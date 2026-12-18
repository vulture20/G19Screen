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
pub mod catalog;
pub mod plugins;
pub mod usage;

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::SystemTime,
};

use anyhow::{bail, Context, Result};
use serde::Deserialize;

pub use action::{Action, Shortcut};
pub use catalog::AppletSettings;
pub use toml;

/// Vorlage mit Erklärungen, wird beim ersten Start geschrieben.
pub const TEMPLATE: &str = r#"# Einstellungen für G19Screen
#
# Änderungen werden nach dem Speichern innerhalb weniger Sekunden übernommen.
# Fehler in dieser Datei stehen in service.log bzw. agent.log.

# Am bequemsten bearbeitest du alles im Fenster „G19Screen-Einstellungen“
# (Startmenü oder Menü-Taste neben dem Display).

[anzeige]
# Helligkeit des Displays in Prozent (0 bis 100).
helligkeit = 100

# Was nach dem Start angezeigt wird: "desktop" oder "applets".
# Umschalten jederzeit mit der Home-Taste neben dem Display.
start = "desktop"

[tastatur]
# Farbe der Tastenbeleuchtung als [Rot, Grün, Blau], jeweils 0 bis 255.
# Auskommentiert lässt G19Screen die Beleuchtung unverändert.
# beleuchtung = [255, 255, 255]

# Helligkeit der Tastenbeleuchtung in Prozent (0 bis 100).
helligkeit = 100

[applets]
# Hinzugefügte Applets in Anzeigereihenfolge. Verfügbar: "uhr", "system", "gpu",
# "octoprint", "claude"
liste = ["uhr", "system", "gpu"]

# Applets aus der Liste, die gerade ausgeschaltet sind.
inaktiv = []

# Automatisch alle so viele Sekunden zum nächsten Applet wechseln (0 = aus).
rotation = 0

# Einstellungen einzelner Applets stehen in eigenen Abschnitten. Am
# bequemsten änderst du sie im Einstellungsfenster über „Einstellungen“
# neben dem Applet. Beispiel:
#
# [applet.uhr]
# sekunden = true        Sekundenbalken unter der Uhrzeit
# datum = "lang"         "lang", "kurz" oder "aus"

[updates]
# Beim Start und danach alle 4 Stunden nach einer neuen Version suchen und
# per Windows-Benachrichtigung darauf hinweisen (true oder false).
automatisch = true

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
pub const DEFAULT_APPLETS: &[&str] = &["uhr", "system", "gpu"];

#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub anzeige: Display,
    pub tastatur: Keyboard,
    pub applets: Applets,
    pub updates: Updates,
    pub tasten: KeyBindings,
    /// Einstellungen je Applet, Abschnitte `[applet.<kennung>]`.
    pub applet: BTreeMap<String, toml::Table>,
}

impl Config {
    /// Geprüfte Einstellungen eines eingebauten Applets, ergänzt um
    /// Standardwerte. `None` für unbekannte Kennungen.
    pub fn applet_settings(&self, id: &str) -> Option<AppletSettings> {
        let info = catalog::info(id)?;
        let stored = self
            .applet
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(info.id))
            .map(|(_, t)| t);
        Some(AppletSettings::resolve(info, stored))
    }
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

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Keyboard {
    pub beleuchtung: Option<[u8; 3]>,
    /// Helligkeit der Tastenbeleuchtung in Prozent.
    pub helligkeit: u8,
}

impl Default for Keyboard {
    fn default() -> Self {
        Self {
            beleuchtung: None,
            helligkeit: 100,
        }
    }
}

impl Keyboard {
    /// Farbe, die an die Tastatur geht: `beleuchtung` mit der Helligkeit verrechnet.
    pub fn effective_color(&self) -> Option<[u8; 3]> {
        let pct = u16::from(self.helligkeit.min(100));
        self.beleuchtung
            .map(|rgb| rgb.map(|c| ((u16::from(c) * pct + 50) / 100) as u8))
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Applets {
    /// Hinzugefügte Applets in Anzeigereihenfolge.
    pub liste: Vec<String>,
    /// Ausgeschaltete Applets aus `liste`.
    pub inaktiv: Vec<String>,
    /// Sekunden bis zum automatischen Wechsel, 0 = aus.
    pub rotation: u32,
}

/// Automatische Update-Suche durch den Tasten-Helfer.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Updates {
    /// Beim Start und alle 4 Stunden suchen und benachrichtigen.
    pub automatisch: bool,
}

impl Default for Updates {
    fn default() -> Self {
        Self { automatisch: true }
    }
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
            inaktiv: Vec::new(),
            rotation: 0,
        }
    }
}

impl Applets {
    /// Eingeschaltete Applets in Anzeigereihenfolge.
    pub fn active(&self) -> impl Iterator<Item = &str> {
        self.liste
            .iter()
            .filter(|id| !self.inaktiv.iter().any(|i| i.eq_ignore_ascii_case(id)))
            .map(String::as_str)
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

    /// Speichert die Einstellungen. Kommentare und Aufbau der vorhandenen
    /// Datei bleiben erhalten; fehlt sie, dient die Vorlage als Grundlage.
    pub fn save(&mut self, cfg: &Config) -> Result<()> {
        let text = std::fs::read_to_string(&self.path).unwrap_or_else(|_| TEMPLATE.to_string());
        let new = update_text(&text, cfg)?;
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = self.path.with_extension("toml.neu");
        std::fs::write(&tmp, new.replace("\r\n", "\n").replace('\n', "\r\n"))
            .with_context(|| format!("{} kann nicht geschrieben werden", tmp.display()))?;
        std::fs::rename(&tmp, &self.path)
            .with_context(|| format!("{} kann nicht ersetzt werden", self.path.display()))?;
        self.modified = std::fs::metadata(&self.path)
            .and_then(|m| m.modified())
            .ok();
        Ok(())
    }

    /// `true`, wenn sich die Datei seit dem letzten Laden geändert hat.
    pub fn changed(&self) -> bool {
        let now = std::fs::metadata(&self.path)
            .and_then(|m| m.modified())
            .ok();
        now != self.modified
    }
}

fn action_table(action: &Action) -> toml_edit::InlineTable {
    let mut t = toml_edit::InlineTable::new();
    match action {
        Action::Shortcut(s) => {
            t.insert("kuerzel", s.to_string().into());
        }
        Action::Text(text) => {
            t.insert("text", text.as_str().into());
        }
        Action::Launch { target, args } => {
            t.insert("starte", target.as_str().into());
            if let Some(a) = args {
                t.insert("argumente", a.as_str().into());
            }
        }
    }
    t
}

/// Schreibt `cfg` in einen vorhandenen TOML-Text und behält dabei
/// Kommentare und Reihenfolge bei.
pub fn update_text(text: &str, cfg: &Config) -> Result<String> {
    use toml_edit::{value, Array, DocumentMut, Item, Table};

    let mut doc: DocumentMut = text.parse().context("config.toml ist kein gültiges TOML")?;

    fn table<'a>(parent: &'a mut Table, key: &str) -> Result<&'a mut Table> {
        let item = parent.entry(key).or_insert(Item::Table(Table::new()));
        item.as_table_mut()
            .ok_or_else(|| anyhow::anyhow!("[{key}] muss eine Tabelle sein"))
    }

    let root = doc.as_table_mut();
    let anzeige = table(root, "anzeige")?;
    anzeige["helligkeit"] = value(i64::from(cfg.anzeige.helligkeit.min(100)));
    anzeige["start"] = value(match cfg.anzeige.start {
        Start::Desktop => "desktop",
        Start::Applets => "applets",
    });

    let tastatur = table(root, "tastatur")?;
    match cfg.tastatur.beleuchtung {
        Some(rgb) => {
            tastatur["beleuchtung"] = value(rgb.iter().map(|c| i64::from(*c)).collect::<Array>());
        }
        None => {
            tastatur.remove("beleuchtung");
        }
    }
    tastatur["helligkeit"] = value(i64::from(cfg.tastatur.helligkeit.min(100)));

    let applets = table(root, "applets")?;
    applets["liste"] = value(
        cfg.applets
            .liste
            .iter()
            .map(String::as_str)
            .collect::<Array>(),
    );
    applets["inaktiv"] = value(
        cfg.applets
            .inaktiv
            .iter()
            .map(String::as_str)
            .collect::<Array>(),
    );
    applets["rotation"] = value(i64::from(cfg.applets.rotation));

    let updates = table(root, "updates")?;
    updates["automatisch"] = value(cfg.updates.automatisch);

    if !cfg.applet.is_empty() {
        let applet = table(root, "applet")?;
        applet.set_implicit(true);
        for (id, values) in &cfg.applet {
            let t = table(applet, id)?;
            let old: Vec<String> = t.iter().map(|(k, _)| k.to_string()).collect();
            for k in old.iter().filter(|k| !values.contains_key(*k)) {
                t.remove(k);
            }
            for (k, v) in values {
                let v: toml_edit::Value = v
                    .to_string()
                    .parse()
                    .with_context(|| format!("[applet.{id}] {k}: Wert nicht darstellbar"))?;
                match t.get_mut(k).and_then(Item::as_value_mut) {
                    // Kommentar am Wert behalten
                    Some(old) => {
                        let decor = old.decor().clone();
                        *old = v;
                        *old.decor_mut() = decor;
                    }
                    None => t[k] = value(v),
                }
            }
        }
    }

    let tasten = table(root, "tasten")?;
    tasten.set_implicit(true);
    for m in 1..=3u8 {
        let name = format!("m{m}");
        let profile = cfg.tasten.profile(m).expect("1 bis 3");
        let t = table(tasten, &name)?;
        let old: Vec<String> = t.iter().map(|(k, _)| k.to_string()).collect();
        for k in old {
            t.remove(&k);
        }
        for n in 1..=12 {
            let key = format!("G{n}");
            if let Some(a) = profile.0.get(&key) {
                t[&key] = value(action_table(a));
            }
        }
    }

    Ok(doc.to_string())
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
        assert_eq!(c.tastatur.helligkeit, 100);
        assert_eq!(c.applets.liste, vec!["system"]);
    }

    #[test]
    fn updates_default_on_and_can_be_switched_off() {
        assert!(
            Config::parse("[anzeige]\nhelligkeit = 50\n")
                .unwrap()
                .updates
                .automatisch
        );
        let c = Config::parse("[updates]\nautomatisch = false\n").unwrap();
        assert!(!c.updates.automatisch);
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
    fn update_keeps_comments_and_roundtrips() {
        let mut cfg = Config::default();
        cfg.anzeige.helligkeit = 40;
        cfg.anzeige.start = Start::Applets;
        cfg.tastatur.beleuchtung = Some([10, 20, 30]);
        cfg.applets.liste = vec!["system".into(), "uhr".into()];
        cfg.applets.inaktiv = vec!["uhr".into()];
        assert_eq!(cfg.applets.active().collect::<Vec<_>>(), vec!["system"]);
        cfg.applets.rotation = 10;
        cfg.updates.automatisch = false;
        cfg.tasten.m1.0.insert(
            "G1".into(),
            Action::Shortcut("Strg+Umschalt+M".parse().unwrap()),
        );
        cfg.tasten
            .m1
            .0
            .insert("G10".into(), Action::Text("Hallo \"Welt\"".into()));
        cfg.tasten.m3.0.insert(
            "G2".into(),
            Action::Launch {
                target: r"C:\Program Files\x.exe".into(),
                args: Some("--a".into()),
            },
        );
        let text = update_text(TEMPLATE, &cfg).unwrap();
        assert!(text.contains("# Einstellungen für G19Screen"));
        assert!(text.contains("Mögliche Aktionen"));
        assert_eq!(Config::parse(&text).unwrap(), cfg);

        // und wieder zurück
        let back = update_text(&text, &Config::default()).unwrap();
        assert_eq!(Config::parse(&back).unwrap(), Config::default());
    }

    #[test]
    fn save_creates_file() {
        let dir = std::env::temp_dir().join(format!("g19screen-save-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut f = ConfigFile::new(dir.join("config.toml"));
        let mut cfg = Config::default();
        cfg.anzeige.helligkeit = 55;
        f.save(&cfg).unwrap();
        assert!(!f.changed());
        assert_eq!(f.load().unwrap(), cfg);
        let raw = std::fs::read_to_string(f.path()).unwrap();
        assert!(raw.contains("\r\n") && !raw.contains("\r\r"));
        let _ = std::fs::remove_dir_all(&dir);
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

    #[test]
    fn keyboard_brightness_scales_color() {
        let mut k = Keyboard {
            beleuchtung: Some([255, 100, 0]),
            helligkeit: 50,
        };
        assert_eq!(k.effective_color(), Some([128, 50, 0]));
        k.helligkeit = 0;
        assert_eq!(k.effective_color(), Some([0, 0, 0]));
        k.helligkeit = 200;
        assert_eq!(k.effective_color(), Some([255, 100, 0]));
        k.beleuchtung = None;
        assert_eq!(k.effective_color(), None);
    }

    #[test]
    fn applet_settings_roundtrip() {
        let mut cfg = Config::default();
        assert!(cfg.applet_settings("uhr").unwrap().bool("sekunden"));
        assert!(cfg.applet_settings("gibtsnicht").is_none());

        let t: toml::Table = toml::from_str("sekunden = false\ndatum = \"kurz\"").unwrap();
        cfg.applet.insert("uhr".into(), t);
        let text = update_text(TEMPLATE, &cfg).unwrap();
        assert!(text.contains("[applet.uhr]"), "{text}");
        let back = Config::parse(&text).unwrap();
        assert_eq!(back, cfg);
        let s = back.applet_settings("Uhr").unwrap();
        assert!(!s.bool("sekunden"));
        assert_eq!(s.text("datum"), "kurz");

        // zweites Speichern ändert nichts
        assert_eq!(update_text(&text, &back).unwrap(), text);
    }
}
