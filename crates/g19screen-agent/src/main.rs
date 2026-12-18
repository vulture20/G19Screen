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
#[cfg(windows)]
mod notify;
#[cfg_attr(not(windows), allow(dead_code))]
mod plugin_host;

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
    use std::{
        sync::{mpsc, Arc},
        time::{Duration, Instant},
    };

    use g19screen_config::{usage::ClaudeUsage, Action, Config, ConfigFile};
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

    use g19screen_claude as claude;

    use crate::{input, logging::log, notify, plugin_host::PluginHost};

    /// Nachricht an den Plugin-Thread.
    enum PluginMsg {
        Key(String, u8),
        Visible(String, bool),
    }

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
        if let Err(e) = std::thread::Builder::new()
            .name("claude".into())
            .spawn(claude_loop)
        {
            log!("Claude-Abfrage nicht gestartet: {e}");
        }
        if let Err(e) = std::thread::Builder::new()
            .name("updates".into())
            .spawn(update_loop)
        {
            log!("Update-Suche nicht gestartet: {e}");
        }
        let (plugin_tx, plugin_rx) = mpsc::channel::<PluginMsg>();
        if let Err(e) = std::thread::Builder::new()
            .name("plugins".into())
            .spawn(move || plugin_loop(plugin_rx))
        {
            log!("Plugins nicht gestartet: {e}");
        }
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
                    KeyEvent::PluginKey { plugin, key } => {
                        let _ = plugin_tx.send(PluginMsg::Key(plugin, key));
                        continue;
                    }
                    KeyEvent::PluginVisible { plugin, visible } => {
                        let _ = plugin_tx.send(PluginMsg::Visible(plugin, visible));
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

    /// Startet und überwacht die Plugins; leitet Tasten an sie weiter.
    fn plugin_loop(rx: mpsc::Receiver<PluginMsg>) {
        for p in g19screen_config::plugins::problems() {
            log!("Plugin übersprungen: {p}");
        }
        let mut host = PluginHost::new(Arc::new(|m: &str| log(m)));
        let mut file = ConfigFile::standard();
        let mut cfg = Config::default();
        let mut loaded = false;
        let mut next_sync = Instant::now();
        loop {
            match rx.recv_timeout(Duration::from_millis(500)) {
                Ok(PluginMsg::Key(id, k)) => host.key(&id, k),
                Ok(PluginMsg::Visible(id, v)) => host.visible(&id, v),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
            if Instant::now() >= next_sync {
                next_sync = Instant::now() + Duration::from_secs(2);
                if !loaded || file.changed() {
                    if let Ok(c) = file.load() {
                        cfg = c;
                    }
                    loaded = true;
                }
                host.sync(&cfg, in_active_session());
            }
        }
    }

    /// Fragt die Claude-Nutzung ab, solange das Applet „claude“ aktiv ist,
    /// und legt das Ergebnis für den Dienst ab.
    fn claude_loop() {
        let mut file = ConfigFile::standard();
        let mut cfg = Config::default();
        let mut loaded = false;
        let mut was_active = false;
        let mut next = Instant::now();
        let mut last_error: Option<String> = None;
        // Anmeldung in den Einstellungen: dann sofort neu abfragen
        let token_stamp = || {
            claude::token_file()
                .and_then(|p| std::fs::metadata(p).ok())
                .and_then(|m| m.modified().ok())
        };
        let mut tokens = token_stamp();
        loop {
            let stamp = token_stamp();
            if stamp != tokens {
                tokens = stamp;
                next = Instant::now();
            }
            if !loaded || file.changed() {
                if let Ok(c) = file.load() {
                    cfg = c;
                }
                loaded = true;
            }
            let active = cfg
                .applets
                .active()
                .any(|a| a.eq_ignore_ascii_case(claude::APPLET));
            if active && !was_active {
                next = Instant::now();
            }
            was_active = active;

            if active && in_active_session() && Instant::now() >= next {
                let interval = cfg
                    .applet_settings(claude::APPLET)
                    .map_or(300, |s| s.number("intervall"))
                    .clamp(60, 3600) as u64;
                next = Instant::now() + Duration::from_secs(interval);
                let usage = match claude::fetch() {
                    Ok(u) => {
                        if last_error.take().is_some() {
                            log("Claude-Nutzung wieder abrufbar.");
                        }
                        u
                    }
                    Err(e) => {
                        let msg = format!("{e:#}");
                        if last_error.as_deref() != Some(msg.as_str()) {
                            log!("Claude-Nutzung: {msg}");
                        }
                        last_error = Some(msg.clone());
                        // letzte Werte behalten, Fehler dazuschreiben
                        let mut u = ClaudeUsage::read().ok().flatten().unwrap_or_default();
                        u.fehler = Some(msg);
                        u
                    }
                };
                if let Err(e) = usage.write() {
                    log!("{e:#}");
                }
                // eine Erneuerung der Tokens löst keine zweite Abfrage aus
                tokens = token_stamp();
            }
            std::thread::sleep(Duration::from_secs(5));
        }
    }

    /// Sucht kurz nach dem Start und danach alle 4 Stunden nach einer neuen
    /// Version und meldet sie per Benachrichtigung, solange
    /// `[updates] automatisch` eingeschaltet ist.
    fn update_loop() {
        /// Wartezeit nach der Anmeldung, bis das Netz meist bereit ist.
        const FIRST: Duration = Duration::from_secs(60);
        const INTERVAL: Duration = Duration::from_secs(4 * 60 * 60);
        /// Nächster Versuch, wenn GitHub nicht erreichbar war.
        const RETRY: Duration = Duration::from_secs(30 * 60);

        let mut file = ConfigFile::standard();
        let mut cfg = Config::default();
        let mut loaded = false;
        let mut was_on = true;
        let mut next = Instant::now() + FIRST;
        // Jede Version nur einmal melden.
        let mut notified: Option<g19screen_update::semver::Version> = None;
        let mut last_error: Option<String> = None;
        loop {
            if !loaded || file.changed() {
                if let Ok(c) = file.load() {
                    cfg = c;
                }
                loaded = true;
            }
            let on = cfg.updates.automatisch;
            if on && !was_on {
                // gerade wieder eingeschaltet
                next = next.min(Instant::now() + FIRST);
            }
            if !on && was_on {
                notify::close();
            }
            was_on = on;

            if on && in_active_session() && Instant::now() >= next {
                match g19screen_update::check() {
                    Ok(info) => {
                        next = Instant::now() + INTERVAL;
                        last_error = None;
                        if info.is_newer() && notified.as_ref() != Some(&info.latest) {
                            log!("Update gefunden: Version {}.", info.latest);
                            notify::update_available(&info.latest.to_string());
                            notified = Some(info.latest);
                        }
                    }
                    Err(e) => {
                        next = Instant::now() + RETRY;
                        let msg = format!("{e:#}");
                        if last_error.as_deref() != Some(msg.as_str()) {
                            log!("Update-Suche: {msg}");
                        }
                        last_error = Some(msg);
                    }
                }
            }
            std::thread::sleep(Duration::from_secs(30));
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
