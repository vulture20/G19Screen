// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! G19Screen-Plugin „Abfahrten“: die nächsten Abfahrten an einer Haltestelle
//! mit Linie, Ziel, Gleis und Verspätung.
//!
//! Die Daten kommen von Transitous (<https://transitous.org>), einem freien,
//! gemeinschaftlich betriebenen Auskunftsdienst auf Basis offener
//! Fahrplandaten (für Deutschland DELFI mit Echtzeit). Nutzungsbedingungen:
//! nur nichtkommerziell, mit Quellenangabe und erkennbarem User-Agent.
//!
//! Hoch/Runter wechselt zwischen mehreren Haltestellen.

#![cfg_attr(windows, windows_subsystem = "windows")]

use std::collections::HashMap;
use std::time::{Duration, Instant};

use chrono::{DateTime, Local, Utc};
use g19screen_plugin::{Align, Call, Column, Context, Element, Event, Key, Screen};
use serde::Deserialize;

const API: &str = "https://api.transitous.org/api";

/// Erkennbarer User-Agent mit Kontakt, wie Transitous es verlangt.
const USER_AGENT: &str = concat!(
    "g19screen-abfahrten/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/vulture20/G19Screen)"
);

/// Zeilen auf dem Display.
const ROWS: usize = 8;

#[derive(Debug, Clone, PartialEq)]
struct Stop {
    id: String,
    name: String,
}

#[derive(Debug, Deserialize)]
struct GeoMatch {
    #[serde(default, rename = "type")]
    kind: String,
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct StopTimes {
    #[serde(default)]
    stop_times: Vec<StopTime>,
}

#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
struct StopTime {
    #[serde(default)]
    place: Place,
    #[serde(default)]
    mode: String,
    #[serde(default)]
    real_time: bool,
    #[serde(default)]
    headsign: String,
    #[serde(default)]
    route_short_name: String,
    #[serde(default)]
    display_name: String,
    #[serde(default)]
    cancelled: bool,
    #[serde(default)]
    trip_cancelled: bool,
}

#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Place {
    #[serde(default)]
    name: String,
    #[serde(default)]
    departure: Option<DateTime<Utc>>,
    #[serde(default)]
    scheduled_departure: Option<DateTime<Utc>>,
    #[serde(default)]
    track: Option<String>,
    #[serde(default)]
    scheduled_track: Option<String>,
}

impl StopTime {
    fn line(&self) -> String {
        let l = if self.display_name.is_empty() {
            &self.route_short_name
        } else {
            &self.display_name
        };
        l.trim().to_string()
    }

    fn cancelled(&self) -> bool {
        self.cancelled || self.trip_cancelled
    }

    /// Tatsächliche (oder geplante) Abfahrt.
    fn when(&self) -> Option<DateTime<Utc>> {
        self.place.departure.or(self.place.scheduled_departure)
    }

    /// Verspätung in Minuten, falls bekannt.
    fn delay(&self) -> Option<i64> {
        let (Some(real), Some(plan)) = (self.place.departure, self.place.scheduled_departure)
        else {
            return None;
        };
        self.real_time.then(|| (real - plan).num_minutes())
    }
}

/// Farbe der Linie nach Verkehrsmittel.
fn mode_colour(mode: &str) -> &'static str {
    match mode {
        "HIGHSPEED_RAIL" | "LONG_DISTANCE" | "NIGHT_RAIL" => "heiss",
        "REGIONAL_RAIL" | "REGIONAL_FAST_RAIL" | "RAIL" => "warnung",
        "SUBURBAN" | "METRO" => "akzent2",
        "SUBWAY" => "#3b82f6",
        "TRAM" => "#e11d48",
        "BUS" | "COACH" => "#a855f7",
        "FERRY" => "#0ea5e9",
        _ => "akzent",
    }
}

/// Abfahrtszeit für die Anzeige: in den nächsten 30 Minuten relativ.
fn time_label(when: DateTime<Utc>, now: DateTime<Utc>) -> String {
    let mins = (when - now).num_seconds().div_euclid(60);
    if mins <= 0 {
        "jetzt".into()
    } else if mins < 30 {
        format!("{mins} min")
    } else {
        when.with_timezone(&Local).format("%H:%M").to_string()
    }
}

fn row(st: &StopTime, now: DateTime<Utc>) -> Element {
    let line = st.line();
    let cancelled = st.cancelled();
    let (time, time_colour) = match st.when() {
        Some(w) => (time_label(w, now), if cancelled { "grau" } else { "text" }),
        None => ("?".into(), "grau"),
    };
    let delay = match st.delay() {
        Some(d) if d > 0 && !cancelled => {
            Some((format!("+{d}"), if d >= 5 { "heiss" } else { "warnung" }))
        }
        _ => None,
    };
    let track_changed = st.place.track.is_some()
        && st.place.scheduled_track.is_some()
        && st.place.track != st.place.scheduled_track;
    let track = st
        .place
        .track
        .clone()
        .or(st.place.scheduled_track.clone())
        .unwrap_or_default();
    Element::Spalten {
        spalten: vec![
            Column {
                breite: 0.20,
                inhalt: vec![Element::styled(
                    if line.is_empty() { "–".into() } else { line },
                    13.0,
                    true,
                    Some(mode_colour(&st.mode)),
                )],
            },
            Column {
                breite: 0.44,
                inhalt: vec![if cancelled {
                    Element::styled(
                        format!("fällt aus · {}", st.headsign.trim()),
                        13.0,
                        false,
                        Some("warnung"),
                    )
                } else {
                    Element::styled(st.headsign.trim(), 13.0, false, Some("text"))
                }],
            },
            Column {
                breite: 0.09,
                inhalt: vec![Element::styled(
                    track,
                    12.0,
                    track_changed,
                    Some(if track_changed { "warnung" } else { "grau" }),
                )
                .align(Align::Mitte)],
            },
            Column {
                breite: 0.18,
                inhalt: vec![
                    Element::styled(time, 13.0, true, Some(time_colour)).align(Align::Rechts)
                ],
            },
            Column {
                breite: 0.09,
                inhalt: vec![match delay {
                    Some((d, c)) => Element::styled(d, 11.0, false, Some(c)).align(Align::Rechts),
                    None => Element::space(0.0),
                }],
            },
        ],
    }
}

fn screen(
    stop: Option<&Stop>,
    index: usize,
    count: usize,
    deps: &[StopTime],
    now: DateTime<Utc>,
    walk: i64,
    error: Option<&str>,
) -> Screen {
    let mut inhalt = vec![];
    let reachable: Vec<&StopTime> = deps
        .iter()
        .filter(|d| {
            d.when()
                .is_some_and(|w| (w - now).num_seconds() >= walk * 60 - 30)
        })
        .take(ROWS)
        .collect();
    if reachable.is_empty() {
        inhalt.push(Element::space(50.0));
        let (a, b) = match error {
            Some(e) => ("Keine Abfahrten abrufbar", e.to_string()),
            None if stop.is_none() => ("Lade Abfahrten …", String::new()),
            None => ("Keine Abfahrten", "in der nächsten Zeit".to_string()),
        };
        inhalt.push(Element::styled(a, 16.0, true, None).align(Align::Mitte));
        inhalt.push(Element::styled(b, 13.0, false, Some("grau")).align(Align::Mitte));
    } else {
        for d in reachable {
            inhalt.push(row(d, now));
            inhalt.push(Element::space(1.0));
        }
        if let Some(e) = error {
            inhalt.push(Element::styled(e, 11.0, false, Some("warnung")));
        }
    }
    inhalt.push(
        Element::styled("Daten: transitous.org", 10.0, false, Some("grau")).align(Align::Rechts),
    );
    let name = stop.map_or("Abfahrten".to_string(), |s| s.name.clone());
    Screen {
        titel: if count > 1 {
            format!("{name} ({}/{count})", index + 1)
        } else {
            name
        },
        inhalt,
        ..Default::default()
    }
}

/// Zugriff auf Transitous.
trait Api {
    fn find(&mut self, name: &str) -> Result<Stop, String>;
    fn departures(&mut self, stop: &Stop) -> Result<Vec<StopTime>, String>;
}

struct Http {
    agent: g19screen_update::ureq::Agent,
}

impl Http {
    fn new() -> Self {
        Self {
            agent: g19screen_update::http_agent(g19screen_update::HttpOptions {
                timeout: Some(Duration::from_secs(15)),
                ..Default::default()
            }),
        }
    }

    fn get(&self, url: &str) -> Result<String, String> {
        self.agent
            .get(url)
            .header("User-Agent", USER_AGENT)
            .call()
            .map_err(|e| match e {
                g19screen_update::ureq::Error::StatusCode(429) => {
                    "zu viele Anfragen, kurz warten".to_string()
                }
                g19screen_update::ureq::Error::StatusCode(c) => format!("Dienst meldet Fehler {c}"),
                _ => "Transitous nicht erreichbar".to_string(),
            })?
            .body_mut()
            .with_config()
            .limit(8 * 1024 * 1024)
            .read_to_string()
            .map_err(|_| "Antwort unlesbar".into())
    }
}

/// Einfache Prozentkodierung.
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

impl Api for Http {
    fn find(&mut self, name: &str) -> Result<Stop, String> {
        let body = self.get(&format!(
            "{API}/v1/geocode?text={}&type=STOP&language=de",
            encode(name)
        ))?;
        let matches: Vec<GeoMatch> =
            serde_json::from_str(&body).map_err(|_| "Antwort unlesbar".to_string())?;
        matches
            .into_iter()
            .find(|m| m.kind.eq_ignore_ascii_case("STOP") && !m.id.is_empty())
            .map(|m| Stop {
                id: m.id,
                name: m.name,
            })
            .ok_or_else(|| format!("Haltestelle „{name}“ nicht gefunden"))
    }

    fn departures(&mut self, stop: &Stop) -> Result<Vec<StopTime>, String> {
        let body = self.get(&format!(
            "{API}/v6/stoptimes?stopId={}&n=20",
            encode(&stop.id)
        ))?;
        let st: StopTimes =
            serde_json::from_str(&body).map_err(|_| "Antwort unlesbar".to_string())?;
        Ok(st.stop_times)
    }
}

/// Haltestellen aus der Einstellung.
fn names(setting: &str) -> Vec<String> {
    setting
        .split([';', '\n'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect()
}

struct State<A> {
    api: A,
    stops: HashMap<String, Stop>,
    index: usize,
    deps: Vec<StopTime>,
    error: Option<String>,
    next: Instant,
    last: Option<Screen>,
}

impl<A: Api> State<A> {
    fn refresh(&mut self, ctx: &Context) {
        let interval = ctx.number("intervall", 60).clamp(30, 600) as u64;
        self.next = Instant::now() + Duration::from_secs(interval);
        let list = names(&ctx.text("haltestellen", ""));
        if list.is_empty() {
            self.error = Some("Keine Haltestelle eingetragen".into());
            self.deps.clear();
            return;
        }
        self.index %= list.len();
        let name = &list[self.index];
        let stop = match self.stops.get(name) {
            Some(s) => s.clone(),
            None => match self.api.find(name) {
                Ok(s) => {
                    self.stops.insert(name.clone(), s.clone());
                    s
                }
                Err(e) => {
                    self.error = Some(e);
                    self.deps.clear();
                    return;
                }
            },
        };
        match self.api.departures(&stop) {
            Ok(d) => {
                self.deps = d;
                self.error = None;
            }
            Err(e) => self.error = Some(e),
        }
    }

    fn show(&mut self, ctx: &mut Context) {
        let list = names(&ctx.text("haltestellen", ""));
        let stop = list.get(self.index).and_then(|n| self.stops.get(n));
        let s = screen(
            stop,
            self.index,
            list.len(),
            &self.deps,
            Utc::now(),
            ctx.number("fussweg", 0).clamp(0, 30),
            self.error.as_deref(),
        );
        if self.last.as_ref() != Some(&s) {
            ctx.show(&s);
            self.last = Some(s);
        }
    }

    fn key(&mut self, ctx: &mut Context, key: Key) {
        let n = names(&ctx.text("haltestellen", "")).len().max(1);
        match key {
            Key::Runter => self.index = (self.index + 1) % n,
            Key::Hoch => self.index = (self.index + n - 1) % n,
            Key::Ok => {}
            _ => return,
        }
        self.deps.clear();
        self.last = None;
        self.show(ctx);
        self.refresh(ctx);
        self.show(ctx);
    }
}

/// Beispiel für `--beispiel` und Tests.
fn sample(now: DateTime<Utc>) -> Vec<StopTime> {
    let st = |mode: &str, line: &str, to: &str, min: i64, delay: i64, track: &str, cancel: bool| {
        let plan = now + chrono::Duration::minutes(min);
        StopTime {
            place: Place {
                name: "Berlin Hbf".into(),
                departure: Some(plan + chrono::Duration::minutes(delay)),
                scheduled_departure: Some(plan),
                track: Some(track.into()),
                scheduled_track: Some(if track == "8" {
                    "6".into()
                } else {
                    track.into()
                }),
            },
            mode: mode.into(),
            real_time: true,
            headsign: to.into(),
            route_short_name: line.into(),
            display_name: line.into(),
            cancelled: cancel,
            trip_cancelled: false,
        }
    };
    vec![
        st("SUBURBAN", "S5", "Strausberg Nord", 1, 0, "15", false),
        st(
            "REGIONAL_RAIL",
            "RE1",
            "Frankfurt (Oder)",
            4,
            2,
            "12",
            false,
        ),
        st("SUBWAY", "U5", "Hönow", 6, 0, "", false),
        st(
            "HIGHSPEED_RAIL",
            "ICE 1005",
            "München Hbf",
            9,
            7,
            "8",
            false,
        ),
        st("BUS", "TXL", "Alexanderplatz", 11, 0, "", false),
        st("SUBURBAN", "S7", "Potsdam Hbf", 14, 0, "16", true),
        st("REGIONAL_RAIL", "RB14", "Nauen", 22, 0, "11", false),
        st("TRAM", "M10", "Warschauer Str.", 41, 1, "", false),
    ]
}

fn main() {
    if std::env::args().any(|a| a == "--beispiel") {
        let now = Utc::now();
        let stop = Stop {
            id: "x".into(),
            name: "Berlin Hbf".into(),
        };
        println!(
            "{}",
            serde_json::to_string(&screen(Some(&stop), 0, 2, &sample(now), now, 0, None))
                .expect("JSON")
        );
        return;
    }
    let mut state = State {
        api: Http::new(),
        stops: HashMap::new(),
        index: 0,
        deps: Vec::new(),
        error: None,
        next: Instant::now(),
        last: None,
    };
    g19screen_plugin::run(Duration::from_secs(5), move |ctx, call| match call {
        Call::Event(Event::Start { .. }) => {
            state.stops.clear();
            state.deps.clear();
            state.last = None;
            state.show(ctx);
            // Erst abfragen, wenn das Applet zu sehen ist.
            state.next = Instant::now();
        }
        Call::Event(Event::Sichtbar { sichtbar: true }) => {
            if Instant::now() >= state.next || state.deps.is_empty() {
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
                // „in x min“ läuft auch ohne neue Daten weiter
                state.show(ctx);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_stoptimes() {
        let json = r#"{"stopTimes":[{"place":{"name":"Hbf","stopId":"de:1","departure":"2026-12-17T22:34:00Z",
            "scheduledDeparture":"2026-12-17T22:30:00Z","track":"3","scheduledTrack":"2"},
            "mode":"REGIONAL_RAIL","realTime":true,"headsign":"Nauen","agencyName":"DB",
            "routeShortName":"RB14","displayName":"RB 14","tripId":"t","cancelled":false}],
            "place":{"name":"Hbf"},"previousPageCursor":"a","nextPageCursor":"b"}"#;
        let st: StopTimes = serde_json::from_str(json).unwrap();
        let d = &st.stop_times[0];
        assert_eq!(d.line(), "RB 14");
        assert_eq!(d.delay(), Some(4));
        assert!(!d.cancelled());
        let geo: Vec<GeoMatch> = serde_json::from_str(
            r#"[{"type":"STOP","name":"Berlin Hbf","id":"de-DELFI_de:11000:900003201","lat":52.5,"lon":13.3,"areas":[]}]"#,
        )
        .unwrap();
        assert_eq!(geo[0].id, "de-DELFI_de:11000:900003201");
    }

    #[test]
    fn labels_and_walk_filter() {
        let now = Utc::now();
        assert_eq!(time_label(now, now), "jetzt");
        assert_eq!(
            time_label(now + chrono::Duration::seconds(299), now),
            "4 min"
        );
        let deps = sample(now);
        let s = serde_json::to_string(&screen(None, 0, 1, &deps, now, 5, None)).unwrap();
        // Mit 5 Minuten Fußweg fehlt die S5; den RE1 (4 min, 2 min später)
        // erreicht man noch.
        assert!(!s.contains("Strausberg") && s.contains("Frankfurt"));
        assert!(s.contains("Hönow"));
        assert!(s.contains("fällt aus"));
        assert!(s.contains("+7"));
        assert!(s.contains("transitous.org"));
    }

    #[test]
    fn stop_names() {
        assert_eq!(
            names(" München Marienplatz; Augsburg Hbf ;; "),
            vec!["München Marienplatz", "Augsburg Hbf"]
        );
        assert_eq!(encode("Köln Hbf"), "K%C3%B6ln%20Hbf");
    }

    struct Fake {
        finds: u32,
    }

    impl Api for Fake {
        fn find(&mut self, name: &str) -> Result<Stop, String> {
            self.finds += 1;
            if name == "Nirgendwo" {
                return Err("Haltestelle „Nirgendwo“ nicht gefunden".into());
            }
            Ok(Stop {
                id: format!("id-{name}"),
                name: name.into(),
            })
        }

        fn departures(&mut self, _: &Stop) -> Result<Vec<StopTime>, String> {
            Ok(sample(Utc::now()))
        }
    }

    #[test]
    fn switching_stops() {
        let mut ctx = Context::default();
        ctx.settings = serde_json::from_str(r#"{"haltestellen":"A-Dorf; Nirgendwo"}"#).unwrap();
        let mut s = State {
            api: Fake { finds: 0 },
            stops: HashMap::new(),
            index: 0,
            deps: vec![],
            error: None,
            next: Instant::now(),
            last: None,
        };
        s.refresh(&ctx);
        s.show(&mut ctx);
        assert!(s.last.as_ref().unwrap().titel.starts_with("A-Dorf (1/2)"));
        s.key(&mut ctx, Key::Runter);
        let json = serde_json::to_string(s.last.as_ref().unwrap()).unwrap();
        assert!(json.contains("nicht gefunden"), "{json}");
        s.key(&mut ctx, Key::Runter);
        assert_eq!(s.api.finds, 2, "gefundene Haltestellen werden gemerkt");
    }
}
