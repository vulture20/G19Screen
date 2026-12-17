// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Plugin-Schnittstelle von G19Screen.
//!
//! Ein Plugin ist ein eigenständiges Programm in beliebiger Sprache. Der
//! Tasten-Helfer startet es in der Sitzung des Benutzers und spricht mit ihm
//! über eine JSON-Zeile je Nachricht:
//!
//! * **G19Screen → Plugin** (Standardeingabe): [`Event`], z. B.
//!   `{"typ":"start","version":1,"einstellungen":{"ort":"Berlin"}}`,
//!   `{"typ":"taste","taste":"ok"}` oder `{"typ":"sichtbar","sichtbar":true}`.
//! * **Plugin → G19Screen** (Standardausgabe): [`Screen`], der komplette
//!   Inhalt des Applets, z. B.
//!   `{"titel":"Wetter","inhalt":[{"art":"text","text":"12 °C","groesse":40}]}`.
//!
//! Das Plugin schickt einen neuen Bildschirm, wann immer sich etwas ändert.
//! Diagnosen gehören auf die Standardfehlerausgabe; sie landen in `agent.log`.
//! Eine vollständige Beschreibung steht in `docs/plugins.md`.
//!
//! Für Plugins in Rust gibt es [`run`], das die Schleife übernimmt.

use std::{
    collections::BTreeMap,
    io::{BufRead, Write},
    sync::mpsc,
    time::Duration,
};

use serde::{Deserialize, Serialize};

/// Version des Protokolls.
pub const PROTOCOL_VERSION: u32 = 1;

/// Nachricht von G19Screen an das Plugin.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "typ", rename_all = "lowercase")]
pub enum Event {
    /// Erste Nachricht, enthält die Einstellungen aus `[applet.<kennung>]`.
    Start {
        version: u32,
        #[serde(default)]
        einstellungen: BTreeMap<String, serde_json::Value>,
    },
    /// Taste am Display, während das Applet zu sehen ist.
    Taste { taste: Key },
    /// Das Applet wird angezeigt (`true`) oder verlassen (`false`).
    Sichtbar { sichtbar: bool },
}

/// Taste am Display.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Key {
    Hoch,
    Runter,
    Links,
    Rechts,
    Ok,
}

impl Key {
    /// Aus der Nummer im Tasten-Kanal (0 hoch … 4 OK).
    pub fn from_index(i: u8) -> Option<Self> {
        Some(match i {
            0 => Key::Hoch,
            1 => Key::Runter,
            2 => Key::Links,
            3 => Key::Rechts,
            4 => Key::Ok,
            _ => return None,
        })
    }
}

/// Inhalt des Applets.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Screen {
    /// Titel in der Kopfzeile.
    pub titel: String,
    /// Elemente von oben nach unten.
    #[serde(default)]
    pub inhalt: Vec<Element>,
    /// Farbe der Tastenbeleuchtung (z. B. für einen Alarm), solange gesetzt.
    /// Gilt nur 5 Sekunden ab dem Senden; zum Halten erneut senden.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beleuchtung: Option<Colour>,
    /// Das Applet nach vorn holen, auch wenn gerade der Desktop zu sehen ist.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub zeigen: bool,
}

/// Farbe: `"text"`, `"grau"`, `"akzent"`, `"akzent2"`, `"warnung"`,
/// `"heiss"`, `"last:0.7"` (grün bis rot je nach Anteil) oder `"#rrggbb"`.
pub type Colour = String;

/// Ausrichtung von Text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Align {
    #[default]
    Links,
    Mitte,
    Rechts,
}

/// Ein Element des Applets. Alle Maße in Pixeln des 320×240-Displays.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "art", rename_all = "lowercase")]
pub enum Element {
    /// Eine Zeile Text (zu lang wird mit … gekürzt).
    Text {
        text: String,
        #[serde(default = "default_size")]
        groesse: f32,
        #[serde(default)]
        fett: bool,
        #[serde(default)]
        farbe: Option<Colour>,
        #[serde(default)]
        ausrichtung: Align,
    },
    /// Bezeichnung links, Wert rechts.
    Wert {
        name: String,
        wert: String,
        #[serde(default)]
        farbe: Option<Colour>,
    },
    /// Fortschrittsbalken, `anteil` von 0 bis 1.
    Balken {
        anteil: f32,
        #[serde(default)]
        farbe: Option<Colour>,
    },
    /// Säulendiagramm, Werte von 0 bis 1, neuester rechts.
    Verlauf {
        werte: Vec<f32>,
        #[serde(default = "default_graph_height")]
        hoehe: f32,
        #[serde(default)]
        farbe: Option<Colour>,
    },
    /// Bild als PNG in Base64, wird in `breite` × `hoehe` eingepasst.
    Bild {
        png: String,
        breite: f32,
        hoehe: f32,
        #[serde(default)]
        ausrichtung: Align,
    },
    /// Freier Platz.
    Abstand { hoehe: f32 },
    /// Spalten nebeneinander; `breite` ist der Anteil an der Gesamtbreite.
    Spalten { spalten: Vec<Column> },
}

fn default_size() -> f32 {
    14.0
}

fn default_graph_height() -> f32 {
    40.0
}

/// Eine Spalte in [`Element::Spalten`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Column {
    pub breite: f32,
    pub inhalt: Vec<Element>,
}

impl Element {
    /// Text in Standardgröße.
    pub fn text(text: impl Into<String>) -> Self {
        Element::Text {
            text: text.into(),
            groesse: default_size(),
            fett: false,
            farbe: None,
            ausrichtung: Align::Links,
        }
    }

    /// Text mit Größe, fett und Farbe.
    pub fn styled(text: impl Into<String>, size: f32, bold: bool, colour: Option<&str>) -> Self {
        Element::Text {
            text: text.into(),
            groesse: size,
            fett: bold,
            farbe: colour.map(str::to_string),
            ausrichtung: Align::Links,
        }
    }

    /// Setzt die Ausrichtung eines Text- oder Bild-Elements.
    pub fn align(mut self, a: Align) -> Self {
        match &mut self {
            Element::Text { ausrichtung, .. } | Element::Bild { ausrichtung, .. } => {
                *ausrichtung = a
            }
            _ => {}
        }
        self
    }

    pub fn value(name: impl Into<String>, value: impl Into<String>) -> Self {
        Element::Wert {
            name: name.into(),
            wert: value.into(),
            farbe: None,
        }
    }

    pub fn bar(fraction: f32, colour: Option<&str>) -> Self {
        Element::Balken {
            anteil: fraction,
            farbe: colour.map(str::to_string),
        }
    }

    pub fn space(height: f32) -> Self {
        Element::Abstand { hoehe: height }
    }
}

/// Was die Plugin-Logik nach einem Ereignis zurückgibt.
pub struct Context {
    out: std::io::Stdout,
    /// Einstellungen aus der Start-Nachricht.
    pub settings: BTreeMap<String, serde_json::Value>,
    /// Applet gerade sichtbar?
    pub visible: bool,
}

impl Default for Context {
    /// Leerer Kontext ohne Einstellungen, z. B. für Tests.
    fn default() -> Self {
        Self {
            out: std::io::stdout(),
            settings: BTreeMap::new(),
            visible: false,
        }
    }
}

impl Context {
    /// Text-Einstellung oder `default`.
    pub fn text(&self, key: &str, default: &str) -> String {
        self.settings
            .get(key)
            .and_then(|v| v.as_str())
            .unwrap_or(default)
            .to_string()
    }

    /// Zahl-Einstellung oder `default`.
    pub fn number(&self, key: &str, default: i64) -> i64 {
        self.settings
            .get(key)
            .and_then(|v| v.as_i64())
            .unwrap_or(default)
    }

    /// Schalter-Einstellung oder `default`.
    pub fn flag(&self, key: &str, default: bool) -> bool {
        self.settings
            .get(key)
            .and_then(|v| v.as_bool())
            .unwrap_or(default)
    }

    /// Schickt einen Bildschirm an G19Screen.
    pub fn show(&mut self, screen: &Screen) {
        if let Ok(line) = serde_json::to_string(screen) {
            let mut out = self.out.lock();
            let _ = writeln!(out, "{line}");
            let _ = out.flush();
        }
    }
}

/// Was [`run`] aufruft.
pub enum Call {
    /// Ein Ereignis von G19Screen (nach dem Start auch [`Event::Start`]).
    Event(Event),
    /// Der Takt ist abgelaufen (siehe `tick` in [`run`]).
    Tick,
}

/// Schleife für Plugins in Rust: liest Ereignisse, ruft `handler` für jedes
/// Ereignis und zusätzlich alle `tick`, und endet, wenn G19Screen die
/// Standardeingabe schließt.
pub fn run(tick: Duration, mut handler: impl FnMut(&mut Context, Call)) {
    let (tx, rx) = mpsc::channel::<Event>();
    std::thread::spawn(move || {
        let stdin = std::io::stdin();
        for line in stdin.lock().lines() {
            let Ok(line) = line else { break };
            match serde_json::from_str::<Event>(&line) {
                Ok(ev) => {
                    if tx.send(ev).is_err() {
                        break;
                    }
                }
                Err(e) => eprintln!("Unbekannte Nachricht: {e}"),
            }
        }
    });
    let mut ctx = Context::default();
    loop {
        match rx.recv_timeout(tick) {
            Ok(ev) => {
                match &ev {
                    Event::Start { einstellungen, .. } => ctx.settings = einstellungen.clone(),
                    Event::Sichtbar { sichtbar } => ctx.visible = *sichtbar,
                    Event::Taste { .. } => {}
                }
                handler(&mut ctx, Call::Event(ev));
            }
            Err(mpsc::RecvTimeoutError::Timeout) => handler(&mut ctx, Call::Tick),
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_from_json() {
        let e: Event =
            serde_json::from_str(r#"{"typ":"start","version":1,"einstellungen":{"ort":"Berlin"}}"#)
                .unwrap();
        assert!(
            matches!(e, Event::Start { version: 1, ref einstellungen } if einstellungen["ort"] == "Berlin")
        );
        let e: Event = serde_json::from_str(r#"{"typ":"taste","taste":"ok"}"#).unwrap();
        assert_eq!(e, Event::Taste { taste: Key::Ok });
        let e: Event = serde_json::from_str(r#"{"typ":"sichtbar","sichtbar":false}"#).unwrap();
        assert_eq!(e, Event::Sichtbar { sichtbar: false });
    }

    #[test]
    fn screen_defaults() {
        let s: Screen = serde_json::from_str(
            r#"{"titel":"T","inhalt":[{"art":"text","text":"a"},{"art":"balken","anteil":0.5},
                {"art":"spalten","spalten":[{"breite":0.5,"inhalt":[{"art":"abstand","hoehe":4}]}]}]}"#,
        )
        .unwrap();
        assert_eq!(s.inhalt[0], Element::text("a"));
        assert_eq!(s.inhalt[1], Element::bar(0.5, None));
        let back: Screen = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back, s);
    }
}
