// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Protokoll unter `%LOCALAPPDATA%\G19Screen\agent.log` (bei 512 KB rotiert).

use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::PathBuf,
};

const MAX_LOG_SIZE: u64 = 512 * 1024;

fn dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("G19Screen")
}

pub fn log(msg: &str) {
    let dir = dir();
    let _ = fs::create_dir_all(&dir);
    let path = dir.join("agent.log");
    if fs::metadata(&path).is_ok_and(|m| m.len() > MAX_LOG_SIZE) {
        let _ = fs::rename(&path, dir.join("agent.old.log"));
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
        let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
        let _ = writeln!(f, "[{now}] {msg}");
    }
}
