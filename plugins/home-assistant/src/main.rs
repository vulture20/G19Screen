// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! G19Screen-Plugin „Home Assistant“: zeigt die Zustände gewählter
//! Entitäten über die REST-Schnittstelle von Home Assistant.
//!
//! Hoch/Runter wählt eine Entität, OK schaltet sie (Lampen, Schalter,
//! Ventilatoren, Rollläden …) oder löst sie aus (Szenen, Skripte, Knöpfe).

#![cfg_attr(windows, windows_subsystem = "windows")]

use std::collections::HashMap;
use std::time::{Duration, Instant};

use g19screen_plugin::{Align, Call, Column, Context, Element, Event, Key, Screen};
use serde::Deserialize;

/// Zeilen, die auf das Display passen.
const ROWS: usize = 9;

/// Zustand einer Entität, wie Home Assistant ihn liefert.
#[derive(Debug, Clone, Deserialize, PartialEq)]
struct State {
    entity_id: String,
    state: String,
    #[serde(default)]
    attributes: Attributes,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
struct Attributes {
    #[serde(default)]
    friendly_name: Option<String>,
    #[serde(default)]
    unit_of_measurement: Option<String>,
    #[serde(default)]
    brightness: Option<f64>,
}

/// Was OK bei einer Entität auslöst: (Domäne, Dienst).
fn action(entity: &str) -> Option<(&'static str, &'static str)> {
    let domain = entity.split('.').next().unwrap_or("");
    Some(match domain {
        "light" | "switch" | "fan" | "input_boolean" | "automation" | "media_player"
        | "humidifier" | "siren" | "remote" => ("homeassistant", "toggle"),
        "cover" => ("cover", "toggle"),
        "lock" => return None, // Schlösser bewusst nicht per Tastendruck
        "scene" => ("scene", "turn_on"),
        "script" => ("script", "turn_on"),
        "button" => ("button", "press"),
        "input_button" => ("input_button", "press"),
        _ => return None,
    })
}

/// Zustand lesbar und farbig.
fn describe(s: &State) -> (String, &'static str) {
    let unit = s.attributes.unit_of_measurement.as_deref().unwrap_or("");
    let on = |t: &str| (t.to_string(), "akzent2");
    let off = |t: &str| (t.to_string(), "grau");
    match s.state.as_str() {
        "on" => match s.attributes.brightness {
            Some(b) if s.entity_id.starts_with("light.") => {
                (format!("An · {} %", (b / 255.0 * 100.0).round()), "akzent2")
            }
            _ => on("An"),
        },
        "off" => off("Aus"),
        "unavailable" => ("nicht erreichbar".into(), "warnung"),
        "unknown" => off("unbekannt"),
        "open" => on("offen"),
        "opening" => on("öffnet"),
        "closed" => off("geschlossen"),
        "closing" => off("schließt"),
        "locked" => off("verriegelt"),
        "unlocked" => ("entriegelt".into(), "warnung"),
        "home" => on("zu Hause"),
        "not_home" => off("unterwegs"),
        "playing" => on("spielt"),
        "paused" => off("pausiert"),
        "idle" => off("bereit"),
        "standby" => off("Standby"),
        "heat" => ("heizen".into(), "heiss"),
        "cool" => ("kühlen".into(), "akzent"),
        "above_horizon" => on("über dem Horizont"),
        "below_horizon" => off("unter dem Horizont"),
        v => {
            // Zahlen mit Komma und Einheit
            if let Ok(n) = v.parse::<f64>() {
                let text = if n.fract() == 0.0 || n.abs() >= 100.0 {
                    format!("{}", n.round())
                } else {
                    format!("{n:.1}").replace('.', ",")
                };
                let text = if unit.is_empty() {
                    text
                } else if unit == "%" || unit.starts_with('°') {
                    format!("{text}{}{unit}", if unit == "%" { " " } else { "" })
                } else {
                    format!("{text} {unit}")
                };
                (text, "text")
            } else if s.entity_id.starts_with("scene.")
                || s.entity_id.starts_with("button.")
                || s.entity_id.starts_with("input_button.")
            {
                ("auslösen".into(), "grau")
            } else {
                (v.to_string(), "text")
            }
        }
    }
}

/// Anzeigename: friendly_name oder die ID ohne Domäne.
fn name(id: &str, s: Option<&State>) -> String {
    s.and_then(|s| s.attributes.friendly_name.clone())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| id.split_once('.').map_or(id, |(_, n)| n).replace('_', " "))
}

/// Einstellungen.
#[derive(Debug, Clone, PartialEq)]
struct Settings {
    url: String,
    token: String,
    entities: Vec<String>,
    verify: bool,
}

impl Settings {
    fn from(ctx: &Context) -> Self {
        Self {
            url: ctx
                .text("adresse", "")
                .trim()
                .trim_end_matches('/')
                .to_string(),
            token: ctx.text("token", "").trim().to_string(),
            entities: ctx
                .text("entitaeten", "")
                .split(|c: char| c.is_whitespace() || c == ',')
                .filter(|s| s.contains('.'))
                .map(|s| s.to_lowercase())
                .collect(),
            verify: !ctx.flag("zertifikat_ignorieren", false),
        }
    }

    /// Fehlende Angaben als Hinweistext.
    fn missing(&self) -> Option<&'static str> {
        if self.url.is_empty() {
            Some("Adresse fehlt")
        } else if !self.url.starts_with("http://") && !self.url.starts_with("https://") {
            Some("Adresse muss mit http:// oder https:// beginnen")
        } else if self.token.is_empty() {
            Some("Zugriffstoken fehlt")
        } else if self.entities.is_empty() {
            Some("Keine Entitäten eingetragen")
        } else {
            None
        }
    }
}

/// Zugriff auf Home Assistant.
trait Api {
    fn state(&mut self, s: &Settings, entity: &str) -> Result<Option<State>, String>;
    fn call(
        &mut self,
        s: &Settings,
        domain: &str,
        service: &str,
        entity: &str,
    ) -> Result<(), String>;
}

#[derive(Default)]
struct Http {
    agent: Option<(bool, g19screen_update::ureq::Agent)>,
}

impl Http {
    fn agent(&mut self, verify: bool) -> &g19screen_update::ureq::Agent {
        if self.agent.as_ref().is_none_or(|(v, _)| *v != verify) {
            let agent = g19screen_update::http_agent(g19screen_update::HttpOptions {
                status_as_error: false,
                verify_certificates: verify,
                timeout: Some(Duration::from_secs(5)),
            });
            self.agent = Some((verify, agent));
        }
        &self.agent.as_ref().expect("gerade gesetzt").1
    }
}

fn net_error(e: g19screen_update::ureq::Error) -> String {
    use g19screen_update::ureq::Error;
    match e {
        Error::Timeout(_) => "Keine Antwort (Zeitüberschreitung)".into(),
        Error::HostNotFound => "Adresse nicht gefunden".into(),
        e if e.to_string().contains("certificate") => {
            "Zertifikat ungültig (selbst signiert? Siehe Einstellungen)".into()
        }
        Error::Io(e) if e.kind() == std::io::ErrorKind::ConnectionRefused => {
            "Verbindung abgelehnt".into()
        }
        _ => "Home Assistant nicht erreichbar".into(),
    }
}

fn check_status(code: u16) -> Result<(), String> {
    match code {
        200..=299 => Ok(()),
        401 | 403 => Err("Zugriffstoken wird abgelehnt".into()),
        c => Err(format!("Home Assistant meldet Fehler {c}")),
    }
}

impl Api for Http {
    fn state(&mut self, s: &Settings, entity: &str) -> Result<Option<State>, String> {
        let mut resp = self
            .agent(s.verify)
            .get(format!("{}/api/states/{entity}", s.url))
            .header("Authorization", format!("Bearer {}", s.token))
            .call()
            .map_err(net_error)?;
        let code = resp.status().as_u16();
        if code == 404 {
            return Ok(None);
        }
        check_status(code)?;
        let body = resp
            .body_mut()
            .read_to_string()
            .map_err(|_| "Antwort unlesbar".to_string())?;
        serde_json::from_str(&body)
            .map(Some)
            .map_err(|_| "Antwort unlesbar (wirklich Home Assistant?)".into())
    }

    fn call(
        &mut self,
        s: &Settings,
        domain: &str,
        service: &str,
        entity: &str,
    ) -> Result<(), String> {
        let resp = self
            .agent(s.verify)
            .post(format!("{}/api/services/{domain}/{service}", s.url))
            .header("Authorization", format!("Bearer {}", s.token))
            .header("Content-Type", "application/json")
            .send(serde_json::json!({ "entity_id": entity }).to_string())
            .map_err(net_error)?;
        check_status(resp.status().as_u16())
    }
}

/// Bildschirm aus den Zuständen.
fn screen(
    settings: &Settings,
    states: &HashMap<String, Option<State>>,
    selected: usize,
    error: Option<&str>,
) -> Screen {
    let mut inhalt = Vec::new();
    if let Some(m) = settings.missing() {
        inhalt.push(Element::space(50.0));
        inhalt.push(Element::styled(m, 16.0, true, None).align(Align::Mitte));
        inhalt.push(
            Element::styled(
                "Bitte in den Einstellungen des Applets eintragen.",
                13.0,
                false,
                Some("grau"),
            )
            .align(Align::Mitte),
        );
        return Screen {
            titel: "Home Assistant".into(),
            inhalt,
            ..Default::default()
        };
    }
    let room = if error.is_some() { ROWS - 1 } else { ROWS };
    let n = settings.entities.len();
    let first = selected
        .saturating_sub(room - 1)
        .min(n.saturating_sub(room));
    inhalt.push(Element::space(2.0));
    for (i, id) in settings.entities.iter().enumerate().skip(first).take(room) {
        let st = states.get(id).and_then(|s| s.as_ref());
        let (value, colour) = match states.get(id) {
            None => ("…".to_string(), "grau"),
            Some(None) => ("unbekannte ID".to_string(), "warnung"),
            Some(Some(s)) => describe(s),
        };
        let sel = i == selected;
        inhalt.push(Element::Spalten {
            spalten: vec![
                Column {
                    breite: 0.05,
                    inhalt: vec![Element::styled(
                        if sel { "›" } else { " " },
                        15.0,
                        true,
                        Some("akzent"),
                    )],
                },
                Column {
                    breite: 0.55,
                    inhalt: vec![Element::styled(
                        name(id, st),
                        15.0,
                        sel,
                        Some(if sel { "text" } else { "grau" }),
                    )],
                },
                Column {
                    breite: 0.40,
                    inhalt: vec![
                        Element::styled(value, 15.0, sel, Some(colour)).align(Align::Rechts)
                    ],
                },
            ],
        });
        inhalt.push(Element::space(2.0));
    }
    if let Some(e) = error {
        inhalt.push(Element::styled(e, 12.0, false, Some("warnung")));
    }
    Screen {
        titel: if n > room {
            format!("Home Assistant · {}/{}", selected + 1, n)
        } else {
            "Home Assistant".into()
        },
        inhalt,
        ..Default::default()
    }
}

struct Plugin<A> {
    api: A,
    states: HashMap<String, Option<State>>,
    selected: usize,
    error: Option<String>,
    next: Instant,
    last: Option<Screen>,
}

impl<A: Api> Plugin<A> {
    fn poll(&mut self, s: &Settings, interval: Duration) {
        self.next = Instant::now() + interval;
        if s.missing().is_some() {
            return;
        }
        self.states.retain(|k, _| s.entities.contains(k));
        for id in &s.entities {
            match self.api.state(s, id) {
                Ok(st) => {
                    self.states.insert(id.clone(), st);
                    self.error = None;
                }
                Err(e) => {
                    self.error = Some(e);
                    // Ist Home Assistant nicht erreichbar, nicht jede Entität
                    // einzeln in die Zeitüberschreitung laufen lassen.
                    break;
                }
            }
        }
    }

    fn show(&mut self, ctx: &mut Context, s: &Settings) {
        self.selected = self.selected.min(s.entities.len().saturating_sub(1));
        let screen = screen(s, &self.states, self.selected, self.error.as_deref());
        if self.last.as_ref() != Some(&screen) {
            ctx.show(&screen);
            self.last = Some(screen);
        }
    }

    fn key(&mut self, ctx: &mut Context, key: Key, interval: Duration) {
        let s = Settings::from(ctx);
        let n = s.entities.len();
        if n == 0 {
            return;
        }
        match key {
            Key::Runter => self.selected = (self.selected + 1) % n,
            Key::Hoch => self.selected = (self.selected + n - 1) % n,
            Key::Ok => {
                let id = &s.entities[self.selected.min(n - 1)];
                if let Some((domain, service)) = action(id) {
                    match self.api.call(&s, domain, service, id) {
                        Ok(()) => {
                            // Home Assistant braucht einen Moment für den neuen Zustand.
                            std::thread::sleep(Duration::from_millis(300));
                            if let Ok(st) = self.api.state(&s, id) {
                                self.states.insert(id.clone(), st);
                            }
                            self.error = None;
                        }
                        Err(e) => self.error = Some(e),
                    }
                }
                // Danach bald noch einmal alles abfragen.
                self.next = Instant::now() + interval.min(Duration::from_secs(2));
            }
            _ => return,
        }
        self.show(ctx, &s);
    }
}

/// Beispiel für `--beispiel` und Tests.
fn sample() -> (Settings, HashMap<String, Option<State>>) {
    let st = |id: &str, state: &str, name: &str, unit: Option<&str>, b: Option<f64>| {
        (
            id.to_string(),
            Some(State {
                entity_id: id.into(),
                state: state.into(),
                attributes: Attributes {
                    friendly_name: Some(name.into()),
                    unit_of_measurement: unit.map(Into::into),
                    brightness: b,
                },
            }),
        )
    };
    let states: HashMap<_, _> = [
        st("light.wohnzimmer", "on", "Wohnzimmer", None, Some(178.0)),
        st("light.flur", "off", "Flur", None, None),
        st("switch.kaffeemaschine", "on", "Kaffeemaschine", None, None),
        st("sensor.aussen", "3.4", "Außentemperatur", Some("°C"), None),
        st(
            "sensor.luftfeuchte",
            "61",
            "Luftfeuchte Bad",
            Some("%"),
            None,
        ),
        st("cover.terrasse", "closed", "Rollladen Terrasse", None, None),
        st("binary_sensor.haustuer", "off", "Haustür", None, None),
        st(
            "sensor.pv_leistung",
            "1834.5",
            "PV-Leistung",
            Some("W"),
            None,
        ),
    ]
    .into_iter()
    .collect();
    let settings = Settings {
        url: "http://homeassistant.local:8123".into(),
        token: "x".into(),
        entities: [
            "light.wohnzimmer",
            "light.flur",
            "switch.kaffeemaschine",
            "sensor.aussen",
            "sensor.luftfeuchte",
            "cover.terrasse",
            "binary_sensor.haustuer",
            "sensor.pv_leistung",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect(),
        verify: true,
    };
    (settings, states)
}

fn main() {
    if std::env::args().any(|a| a == "--beispiel") {
        let (s, states) = sample();
        println!(
            "{}",
            serde_json::to_string(&screen(&s, &states, 0, None)).expect("JSON")
        );
        return;
    }
    let mut plugin = Plugin {
        api: Http::default(),
        states: HashMap::new(),
        selected: 0,
        error: None,
        next: Instant::now(),
        last: None,
    };
    let interval =
        |ctx: &Context| Duration::from_secs(ctx.number("intervall", 10).clamp(2, 300) as u64);
    g19screen_plugin::run(Duration::from_millis(500), move |ctx, call| {
        let s = Settings::from(ctx);
        match call {
            Call::Event(Event::Start { .. }) => {
                plugin.states.clear();
                plugin.last = None;
                plugin.error = None;
                plugin.show(ctx, &s);
                plugin.poll(&s, interval(ctx));
                plugin.show(ctx, &s);
            }
            Call::Event(Event::Sichtbar { sichtbar: true }) => {
                plugin.poll(&s, interval(ctx));
                plugin.show(ctx, &s);
            }
            Call::Event(Event::Taste { taste }) => {
                let i = interval(ctx);
                plugin.key(ctx, taste, i);
            }
            Call::Event(_) => {}
            Call::Tick => {
                if ctx.visible && Instant::now() >= plugin.next {
                    plugin.poll(&s, interval(ctx));
                    plugin.show(ctx, &s);
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descriptions() {
        let (_, states) = sample();
        let d = |id: &str| describe(states[id].as_ref().unwrap()).0;
        assert_eq!(d("light.wohnzimmer"), "An · 70 %");
        assert_eq!(d("light.flur"), "Aus");
        assert_eq!(d("sensor.aussen"), "3,4°C");
        assert_eq!(d("sensor.luftfeuchte"), "61 %");
        assert_eq!(d("sensor.pv_leistung"), "1835 W");
        assert_eq!(d("cover.terrasse"), "geschlossen");
    }

    #[test]
    fn actions_and_names() {
        assert_eq!(action("light.x"), Some(("homeassistant", "toggle")));
        assert_eq!(action("cover.x"), Some(("cover", "toggle")));
        assert_eq!(action("scene.abend"), Some(("scene", "turn_on")));
        assert_eq!(action("lock.haustuer"), None);
        assert_eq!(action("sensor.x"), None);
        assert_eq!(name("light.ess_tisch", None), "ess tisch");
    }

    #[derive(Default)]
    struct Fake {
        on: bool,
        calls: Vec<String>,
    }

    impl Api for Fake {
        fn state(&mut self, _: &Settings, entity: &str) -> Result<Option<State>, String> {
            Ok((entity == "light.a").then(|| State {
                entity_id: entity.into(),
                state: if self.on { "on" } else { "off" }.into(),
                attributes: Attributes::default(),
            }))
        }

        fn call(&mut self, _: &Settings, d: &str, sv: &str, e: &str) -> Result<(), String> {
            self.calls.push(format!("{d}.{sv} {e}"));
            self.on = !self.on;
            Ok(())
        }
    }

    #[test]
    fn toggle_and_select() {
        let mut ctx = Context::default();
        ctx.settings = serde_json::from_str(
            r#"{"adresse":"http://ha:8123/","token":"t","entitaeten":"light.a, sensor.fehlt"}"#,
        )
        .unwrap();
        let s = Settings::from(&ctx);
        assert_eq!(s.url, "http://ha:8123");
        let mut p = Plugin {
            api: Fake::default(),
            states: HashMap::new(),
            selected: 0,
            error: None,
            next: Instant::now(),
            last: None,
        };
        p.poll(&s, Duration::from_secs(10));
        p.show(&mut ctx, &s);
        let json = serde_json::to_string(p.last.as_ref().unwrap()).unwrap();
        assert!(json.contains("Aus") && json.contains("unbekannte ID"));
        p.key(&mut ctx, Key::Ok, Duration::from_secs(10));
        assert_eq!(p.api.calls, vec!["homeassistant.toggle light.a"]);
        let json = serde_json::to_string(p.last.as_ref().unwrap()).unwrap();
        assert!(json.contains("\"An\""));
        p.key(&mut ctx, Key::Runter, Duration::from_secs(10));
        assert_eq!(p.selected, 1);
        p.key(&mut ctx, Key::Ok, Duration::from_secs(10));
        assert_eq!(p.api.calls.len(), 1, "Sensoren werden nicht geschaltet");
    }

    #[test]
    fn missing_settings() {
        let ctx = Context::default();
        let s = Settings::from(&ctx);
        let json = serde_json::to_string(&screen(&s, &HashMap::new(), 0, None)).unwrap();
        assert!(json.contains("Adresse fehlt"));
    }
}
