// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! G19Screen-Plugin „Spritpreise“: aktuelle Preise der Tankstellen im
//! Umkreis, die günstigste oben.
//!
//! Daten: Tankerkönig (<https://creativecommons.tankerkoenig.de>), Daten der
//! Markttransparenzstelle für Kraftstoffe, Lizenz CC BY 4.0. Tankerkönig
//! erlaubt automatischen Abfragen höchstens alle 5 Minuten; eine Abfrage mit
//! `type=all` liefert alle Sorten auf einmal, das Umschalten der Sorte
//! braucht also keine neue Abfrage.
//!
//! Links/Rechts wechselt die Sorte, OK sortiert nach Preis oder Entfernung,
//! Hoch/Runter blättert.

#![cfg_attr(windows, windows_subsystem = "windows")]

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use g19screen_plugin::{Align, Call, Column, Context, Element, Event, Key, Screen};
use serde::Deserialize;

/// Zeilen auf dem Display.
const ROWS: usize = 7;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fuel {
    E5,
    E10,
    Diesel,
}

impl Fuel {
    const ALL: [Fuel; 3] = [Fuel::E5, Fuel::E10, Fuel::Diesel];

    fn from(s: &str) -> Self {
        match s {
            "e5" => Fuel::E5,
            "diesel" => Fuel::Diesel,
            _ => Fuel::E10,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Fuel::E5 => "Super E5",
            Fuel::E10 => "Super E10",
            Fuel::Diesel => "Diesel",
        }
    }
}

#[derive(Debug, Clone, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
struct Station {
    #[serde(default)]
    name: String,
    #[serde(default)]
    brand: String,
    #[serde(default)]
    street: String,
    #[serde(default)]
    place: String,
    #[serde(default)]
    dist: f64,
    #[serde(default, deserialize_with = "price")]
    e5: Option<f64>,
    #[serde(default, deserialize_with = "price")]
    e10: Option<f64>,
    #[serde(default, deserialize_with = "price")]
    diesel: Option<f64>,
    #[serde(default)]
    is_open: bool,
}

/// Preise kommen als Zahl, bei fehlender Sorte als `false` oder `null`.
fn price<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<f64>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(v.as_f64().filter(|p| *p > 0.0))
}

impl Station {
    fn price(&self, f: Fuel) -> Option<f64> {
        match f {
            Fuel::E5 => self.e5,
            Fuel::E10 => self.e10,
            Fuel::Diesel => self.diesel,
        }
    }

    /// Kurzer Name: Marke, sonst Name; dazu die Straße.
    fn label(&self) -> (String, String) {
        let brand = if self.brand.trim().is_empty() {
            self.name.trim()
        } else {
            self.brand.trim()
        };
        let street = title_case(self.street.trim());
        (brand.to_string(), street)
    }
}

/// „HAUPTSTRASSE“ → „Hauptstrasse“ (manche Tankstellen melden Großbuchstaben).
fn title_case(s: &str) -> String {
    if s.chars().any(|c| c.is_lowercase()) {
        return s.to_string();
    }
    s.split(' ')
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(f) => f
                    .to_uppercase()
                    .chain(c.flat_map(char::to_lowercase))
                    .collect(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Debug, Deserialize)]
struct ListResponse {
    #[serde(default)]
    ok: bool,
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    stations: Vec<Station>,
}

/// Preis wie an der Tankstelle: „1,78“ und die kleine „9“.
fn price_parts(p: f64) -> (String, String) {
    let milli = (p * 1000.0).round() as i64;
    (
        format!("{},{:02}", milli / 1000, milli / 10 % 100),
        format!("{}", milli % 10),
    )
}

fn km(d: f64) -> String {
    if d < 10.0 {
        format!("{d:.1} km").replace('.', ",")
    } else {
        format!("{d:.0} km")
    }
}

struct View<'a> {
    place: &'a str,
    stations: &'a [Station],
    fuel: Fuel,
    by_price: bool,
    closed: bool,
    error: Option<&'a str>,
    age_min: Option<u64>,
}

fn screen(v: &View, scroll: &mut usize) -> Screen {
    let mut list: Vec<&Station> = v
        .stations
        .iter()
        .filter(|s| s.price(v.fuel).is_some() && (v.closed || s.is_open))
        .collect();
    if v.by_price {
        list.sort_by(|a, b| {
            (!a.is_open, a.price(v.fuel))
                .partial_cmp(&(!b.is_open, b.price(v.fuel)))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
    } else {
        list.sort_by(|a, b| {
            a.dist
                .partial_cmp(&b.dist)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
    }
    let cheapest = list
        .iter()
        .filter(|s| s.is_open)
        .filter_map(|s| s.price(v.fuel))
        .fold(f64::MAX, f64::min);

    let mut inhalt = vec![];
    if list.is_empty() {
        inhalt.push(Element::space(50.0));
        let (a, b) = match v.error {
            Some(e) => ("Keine Preise abrufbar", e),
            None if v.stations.is_empty() => ("Lade Preise …", ""),
            None => ("Keine offene Tankstelle", "mit dieser Sorte im Umkreis"),
        };
        inhalt.push(Element::styled(a, 16.0, true, None).align(Align::Mitte));
        inhalt.push(Element::styled(b, 13.0, false, Some("grau")).align(Align::Mitte));
    } else {
        *scroll = (*scroll).min(list.len().saturating_sub(ROWS));
        for s in list.iter().skip(*scroll).take(ROWS) {
            let p = s.price(v.fuel).unwrap_or_default();
            let (main, tenth) = price_parts(p);
            let best = s.is_open && (p - cheapest).abs() < 0.0005;
            let colour = if !s.is_open {
                "grau"
            } else if best {
                "akzent2"
            } else {
                "text"
            };
            let (brand, street) = s.label();
            inhalt.push(Element::Spalten {
                spalten: vec![
                    Column {
                        breite: 0.58,
                        inhalt: vec![
                            Element::styled(
                                brand,
                                13.0,
                                best,
                                Some(if s.is_open { "text" } else { "grau" }),
                            ),
                            Element::styled(
                                if s.is_open {
                                    format!("{} · {street}", km(s.dist))
                                } else {
                                    format!("geschlossen · {street}")
                                },
                                10.0,
                                false,
                                Some("grau"),
                            ),
                        ],
                    },
                    Column {
                        breite: 0.36,
                        inhalt: vec![
                            Element::styled(main, 22.0, true, Some(colour)).align(Align::Rechts)
                        ],
                    },
                    Column {
                        breite: 0.06,
                        inhalt: vec![Element::styled(tenth, 12.0, true, Some(colour))],
                    },
                ],
            });
        }
        if let Some(e) = v.error {
            inhalt.push(Element::styled(e, 11.0, false, Some("warnung")));
        }
    }
    let age = match v.age_min {
        Some(0) => " · gerade eben".to_string(),
        Some(m) => format!(" · vor {m} min"),
        None => String::new(),
    };
    inhalt.push(
        Element::styled(
            format!(
                "{}{age} · tankerkoenig.de (CC BY 4.0)",
                if v.by_price {
                    "nach Preis"
                } else {
                    "nach Entfernung"
                }
            ),
            10.0,
            false,
            Some("grau"),
        )
        .align(Align::Rechts),
    );
    Screen {
        titel: if v.place.is_empty() {
            v.fuel.name().to_string()
        } else {
            format!("{} · {}", v.fuel.name(), v.place)
        },
        inhalt,
        ..Default::default()
    }
}

/// Zugriff auf Ortssuche und Tankerkönig.
trait Api {
    fn locate(&mut self, query: &str) -> Result<(String, f64, f64), String>;
    fn list(&mut self, key: &str, lat: f64, lon: f64, radius: u32) -> Result<Vec<Station>, String>;
}

struct Http {
    agent: g19screen_update::ureq::Agent,
}

fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// „48.37, 10.89“ oder „48,37 10,89“ als Koordinaten.
fn coordinates(s: &str) -> Option<(f64, f64)> {
    let parts: Vec<&str> = s.split([',', ';', ' ']).filter(|p| !p.is_empty()).collect();
    // „48,37 10,89“: Komma als Dezimaltrenner
    let nums: Vec<f64> = if parts.len() == 4 {
        vec![
            format!("{}.{}", parts[0], parts[1]).parse().ok()?,
            format!("{}.{}", parts[2], parts[3]).parse().ok()?,
        ]
    } else if parts.len() == 2 {
        vec![parts[0].parse().ok()?, parts[1].parse().ok()?]
    } else {
        return None;
    };
    let (lat, lon) = (nums[0], nums[1]);
    ((-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon)).then_some((lat, lon))
}

#[derive(Deserialize)]
struct GeoResponse {
    #[serde(default)]
    results: Vec<GeoResult>,
}

#[derive(Deserialize)]
struct GeoResult {
    name: String,
    latitude: f64,
    longitude: f64,
}

impl Http {
    fn get(&self, url: &str) -> Result<String, String> {
        self.agent
            .get(url)
            .call()
            .map_err(|e| match e {
                g19screen_update::ureq::Error::StatusCode(c) => format!("Dienst meldet Fehler {c}"),
                _ => "nicht erreichbar".to_string(),
            })?
            .body_mut()
            .read_to_string()
            .map_err(|_| "Antwort unlesbar".into())
    }
}

impl Api for Http {
    fn locate(&mut self, query: &str) -> Result<(String, f64, f64), String> {
        if let Some((lat, lon)) = coordinates(query) {
            return Ok((String::new(), lat, lon));
        }
        let body = self.get(&format!(
            "https://geocoding-api.open-meteo.com/v1/search?name={}&count=1&language=de&countryCode=DE&format=json",
            encode(query.trim())
        ))?;
        let r: GeoResponse = serde_json::from_str(&body).map_err(|_| "Antwort unlesbar")?;
        let g = r
            .results
            .into_iter()
            .next()
            .ok_or_else(|| format!("Ort „{}“ nicht gefunden", query.trim()))?;
        Ok((g.name, g.latitude, g.longitude))
    }

    fn list(&mut self, key: &str, lat: f64, lon: f64, radius: u32) -> Result<Vec<Station>, String> {
        let body = self.get(&format!(
            "https://creativecommons.tankerkoenig.de/json/list.php?lat={lat:.5}&lng={lon:.5}&rad={radius}&sort=dist&type=all&apikey={}",
            encode(key.trim())
        ))?;
        let r: ListResponse = serde_json::from_str(&body).map_err(|_| "Antwort unlesbar")?;
        if !r.ok {
            let m = r.message.unwrap_or_default();
            return Err(
                if m.to_lowercase().contains("apikey") || m.to_lowercase().contains("key") {
                    "API-Schlüssel ungültig".into()
                } else if m.is_empty() {
                    "Tankerkönig meldet einen Fehler".into()
                } else {
                    m
                },
            );
        }
        Ok(r.stations)
    }
}

struct State<A> {
    api: A,
    located: Option<(String, String, f64, f64)>,
    stations: Vec<Station>,
    fetched: Option<Instant>,
    error: Option<String>,
    next: Instant,
    fuel: Fuel,
    by_price: bool,
    scroll: usize,
    last: Option<Screen>,
}

/// Zufällige Verzögerung bis 30 s, damit nicht alle zur selben Zeit fragen.
fn jitter() -> Duration {
    let n = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .subsec_nanos();
    Duration::from_millis(u64::from(n % 30_000))
}

impl<A: Api> State<A> {
    fn refresh(&mut self, ctx: &Context) {
        let minutes = ctx.number("intervall", 10).clamp(5, 120) as u64;
        self.next = Instant::now() + Duration::from_secs(minutes * 60) + jitter();
        let key = ctx.text("api_schluessel", "");
        let place = ctx.text("ort", "");
        if key.trim().is_empty() {
            self.error = Some("API-Schlüssel fehlt (Einstellungen)".into());
            return;
        }
        if place.trim().is_empty() {
            self.error = Some("Ort fehlt (Einstellungen)".into());
            return;
        }
        if self.located.as_ref().is_none_or(|(q, ..)| *q != place) {
            match self.api.locate(&place) {
                Ok((name, lat, lon)) => self.located = Some((place.clone(), name, lat, lon)),
                Err(e) => {
                    self.error = Some(e);
                    self.next = Instant::now() + Duration::from_secs(300);
                    return;
                }
            }
        }
        let (_, _, lat, lon) = self.located.clone().expect("gerade gesetzt");
        let radius = ctx.number("umkreis", 5).clamp(1, 25) as u32;
        match self.api.list(&key, lat, lon, radius) {
            Ok(s) => {
                self.stations = s;
                self.fetched = Some(Instant::now());
                self.error = None;
            }
            Err(e) => {
                self.error = Some(e);
                // nicht öfter als erlaubt erneut versuchen
                self.next = Instant::now() + Duration::from_secs(300) + jitter();
            }
        }
    }

    fn show(&mut self, ctx: &mut Context) {
        let name = self
            .located
            .as_ref()
            .map(|(q, n, ..)| if n.is_empty() { q.clone() } else { n.clone() })
            .unwrap_or_default();
        let view = View {
            place: &name,
            stations: &self.stations,
            fuel: self.fuel,
            by_price: self.by_price,
            closed: ctx.flag("geschlossene", false),
            error: self.error.as_deref(),
            age_min: self.fetched.map(|t| t.elapsed().as_secs() / 60),
        };
        let mut scroll = self.scroll;
        let s = screen(&view, &mut scroll);
        self.scroll = scroll;
        if self.last.as_ref() != Some(&s) {
            ctx.show(&s);
            self.last = Some(s);
        }
    }

    fn key(&mut self, ctx: &mut Context, key: Key) {
        match key {
            Key::Links | Key::Rechts => {
                let i = Fuel::ALL.iter().position(|f| *f == self.fuel).unwrap_or(0);
                let n = Fuel::ALL.len();
                self.fuel = Fuel::ALL[if key == Key::Rechts {
                    (i + 1) % n
                } else {
                    (i + n - 1) % n
                }];
                self.scroll = 0;
            }
            Key::Ok => {
                self.by_price = !self.by_price;
                self.scroll = 0;
            }
            Key::Runter => self.scroll += 1,
            Key::Hoch => self.scroll = self.scroll.saturating_sub(1),
        }
        self.show(ctx);
    }
}

/// Beispiel für `--beispiel` und Tests.
fn sample() -> Vec<Station> {
    let s = |brand: &str, street: &str, dist: f64, e5: f64, e10: f64, diesel: f64, open: bool| {
        Station {
            name: format!("{brand} Tankstelle"),
            brand: brand.into(),
            street: street.into(),
            place: "Augsburg".into(),
            dist,
            e5: Some(e5),
            e10: Some(e10),
            diesel: Some(diesel),
            is_open: open,
        }
    };
    vec![
        s("ARAL", "Haunstetter Straße", 0.8, 1.839, 1.779, 1.689, true),
        s("JET", "Friedberger Str.", 1.4, 1.799, 1.739, 1.649, true),
        s(
            "Shell",
            "Donauwörther Straße",
            2.1,
            1.859,
            1.799,
            1.709,
            true,
        ),
        s("AVIA", "GÖGGINGER STRASSE", 2.6, 1.819, 1.759, 1.669, true),
        s("HEM", "Neusässer Str.", 3.3, 1.809, 1.749, 1.659, true),
        s(
            "Esso",
            "Bgm.-Aurnhammer-Str.",
            3.9,
            1.849,
            1.789,
            1.699,
            false,
        ),
        s("Star", "Ulmer Straße", 4.4, 1.829, 1.769, 1.679, true),
    ]
}

fn main() {
    if std::env::args().any(|a| a == "--beispiel") {
        let stations = sample();
        let v = View {
            place: "Augsburg",
            stations: &stations,
            fuel: Fuel::E10,
            by_price: true,
            closed: false,
            error: None,
            age_min: Some(3),
        };
        println!(
            "{}",
            serde_json::to_string(&screen(&v, &mut 0)).expect("JSON")
        );
        return;
    }
    let mut state = State {
        api: Http {
            agent: g19screen_update::http_agent(g19screen_update::HttpOptions {
                timeout: Some(Duration::from_secs(15)),
                ..Default::default()
            }),
        },
        located: None,
        stations: Vec::new(),
        fetched: None,
        error: None,
        next: Instant::now(),
        fuel: Fuel::E10,
        by_price: true,
        scroll: 0,
        last: None,
    };
    g19screen_plugin::run(Duration::from_secs(5), move |ctx, call| match call {
        Call::Event(Event::Start { .. }) => {
            state.fuel = Fuel::from(&ctx.text("sorte", "e10"));
            state.located = None;
            state.stations.clear();
            state.fetched = None;
            state.next = Instant::now();
            state.last = None;
            state.show(ctx);
        }
        Call::Event(Event::Sichtbar { sichtbar: true }) => {
            if Instant::now() >= state.next {
                state.refresh(ctx);
            }
            state.show(ctx);
        }
        Call::Event(Event::Taste { taste }) => state.key(ctx, taste),
        Call::Event(_) => {}
        Call::Tick => {
            if ctx.visible {
                if Instant::now() >= state.next {
                    state.refresh(ctx);
                }
                state.show(ctx);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tankerkoenig() {
        let json = r#"{"ok":true,"license":"CC BY 4.0 -  https://creativecommons.tankerkoenig.de","data":"MTS-K","status":"ok",
            "stations":[{"id":"474e5046-deaf-4f9b-9a32-9797b778f047","name":"TOTAL BERLIN","brand":"TOTAL",
            "street":"MARGARETE-SOMMER-STR.","place":"BERLIN","lat":52.53083,"lng":13.440946,"dist":1.1,
            "diesel":1.109,"e5":1.339,"e10":false,"isOpen":true,"houseNumber":"2","postCode":10407}]}"#;
        let r: ListResponse = serde_json::from_str(json).unwrap();
        assert!(r.ok);
        let s = &r.stations[0];
        assert_eq!(s.e5, Some(1.339));
        assert_eq!(s.e10, None);
        assert_eq!(
            s.label(),
            ("TOTAL".to_string(), "Margarete-sommer-str.".to_string())
        );
        let err: ListResponse =
            serde_json::from_str(r#"{"ok":false,"message":"apikey nicht angegeben, falsch, oder im falschen Format","status":"error"}"#).unwrap();
        assert!(!err.ok);
    }

    #[test]
    fn formatting() {
        assert_eq!(price_parts(1.789), ("1,78".into(), "9".into()));
        assert_eq!(price_parts(1.7), ("1,70".into(), "0".into()));
        assert_eq!(km(0.84), "0,8 km");
        assert_eq!(km(12.4), "12 km");
        assert_eq!(coordinates("48.37, 10.89"), Some((48.37, 10.89)));
        assert_eq!(coordinates("48,37 10,89"), Some((48.37, 10.89)));
        assert_eq!(coordinates("Augsburg"), None);
        assert_eq!(coordinates("86150"), None);
    }

    #[test]
    fn sorting_and_switching() {
        let stations = sample();
        let mut v = View {
            place: "Augsburg",
            stations: &stations,
            fuel: Fuel::E10,
            by_price: true,
            closed: false,
            error: None,
            age_min: None,
        };
        let json = serde_json::to_string(&screen(&v, &mut 0)).unwrap();
        // JET ist am günstigsten, steht oben; Esso ist zu und fehlt
        let jet = json.find("JET").unwrap();
        let aral = json.find("ARAL").unwrap();
        assert!(jet < aral);
        assert!(!json.contains("Esso"));
        assert!(json.contains("1,73") && json.contains("akzent2"));
        v.by_price = false;
        v.closed = true;
        let json = serde_json::to_string(&screen(&v, &mut 0)).unwrap();
        assert!(json.find("ARAL").unwrap() < json.find("JET").unwrap());
        assert!(json.contains("geschlossen"));
        v.fuel = Fuel::Diesel;
        let s = screen(&v, &mut 0);
        assert_eq!(s.titel, "Diesel · Augsburg");
    }

    struct Fake {
        calls: u32,
    }

    impl Api for Fake {
        fn locate(&mut self, q: &str) -> Result<(String, f64, f64), String> {
            Ok((q.to_string(), 48.0, 10.0))
        }

        fn list(&mut self, _: &str, _: f64, _: f64, _: u32) -> Result<Vec<Station>, String> {
            self.calls += 1;
            Ok(sample())
        }
    }

    #[test]
    fn keys_do_not_refetch() {
        let mut ctx = Context::default();
        ctx.settings = serde_json::from_str(r#"{"api_schluessel":"k","ort":"Augsburg"}"#).unwrap();
        let mut s = State {
            api: Fake { calls: 0 },
            located: None,
            stations: vec![],
            fetched: None,
            error: None,
            next: Instant::now(),
            fuel: Fuel::E10,
            by_price: true,
            scroll: 0,
            last: None,
        };
        s.refresh(&ctx);
        s.key(&mut ctx, Key::Rechts);
        assert_eq!(s.fuel, Fuel::Diesel);
        s.key(&mut ctx, Key::Ok);
        assert!(!s.by_price);
        assert_eq!(s.api.calls, 1, "Sorte und Sortierung ohne neue Abfrage");
        let mut ctx = Context::default();
        let mut s2 = State {
            api: Fake { calls: 0 },
            ..s
        };
        s2.refresh(&ctx);
        assert!(s2.error.as_deref().unwrap().contains("API-Schlüssel"));
        s2.show(&mut ctx);
    }
}
