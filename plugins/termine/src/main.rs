// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! G19Screen-Plugin „Termine“: die nächsten Termine aus Kalendern im
//! iCalendar-Format (ICS), nach Tagen gruppiert.
//!
//! Hoch/Runter blättert, wenn nicht alles auf das Display passt.

#![cfg_attr(windows, windows_subsystem = "windows")]

mod ics;

use std::time::{Duration as StdDuration, Instant};

use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, TimeZone};
use g19screen_plugin::{Align, Call, Column, Context, Element, Event, Key, Screen};
use ics::Occurrence;

const WEEKDAYS: [&str; 7] = ["Mo", "Di", "Mi", "Do", "Fr", "Sa", "So"];

/// Zeilen, die auf das Display passen (Tagesüberschriften mitgezählt).
const ROWS: usize = 12;

/// Farben je Kalender (Reihenfolge der Adressen).
const CALENDAR_COLOURS: [&str; 5] = ["akzent", "akzent2", "warnung", "heiss", "text"];

/// Adressen aus der Einstellung.
fn sources(setting: &str) -> Vec<String> {
    setting
        .split(|c: char| c.is_whitespace() || c == ',' || c == ';')
        .filter(|s| !s.is_empty())
        .map(|s| match s.strip_prefix("webcal://") {
            Some(rest) => format!("https://{rest}"),
            None => s.to_string(),
        })
        .collect()
}

/// Kalender laden: http(s) oder Datei.
fn load(source: &str) -> Result<String, String> {
    if source.starts_with("http://") || source.starts_with("https://") {
        let agent = g19screen_update::http_agent(g19screen_update::HttpOptions {
            timeout: Some(StdDuration::from_secs(30)),
            ..Default::default()
        });
        agent
            .get(source)
            .call()
            .map_err(|e| match e {
                g19screen_update::ureq::Error::StatusCode(404) => "Adresse nicht gefunden".into(),
                g19screen_update::ureq::Error::StatusCode(401 | 403) => "Zugriff verweigert".into(),
                _ => "nicht erreichbar".to_string(),
            })?
            .body_mut()
            .with_config()
            .limit(20 * 1024 * 1024)
            .read_to_string()
            .map_err(|_| "Antwort unlesbar".into())
    } else {
        std::fs::read_to_string(source).map_err(|_| "Datei nicht lesbar".into())
    }
}

/// Überschrift eines Tages.
fn day_label(day: NaiveDate, today: NaiveDate) -> String {
    let wd = WEEKDAYS[day.weekday().num_days_from_monday() as usize];
    let date = format!("{wd} {}.{}.", day.day(), day.month());
    match (day - today).num_days() {
        0 => format!("Heute · {date}"),
        1 => format!("Morgen · {date}"),
        _ => date,
    }
}

/// Uhrzeit-Spalte und ihre Farbe.
fn time_label(o: &Occurrence, now: DateTime<Local>) -> (String, &'static str) {
    if o.start <= now && now < o.end {
        return (
            if o.all_day {
                "ganztägig".into()
            } else {
                format!("bis {}", o.end.format("%H:%M"))
            },
            "akzent2",
        );
    }
    if o.all_day {
        return ("ganztägig".into(), "grau");
    }
    let soon = o.start > now && o.start - now <= Duration::minutes(15);
    (
        o.start.format("%H:%M").to_string(),
        if soon { "warnung" } else { "text" },
    )
}

/// Zeilen der Liste (Überschriften und Termine).
fn rows(occ: &[Occurrence], now: DateTime<Local>) -> Vec<Element> {
    let today = now.date_naive();
    let mut out = Vec::new();
    let mut last_day = None;
    for o in occ {
        // Laufende und mehrtägige Termine erscheinen unter „Heute“.
        let day = o.start.date_naive().max(today);
        if last_day != Some(day) {
            if last_day.is_some() {
                out.push(Element::space(3.0));
            }
            out.push(Element::styled(
                day_label(day, today),
                12.0,
                true,
                Some("grau"),
            ));
            last_day = Some(day);
        }
        let (time, colour) = time_label(o, now);
        let mut title = o.summary.clone();
        if title.is_empty() {
            title = "(ohne Titel)".into();
        }
        out.push(Element::Spalten {
            spalten: vec![
                Column {
                    breite: 0.04,
                    inhalt: vec![Element::styled(
                        "▌",
                        14.0,
                        true,
                        Some(CALENDAR_COLOURS[o.calendar % CALENDAR_COLOURS.len()]),
                    )],
                },
                Column {
                    breite: 0.24,
                    inhalt: vec![Element::styled(time, 14.0, false, Some(colour))],
                },
                Column {
                    breite: 0.72,
                    inhalt: vec![Element::styled(title, 14.0, false, None)],
                },
            ],
        });
    }
    out
}

fn screen(
    occ: &[Occurrence],
    now: DateTime<Local>,
    days: i64,
    scroll: &mut usize,
    errors: &[String],
) -> Screen {
    let mut inhalt = Vec::new();
    let all = rows(occ, now);
    let room = ROWS.saturating_sub(errors.len().min(2));
    if all.is_empty() {
        inhalt.push(Element::space(50.0));
        inhalt.push(Element::styled("Keine Termine", 16.0, true, None).align(Align::Mitte));
        inhalt.push(
            Element::styled(
                format!(
                    "in {}",
                    if days == 1 {
                        "den nächsten 24 Stunden".to_string()
                    } else {
                        format!("den nächsten {days} Tagen")
                    }
                ),
                13.0,
                false,
                Some("grau"),
            )
            .align(Align::Mitte),
        );
    } else {
        *scroll = (*scroll).min(all.len().saturating_sub(room));
        let mut end = (*scroll + room).min(all.len());
        // Hinweis aufs Blättern statt der letzten Zeile
        let hint = end < all.len();
        if hint {
            end -= 1;
        }
        inhalt.extend(all[*scroll..end].iter().cloned());
        if hint {
            inhalt.push(
                Element::styled(
                    format!("… {} weitere Zeilen (Runter)", all.len() - end),
                    11.0,
                    false,
                    Some("grau"),
                )
                .align(Align::Rechts),
            );
        }
    }
    for e in errors.iter().take(2) {
        inhalt.push(Element::styled(e, 12.0, false, Some("warnung")));
    }
    Screen {
        titel: match occ.len() {
            0 => "Termine".into(),
            1 => "Termine · 1 Termin".into(),
            n => format!("Termine · {n} Termine"),
        },
        inhalt,
        ..Default::default()
    }
}

fn message(lines: &[&str]) -> Screen {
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
        titel: "Termine".into(),
        inhalt,
        ..Default::default()
    }
}

struct State {
    calendars: Vec<Vec<ics::Event>>,
    errors: Vec<String>,
    loaded: bool,
    next: Instant,
    scroll: usize,
    last: Option<Screen>,
}

impl State {
    fn refresh(&mut self, ctx: &Context) {
        let minutes = ctx.number("intervall", 15).clamp(5, 240) as u64;
        self.next = Instant::now() + StdDuration::from_secs(minutes * 60);
        let list = sources(&ctx.text("kalender", ""));
        let mut calendars = Vec::new();
        let mut errors = Vec::new();
        for (i, s) in list.iter().enumerate() {
            match load(s) {
                Ok(text) => calendars.push(ics::parse(&text)),
                Err(e) => {
                    eprintln!("Kalender {}: {e}", i + 1);
                    errors.push(if list.len() > 1 {
                        format!("Kalender {}: {e}", i + 1)
                    } else {
                        format!("Kalender: {e}")
                    });
                    // alte Daten behalten
                    calendars.push(self.calendars.get(i).cloned().unwrap_or_default());
                }
            }
        }
        if !errors.is_empty() {
            self.next = Instant::now() + StdDuration::from_secs(120);
        }
        self.calendars = calendars;
        self.errors = errors;
        self.loaded = true;
    }

    fn show(&mut self, ctx: &mut Context) {
        let screen = if sources(&ctx.text("kalender", "")).is_empty() {
            message(&[
                "Kein Kalender eingetragen",
                "Adresse in den Einstellungen des Applets",
                "eintragen (ICS bzw. iCal-Format).",
            ])
        } else if !self.loaded {
            message(&["Lade Termine …"])
        } else {
            let days = ctx.number("tage", 7).clamp(1, 60);
            let now = Local::now();
            let today = now.date_naive();
            let end = today
                .checked_add_days(chrono::Days::new(days as u64))
                .and_then(|d| {
                    Local
                        .from_local_datetime(&d.and_hms_opt(0, 0, 0)?)
                        .earliest()
                })
                .unwrap_or(now + Duration::days(days));
            let occ = ics::occurrences(&self.calendars, now, end);
            screen(&occ, now, days, &mut self.scroll, &self.errors)
        };
        if self.last.as_ref() != Some(&screen) {
            ctx.show(&screen);
            self.last = Some(screen);
        }
    }
}

/// Beispiel für `--beispiel` und Tests.
fn sample(now: DateTime<Local>) -> Vec<Occurrence> {
    let at = |days: i64, h: u32, m: u32| {
        let d = now.date_naive() + Duration::days(days);
        Local
            .from_local_datetime(&d.and_hms_opt(h, m, 0).expect("Uhrzeit"))
            .earliest()
            .expect("Ortszeit")
    };
    let mk = |s: DateTime<Local>, mins: i64, all_day: bool, t: &str, cal: usize| Occurrence {
        start: s,
        end: s + Duration::minutes(mins),
        all_day,
        summary: t.into(),
        location: String::new(),
        calendar: cal,
    };
    vec![
        mk(
            now - Duration::minutes(20),
            60,
            false,
            "Team-Besprechung",
            0,
        ),
        mk(now + Duration::minutes(10), 15, false, "Anruf Werkstatt", 1),
        mk(at(0, 18, 30), 90, false, "Training", 1),
        mk(at(1, 0, 0), 24 * 60, true, "Heiligabend", 2),
        mk(at(1, 9, 0), 30, false, "Zahnarzt", 0),
        mk(at(1, 14, 0), 60, false, "Paket abholen", 1),
        mk(at(3, 10, 0), 120, false, "Familienbesuch", 1),
    ]
}

fn main() {
    if std::env::args().any(|a| a == "--beispiel") {
        let now = Local::now()
            .date_naive()
            .and_hms_opt(10, 30, 0)
            .and_then(|n| Local.from_local_datetime(&n).earliest())
            .unwrap_or_else(Local::now);
        let mut scroll = 0;
        println!(
            "{}",
            serde_json::to_string(&screen(&sample(now), now, 7, &mut scroll, &[])).expect("JSON")
        );
        return;
    }
    let mut state = State {
        calendars: Vec::new(),
        errors: Vec::new(),
        loaded: false,
        next: Instant::now(),
        scroll: 0,
        last: None,
    };
    g19screen_plugin::run(StdDuration::from_secs(30), move |ctx, call| match call {
        Call::Event(Event::Start { .. }) => {
            state.loaded = false;
            state.last = None;
            state.show(ctx);
            state.refresh(ctx);
            state.show(ctx);
        }
        Call::Event(Event::Taste { taste }) => {
            match taste {
                Key::Runter => state.scroll += 1,
                Key::Hoch => state.scroll = state.scroll.saturating_sub(1),
                _ => return,
            }
            state.show(ctx);
        }
        Call::Event(Event::Sichtbar { sichtbar: true }) => {
            state.scroll = 0;
            state.show(ctx);
        }
        Call::Event(_) => {}
        Call::Tick => {
            if Instant::now() >= state.next {
                state.refresh(ctx);
            }
            state.show(ctx);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_list() {
        assert_eq!(
            sources(" webcal://a.example/x.ics, https://b.example/y.ics;C:\\k.ics "),
            vec![
                "https://a.example/x.ics",
                "https://b.example/y.ics",
                "C:\\k.ics"
            ]
        );
        assert!(sources("  ").is_empty());
    }

    #[test]
    fn labels() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 17).unwrap();
        assert_eq!(day_label(today, today), "Heute · Do 17.12.");
        assert_eq!(
            day_label(today.succ_opt().unwrap(), today),
            "Morgen · Fr 18.12."
        );
        assert_eq!(
            day_label(NaiveDate::from_ymd_opt(2026, 12, 21).unwrap(), today),
            "Mo 21.12."
        );
    }

    #[test]
    fn sample_screen_and_scrolling() {
        let now = Local::now();
        let occ = sample(now);
        let mut scroll = 0;
        let s = screen(&occ, now, 7, &mut scroll, &[]);
        let json = serde_json::to_string(&s).unwrap();
        assert!(json.contains("Heute"));
        assert!(json.contains("bis "), "laufender Termin");
        assert!(json.contains("ganztägig"));
        assert_eq!(s.titel, "Termine · 7 Termine");
        // 7 Termine + 3 Tage + 2 Abstände = 12 Zeilen passen genau
        assert!(!json.contains("weitere"));
        let mut scroll = 100;
        let s = screen(
            &occ,
            now,
            7,
            &mut scroll,
            &["Kalender: nicht erreichbar".into()],
        );
        assert!(scroll <= 12);
        assert!(serde_json::to_string(&s)
            .unwrap()
            .contains("nicht erreichbar"));
        let s = screen(&[], now, 1, &mut scroll, &[]);
        assert!(serde_json::to_string(&s).unwrap().contains("24 Stunden"));
    }
}
