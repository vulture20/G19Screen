// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Ausgabe: in der Konsole auf stdout, als Dienst in eine Logdatei unter
//! `%ProgramData%\G19Screen\service.log` (wird bei 1 MB einmal rotiert).

use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
};

static SERVICE_MODE: AtomicBool = AtomicBool::new(false);
static FILE_LOCK: Mutex<()> = Mutex::new(());

const MAX_LOG_SIZE: u64 = 1024 * 1024;

/// Schaltet auf Logdatei um (Dienstbetrieb).
pub fn set_service_mode() {
    SERVICE_MODE.store(true, Ordering::Relaxed);
}

/// `true`, solange das Programm in einer Konsole läuft.
pub fn is_console() -> bool {
    !SERVICE_MODE.load(Ordering::Relaxed)
}

/// Ordner für Logdatei und Einstellungen.
pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("ProgramData")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("G19Screen")
}

pub fn log(msg: &str) {
    if is_console() {
        println!("{msg}");
        return;
    }
    let _guard = FILE_LOCK.lock();
    let dir = data_dir();
    let _ = fs::create_dir_all(&dir);
    let path = dir.join("service.log");
    if fs::metadata(&path).is_ok_and(|m| m.len() > MAX_LOG_SIZE) {
        let _ = fs::rename(&path, dir.join("service.old.log"));
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let _ = writeln!(f, "[{secs}] {msg}");
    }
}
