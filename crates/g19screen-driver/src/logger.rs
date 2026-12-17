// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Einfacher Logger: schreibt per `OutputDebugStringW`. Die Meldungen lassen
//! sich mit DebugView (Sysinternals, „Capture Global Win32“) mitlesen.

use log::{Level, LevelFilter, Log, Metadata, Record};
use windows::{core::HSTRING, Win32::System::Diagnostics::Debug::OutputDebugStringW};

struct DebugLogger;

static LOGGER: DebugLogger = DebugLogger;

impl Log for DebugLogger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        metadata.level() <= max_level()
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let msg = HSTRING::from(format!(
            "[G19Screen] {}: {}\n",
            record.level(),
            record.args()
        ));
        // SAFETY: nullterminierter String
        unsafe { OutputDebugStringW(&msg) };
    }

    fn flush(&self) {}
}

fn max_level() -> Level {
    if cfg!(debug_assertions) {
        Level::Debug
    } else {
        Level::Info
    }
}

/// Richtet den Logger ein. Mehrfacher Aufruf ist unschädlich.
pub fn init() {
    if log::set_logger(&LOGGER).is_ok() {
        log::set_max_level(LevelFilter::from(max_level().to_level_filter()));
    }
}

/// Protokolliert Panics, statt sie stumm verschwinden zu lassen.
pub fn set_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        log::error!("{info}");
    }));
}
