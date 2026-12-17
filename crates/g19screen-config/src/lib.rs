// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Einstellungsdatei `%ProgramData%\G19Screen\config.toml`.
//!
//! Der Dienst liest Anzeige, Tastatur und Applets, der Tasten-Helfer in der
//! Windows-Sitzung liest die Belegung der G-Tasten. Fehlt die Datei, legt der
//! Dienst sie mit Standardwerten und Erklärungen an. Änderungen werden ohne
//! Neustart übernommen.

pub mod action;

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::SystemTime,
};

use anyhow::{bail, Context, Result};
use serde::Deserialize;

pub use action::{Action, Shortcut};

/// Vorlage mit Erklärungen, wird beim ersten Start geschrieben.
pub const TEMPLATE: &str = r#"# Einstellungen für G19Screen
#
# Änderungen werden nach dem Speichern innerhalb weniger Sekunden übernommen.
# Fehler in dieser Datei stehen in service.log bzw. agent.log.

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

# Belegung der G-Tasten. Mit M1, M2 und M3 wählst du eine von drei
# Belegungen; die LED der gewählten M-Taste leuchtet.
#
# Mögliche Aktionen:
#   G1 = { kuerzel = "Strg+Umschalt+M" }        Tastenkürzel drücken
#   G2 = { text = "Viele Grüße" }               Text eintippen
#   G3 = { starte = "C:\\Tools\\obs.exe" }      Programm, Datei oder Webseite öffnen
#   G4 = { starte = "notepad.exe", argumente = "C:\\notiz.txt" }
#
# Tastennamen für Kürzel: Strg, Umschalt, Alt, AltGr, Win, A–Z, 0–9, F1–F24,
# Eingabe, Esc, Tab, Leertaste, Rück, Entf, Einfg, Pos1, Ende, BildAuf,
# BildAb, Links, Rechts, Oben, Unten, Druck, Pause, Plus, Minus, Komma, Punkt,
# Wiedergabe, Stopp, Weiter, Zurück, Lauter, Leiser, Stumm.
# Englische Namen (Ctrl, Shift, Enter, …) gehen auch.

[tasten.m1]
# G1 = { kuerzel = "Strg+Umschalt+Esc" }

[tasten.m2]

[tasten.m3]
"#;

/// Standardliste der Applets (muss zu `g19screen_applets::applets::BUILTIN` passen).
pub const DEFAULT_APPLETS: &[&str] = &["uhr", "system"];

#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub anzeige: Display,
    pub tastatur: Keyboard,
    pub applets: Applets,
    pub tasten: KeyBindings,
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

/// Belegung der G-Tasten für die drei M-Profile.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct KeyBindings {
    pub m1: Profile,
    pub m2: Profile,
    pub m3: Profile,
}

/// Belegung von G1 bis G12 in einem Profil.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(transparent)]
pub struct Profile(pub BTreeMap<String, Action>);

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
            liste: DEFAULT_APPLETS.iter().map(|s| s.to_string()).collect(),
        }
    }
}

impl KeyBindings {
    /// Profil 1 bis 3 (M1 bis M3).
    pub fn profile(&self, m: u8) -> Option<&Profile> {
        match m {
            1 => Some(&self.m1),
            2 => Some(&self.m2),
            3 => Some(&self.m3),
            _ => None,
        }
    }

    /// Aktion für eine G-Taste (`"G1"` … `"G12"`) im Profil `m`.
    pub fn action(&self, m: u8, key: &str) -> Option<&Action> {
        self.profile(m)?.0.get(&key.to_uppercase())
    }

    fn validate(&self) -> Result<()> {
        for (m, p) in [(1, &self.m1), (2, &self.m2), (3, &self.m3)] {
            for key in p.0.keys() {
                let n: Option<u8> = key.strip_prefix('G').and_then(|n| n.parse().ok());
                if !matches!(n, Some(1..=12)) {
                    bail!("[tasten.m{m}]: „{key}“ ist keine G-Taste (G1 bis G12)");
                }
            }
        }
        Ok(())
    }
}

impl Config {
    pub fn parse(text: &str) -> Result<Self> {
        let mut cfg: Config = toml::from_str(text)?;
        cfg.anzeige.helligkeit = cfg.anzeige.helligkeit.min(100);
        cfg.tasten.validate()?;
        Ok(cfg)
    }
}

/// Ordner für Einstellungen und Dienst-Protokoll: `%ProgramData%\G19Screen`.
pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("ProgramData")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("G19Screen")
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

    /// Die Datei unter [`data_dir`].
    pub fn standard() -> Self {
        Self::new(data_dir().join("config.toml"))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Legt die Datei mit der Vorlage an, falls sie fehlt.
    pub fn create_if_missing(&self) -> Result<()> {
        if !self.path.exists() {
            if let Some(dir) = self.path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::write(&self.path, TEMPLATE.replace('\n', "\r\n"))
                .with_context(|| format!("{} kann nicht angelegt werden", self.path.display()))?;
        }
        Ok(())
    }

    /// Lädt die Datei. Fehlt sie, gelten die Standardwerte.
    pub fn load(&mut self) -> Result<Config> {
        self.modified = std::fs::metadata(&self.path)
            .and_then(|m| m.modified())
            .ok();
        if self.modified.is_none() {
            return Ok(Config::default());
        }
        let text = std::fs::read_to_string(&self.path)
            .with_context(|| format!("{} ist nicht lesbar", self.path.display()))?;
        Config::parse(&text).with_context(|| format!("Fehler in {}", self.path.display()))
    }

    /// `true`, wenn sich die Datei seit dem letzten Laden geändert hat.
    pub fn changed(&self) -> bool {
        let now = std::fs::metadata(&self.path)
            .and_then(|m| m.modified())
            .ok();
        now != self.modified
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
    fn key_bindings() {
        let c = Config::parse(
            "[tasten.m1]\nG1 = { kuerzel = \"Strg+Umschalt+M\" }\nG12 = { text = \"Hallo\" }\n[tasten.m2]\nG3 = { starte = \"notepad.exe\", argumente = \"a.txt\" }\n",
        )
        .unwrap();
        assert!(matches!(
            c.tasten.action(1, "g1"),
            Some(Action::Shortcut { .. })
        ));
        assert!(matches!(
            c.tasten.action(1, "G12"),
            Some(Action::Text { .. })
        ));
        assert!(matches!(
            c.tasten.action(2, "G3"),
            Some(Action::Launch { .. })
        ));
        assert!(c.tasten.action(3, "G1").is_none());
    }

    #[test]
    fn bad_bindings_are_reported() {
        assert!(Config::parse("[tasten.m1]\nG13 = { text = \"x\" }\n").is_err());
        assert!(Config::parse("[tasten.m1]\nG1 = { kuerzel = \"Strg+Quatsch\" }\n").is_err());
        assert!(Config::parse("[tasten.m1]\nG1 = { text = \"x\", starte = \"y\" }\n").is_err());
        assert!(Config::parse("[tasten.m4]\n").is_err());
    }

    #[test]
    fn file_is_created_and_watched() {
        let dir = std::env::temp_dir().join(format!("g19screen-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut f = ConfigFile::new(dir.join("config.toml"));
        assert_eq!(f.load().unwrap(), Config::default());
        f.create_if_missing().unwrap();
        assert!(f.changed());
        assert_eq!(f.load().unwrap(), Config::default());
        assert!(!f.changed());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
