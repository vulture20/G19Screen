// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Aktionen für die G-Tasten und das Format der Tastenkürzel.

use std::fmt;

use anyhow::{anyhow, bail, Result};
use serde::Deserialize;

/// Was beim Druck einer G-Taste passiert.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "RawAction")]
pub enum Action {
    /// Tastenkürzel drücken, z. B. `Strg+Umschalt+M`.
    Shortcut(Shortcut),
    /// Text eintippen.
    Text(String),
    /// Programm, Datei oder Webseite öffnen.
    Launch {
        target: String,
        args: Option<String>,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawAction {
    kuerzel: Option<String>,
    text: Option<String>,
    starte: Option<String>,
    argumente: Option<String>,
}

impl TryFrom<RawAction> for Action {
    type Error = anyhow::Error;

    fn try_from(r: RawAction) -> Result<Self> {
        match (r.kuerzel, r.text, r.starte) {
            (Some(k), None, None) if r.argumente.is_none() => Ok(Action::Shortcut(k.parse()?)),
            (None, Some(t), None) if r.argumente.is_none() => Ok(Action::Text(t)),
            (None, None, Some(s)) => Ok(Action::Launch {
                target: s,
                args: r.argumente,
            }),
            (None, None, None) => bail!("keine Aktion angegeben (kuerzel, text oder starte)"),
            _ => bail!(
                "genau eine Aktion angeben: kuerzel, text oder starte (argumente nur mit starte)"
            ),
        }
    }
}

/// Umschalttasten.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Modifier {
    Ctrl,
    Shift,
    Alt,
    /// AltGr (unter Windows = Strg+Alt rechts).
    AltGr,
    Win,
}

/// Benannte Tasten ohne Zeichen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NamedKey {
    Enter,
    Escape,
    Tab,
    Space,
    Backspace,
    Delete,
    Insert,
    Home,
    End,
    PageUp,
    PageDown,
    Left,
    Right,
    Up,
    Down,
    PrintScreen,
    Pause,
    Plus,
    Minus,
    Comma,
    Period,
    MediaPlayPause,
    MediaStop,
    MediaNext,
    MediaPrev,
    VolumeUp,
    VolumeDown,
    VolumeMute,
}

impl NamedKey {
    /// Alle benannten Tasten.
    pub const ALL: [NamedKey; 28] = {
        use NamedKey::*;
        [
            Enter,
            Escape,
            Tab,
            Space,
            Backspace,
            Delete,
            Insert,
            Home,
            End,
            PageUp,
            PageDown,
            Left,
            Right,
            Up,
            Down,
            PrintScreen,
            Pause,
            Plus,
            Minus,
            Comma,
            Period,
            MediaPlayPause,
            MediaStop,
            MediaNext,
            MediaPrev,
            VolumeUp,
            VolumeDown,
            VolumeMute,
        ]
    };

    /// Deutscher Name, wie er in der Einstellungsdatei steht.
    pub const fn name(self) -> &'static str {
        use NamedKey::*;
        match self {
            Enter => "Eingabe",
            Escape => "Esc",
            Tab => "Tab",
            Space => "Leertaste",
            Backspace => "Rück",
            Delete => "Entf",
            Insert => "Einfg",
            Home => "Pos1",
            End => "Ende",
            PageUp => "BildAuf",
            PageDown => "BildAb",
            Left => "Links",
            Right => "Rechts",
            Up => "Oben",
            Down => "Unten",
            PrintScreen => "Druck",
            Pause => "Pause",
            Plus => "Plus",
            Minus => "Minus",
            Comma => "Komma",
            Period => "Punkt",
            MediaPlayPause => "Wiedergabe",
            MediaStop => "Stopp",
            MediaNext => "Weiter",
            MediaPrev => "Zurück",
            VolumeUp => "Lauter",
            VolumeDown => "Leiser",
            VolumeMute => "Stumm",
        }
    }
}

/// Die eigentliche Taste eines Kürzels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// Buchstabe A–Z oder Ziffer 0–9 (als Großbuchstabe gespeichert).
    Char(char),
    /// Funktionstaste F1–F24.
    F(u8),
    Named(NamedKey),
}

/// Ein Tastenkürzel, z. B. `Strg+Umschalt+M`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shortcut {
    pub modifiers: Vec<Modifier>,
    pub key: Key,
}

fn modifier(name: &str) -> Option<Modifier> {
    Some(match name {
        "strg" | "ctrl" | "control" => Modifier::Ctrl,
        "umschalt" | "shift" => Modifier::Shift,
        "alt" => Modifier::Alt,
        "altgr" => Modifier::AltGr,
        "win" | "windows" | "super" => Modifier::Win,
        _ => return None,
    })
}

fn key(name: &str) -> Option<Key> {
    use NamedKey::*;
    let mut chars = name.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        if c.is_ascii_alphanumeric() {
            return Some(Key::Char(c.to_ascii_uppercase()));
        }
        return match c {
            '+' => Some(Key::Named(Plus)),
            '-' => Some(Key::Named(Minus)),
            ',' => Some(Key::Named(Comma)),
            '.' => Some(Key::Named(Period)),
            _ => None,
        };
    }
    if let Some(n) = name.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()) {
        return (1..=24).contains(&n).then_some(Key::F(n));
    }
    let named = match name {
        "eingabe" | "enter" | "return" => Enter,
        "esc" | "escape" => Escape,
        "tab" => Tab,
        "leertaste" | "leer" | "space" => Space,
        "rück" | "rueck" | "rücktaste" | "backspace" => Backspace,
        "entf" | "delete" | "del" => Delete,
        "einfg" | "insert" | "ins" => Insert,
        "pos1" | "home" => Home,
        "ende" | "end" => End,
        "bildauf" | "pageup" | "pgup" => PageUp,
        "bildab" | "pagedown" | "pgdn" => PageDown,
        "links" | "left" => Left,
        "rechts" | "right" => Right,
        "oben" | "up" => Up,
        "unten" | "down" => Down,
        "druck" | "print" | "printscreen" => PrintScreen,
        "pause" => Pause,
        "plus" => Plus,
        "minus" => Minus,
        "komma" | "comma" => Comma,
        "punkt" | "period" => Period,
        "wiedergabe" | "play" | "playpause" => MediaPlayPause,
        "stopp" | "stop" => MediaStop,
        "weiter" | "next" => MediaNext,
        "zurück" | "zurueck" | "prev" | "previous" => MediaPrev,
        "lauter" | "volumeup" => VolumeUp,
        "leiser" | "volumedown" => VolumeDown,
        "stumm" | "mute" => VolumeMute,
        _ => return None,
    };
    Some(Key::Named(named))
}

impl std::str::FromStr for Shortcut {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self> {
        // „+“ als Taste: „Strg++“ bzw. „Strg+Plus“
        let s = s.trim();
        let (head, last) = match s.strip_suffix("++") {
            Some(h) => (h, "+"),
            None => match s.rsplit_once('+') {
                Some((h, l)) => (h, l),
                None => ("", s),
            },
        };
        let mut modifiers = Vec::new();
        for part in head.split('+').map(str::trim).filter(|p| !p.is_empty()) {
            let m = modifier(&part.to_lowercase()).ok_or_else(|| {
                anyhow!("„{part}“ ist keine Umschalttaste (Strg, Umschalt, Alt, AltGr, Win)")
            })?;
            if !modifiers.contains(&m) {
                modifiers.push(m);
            }
        }
        let last = last.trim();
        let lower = last.to_lowercase();
        let key = key(&lower).ok_or_else(|| {
            if modifier(&lower).is_some() {
                anyhow!("im Kürzel „{s}“ fehlt die eigentliche Taste")
            } else {
                anyhow!("unbekannte Taste „{last}“ im Kürzel „{s}“")
            }
        })?;
        modifiers.sort();
        Ok(Shortcut { modifiers, key })
    }
}

impl fmt::Display for Shortcut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for m in &self.modifiers {
            let name = match m {
                Modifier::Ctrl => "Strg",
                Modifier::Shift => "Umschalt",
                Modifier::Alt => "Alt",
                Modifier::AltGr => "AltGr",
                Modifier::Win => "Win",
            };
            write!(f, "{name}+")?;
        }
        match self.key {
            Key::Char(c) => write!(f, "{c}"),
            Key::F(n) => write!(f, "F{n}"),
            Key::Named(n) => f.write_str(n.name()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sc(s: &str) -> Shortcut {
        s.parse().unwrap()
    }

    #[test]
    fn german_and_english_names() {
        assert_eq!(sc("Strg+Umschalt+M"), sc("ctrl+shift+m"));
        assert_eq!(sc("Strg+Umschalt+M").key, Key::Char('M'));
        assert_eq!(sc("Alt+F4").key, Key::F(4));
        assert_eq!(sc("Win+Pos1").key, Key::Named(NamedKey::Home));
        assert_eq!(sc("Lauter").modifiers, vec![]);
        assert_eq!(sc("Strg++").key, Key::Named(NamedKey::Plus));
        assert_eq!(
            sc(" Strg + Alt + Entf ").modifiers,
            vec![Modifier::Ctrl, Modifier::Alt]
        );
    }

    #[test]
    fn errors() {
        assert!("Strg+Umschalt".parse::<Shortcut>().is_err());
        assert!("Strg+Quatsch".parse::<Shortcut>().is_err());
        assert!("Hyper+A".parse::<Shortcut>().is_err());
        assert!("F25".parse::<Shortcut>().is_err());
        assert!("".parse::<Shortcut>().is_err());
    }

    #[test]
    fn all_names_roundtrip() {
        for n in NamedKey::ALL {
            let s = Shortcut {
                modifiers: vec![Modifier::Ctrl],
                key: Key::Named(n),
            };
            assert_eq!(s.to_string().parse::<Shortcut>().unwrap(), s, "{n:?}");
        }
        for k in [Key::Char('A'), Key::Char('7'), Key::F(12)] {
            let s = Shortcut {
                modifiers: vec![],
                key: k,
            };
            assert_eq!(s.to_string().parse::<Shortcut>().unwrap(), s);
        }
    }

    #[test]
    fn display() {
        assert_eq!(sc("shift+ctrl+m").to_string(), "Strg+Umschalt+M");
    }
}
