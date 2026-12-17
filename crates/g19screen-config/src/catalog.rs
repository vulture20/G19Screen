// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Verzeichnis der eingebauten Applets mit ihren Einstellungen.
//!
//! Dienst und Einstellungsfenster lesen beide von hier: der Dienst, um die
//! Werte aus `[applet.<kennung>]` mit Standardwerten zu ergänzen, das Fenster,
//! um daraus die Eingabefelder zu bauen.

use toml::{Table, Value};

/// Ein Applet im Verzeichnis.
#[derive(Debug)]
pub struct AppletInfo {
    /// Kennung in `config.toml`, z. B. `"uhr"`.
    pub id: &'static str,
    /// Anzeigename.
    pub name: &'static str,
    /// Kurze Beschreibung für die Übersicht.
    pub description: &'static str,
    /// Einstellungen in Anzeigereihenfolge (leer = keine).
    pub settings: &'static [Setting],
}

/// Eine Einstellung eines Applets.
#[derive(Debug)]
pub struct Setting {
    /// Schlüssel in `[applet.<kennung>]`.
    pub key: &'static str,
    /// Beschriftung im Einstellungsfenster.
    pub label: &'static str,
    /// Erklärung (Tooltip), darf leer sein.
    pub help: &'static str,
    pub kind: SettingKind,
}

#[derive(Debug, Clone, Copy)]
pub enum SettingKind {
    /// Ein/Aus.
    Bool { default: bool },
    /// Ganzzahl in einem Bereich.
    Number {
        default: i64,
        min: i64,
        max: i64,
        suffix: &'static str,
    },
    /// Freitext. `secret` blendet die Eingabe aus (z. B. API-Schlüssel).
    Text {
        default: &'static str,
        placeholder: &'static str,
        secret: bool,
    },
    /// Auswahl aus festen Werten: (Wert in config.toml, Anzeigename).
    Choice {
        default: &'static str,
        options: &'static [(&'static str, &'static str)],
    },
}

impl Setting {
    /// Standardwert als TOML-Wert.
    pub fn default_value(&self) -> Value {
        match self.kind {
            SettingKind::Bool { default } => Value::Boolean(default),
            SettingKind::Number { default, .. } => Value::Integer(default),
            SettingKind::Text { default, .. } | SettingKind::Choice { default, .. } => {
                Value::String(default.into())
            }
        }
    }

    /// Prüft und bereinigt einen Wert aus der Datei. Falscher Typ ergibt den
    /// Standardwert, Zahlen werden in den erlaubten Bereich geholt, unbekannte
    /// Auswahlwerte ergeben den Standardwert.
    pub fn sanitize(&self, value: Option<&Value>) -> Value {
        match (self.kind, value) {
            (SettingKind::Bool { .. }, Some(Value::Boolean(b))) => Value::Boolean(*b),
            (SettingKind::Number { min, max, .. }, Some(Value::Integer(n))) => {
                Value::Integer((*n).clamp(min, max))
            }
            (SettingKind::Text { .. }, Some(Value::String(s))) => Value::String(s.clone()),
            (SettingKind::Choice { options, .. }, Some(Value::String(s)))
                if options.iter().any(|(v, _)| v == s) =>
            {
                Value::String(s.clone())
            }
            _ => self.default_value(),
        }
    }
}

const CLOCK: AppletInfo = AppletInfo {
    id: "uhr",
    name: "Uhr",
    description: "Uhrzeit, Fortschritt der Minute und Datum",
    settings: &[
        Setting {
            key: "sekunden",
            label: "Sekundenbalken",
            help: "Balken unter der Uhrzeit, der die laufende Minute füllt. Am Display mit OK umschaltbar.",
            kind: SettingKind::Bool { default: true },
        },
        Setting {
            key: "datum",
            label: "Datum",
            help: "",
            kind: SettingKind::Choice {
                default: "lang",
                options: &[
                    ("lang", "Donnerstag, 17. Dezember 2026"),
                    ("kurz", "Do, 17.12.2026"),
                    ("aus", "nicht anzeigen"),
                ],
            },
        },
    ],
};

const SYSTEM: AppletInfo = AppletInfo {
    id: "system",
    name: "System",
    description: "CPU-Last, Temperatur, Arbeitsspeicher und Laufzeit",
    settings: &[Setting {
        key: "kerne",
        label: "Last je Kern",
        help: "Kleine Balken für jeden CPU-Kern unter der Gesamtlast.",
        kind: SettingKind::Bool { default: true },
    }],
};

const GPU: AppletInfo = AppletInfo {
    id: "gpu",
    name: "GPU",
    description: "Grafikkarte: Last mit Verlauf, Speicher, bei NVIDIA auch Temperatur",
    settings: &[Setting {
        key: "karte",
        label: "Grafikkarte",
        help: "Bei mehreren Grafikkarten: 1 ist die mit dem meisten Grafikspeicher, 2 die nächste usw.",
        kind: SettingKind::Number {
            default: 1,
            min: 1,
            max: 4,
            suffix: "",
        },
    }],
};

const OCTOPRINT: AppletInfo = AppletInfo {
    id: "octoprint",
    name: "OctoPrint",
    description: "3D-Drucker: Zustand, Fortschritt, Restzeit und Temperaturen",
    settings: &[
        Setting {
            key: "adresse",
            label: "Adresse",
            help: "Adresse von OctoPrint, z. B. http://octopi.local, https://octopi.local oder http://192.168.1.50.",
            kind: SettingKind::Text {
                default: "",
                placeholder: "http://octopi.local",
                secret: false,
            },
        },
        Setting {
            key: "api_schluessel",
            label: "API-Schlüssel",
            help: "In OctoPrint unter Einstellungen → Application Keys (oder API) erzeugen. \
                   Er steht im Klartext in config.toml, die alle Benutzer dieses PCs lesen können.",
            kind: SettingKind::Text {
                default: "",
                placeholder: "Schlüssel aus OctoPrint",
                secret: true,
            },
        },
        Setting {
            key: "intervall",
            label: "Abfrage alle",
            help: "Wie oft OctoPrint abgefragt wird, solange das Applet zu sehen ist.",
            kind: SettingKind::Number {
                default: 5,
                min: 2,
                max: 300,
                suffix: " s",
            },
        },
        Setting {
            key: "zertifikat_ignorieren",
            label: "Zertifikat nicht prüfen",
            help: "Nur für https:// mit selbst signiertem Zertifikat (Standard bei OctoPi). \
                   Macht die Verbindung angreifbar, deshalb nur im eigenen Heimnetz verwenden.",
            kind: SettingKind::Bool { default: false },
        },
    ],
};

const CLAUDE: AppletInfo = AppletInfo {
    id: "claude",
    name: "Claude",
    description: "Auslastung des Claude-Abos: 5-Stunden-Fenster und Woche",
    settings: &[Setting {
        key: "intervall",
        label: "Abfrage alle",
        help: "Wie oft die Nutzung abgefragt wird. Zu häufige Abfragen lehnt Claude ab.",
        kind: SettingKind::Number {
            default: 300,
            min: 60,
            max: 3600,
            suffix: " s",
        },
    }],
};

/// Alle eingebauten Applets in Standardreihenfolge.
pub const CATALOG: &[AppletInfo] = &[CLOCK, SYSTEM, GPU, OCTOPRINT, CLAUDE];

/// Sucht ein eingebautes Applet oder installiertes Plugin anhand seiner
/// Kennung (Groß-/Kleinschreibung egal).
pub fn info(id: &str) -> Option<&'static AppletInfo> {
    builtin(id).or_else(|| crate::plugins::find(id).map(|p| p.info))
}

/// Nur eingebaute Applets.
pub fn builtin(id: &str) -> Option<&'static AppletInfo> {
    CATALOG.iter().find(|a| a.id.eq_ignore_ascii_case(id))
}

/// Eingebaute Applets und danach installierte Plugins.
pub fn all() -> impl Iterator<Item = &'static AppletInfo> {
    CATALOG
        .iter()
        .chain(crate::plugins::installed().iter().map(|p| p.info))
}

/// Ist das ein Plugin (kein eingebautes Applet)?
pub fn is_plugin(id: &str) -> bool {
    builtin(id).is_none()
}

/// Vollständige, geprüfte Einstellungen eines Applets: Werte aus der Datei,
/// sonst Standardwerte. Unbekannte Schlüssel aus der Datei fallen weg.
#[derive(Debug, Clone, PartialEq)]
pub struct AppletSettings(Table);

impl AppletSettings {
    pub fn resolve(info: &AppletInfo, stored: Option<&Table>) -> Self {
        Self(
            info.settings
                .iter()
                .map(|s| {
                    (
                        s.key.to_string(),
                        s.sanitize(stored.and_then(|t| t.get(s.key))),
                    )
                })
                .collect(),
        )
    }

    pub fn table(&self) -> &Table {
        &self.0
    }

    pub fn bool(&self, key: &str) -> bool {
        self.0.get(key).and_then(Value::as_bool).unwrap_or(false)
    }

    pub fn number(&self, key: &str) -> i64 {
        self.0.get(key).and_then(Value::as_integer).unwrap_or(0)
    }

    pub fn text(&self, key: &str) -> &str {
        self.0.get(key).and_then(Value::as_str).unwrap_or("")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_and_lowercase() {
        for (i, a) in CATALOG.iter().enumerate() {
            assert_eq!(a.id, a.id.to_lowercase());
            assert!(CATALOG[i + 1..].iter().all(|b| b.id != a.id));
        }
    }

    #[test]
    fn defaults_are_valid() {
        for a in CATALOG {
            for s in a.settings {
                assert_eq!(s.sanitize(Some(&s.default_value())), s.default_value());
            }
        }
    }

    #[test]
    fn resolve_fills_defaults_and_cleans_values() {
        let stored: Table =
            toml::from_str("sekunden = false\ndatum = \"quatsch\"\nalt = 1").unwrap();
        let s = AppletSettings::resolve(info("UHR").unwrap(), Some(&stored));
        assert!(!s.bool("sekunden"));
        assert_eq!(s.text("datum"), "lang");
        assert!(!s.table().contains_key("alt"));

        let n = Setting {
            key: "n",
            label: "",
            help: "",
            kind: SettingKind::Number {
                default: 5,
                min: 1,
                max: 10,
                suffix: "",
            },
        };
        assert_eq!(n.sanitize(Some(&Value::Integer(99))), Value::Integer(10));
        assert_eq!(n.sanitize(Some(&Value::Boolean(true))), Value::Integer(5));
    }
}
