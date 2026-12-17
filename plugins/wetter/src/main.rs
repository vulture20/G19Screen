// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! G19Screen-Plugin „Wetter“: aktuelles Wetter und Vorhersage über
//! Open-Meteo (<https://open-meteo.com>, frei nutzbar ohne Schlüssel,
//! Daten unter CC BY 4.0).
//!
//! OK wechselt zwischen den nächsten Stunden und den nächsten Tagen.

#![cfg_attr(windows, windows_subsystem = "windows")]

mod icons;

use std::time::{Duration, Instant};

use g19screen_plugin::{Align, Call, Column, Context, Element, Event, Key, Screen};
use serde::Deserialize;

const WEEKDAYS: [&str; 7] = ["Mo", "Di", "Mi", "Do", "Fr", "Sa", "So"];

#[derive(Debug, Clone, PartialEq)]
struct Place {
    name: String,
    lat: f64,
    lon: f64,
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

#[derive(Debug, Deserialize)]
struct Forecast {
    current: Current,
    hourly: Hourly,
    daily: Daily,
    #[serde(default)]
    current_units: Units,
}

#[derive(Debug, Deserialize, Default)]
struct Units {
    #[serde(default)]
    temperature_2m: String,
}

#[derive(Debug, Deserialize)]
struct Current {
    time: String,
    temperature_2m: f64,
    apparent_temperature: f64,
    relative_humidity_2m: f64,
    weather_code: u8,
    wind_speed_10m: f64,
    is_day: u8,
}

#[derive(Debug, Deserialize)]
struct Hourly {
    time: Vec<String>,
    temperature_2m: Vec<f64>,
    weather_code: Vec<u8>,
    precipitation_probability: Vec<Option<f64>>,
}

#[derive(Debug, Deserialize)]
struct Daily {
    time: Vec<String>,
    weather_code: Vec<u8>,
    temperature_2m_max: Vec<f64>,
    temperature_2m_min: Vec<f64>,
}

/// Text zu einem WMO-Wettercode.
pub fn describe(code: u8) -> &'static str {
    match code {
        0 => "Klar",
        1 => "Überwiegend klar",
        2 => "Teils bewölkt",
        3 => "Bedeckt",
        45 | 48 => "Nebel",
        51 | 53 | 55 => "Nieselregen",
        56 | 57 => "Gefrierender Niesel",
        61 => "Leichter Regen",
        63 => "Regen",
        65 => "Starker Regen",
        66 | 67 => "Gefrierender Regen",
        71 => "Leichter Schneefall",
        73 => "Schneefall",
        75 => "Starker Schneefall",
        77 => "Schneegriesel",
        80 | 81 => "Regenschauer",
        82 => "Heftige Schauer",
        85 | 86 => "Schneeschauer",
        95 => "Gewitter",
        96 | 99 => "Gewitter mit Hagel",
        _ => "Unbekannt",
    }
}

fn get(url: &str) -> Result<String, String> {
    let agent = g19screen_update::http_agent(g19screen_update::HttpOptions {
        timeout: Some(Duration::from_secs(15)),
        ..Default::default()
    });
    agent
        .get(url)
        .call()
        .map_err(|e| format!("Abruf fehlgeschlagen: {e}"))?
        .body_mut()
        .read_to_string()
        .map_err(|e| format!("Antwort unlesbar: {e}"))
}

/// Einfache Prozentkodierung für den Ortsnamen.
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

fn geocode(name: &str) -> Result<Place, String> {
    let body = get(&format!(
        "https://geocoding-api.open-meteo.com/v1/search?name={}&count=1&language=de&format=json",
        encode(name.trim())
    ))?;
    let r: GeoResponse = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    let g = r
        .results
        .into_iter()
        .next()
        .ok_or_else(|| format!("Ort „{name}“ nicht gefunden"))?;
    Ok(Place {
        name: g.name,
        lat: g.latitude,
        lon: g.longitude,
    })
}

fn forecast(p: &Place, fahrenheit: bool) -> Result<Forecast, String> {
    let body = get(&format!(
        "https://api.open-meteo.com/v1/forecast?latitude={:.4}&longitude={:.4}\
         &current=temperature_2m,apparent_temperature,relative_humidity_2m,weather_code,wind_speed_10m,is_day\
         &hourly=temperature_2m,weather_code,precipitation_probability\
         &daily=weather_code,temperature_2m_max,temperature_2m_min\
         &timezone=auto&forecast_days=4{}",
        p.lat,
        p.lon,
        if fahrenheit {
            "&temperature_unit=fahrenheit"
        } else {
            ""
        }
    ))?;
    serde_json::from_str(&body).map_err(|e| format!("Unerwartete Antwort: {e}"))
}

fn deg(v: f64) -> String {
    format!("{}°", v.round() as i64)
}

/// Wochentag aus „2026-12-17“ (Zeller-ähnlich über Tage seit 1970).
fn weekday(date: &str) -> &'static str {
    let mut it = date.split('-').filter_map(|p| p.parse::<i64>().ok());
    let (Some(y), Some(m), Some(d)) = (it.next(), it.next(), it.next()) else {
        return "";
    };
    // Tage seit 1970-01-01 (Algorithmus von Howard Hinnant)
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    // 1970-01-01 war ein Donnerstag (Index 3)
    WEEKDAYS[(days + 3).rem_euclid(7) as usize]
}

fn screen(place: &Place, f: &Forecast, hourly: bool) -> Screen {
    let c = &f.current;
    let unit = if f.current_units.temperature_2m.contains('F') {
        "°F"
    } else {
        "°C"
    };
    let night = c.is_day == 0;
    let mut inhalt = vec![Element::Spalten {
        spalten: vec![
            Column {
                breite: 0.36,
                inhalt: vec![icons::element(c.weather_code, night, 84.0)],
            },
            Column {
                breite: 0.64,
                inhalt: vec![
                    Element::space(4.0),
                    Element::styled(
                        format!("{} {unit}", c.temperature_2m.round() as i64),
                        38.0,
                        true,
                        None,
                    ),
                    Element::styled(describe(c.weather_code), 15.0, false, None),
                    Element::styled(
                        format!("gefühlt {}", deg(c.apparent_temperature)),
                        12.0,
                        false,
                        Some("grau"),
                    ),
                    Element::styled(
                        format!(
                            "Feuchte {} %  ·  Wind {} km/h",
                            c.relative_humidity_2m.round() as i64,
                            c.wind_speed_10m.round() as i64
                        ),
                        12.0,
                        false,
                        Some("grau"),
                    ),
                ],
            },
        ],
    }];
    inhalt.push(Element::space(6.0));

    let mut cols = Vec::new();
    if hourly {
        // Nächste 4 Stunden ab jetzt, in 2-Stunden-Schritten
        let start = f
            .hourly
            .time
            .iter()
            .position(|t| t.as_str() > c.time.as_str())
            .unwrap_or(0);
        for i in (start..f.hourly.time.len()).step_by(2).take(4) {
            let hour = f.hourly.time[i].get(11..13).unwrap_or("").to_string();
            let rain = f
                .hourly
                .precipitation_probability
                .get(i)
                .copied()
                .flatten()
                .map_or(String::new(), |p| format!("Regen {} %", p.round() as i64));
            // grobe Nacht-Annahme für die Symbole
            let h: u32 = hour.parse().unwrap_or(12);
            let dark = !(7..18).contains(&h);
            cols.push(Column {
                breite: 1.0,
                inhalt: vec![
                    Element::styled(format!("{hour} Uhr"), 12.0, false, Some("grau"))
                        .align(Align::Mitte),
                    icons::element(f.hourly.weather_code[i], dark, 30.0).align(Align::Mitte),
                    Element::styled(deg(f.hourly.temperature_2m[i]), 13.0, true, None)
                        .align(Align::Mitte),
                    Element::styled(rain, 10.0, false, Some("grau")).align(Align::Mitte),
                ],
            });
        }
    } else {
        for i in 1..f.daily.time.len().min(4) {
            cols.push(Column {
                breite: 1.0,
                inhalt: vec![
                    Element::styled(weekday(&f.daily.time[i]), 12.0, false, Some("grau"))
                        .align(Align::Mitte),
                    icons::element(f.daily.weather_code[i], false, 30.0).align(Align::Mitte),
                    Element::styled(
                        format!(
                            "{} / {}",
                            deg(f.daily.temperature_2m_max[i]),
                            deg(f.daily.temperature_2m_min[i])
                        ),
                        13.0,
                        true,
                        None,
                    )
                    .align(Align::Mitte),
                ],
            });
        }
    }
    inhalt.push(Element::Spalten { spalten: cols });
    Screen {
        titel: format!("Wetter · {}", place.name),
        inhalt,
        ..Default::default()
    }
}

fn message(title: &str, lines: &[&str]) -> Screen {
    let mut inhalt = vec![Element::space(50.0)];
    for (i, l) in lines.iter().enumerate() {
        inhalt.push(
            Element::styled(
                *l,
                if i == 0 { 16.0 } else { 13.0 },
                i == 0,
                (i > 0).then_some("grau"),
            )
            .align(Align::Mitte),
        );
    }
    Screen {
        titel: title.into(),
        inhalt,
        ..Default::default()
    }
}

struct State {
    place: Option<(String, Place)>,
    data: Option<Forecast>,
    next: Instant,
    hourly: bool,
}

impl State {
    fn refresh(&mut self, ctx: &mut Context) {
        let name = ctx.text("ort", "Berlin");
        let fahrenheit = ctx.text("einheit", "celsius") == "fahrenheit";
        let minutes = ctx.number("intervall", 15).clamp(5, 120) as u64;
        self.next = Instant::now() + Duration::from_secs(minutes * 60);
        if self.place.as_ref().is_none_or(|(n, _)| *n != name) {
            match geocode(&name) {
                Ok(p) => self.place = Some((name.clone(), p)),
                Err(e) => {
                    eprintln!("{e}");
                    // in einer Minute erneut
                    self.next = Instant::now() + Duration::from_secs(60);
                    return ctx.show(&message("Wetter", &["Ort unbekannt", &e]));
                }
            }
        }
        let (_, place) = self.place.as_ref().expect("gerade gesetzt");
        match forecast(place, fahrenheit) {
            Ok(f) => {
                ctx.show(&screen(place, &f, self.hourly));
                self.data = Some(f);
            }
            Err(e) => {
                eprintln!("{e}");
                self.next = Instant::now() + Duration::from_secs(60);
                if self.data.is_none() {
                    ctx.show(&message("Wetter", &["Keine Wetterdaten", &e]));
                }
            }
        }
    }
}

/// Beispieldaten für `--beispiel` und Tests.
const SAMPLE: &str = r#"{
        "current_units":{"temperature_2m":"°C"},
        "current":{"time":"2026-12-17T12:15","temperature_2m":4.3,"apparent_temperature":1.2,
                   "relative_humidity_2m":81,"weather_code":2,"wind_speed_10m":14.2,"is_day":1},
        "hourly":{"time":["2026-12-17T12:00","2026-12-17T13:00","2026-12-17T14:00","2026-12-17T15:00",
                          "2026-12-17T16:00","2026-12-17T17:00","2026-12-17T18:00","2026-12-17T19:00",
                          "2026-12-17T20:00"],
                  "temperature_2m":[4,4.5,5,4.8,4,3,2.5,2,1.5],
                  "weather_code":[2,2,3,61,61,3,3,0,0],
                  "precipitation_probability":[10,10,20,60,70,30,10,null,0]},
        "daily":{"time":["2026-12-17","2026-12-18","2026-12-19","2026-12-20"],
                 "weather_code":[2,61,71,0],
                 "temperature_2m_max":[5,7,1,3],"temperature_2m_min":[-1,2,-3,-4]}
    }"#;

fn main() {
    // `wetter --beispiel`: ein Bildschirm mit Beispieldaten, ohne Netz
    // (für Vorschaubilder und zum Ausprobieren).
    if std::env::args().any(|a| a == "--beispiel") {
        let f: Forecast = serde_json::from_str(SAMPLE).expect("Beispiel gültig");
        let p = Place {
            name: "Berlin".into(),
            lat: 52.52,
            lon: 13.41,
        };
        println!(
            "{}",
            serde_json::to_string(&screen(&p, &f, true)).expect("JSON")
        );
        return;
    }
    let mut state = State {
        place: None,
        data: None,
        next: Instant::now(),
        hourly: true,
    };
    g19screen_plugin::run(Duration::from_secs(5), move |ctx, call| match call {
        Call::Event(Event::Start { .. }) => {
            ctx.show(&message("Wetter", &["Lade Wetter …"]));
            state.place = None;
            state.refresh(ctx);
        }
        Call::Event(Event::Taste { taste: Key::Ok }) => {
            state.hourly = !state.hourly;
            if let (Some((_, p)), Some(f)) = (&state.place, &state.data) {
                ctx.show(&screen(p, f, state.hourly));
            }
        }
        Call::Event(_) => {}
        Call::Tick => {
            if Instant::now() >= state.next {
                state.refresh(ctx);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weekdays() {
        assert_eq!(weekday("2026-12-17"), "Do");
        assert_eq!(weekday("2026-12-21"), "Mo");
        assert_eq!(weekday("2000-02-29"), "Di");
    }

    #[test]
    fn url_encoding() {
        assert_eq!(encode("München"), "M%C3%BCnchen");
        assert_eq!(encode("Bad Tölz"), "Bad%20T%C3%B6lz");
    }

    #[test]
    fn screen_from_sample() {
        let f: Forecast = serde_json::from_str(SAMPLE).unwrap();
        let p = Place {
            name: "Berlin".into(),
            lat: 52.5,
            lon: 13.4,
        };
        let s = screen(&p, &f, true);
        assert_eq!(s.titel, "Wetter · Berlin");
        let json = serde_json::to_string(&s).unwrap();
        assert!(json.contains("Teils bewölkt"));
        assert!(json.contains("13 Uhr"));
        let d = serde_json::to_string(&screen(&p, &f, false)).unwrap();
        assert!(d.contains("\"Fr\""), "{d}");
    }
}
