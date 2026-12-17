// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Applet „Claude“: Auslastung des Claude-Abos im 5-Stunden-Fenster und in
//! der Woche, jeweils mit Zeitpunkt des Zurücksetzens.
//!
//! Die Werte holt der Tasten-Helfer in der Sitzung des Benutzers (dort liegt
//! die Anmeldung bei Claude) und legt sie in
//! `%ProgramData%\G19Screen\claude-nutzung.json` ab. Das Applet liest nur diese
//! Datei.

use std::time::Duration;

use chrono::{DateTime, Datelike, Local, TimeZone};
use g19screen_config::usage::{ClaudeUsage, Window};

use super::de_number;
use crate::{
    applet::{Applet, Area},
    canvas::{Align, Canvas, TextStyle, Weight},
    theme,
};

pub const ID: &str = "claude";

const WEEKDAYS: [&str; 7] = ["Mo", "Di", "Mi", "Do", "Fr", "Sa", "So"];

/// Quelle für die Nutzungsdaten (austauschbar für Tests und Vorschaubilder).
pub trait UsageSource: Send {
    fn read(&mut self) -> Result<Option<ClaudeUsage>, String>;
}

/// Liest die Datei des Tasten-Helfers.
pub struct FileSource;

impl UsageSource for FileSource {
    fn read(&mut self) -> Result<Option<ClaudeUsage>, String> {
        ClaudeUsage::read().map_err(|e| format!("{e:#}"))
    }
}

pub struct Claude<S> {
    source: S,
    data: Result<Option<ClaudeUsage>, String>,
}

impl<S: UsageSource> Claude<S> {
    pub fn new(source: S) -> Self {
        Self {
            source,
            data: Ok(None),
        }
    }
}

/// Zeit bis zum Zurücksetzen, z. B. „in 2 Std 13 Min“ oder „Mo 08:00“.
pub fn reset_text(reset: i64, now: DateTime<Local>) -> String {
    let secs = reset - now.timestamp();
    if secs <= 0 {
        return "gleich".into();
    }
    if secs < 24 * 3600 {
        let (h, m) = (
            secs / 3600,
            (secs / 60 % 60).max(if secs < 60 { 1 } else { 0 }),
        );
        return if h > 0 {
            format!("in {h} Std {m} Min")
        } else {
            format!("in {m} Min")
        };
    }
    match Local.timestamp_opt(reset, 0).single() {
        Some(t) => format!(
            "{} {}",
            WEEKDAYS[t.weekday().num_days_from_monday() as usize],
            t.format("%H:%M")
        ),
        None => String::new(),
    }
}

fn draw_window(
    c: &mut Canvas,
    a: Area,
    y: f32,
    name: &str,
    w: &Window,
    now: DateTime<Local>,
) -> f32 {
    let label = TextStyle::new(14.0, Weight::Regular, theme::MUTED);
    let right = a.x + a.w;
    c.text(a.x, y, name, label);
    c.text(
        right,
        y + 2.0,
        &format!("{} %", de_number(f64::from(w.prozent), 0)),
        TextStyle::new(20.0, Weight::SemiBold, theme::TEXT).align(Align::Right),
    );
    let f = (w.prozent / 100.0).clamp(0.0, 1.0);
    c.bar(
        a.x,
        y + 10.0,
        a.w,
        8.0,
        f,
        theme::load_color(f),
        theme::TRACK,
    );
    if let Some(r) = w.zuruecksetzen {
        c.text(
            a.x,
            y + 34.0,
            &format!("zurückgesetzt {}", reset_text(r, now)),
            TextStyle::new(12.0, Weight::Regular, theme::MUTED),
        );
    }
    y + 58.0
}

impl<S: UsageSource> Applet for Claude<S> {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> String {
        "Claude".into()
    }

    fn interval(&self) -> Duration {
        Duration::from_secs(5)
    }

    fn update(&mut self) {
        self.data = self.source.read();
    }

    fn draw(&mut self, c: &mut Canvas, a: Area, now: DateTime<Local>) {
        let center = |c: &mut Canvas, lines: &[&str]| {
            let mut y = a.y + a.h / 2.0 - 10.0 * (lines.len() as f32 - 1.0);
            for (i, l) in lines.iter().enumerate() {
                let style = if i == 0 {
                    TextStyle::new(16.0, Weight::SemiBold, theme::TEXT)
                } else {
                    TextStyle::new(13.0, Weight::Regular, theme::MUTED)
                };
                let text = c.ellipsize(l, style.size, style.weight, a.w);
                c.text(a.x + a.w / 2.0, y, &text, style.align(Align::Center));
                y += 22.0;
            }
        };
        let u = match &self.data {
            Err(e) => return center(c, &["Daten unlesbar", e]),
            Ok(None) => {
                return center(
                    c,
                    &[
                        "Warte auf Daten …",
                        "Anmelden: Einstellungen,",
                        "Applets, Claude, Einstellungen.",
                    ],
                )
            }
            Ok(Some(u)) => u.clone(),
        };
        let has_values = u.fuenf_stunden.is_some() || u.woche.is_some();
        if !has_values {
            let e = u.fehler.as_deref().unwrap_or("Keine Werte erhalten");
            return center(c, &["Keine Nutzungsdaten", e]);
        }

        let mut y = a.y + 16.0;
        if let Some(w) = &u.fuenf_stunden {
            y = draw_window(c, a, y, "5 Stunden", w, now);
        }
        if let Some(w) = &u.woche {
            y = draw_window(c, a, y, "Woche", w, now);
        }
        // Opus nur, wenn Platz ist (beide anderen belegen schon 2 × 58 px)
        if let Some(w) = &u.woche_opus {
            if y + 40.0 < a.y + a.h {
                y = draw_window(c, a, y, "Woche Opus", w, now);
            }
        }
        let _ = y;

        // Fußzeile: Stand oder Fehler
        let foot_y = a.y + a.h - 2.0;
        let (text, color) = match &u.fehler {
            Some(e) => (e.clone(), theme::WARN),
            None => {
                let at = Local
                    .timestamp_opt(u.abgerufen, 0)
                    .single()
                    .map_or(String::new(), |t| t.format("%H:%M").to_string());
                (format!("Stand {at}"), theme::MUTED)
            }
        };
        let text = c.ellipsize(&text, 12.0, Weight::Regular, a.w);
        c.text(
            a.x + a.w,
            foot_y,
            &text,
            TextStyle::new(12.0, Weight::Regular, color).align(Align::Right),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reset_texts() {
        let now = Local.with_ymd_and_hms(2026, 12, 17, 21, 0, 0).unwrap();
        let t = now.timestamp();
        assert_eq!(reset_text(t - 5, now), "gleich");
        assert_eq!(reset_text(t + 30, now), "in 1 Min");
        assert_eq!(reset_text(t + 2 * 3600 + 13 * 60, now), "in 2 Std 13 Min");
        // Montag, 21.12.2026, 08:00
        let monday = Local.with_ymd_and_hms(2026, 12, 21, 8, 0, 0).unwrap();
        assert_eq!(reset_text(monday.timestamp(), now), "Mo 08:00");
    }

    struct Fixed(Result<Option<ClaudeUsage>, String>);
    impl UsageSource for Fixed {
        fn read(&mut self) -> Result<Option<ClaudeUsage>, String> {
            self.0.clone()
        }
    }

    #[test]
    fn draws_every_state() {
        let now = Local::now();
        let area = Area {
            x: 12.0,
            y: 36.0,
            w: 296.0,
            h: 190.0,
        };
        let full = ClaudeUsage {
            abgerufen: now.timestamp(),
            fuenf_stunden: Some(Window {
                prozent: 40.0,
                zuruecksetzen: Some(now.timestamp() + 3600),
            }),
            woche: Some(Window {
                prozent: 120.0,
                zuruecksetzen: None,
            }),
            woche_opus: Some(Window {
                prozent: 5.0,
                zuruecksetzen: None,
            }),
            fehler: Some("Zu viele Abfragen".into()),
        };
        for data in [
            Ok(None),
            Err("kaputt".into()),
            Ok(Some(ClaudeUsage::default())),
            Ok(Some(full)),
        ] {
            let mut a = Claude::new(Fixed(data));
            a.update();
            a.draw(&mut Canvas::new(), area, now);
        }
    }
}
