// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Tastenereignisse vom Dienst an den Tasten-Helfer in der Windows-Sitzung.
//!
//! Übertragen wird eine Zeile Text je Ereignis, z. B. `down 5 1` (G5 im
//! Profil M1 gedrückt), `up 5 1`, `profile 2` oder `settings`.

/// Name der Named Pipe.
pub const PIPE_NAME: &str = r"\\.\pipe\G19ScreenKeys";

/// Ein Ereignis der G-/M-Tasten.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyEvent {
    /// G-Taste `key` (1–12) im Profil `profile` (1–3) gedrückt.
    Down { key: u8, profile: u8 },
    /// G-Taste losgelassen.
    Up { key: u8, profile: u8 },
    /// Profil gewechselt (M1–M3).
    Profile(u8),
    /// Menü-Taste: Einstellungsfenster öffnen.
    OpenSettings,
}

impl KeyEvent {
    /// Textzeile inklusive Zeilenumbruch.
    pub fn to_line(self) -> String {
        match self {
            KeyEvent::Down { key, profile } => format!("down {key} {profile}\n"),
            KeyEvent::Up { key, profile } => format!("up {key} {profile}\n"),
            KeyEvent::Profile(p) => format!("profile {p}\n"),
            KeyEvent::OpenSettings => "settings\n".to_string(),
        }
    }

    /// Liest eine Zeile (ohne Zeilenumbruch). Unbekanntes ergibt `None`.
    pub fn parse(line: &str) -> Option<Self> {
        let mut parts = line.split_whitespace();
        let kind = parts.next()?;
        let mut num = || parts.next().and_then(|s| s.parse::<u8>().ok());
        let ev = match kind {
            "down" => KeyEvent::Down {
                key: num()?,
                profile: num()?,
            },
            "up" => KeyEvent::Up {
                key: num()?,
                profile: num()?,
            },
            "profile" => KeyEvent::Profile(num()?),
            "settings" => KeyEvent::OpenSettings,
            _ => return None,
        };
        let ok = match ev {
            KeyEvent::Down { key, profile } | KeyEvent::Up { key, profile } => {
                (1..=12).contains(&key) && (1..=3).contains(&profile)
            }
            KeyEvent::Profile(p) => (1..=3).contains(&p),
            KeyEvent::OpenSettings => true,
        };
        ok.then_some(ev)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        for ev in [
            KeyEvent::Down { key: 5, profile: 1 },
            KeyEvent::Up {
                key: 12,
                profile: 3,
            },
            KeyEvent::Profile(2),
            KeyEvent::OpenSettings,
        ] {
            assert_eq!(KeyEvent::parse(ev.to_line().trim_end()), Some(ev));
        }
    }

    #[test]
    fn rejects_garbage() {
        assert_eq!(KeyEvent::parse("down 13 1"), None);
        assert_eq!(KeyEvent::parse("profile 4"), None);
        assert_eq!(KeyEvent::parse("hallo"), None);
        assert_eq!(KeyEvent::parse(""), None);
    }
}
