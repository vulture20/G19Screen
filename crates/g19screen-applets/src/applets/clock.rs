// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Applet „Uhr“: große Uhrzeit und Datum.

use chrono::{DateTime, Datelike, Local, Timelike};
use g19screen_config::AppletSettings;

use crate::{
    applet::{Applet, AppletKey, Area},
    canvas::{Align, Canvas, TextStyle, Weight},
    theme,
};

pub const ID: &str = "uhr";

const WEEKDAYS: [&str; 7] = [
    "Montag",
    "Dienstag",
    "Mittwoch",
    "Donnerstag",
    "Freitag",
    "Samstag",
    "Sonntag",
];
const MONTHS: [&str; 12] = [
    "Januar",
    "Februar",
    "März",
    "April",
    "Mai",
    "Juni",
    "Juli",
    "August",
    "September",
    "Oktober",
    "November",
    "Dezember",
];

/// Datum auf Deutsch, z. B. „Donnerstag, 17. Dezember 2026“.
pub fn german_date(now: &DateTime<Local>) -> String {
    format!(
        "{}, {}. {} {}",
        WEEKDAYS[now.weekday().num_days_from_monday() as usize],
        now.day(),
        MONTHS[now.month0() as usize],
        now.year()
    )
}

/// Form des Datums unter der Uhrzeit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateStyle {
    Long,
    Short,
    Off,
}

pub struct Clock {
    /// Sekunden anzeigen (umschaltbar mit OK).
    seconds: bool,
    date: DateStyle,
}

impl Clock {
    pub fn new() -> Self {
        Self {
            seconds: true,
            date: DateStyle::Long,
        }
    }

    /// Mit Einstellungen aus `[applet.uhr]`.
    pub fn with_settings(s: &AppletSettings) -> Self {
        Self {
            seconds: s.bool("sekunden"),
            date: match s.text("datum") {
                "kurz" => DateStyle::Short,
                "aus" => DateStyle::Off,
                _ => DateStyle::Long,
            },
        }
    }
}

/// Kurzes Datum, z. B. „Do, 17.12.2026“.
pub fn short_date(now: &DateTime<Local>) -> String {
    format!(
        "{}, {}",
        &WEEKDAYS[now.weekday().num_days_from_monday() as usize][..2],
        now.format("%d.%m.%Y")
    )
}

impl Default for Clock {
    fn default() -> Self {
        Self::new()
    }
}

impl Applet for Clock {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> String {
        "Uhr".into()
    }

    fn draw(&mut self, c: &mut Canvas, area: Area, now: DateTime<Local>) {
        let cx = area.x + area.w / 2.0;
        let time = now.format("%H:%M").to_string();
        let big = 80.0;
        // ohne Datum etwas tiefer, damit die Uhr mittig steht
        let base = area.y
            + if self.date == DateStyle::Off {
                118.0
            } else {
                98.0
            };
        c.text(
            cx,
            base,
            &time,
            TextStyle::new(big, Weight::SemiBold, theme::TEXT).align(Align::Center),
        );

        // Sekunden als Fortschrittsbalken der laufenden Minute
        let bar_w = c.measure(&time, big, Weight::SemiBold).min(area.w);
        let bar_y = base + 16.0;
        if self.seconds {
            let frac = (now.second() as f32 + 1.0) / 60.0;
            c.bar(
                cx - bar_w / 2.0,
                bar_y,
                bar_w,
                4.0,
                frac,
                theme::ACCENT,
                theme::TRACK,
            );
        }

        let date = match self.date {
            DateStyle::Long => german_date(&now),
            DateStyle::Short => short_date(&now),
            DateStyle::Off => return,
        };
        c.text(
            cx,
            bar_y + 40.0,
            &date,
            TextStyle::new(17.0, Weight::Regular, theme::MUTED).align(Align::Center),
        );
    }

    fn on_key(&mut self, key: AppletKey) -> bool {
        if key == AppletKey::Ok {
            self.seconds = !self.seconds;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn date_in_german() {
        let d = Local.with_ymd_and_hms(2026, 12, 17, 12, 0, 0).unwrap();
        assert_eq!(german_date(&d), "Donnerstag, 17. Dezember 2026");
        assert_eq!(short_date(&d), "Do, 17.12.2026");
    }
}
