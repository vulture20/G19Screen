// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Verbindet die Einstellungen mit den eingebauten Applets.

use std::time::Duration;

use g19screen_applets::{applets, Applet, Host, Mode};
use g19screen_config::{Config, Start};

/// Startansicht aus den Einstellungen.
pub fn start_mode(cfg: &Config) -> Mode {
    match cfg.anzeige.start {
        Start::Desktop => Mode::Desktop,
        Start::Applets => Mode::Applets,
    }
}

/// Erzeugt den Applet-Rahmen samt Rotation aus den Einstellungen.
pub fn build_host(cfg: &Config, mode: Mode, warn: impl Fn(&str)) -> Host {
    let mut host = Host::new(create(cfg, warn), mode);
    host.set_rotation(
        (cfg.applets.rotation > 0).then(|| Duration::from_secs(u64::from(cfg.applets.rotation))),
    );
    host
}

/// Muss der Applet-Rahmen nach geänderten Einstellungen neu gebaut werden?
pub fn needs_rebuild(old: &Config, new: &Config) -> bool {
    old.applets != new.applets || old.applet != new.applet
}

/// Erzeugt die Applets in der eingestellten Reihenfolge. Unbekannte Namen
/// werden mit einer Meldung übersprungen.
pub fn create(cfg: &Config, warn: impl Fn(&str)) -> Vec<Box<dyn Applet>> {
    cfg.applets
        .active()
        .filter_map(|id| {
            let id = id.to_lowercase();
            let applet = cfg
                .applet_settings(&id)
                .and_then(|s| applets::create(&id, &s));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_builtin() {
        // Standardliste: alle, die ohne Einrichtung funktionieren
        for id in g19screen_config::DEFAULT_APPLETS {
            assert!(applets::BUILTIN.contains(id), "{id}");
        }
    }

    #[test]
    fn unknown_applets_are_skipped() {
        let c = Config::parse(
            "[applets]\nliste = [\"uhr\", \"system\", \"gibtsnicht\"]\ninaktiv = [\"system\"]\n",
        )
        .unwrap();
        let warned = std::cell::Cell::new(0);
        let list = create(&c, |_| warned.set(warned.get() + 1));
        assert_eq!(list.len(), 1);
        assert_eq!(warned.get(), 1);
    }
}
