// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Schnittstelle für Applets.

use std::time::Duration;

use chrono::{DateTime, Local};

use crate::canvas::Canvas;

/// Tasten, die an ein Applet weitergereicht werden. Home, Menü und Zurück
/// verwendet der Rahmen selbst.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppletKey {
    Up,
    Down,
    Left,
    Right,
    Ok,
}

/// Bereich, in den ein Applet zeichnen darf (unterhalb der Titelleiste,
/// oberhalb der Seitenpunkte).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Wünsche eines Applets an den Rahmen, auch wenn es nicht angezeigt wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Signals {
    /// Tastenbeleuchtung vorübergehend in dieser Farbe (z. B. Alarm).
    pub backlight: Option<[u8; 3]>,
    /// Das Applet möchte nach vorn geholt werden.
    pub focus: bool,
}

/// Ein Applet zeigt etwas auf dem Display an.
pub trait Applet: Send {
    /// Kurzer, eindeutiger Name für die Einstellungsdatei, z. B. `uhr`.
    fn id(&self) -> &'static str;

    /// Titel für die Titelleiste.
    fn title(&self) -> String;

    /// Wie oft das Applet neu gezeichnet werden soll.
    fn interval(&self) -> Duration {
        Duration::from_secs(1)
    }

    /// Daten auffrischen (wird vor jedem Zeichnen aufgerufen).
    fn update(&mut self) {}

    /// Inhalt zeichnen.
    fn draw(&mut self, canvas: &mut Canvas, area: Area, now: DateTime<Local>);

    /// Eine Taste wurde gedrückt. `true`, wenn neu gezeichnet werden soll.
    fn on_key(&mut self, _key: AppletKey) -> bool {
        false
    }

    /// Das Applet wird gerade angezeigt (`true`) oder verlassen (`false`).
    fn on_visible(&mut self, _visible: bool) {}

    /// Wünsche an den Rahmen; wird regelmäßig für alle Applets abgefragt.
    /// `focus` gilt jeweils nur für einen Aufruf.
    fn signals(&mut self) -> Signals {
        Signals::default()
    }
}
