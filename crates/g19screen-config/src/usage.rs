// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Zwischenablage für die Claude-Nutzung: `%ProgramData%\G19Screen\claude-nutzung.json`.
//!
//! Der Tasten-Helfer fragt die Nutzung in der Sitzung des Benutzers ab (nur
//! dort liegt die Anmeldung von Claude Code) und schreibt hier nur die
//! Prozentwerte hinein, nie den Zugangsschlüssel. Der Dienst liest die Datei
//! für das Applet „Claude“.

use std::path::PathBuf;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

/// Auslastung eines Zeitfensters.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Window {
    /// Auslastung in Prozent (0–100, kann darüber liegen).
    pub prozent: f32,
    /// Zeitpunkt des Zurücksetzens, Unix-Sekunden.
    pub zuruecksetzen: Option<i64>,
}

/// Inhalt der Datei.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ClaudeUsage {
    /// Zeitpunkt der Abfrage, Unix-Sekunden.
    pub abgerufen: i64,
    /// Rollendes 5-Stunden-Fenster.
    pub fuenf_stunden: Option<Window>,
    /// Wochenlimit über alle Modelle.
    pub woche: Option<Window>,
    /// Eigenes Wochenlimit für Opus, falls das Abo eines hat.
    pub woche_opus: Option<Window>,
    /// Fehlermeldung der letzten Abfrage (dann fehlen die Werte).
    pub fehler: Option<String>,
}

/// Pfad der Datei.
pub fn path() -> PathBuf {
    crate::data_dir().join("claude-nutzung.json")
}

impl ClaudeUsage {
    /// Liest die Datei. `Ok(None)`, wenn es sie (noch) nicht gibt.
    pub fn read() -> Result<Option<Self>> {
        let p = path();
        match std::fs::read_to_string(&p) {
            Ok(text) => Ok(Some(
                serde_json::from_str(&text).with_context(|| format!("{} unlesbar", p.display()))?,
            )),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e).with_context(|| format!("{} unlesbar", p.display())),
        }
    }

    /// Schreibt die Datei atomar (erst Hilfsdatei, dann umbenennen).
    pub fn write(&self) -> Result<()> {
        let p = path();
        let tmp = p.with_extension("json.neu");
        std::fs::write(&tmp, serde_json::to_string_pretty(self)?)
            .with_context(|| format!("{} nicht schreibbar", tmp.display()))?;
        std::fs::rename(&tmp, &p).with_context(|| format!("{} nicht schreibbar", p.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_roundtrip() {
        let u = ClaudeUsage {
            abgerufen: 1_800_000_000,
            fuenf_stunden: Some(Window {
                prozent: 37.5,
                zuruecksetzen: Some(1_800_003_600),
            }),
            woche: None,
            woche_opus: None,
            fehler: None,
        };
        let text = serde_json::to_string(&u).unwrap();
        assert_eq!(serde_json::from_str::<ClaudeUsage>(&text).unwrap(), u);
    }
}
