// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Eingebaute Applets.

pub mod clock;
pub mod system;

use crate::applet::Applet;

/// Kennungen aller eingebauten Applets in Standardreihenfolge.
pub const BUILTIN: &[&str] = &[clock::ID, system::ID];

/// Erzeugt ein eingebautes Applet anhand seiner Kennung.
pub fn create(id: &str) -> Option<Box<dyn Applet>> {
    match id {
        clock::ID => Some(Box::new(clock::Clock::new())),
        system::ID => Some(Box::new(system::System::new(system::SysinfoSource::new()))),
        _ => None,
    }
}

/// Deutsche Zahl mit `decimals` Nachkommastellen (Komma statt Punkt).
pub(crate) fn de_number(value: f64, decimals: usize) -> String {
    format!("{value:.decimals$}").replace('.', ",")
}
