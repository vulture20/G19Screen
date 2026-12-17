// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Installierte Plugins finden.
//!
//! Jedes Plugin liegt in einem eigenen Ordner mit einer Datei `plugin.toml`:
//!
//! * `<Programmordner>\plugins\<kennung>\` – mitgelieferte Plugins (nur mit
//!   Administratorrechten änderbar),
//! * `%LOCALAPPDATA%\G19Screen\plugins\<kennung>\` – eigene Plugins des
//!   Benutzers.
//!
//! Gibt es eine Kennung doppelt, gewinnt das mitgelieferte Plugin. Kennungen
//! eingebauter Applets sind gesperrt.

use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
};

use anyhow::{bail, Context, Result};
use serde::Deserialize;

use crate::catalog::{self, AppletInfo, Setting, SettingKind};

/// Ein gefundenes Plugin.
#[derive(Debug)]
pub struct Plugin {
    /// Ordner des Plugins (Arbeitsverzeichnis beim Start).
    pub dir: PathBuf,
    /// Programm, absolut oder relativ zum Plugin-Ordner (oder im Suchpfad,
    /// z. B. `powershell.exe`).
    pub command: String,
    pub args: Vec<String>,
    /// Name, Beschreibung und Einstellungen wie bei eingebauten Applets.
    pub info: &'static AppletInfo,
}

impl Plugin {
    /// Vollständiger Pfad des Programms, falls es im Plugin-Ordner liegt.
    pub fn program(&self) -> PathBuf {
        let local = self.dir.join(&self.command);
        if local.exists() {
            local
        } else {
            PathBuf::from(&self.command)
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    id: String,
    name: String,
    #[serde(default)]
    beschreibung: String,
    befehl: String,
    #[serde(default)]
    argumente: Vec<String>,
    #[serde(default)]
    einstellung: Vec<RawSetting>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSetting {
    schluessel: String,
    bezeichnung: String,
    #[serde(default)]
    hilfe: String,
    typ: String,
    standard: Option<toml::Value>,
    min: Option<i64>,
    max: Option<i64>,
    #[serde(default)]
    einheit: String,
    #[serde(default)]
    platzhalter: String,
    #[serde(default)]
    geheim: bool,
    #[serde(default)]
    optionen: Vec<(String, String)>,
}

fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

fn convert(r: RawSetting) -> Result<Setting> {
    let key = r.schluessel.clone();
    let kind = match r.typ.as_str() {
        "schalter" => SettingKind::Bool {
            default: r
                .standard
                .as_ref()
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
        },
        "zahl" => {
            let min = r.min.unwrap_or(0);
            let max = r.max.unwrap_or(i64::MAX).max(min);
            SettingKind::Number {
                default: r
                    .standard
                    .as_ref()
                    .and_then(|v| v.as_integer())
                    .unwrap_or(min)
                    .clamp(min, max),
                min,
                max,
                suffix: leak(if r.einheit.is_empty() {
                    String::new()
                } else {
                    format!(" {}", r.einheit)
                }),
            }
        }
        "text" => SettingKind::Text {
            default: leak(
                r.standard
                    .as_ref()
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
            ),
            placeholder: leak(r.platzhalter),
            secret: r.geheim,
        },
        "auswahl" => {
            if r.optionen.is_empty() {
                bail!("Einstellung „{key}“: „optionen“ fehlt");
            }
            let options: Vec<(&'static str, &'static str)> = r
                .optionen
                .into_iter()
                .map(|(v, n)| (leak(v), leak(n)))
                .collect();
            let default = r
                .standard
                .as_ref()
                .and_then(|v| v.as_str())
                .and_then(|d| options.iter().find(|(v, _)| *v == d))
                .map_or(options[0].0, |(v, _)| *v);
            SettingKind::Choice {
                default,
                options: Box::leak(options.into_boxed_slice()),
            }
        }
        t => bail!("Einstellung „{key}“: unbekannter Typ „{t}“ (schalter, zahl, text, auswahl)"),
    };
    Ok(Setting {
        key: leak(r.schluessel),
        label: leak(r.bezeichnung),
        help: leak(r.hilfe),
        kind,
    })
}

/// Liest eine `plugin.toml`.
pub fn load(dir: &Path) -> Result<Plugin> {
    let path = dir.join("plugin.toml");
    let text =
        std::fs::read_to_string(&path).with_context(|| format!("{} unlesbar", path.display()))?;
    let m: Manifest =
        toml::from_str(&text).with_context(|| format!("{} fehlerhaft", path.display()))?;
    if !valid_id(&m.id) {
        bail!(
            "{}: Kennung „{}“ ungültig (1–32 Zeichen a–z, 0–9, - und _)",
            path.display(),
            m.id
        );
    }
    if catalog::CATALOG.iter().any(|a| a.id == m.id) {
        bail!(
            "{}: Kennung „{}“ gehört einem eingebauten Applet",
            path.display(),
            m.id
        );
    }
    let settings = m
        .einstellung
        .into_iter()
        .map(convert)
        .collect::<Result<Vec<_>>>()
        .with_context(|| path.display().to_string())?;
    let info = Box::leak(Box::new(AppletInfo {
        id: leak(m.id),
        name: leak(m.name),
        description: leak(m.beschreibung),
        settings: Box::leak(settings.into_boxed_slice()),
    }));
    Ok(Plugin {
        dir: dir.to_path_buf(),
        command: m.befehl,
        args: m.argumente,
        info,
    })
}

/// Gleiche Regel wie im Tasten-Kanal (`g19screen-ipc`).
pub fn valid_id(id: &str) -> bool {
    (1..=32).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

/// Ordner, in denen nach Plugins gesucht wird, mitgelieferte zuerst.
pub fn plugin_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(exe_dir) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
    {
        dirs.push(exe_dir.join("plugins"));
    }
    dirs.extend(user_plugin_dir());
    dirs
}

/// Ordner für eigene Plugins des Benutzers.
pub fn user_plugin_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join("G19Screen").join("plugins"))
}

/// Sucht Plugins in `dirs`. Fehlerhafte Plugins kommen als Meldung zurück.
pub fn discover_in(dirs: &[PathBuf]) -> (Vec<Plugin>, Vec<String>) {
    let mut found: Vec<Plugin> = Vec::new();
    let mut errors = Vec::new();
    for base in dirs {
        let Ok(entries) = std::fs::read_dir(base) else {
            continue;
        };
        let mut subdirs: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.join("plugin.toml").is_file())
            .collect();
        subdirs.sort();
        for dir in subdirs {
            match load(&dir) {
                Ok(p) if found.iter().any(|f| f.info.id == p.info.id) => errors.push(format!(
                    "{}: Kennung „{}“ gibt es schon, übersprungen",
                    dir.display(),
                    p.info.id
                )),
                Ok(p) => found.push(p),
                Err(e) => errors.push(format!("{e:#}")),
            }
        }
    }
    (found, errors)
}

static INSTALLED: OnceLock<(Vec<Plugin>, Vec<String>)> = OnceLock::new();

/// Alle installierten Plugins (einmal je Programmlauf gesucht).
pub fn installed() -> &'static [Plugin] {
    &INSTALLED.get_or_init(|| discover_in(&plugin_dirs())).0
}

/// Meldungen zu fehlerhaften Plugins aus [`installed`].
pub fn problems() -> &'static [String] {
    installed();
    &INSTALLED.get().expect("gerade gesucht").1
}

/// Plugin mit dieser Kennung.
pub fn find(id: &str) -> Option<&'static Plugin> {
    installed()
        .iter()
        .find(|p| p.info.id.eq_ignore_ascii_case(id))
}

/// Ordner, in dem das Plugin seinen Bildschirm für den Dienst ablegt.
pub fn screen_dir() -> PathBuf {
    crate::data_dir().join("plugins")
}

/// Datei mit dem letzten Bildschirm des Plugins `id`.
pub fn screen_file(id: &str) -> PathBuf {
    screen_dir().join(format!("{id}.json"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, id: &str, extra: &str) {
        let d = dir.join(id);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(
            d.join("plugin.toml"),
            format!("id = \"{id}\"\nname = \"N {id}\"\nbefehl = \"x.exe\"\n{extra}"),
        )
        .unwrap();
    }

    #[test]
    fn manifests_are_found_and_checked() {
        let tmp = std::env::temp_dir().join(format!("g19-plugins-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let (a, b) = (tmp.join("a"), tmp.join("b"));
        write(
            &a,
            "wetter",
            r#"
[[einstellung]]
schluessel = "ort"
bezeichnung = "Ort"
typ = "text"
standard = "Berlin"

[[einstellung]]
schluessel = "tage"
bezeichnung = "Tage"
typ = "zahl"
min = 1
max = 7
standard = 30
einheit = "Tage"

[[einstellung]]
schluessel = "einheit"
bezeichnung = "Einheit"
typ = "auswahl"
optionen = [["c", "Celsius"], ["f", "Fahrenheit"]]
"#,
        );
        write(&b, "wetter", ""); // doppelt
        write(&b, "uhr", ""); // eingebaut
        write(&b, "Böse", "");
        write(&b, "kaputt", "typ_falsch = 1\n");

        let (found, errors) = discover_in(&[a, b]);
        assert_eq!(found.len(), 1);
        assert_eq!(errors.len(), 4, "{errors:#?}");
        let p = &found[0];
        assert_eq!(p.info.name, "N wetter");
        assert_eq!(p.info.settings.len(), 3);
        assert!(matches!(
            p.info.settings[1].kind,
            SettingKind::Number {
                default: 7,
                min: 1,
                max: 7,
                suffix: " Tage"
            }
        ));
        assert!(matches!(
            p.info.settings[2].kind,
            SettingKind::Choice { default: "c", .. }
        ));
        let s = crate::AppletSettings::resolve(p.info, None);
        assert_eq!(s.text("ort"), "Berlin");
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
