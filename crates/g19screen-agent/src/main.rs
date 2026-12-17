// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! `g19screen-agent`: Tasten-Helfer in der Windows-Sitzung.
//!
//! Der Dienst läuft in der abgeschotteten Sitzung 0 und kann dort weder
//! Tastendrücke an Programme schicken noch Programme auf dem Desktop starten.
//! Deshalb startet dieses kleine Programm bei jeder Anmeldung (ohne Fenster),
//! empfängt die G-Tasten vom Dienst und führt die Belegung aus
//! `config.toml` aus.

#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod input;
#[cfg(windows)]
mod logging;

#[cfg(not(windows))]
fn main() {
    eprintln!("g19screen-agent läuft nur unter Windows.");
}

#[cfg(windows)]
fn main() {
    win::run();
}

#[cfg(windows)]
mod win {
    use std::time::Duration;

    use g19screen_config::{Action, Config, ConfigFile};
    use g19screen_ipc::{key_pipe::KeyEventClient, keys::KeyEvent};
    use windows::{
        core::w,
        Win32::{
            Foundation::{GetLastError, ERROR_ALREADY_EXISTS},
            System::{
                RemoteDesktop::{ProcessIdToSessionId, WTSGetActiveConsoleSessionId},
                Threading::{CreateMutexW, GetCurrentProcessId},
            },
        },
    };

    use crate::{input, logging::log};

    macro_rules! log {
        ($($t:tt)*) => { log(&format!($($t)*)) };
    }

    pub fn run() {
        // Nur eine Instanz je Sitzung.
        // SAFETY: Name ist ein gültiger, statischer String.
        let mutex = unsafe { CreateMutexW(None, false, w!("Local\\G19ScreenAgent")) };
        // SAFETY: direkt nach CreateMutexW gelesen.
        if mutex.is_err() || unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            return;
        }
        let _mutex = mutex;

        log("Tasten-Helfer gestartet.");
        let mut config_file = ConfigFile::standard();
        let mut config = load(&mut config_file, Config::default());
        let mut warned = false;

        loop {
            let mut client = match KeyEventClient::connect() {
                Ok(c) => {
                    log("Mit dem G19Screen-Dienst verbunden.");
                    warned = false;
                    c
                }
                Err(e) => {
                    if !warned {
                        log!("Warte auf den G19Screen-Dienst ({e}) …");
                        warned = true;
                    }
                    std::thread::sleep(Duration::from_secs(3));
                    continue;
                }
            };

            loop {
                let ev = match client.next_event() {
                    Ok(ev) => ev,
                    Err(e) => {
                        log!("Verbindung zum Dienst getrennt ({e}).");
                        break;
                    }
                };
                if !in_active_session() {
                    continue;
                }
                let (key, profile) = match ev {
                    KeyEvent::Down { key, profile } => (key, profile),
                    KeyEvent::OpenSettings => {
                        if let Err(e) = open_settings() {
                            log!("Einstellungen: {e:#}");
                        }
                        continue;
                    }
                    KeyEvent::Up { .. } | KeyEvent::Profile(_) => continue,
                };
                if config_file.changed() {
                    config = load(&mut config_file, config);
                }
                let name = format!("G{key}");
                if let Some(action) = config.tasten.action(profile, &name) {
                    if let Err(e) = execute(action) {
                        log!("M{profile} {name}: {e:#}");
                    }
                }
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    }

    fn load(file: &mut ConfigFile, previous: Config) -> Config {
        match file.load() {
            Ok(c) => c,
            Err(e) => {
                log!("{e:#}. Die bisherige Tastenbelegung bleibt aktiv.");
                previous
            }
        }
    }

    /// Nur die Sitzung am Bildschirm reagiert (bei mehreren angemeldeten
    /// Benutzern).
    fn in_active_session() -> bool {
        let mut own = 0u32;
        // SAFETY: Ausgabeparameter ist gültig.
        let ok = unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut own) }.is_ok();
        // SAFETY: ohne Parameter.
        !ok || own == unsafe { WTSGetActiveConsoleSessionId() }
    }

    /// Startet das Einstellungsfenster aus dem Programmordner.
    fn open_settings() -> anyhow::Result<()> {
        let exe = std::env::current_exe()?.with_file_name("g19screen-settings.exe");
        input::launch(&exe.to_string_lossy(), None)
    }

    fn execute(action: &Action) -> anyhow::Result<()> {
        match action {
            Action::Shortcut(s) => input::send_shortcut(s),
            Action::Text(t) => input::type_text(t),
            Action::Launch { target, args } => input::launch(target, args.as_deref()),
        }
    }
}
