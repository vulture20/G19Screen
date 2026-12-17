// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Einstellungsdatei `%ProgramData%\G19Screen\config.toml`.
//!
//! Fehlt sie, legt der Dienst sie mit Standardwerten und Erklärungen an.
//! Änderungen werden ohne Neustart übernommen.

use std::{
    path::{Path, PathBuf},
    time::SystemTime,
};

use anyhow::{Context, Result};
use g19screen_applets::{applets, Mode};
use serde::Deserialize;

/// Vorlage mit Erklärungen, wird beim ersten Start geschrieben.
const TEMPLATE: &str = r#"# Einstellungen für G19Screen
#
# Änderungen werden nach dem Speichern innerhalb weniger Sekunden übernommen.
# Fehler in dieser Datei stehen in service.log im selben Ordner.

[anzeige]
# Helligkeit des Displays in Prozent (0 bis 100).
# Auf dem Desktop lässt sie sich auch mit den Tasten Oben/Unten ändern.
helligkeit = 100

# Was nach dem Start angezeigt wird: "desktop" oder "applets".
# Umschalten jederzeit mit der Menü-Taste neben dem Display.
start = "desktop"

[tastatur]
# Farbe der Tastenbeleuchtung als [Rot, Grün, Blau], jeweils 0 bis 255.
# Auskommentiert lässt G19Screen die Beleuchtung unverändert.
# beleuchtung = [255, 255, 255]

[applets]
# Welche Applets in welcher Reihenfolge angezeigt werden.
# Verfügbar: "uhr", "system"
liste = ["uhr", "system"]
"#;

#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub anzeige: Display,
    pub tastatur: Keyboard,
    pub applets: Applets,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Display {
    pub helligkeit: u8,
    pub start: Start,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Start {
    Desktop,
    Applets,
}

#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Keyboard {
    pub beleuchtung: Option<[u8; 3]>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Applets {
    pub liste: Vec<String>,
}

impl Default for Display {
    fn default() -> Self {
        Self {
            helligkeit: 100,
            start: Start::Desktop,
        }
    }
}

impl Default for Applets {
    fn default() -> Self {
        Self {
            liste: applets::BUILTIN.iter().map(|s| s.to_string()).collect(),
        }
    }
}

impl From<Start> for Mode {
    fn from(s: Start) -> Self {
        match s {
            Start::Desktop => Mode::Desktop,
            Start::Applets => Mode::Applets,
        }
    }
}

impl Config {
    pub fn parse(text: &str) -> Result<Self> {
        let mut cfg: Config = toml::from_str(text)?;
        cfg.anzeige.helligkeit = cfg.anzeige.helligkeit.min(100);
        Ok(cfg)
    }

    /// Erzeugt die Applets in der eingestellten Reihenfolge. Unbekannte
    /// Namen werden mit einer Meldung übersprungen.
    pub fn create_applets(&self, warn: impl Fn(&str)) -> Vec<Box<dyn g19screen_applets::Applet>> {
        self.applets
            .liste
            .iter()
            .filter_map(|id| {
                let applet = applets::create(&id.to_lowercase());
                if applet.is_none() {
                    warn(&format!(
                        "Unbekanntes Applet „{id}“ in config.toml (verfügbar: {})",
                        applets::BUILTIN.join(", ")
                    ));
                }
                applet
            })
            .collect()
    }
}

/// Beobachtet die Einstellungsdatei auf Änderungen.
pub struct ConfigFile {
    path: PathBuf,
    modified: Option<SystemTime>,
}

impl ConfigFile {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            modified: None,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Lädt die Datei; legt sie mit der Vorlage an, falls sie fehlt.
    pub fn load(&mut self) -> Result<Config> {
        if !self.path.exists() {
            if let Some(dir) = self.path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::write(&self.path, TEMPLATE.replace('\n', "\r\n"))
                .with_context(|| format!("{} kann nicht angelegt werden", self.path.display()))?;
        }
        self.modified = std::fs::metadata(&self.path)
            .and_then(|m| m.modified())
            .ok();
        let text = std::fs::read_to_string(&self.path)
            .with_context(|| format!("{} ist nicht lesbar", self.path.display()))?;
        Config::parse(&text).with_context(|| format!("Fehler in {}", self.path.display()))
    }

    /// `true`, wenn sich die Datei seit dem letzten Laden geändert hat.
    pub fn changed(&self) -> bool {
        let now = std::fs::metadata(&self.path)
            .and_then(|m| m.modified())
            .ok();
        now.is_some() && now != self.modified
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_parses_to_defaults() {
        assert_eq!(Config::parse(TEMPLATE).unwrap(), Config::default());
    }

    #[test]
    fn empty_file_gives_defaults() {
        assert_eq!(Config::parse("").unwrap(), Config::default());
    }

    #[test]
    fn values_are_read() {
        let c = Config::parse(
            "[anzeige]\nhelligkeit = 150\nstart = \"applets\"\n[tastatur]\nbeleuchtung = [1, 2, 3]\n[applets]\nliste = [\"system\"]\n",
        )
        .unwrap();
        assert_eq!(c.anzeige.helligkeit, 100);
        assert_eq!(c.anzeige.start, Start::Applets);
        assert_eq!(c.tastatur.beleuchtung, Some([1, 2, 3]));
        assert_eq!(c.applets.liste, vec!["system"]);
    }

    #[test]
    fn typos_are_reported() {
        assert!(Config::parse("[anzeige]\nhelligkiet = 5\n").is_err());
    }

    #[test]
    fn unknown_applets_are_skipped() {
        let c = Config::parse("[applets]\nliste = [\"uhr\", \"gibtsnicht\"]\n").unwrap();
        let warned = std::cell::Cell::new(0);
        let list = c.create_applets(|_| warned.set(warned.get() + 1));
        assert_eq!(list.len(), 1);
        assert_eq!(warned.get(), 1);
    }

    #[test]
    fn file_is_created_and_watched() {
        let dir = std::env::temp_dir().join(format!("g19screen-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut f = ConfigFile::new(dir.join("config.toml"));
        assert_eq!(f.load().unwrap(), Config::default());
        assert!(!f.changed());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
