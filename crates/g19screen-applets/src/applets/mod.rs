// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Eingebaute Applets.

pub mod claude;
pub mod clock;
pub mod gpu;
pub mod octoprint;
pub mod plugin;
pub mod system;

use g19screen_config::AppletSettings;

use crate::applet::Applet;

/// Kennungen aller eingebauten Applets in Standardreihenfolge.
pub const BUILTIN: &[&str] = &[clock::ID, system::ID, gpu::ID, octoprint::ID, claude::ID];

/// Erzeugt ein eingebautes Applet anhand seiner Kennung mit seinen
/// Einstellungen (siehe `g19screen_config::catalog`).
pub fn create(id: &str, settings: &AppletSettings) -> Option<Box<dyn Applet>> {
    match id {
        clock::ID => Some(Box::new(clock::Clock::with_settings(settings))),
        system::ID => Some(Box::new(
            system::System::new(system::SysinfoSource::new()).with_settings(settings),
        )),
        gpu::ID => Some(Box::new(
            gpu::Gpu::new(gpu::SystemGpuSource::new()).with_settings(settings),
        )),
        octoprint::ID => Some(Box::new(octoprint::OctoPrint::with_settings(settings))),
        claude::ID => Some(Box::new(claude::Claude::new(claude::FileSource))),
        _ => None,
    }
}

/// Deutsche Zahl mit `decimals` Nachkommastellen (Komma statt Punkt).
pub(crate) fn de_number(value: f64, decimals: usize) -> String {
    format!("{value:.decimals$}").replace('.', ",")
}

#[cfg(test)]
mod tests {
    use g19screen_config::{catalog::CATALOG, Config};

    #[test]
    fn catalog_matches_builtin() {
        let ids: Vec<_> = CATALOG.iter().map(|a| a.id).collect();
        assert_eq!(ids, super::BUILTIN);
        let cfg = Config::default();
        for id in super::BUILTIN {
            let s = cfg.applet_settings(id).unwrap();
            assert_eq!(super::create(id, &s).unwrap().id(), *id);
        }
    }
}
