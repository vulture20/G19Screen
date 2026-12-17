// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Verbindet die Einstellungen mit den eingebauten Applets und Plugins.

use std::time::Duration;

use g19screen_applets::{
    applets::{self, plugin::Notify, plugin::PluginApplet},
    Applet, Host, Mode,
};
use g19screen_config::{catalog, plugins, Config, Start};

/// Startansicht aus den Einstellungen.
pub fn start_mode(cfg: &Config) -> Mode {
    match cfg.anzeige.start {
        Start::Desktop => Mode::Desktop,
        Start::Applets => Mode::Applets,
    }
}

/// Erzeugt den Applet-Rahmen samt Rotation aus den Einstellungen.
pub fn build_host(
    cfg: &Config,
    mode: Mode,
    warn: impl Fn(&str),
    notify: impl Fn() -> Option<Notify>,
) -> Host {
    let mut host = Host::new(create(cfg, warn, notify), mode);
    host.set_rotation(
        (cfg.applets.rotation > 0).then(|| Duration::from_secs(u64::from(cfg.applets.rotation))),
    );
    host
}

/// Muss der Applet-Rahmen nach geänderten Einstellungen neu gebaut werden?
pub fn needs_rebuild(old: &Config, new: &Config) -> bool {
    old.applets != new.applets || old.applet != new.applet
}

/// Erzeugt die Applets in der eingestellten Reihenfolge. Alles, was kein
/// eingebautes Applet ist, gilt als Plugin; der Tasten-Helfer startet es in
/// der Sitzung des Benutzers. Ungültige Namen werden mit einer Meldung
/// übersprungen.
pub fn create(
    cfg: &Config,
    warn: impl Fn(&str),
    notify: impl Fn() -> Option<Notify>,
) -> Vec<Box<dyn Applet>> {
    cfg.applets
        .active()
        .filter_map(|id| {
            let id = id.to_lowercase();
            if catalog::builtin(&id).is_some() {
                return cfg
                    .applet_settings(&id)
                    .and_then(|s| applets::create(&id, &s));
            }
            if !plugins::valid_id(&id) {
                warn(&format!(
                    "Ungültiger Applet-Name „{id}“ in config.toml (eingebaut: {})",
                    applets::BUILTIN.join(", ")
                ));
                return None;
            }
            // Name aus dem mitgelieferten Plugin, sonst die Kennung
            let name = catalog::info(&id).map_or(id.clone(), |i| i.name.to_string());
            Some(Box::new(PluginApplet::new(&id, &name, notify())) as Box<dyn Applet>)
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
    fn plugins_and_invalid_names() {
        let c = Config::parse(
            "[applets]\nliste = [\"uhr\", \"system\", \"wetter\", \"Böse Name\"]\ninaktiv = [\"system\"]\n",
        )
        .unwrap();
        let warned = std::cell::Cell::new(0);
        let list = create(&c, |_| warned.set(warned.get() + 1), || None);
        let ids: Vec<_> = list.iter().map(|a| a.id()).collect();
        assert_eq!(ids, ["uhr", "wetter"]);
        assert_eq!(warned.get(), 1);
    }
}
