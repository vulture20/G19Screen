// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Bearbeitbarer Zustand des Fensters und Umwandlung in die Einstellungen.

use eframe::egui;
use std::collections::{BTreeMap, BTreeSet};

use g19screen_config::{
    action::{Key, Modifier, NamedKey},
    catalog::{self, AppletInfo},
    toml::Table,
    Action, AppletSettings, Config, Shortcut, Start,
};

pub const SHORTCUT_HELP: &str = "Tasten mit + verbinden, z. B. Strg+Umschalt+M oder Alt+F4.\n\
Umschalttasten: Strg, Umschalt, Alt, AltGr, Win\n\
Weitere Namen: Eingabe, Esc, Tab, Leertaste, Rück, Entf, Einfg, Pos1, Ende,\n\
BildAuf, BildAb, Links, Rechts, Oben, Unten, Druck, Pause, Plus, Minus,\n\
Komma, Punkt, Wiedergabe, Stopp, Weiter, Zurück, Lauter, Leiser, Stumm";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionKind {
    None,
    Shortcut,
    Text,
    Launch,
}

impl ActionKind {
    pub const ALL: [ActionKind; 4] = [
        ActionKind::None,
        ActionKind::Shortcut,
        ActionKind::Text,
        ActionKind::Launch,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ActionKind::None => "Nicht belegt",
            ActionKind::Shortcut => "Tastenkürzel",
            ActionKind::Text => "Text eintippen",
            ActionKind::Launch => "Öffnen",
        }
    }
}

/// Eine G-Taste; die Felder aller Arten bleiben erhalten, damit beim
/// Umschalten der Art nichts verloren geht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub kind: ActionKind,
    pub shortcut: String,
    pub text: String,
    pub target: String,
    pub args: String,
}

impl Default for Entry {
    fn default() -> Self {
        Self {
            kind: ActionKind::None,
            shortcut: String::new(),
            text: String::new(),
            target: String::new(),
            args: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Model {
    pub profiles: [[Entry; 12]; 3],
    pub brightness: u8,
    pub start_applets: bool,
    pub backlight_on: bool,
    pub backlight: [u8; 3],
    pub backlight_brightness: u8,
    /// Hinzugefügte Applets in Anzeigereihenfolge, mit „aktiv“.
    pub applets: Vec<(String, bool)>,
    /// Sekunden bis zum automatischen Wechsel, 0 = aus.
    pub rotation: u32,
    /// Einstellungen je Applet: für bekannte Applets vollständig und geprüft,
    /// für unbekannte unverändert aus der Datei (gehen beim Speichern nicht
    /// verloren).
    pub applet_settings: BTreeMap<String, Table>,
    /// Beim Start und alle 4 Stunden nach Updates suchen.
    pub auto_update: bool,
    /// Applets, die schon einen Abschnitt in der Datei haben.
    stored_settings: BTreeSet<String>,
}

impl Default for Model {
    fn default() -> Self {
        Self::from_config(&Config::default())
    }
}

impl Model {
    pub fn from_config(cfg: &Config) -> Self {
        let profiles = std::array::from_fn(|m| {
            std::array::from_fn(|i| {
                let mut e = Entry::default();
                match cfg.tasten.action(m as u8 + 1, &format!("G{}", i + 1)) {
                    None => {}
                    Some(Action::Shortcut(s)) => {
                        e.kind = ActionKind::Shortcut;
                        e.shortcut = s.to_string();
                    }
                    Some(Action::Text(t)) => {
                        e.kind = ActionKind::Text;
                        e.text = t.clone();
                    }
                    Some(Action::Launch { target, args }) => {
                        e.kind = ActionKind::Launch;
                        e.target = target.clone();
                        e.args = args.clone().unwrap_or_default();
                    }
                }
                e
            })
        });

        let inactive: Vec<String> = cfg
            .applets
            .inaktiv
            .iter()
            .map(|i| i.to_lowercase())
            .collect();
        let mut applets: Vec<(String, bool)> = Vec::new();
        for id in &cfg.applets.liste {
            let id = id.to_lowercase();
            if !applets.iter().any(|(a, _)| *a == id) {
                let on = !inactive.contains(&id);
                applets.push((id, on));
            }
        }

        let mut applet_settings: BTreeMap<String, Table> = cfg
            .applet
            .iter()
            .filter(|(id, _)| catalog::info(id).is_none())
            .map(|(id, t)| (id.clone(), t.clone()))
            .collect();
        for info in catalog::all().filter(|a| !a.settings.is_empty()) {
            let s = cfg.applet_settings(info.id).expect("im Verzeichnis");
            applet_settings.insert(info.id.to_string(), s.table().clone());
        }

        Self {
            profiles,
            brightness: cfg.anzeige.helligkeit,
            start_applets: cfg.anzeige.start == Start::Applets,
            backlight_on: cfg.tastatur.beleuchtung.is_some(),
            backlight: cfg.tastatur.beleuchtung.unwrap_or([255, 255, 255]),
            backlight_brightness: cfg.tastatur.helligkeit.min(100),
            applets,
            rotation: cfg.applets.rotation,
            applet_settings,
            auto_update: cfg.updates.automatisch,
            stored_settings: cfg.applet.keys().map(|k| k.to_lowercase()).collect(),
        }
    }

    /// Setzt die Einstellungen eines Applets auf die Standardwerte.
    pub fn reset_applet(&mut self, info: &AppletInfo) {
        self.applet_settings.insert(
            info.id.to_string(),
            AppletSettings::resolve(info, None).table().clone(),
        );
    }

    /// Applets, die noch hinzugefügt werden können.
    pub fn addable_applets(&self) -> impl Iterator<Item = &'static AppletInfo> + '_ {
        catalog::all().filter(|info| !self.applets.iter().any(|(a, _)| a == info.id))
    }

    pub fn profile_mut(&mut self, m: u8) -> &mut [Entry; 12] {
        &mut self.profiles[usize::from(m.clamp(1, 3)) - 1]
    }

    /// Wandelt in Einstellungen um. Fehler beschreiben, welche Taste
    /// nicht stimmt.
    pub fn to_config(&self) -> Result<Config, String> {
        let mut cfg = Config::default();
        cfg.anzeige.helligkeit = self.brightness.min(100);
        cfg.anzeige.start = if self.start_applets {
            Start::Applets
        } else {
            Start::Desktop
        };
        cfg.tastatur.beleuchtung = self.backlight_on.then_some(self.backlight);
        cfg.tastatur.helligkeit = self.backlight_brightness;
        cfg.applets.liste = self.applets.iter().map(|(id, _)| id.clone()).collect();
        cfg.applets.inaktiv = self
            .applets
            .iter()
            .filter(|(_, on)| !*on)
            .map(|(id, _)| id.clone())
            .collect();
        cfg.applets.rotation = self.rotation;
        cfg.updates.automatisch = self.auto_update;
        // Abschnitte nur schreiben, wenn sie schon da waren oder etwas vom
        // Standard abweicht, damit config.toml übersichtlich bleibt.
        cfg.applet = self
            .applet_settings
            .iter()
            .filter(|(id, t)| match catalog::info(id) {
                Some(info) => {
                    self.stored_settings.contains(*id)
                        || *t != AppletSettings::resolve(info, None).table()
                }
                None => true,
            })
            .map(|(id, t)| (id.clone(), t.clone()))
            .collect();

        for (m, entries) in self.profiles.iter().enumerate() {
            let profile = match m {
                0 => &mut cfg.tasten.m1,
                1 => &mut cfg.tasten.m2,
                _ => &mut cfg.tasten.m3,
            };
            for (i, e) in entries.iter().enumerate() {
                let name = format!("G{}", i + 1);
                let where_ = || format!("M{} {name}", m + 1);
                let action = match e.kind {
                    ActionKind::None => continue,
                    ActionKind::Shortcut => {
                        if e.shortcut.trim().is_empty() {
                            continue;
                        }
                        let s: Shortcut = e
                            .shortcut
                            .parse()
                            .map_err(|err| format!("{}: {err}", where_()))?;
                        Action::Shortcut(s)
                    }
                    ActionKind::Text => {
                        if e.text.is_empty() {
                            continue;
                        }
                        Action::Text(e.text.clone())
                    }
                    ActionKind::Launch => {
                        if e.target.trim().is_empty() {
                            continue;
                        }
                        Action::Launch {
                            target: e.target.trim().to_string(),
                            args: (!e.args.trim().is_empty()).then(|| e.args.trim().to_string()),
                        }
                    }
                };
                profile.0.insert(name, action);
            }
        }
        Ok(cfg)
    }
}

/// Baut aus einem Tastendruck im Fenster ein Kürzel (als Text). Reine
/// Umschalttasten liefert egui nicht als eigenes Ereignis.
pub fn shortcut_from_egui(key: egui::Key, mods: egui::Modifiers) -> Option<String> {
    use egui::Key as E;
    let k = match key {
        E::Enter => Key::Named(NamedKey::Enter),
        E::Escape => Key::Named(NamedKey::Escape),
        E::Tab => Key::Named(NamedKey::Tab),
        E::Space => Key::Named(NamedKey::Space),
        E::Backspace => Key::Named(NamedKey::Backspace),
        E::Delete => Key::Named(NamedKey::Delete),
        E::Insert => Key::Named(NamedKey::Insert),
        E::Home => Key::Named(NamedKey::Home),
        E::End => Key::Named(NamedKey::End),
        E::PageUp => Key::Named(NamedKey::PageUp),
        E::PageDown => Key::Named(NamedKey::PageDown),
        E::ArrowLeft => Key::Named(NamedKey::Left),
        E::ArrowRight => Key::Named(NamedKey::Right),
        E::ArrowUp => Key::Named(NamedKey::Up),
        E::ArrowDown => Key::Named(NamedKey::Down),
        E::Plus => Key::Named(NamedKey::Plus),
        E::Minus => Key::Named(NamedKey::Minus),
        E::Comma => Key::Named(NamedKey::Comma),
        E::Period => Key::Named(NamedKey::Period),
        other => {
            let name = other.name();
            if let Some(n) = name.strip_prefix('F').and_then(|n| n.parse::<u8>().ok()) {
                if !(1..=24).contains(&n) {
                    return None;
                }
                Key::F(n)
            } else {
                let mut chars = name.chars();
                match (chars.next(), chars.next()) {
                    (Some(c), None) if c.is_ascii_alphanumeric() => {
                        Key::Char(c.to_ascii_uppercase())
                    }
                    _ => return None,
                }
            }
        }
    };
    let mut modifiers = Vec::new();
    if mods.ctrl || mods.command {
        modifiers.push(Modifier::Ctrl);
    }
    if mods.shift {
        modifiers.push(Modifier::Shift);
    }
    if mods.alt {
        modifiers.push(Modifier::Alt);
    }
    modifiers.sort();
    modifiers.dedup();
    Some(Shortcut { modifiers, key: k }.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use g19screen_config::DEFAULT_APPLETS;

    #[test]
    fn default_lists_all_applets_enabled() {
        let m = Model::default();
        assert_eq!(m.applets.len(), DEFAULT_APPLETS.len());
        assert!(m.applets.iter().all(|(_, on)| *on));
    }

    #[test]
    fn roundtrip() {
        let mut m = Model {
            brightness: 30,
            backlight_on: true,
            backlight: [1, 2, 3],
            backlight_brightness: 40,
            rotation: 15,
            ..Model::default()
        };
        m.applets[0].1 = false;
        m.profile_mut(2)[4] = Entry {
            kind: ActionKind::Shortcut,
            shortcut: "ctrl+shift+m".into(),
            ..Entry::default()
        };
        m.profile_mut(3)[11] = Entry {
            kind: ActionKind::Launch,
            target: "notepad.exe".into(),
            args: "a.txt".into(),
            ..Entry::default()
        };
        let cfg = m.to_config().unwrap();
        assert_eq!(cfg.applets.liste, vec!["uhr", "system", "gpu"]);
        assert_eq!(cfg.applets.inaktiv, vec!["uhr"]);
        let back = Model::from_config(&cfg);
        assert_eq!(
            (back.applets.clone(), back.rotation),
            (m.applets.clone(), 15)
        );
        assert_eq!(back.profiles[1][4].shortcut, "Strg+Umschalt+M");
        assert_eq!(back.profiles[2][11].args, "a.txt");
        assert_eq!(back.backlight, [1, 2, 3]);
        assert_eq!(back.backlight_brightness, 40);
    }

    #[test]
    fn applet_settings_only_written_when_changed() {
        let mut m = Model::default();
        assert!(m.to_config().unwrap().applet.is_empty());

        m.applet_settings
            .get_mut("uhr")
            .unwrap()
            .insert("datum".into(), "kurz".into());
        let cfg = m.to_config().unwrap();
        assert_eq!(cfg.applet_settings("uhr").unwrap().text("datum"), "kurz");
        assert!(!cfg.applet.contains_key("system"));

        // einmal gespeichert, bleibt der Abschnitt auch mit Standardwerten
        let mut back = Model::from_config(&cfg);
        back.reset_applet(catalog::info("uhr").unwrap());
        assert!(back.to_config().unwrap().applet.contains_key("uhr"));
    }

    #[test]
    fn unknown_applet_sections_survive() {
        let cfg = Config::parse("[applet.fremd]\nx = 1\n").unwrap();
        let back = Model::from_config(&cfg).to_config().unwrap();
        assert_eq!(back.applet.get("fremd"), cfg.applet.get("fremd"));
    }

    #[test]
    fn removed_applets_can_be_added_again() {
        let mut m = Model::default();
        let ids = |m: &Model| m.addable_applets().map(|a| a.id).collect::<Vec<_>>();
        assert_eq!(ids(&m), ["octoprint", "claude"]);
        m.applets.remove(0);
        assert_eq!(ids(&m), ["uhr", "octoprint", "claude"]);
    }

    #[test]
    fn invalid_shortcut_names_the_key() {
        let mut m = Model::default();
        m.profile_mut(1)[2] = Entry {
            kind: ActionKind::Shortcut,
            shortcut: "Strg+Quatsch".into(),
            ..Entry::default()
        };
        let err = m.to_config().unwrap_err();
        assert!(err.starts_with("M1 G3"), "{err}");
    }

    #[test]
    fn egui_keys() {
        let mods = egui::Modifiers {
            ctrl: true,
            shift: true,
            ..Default::default()
        };
        assert_eq!(
            shortcut_from_egui(egui::Key::M, mods).as_deref(),
            Some("Strg+Umschalt+M")
        );
        assert_eq!(
            shortcut_from_egui(egui::Key::F5, egui::Modifiers::NONE).as_deref(),
            Some("F5")
        );
        assert_eq!(
            shortcut_from_egui(egui::Key::Num7, egui::Modifiers::NONE).as_deref(),
            Some("7")
        );
    }
}
