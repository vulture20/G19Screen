// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Verbindet die Einstellungen mit den eingebauten Applets.

use g19screen_applets::{applets, Applet, Mode};
use g19screen_config::{Config, Start};

/// Startansicht aus den Einstellungen.
pub fn start_mode(cfg: &Config) -> Mode {
    match cfg.anzeige.start {
        Start::Desktop => Mode::Desktop,
        Start::Applets => Mode::Applets,
    }
}

/// Erzeugt die Applets in der eingestellten Reihenfolge. Unbekannte Namen
/// werden mit einer Meldung übersprungen.
pub fn create(cfg: &Config, warn: impl Fn(&str)) -> Vec<Box<dyn Applet>> {
    cfg.applets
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_builtin() {
        assert_eq!(g19screen_config::DEFAULT_APPLETS, applets::BUILTIN);
    }

    #[test]
    fn unknown_applets_are_skipped() {
        let c = Config::parse("[applets]\nliste = [\"uhr\", \"gibtsnicht\"]\n").unwrap();
        let warned = std::cell::Cell::new(0);
        let list = create(&c, |_| warned.set(warned.get() + 1));
        assert_eq!(list.len(), 1);
        assert_eq!(warned.get(), 1);
    }
}
