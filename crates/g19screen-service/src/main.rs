// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! `g19screen-service`: holt die Bilder des G19Screen-Monitors vom Treiber
//! und schickt sie per USB an das Display der G19.
//!
//! Ohne Unterbefehl läuft das Programm in der Konsole. Der Installer trägt es
//! mit `install-service` als Windows-Dienst ein.

// Plattformunabhängig, damit die Tests auch unter Linux laufen.
#[cfg_attr(not(windows), allow(dead_code))]
mod applets;
#[cfg(windows)]
mod logging;
#[cfg(windows)]
mod service;
#[cfg(windows)]
mod worker;

use anyhow::Result;
use clap::{Parser, Subcommand};

/// Standard-Bildrate im Dienstbetrieb.
pub const DEFAULT_FPS: u32 = 30;

#[derive(Parser)]
#[command(
    name = "g19screen-service",
    version,
    about = "Überträgt den G19Screen-Monitor auf das Display der Logitech G19"
)]
struct Cli {
    /// Höchstens so viele Bilder pro Sekunde an die G19 senden (nur Konsole)
    #[arg(long, default_value_t = DEFAULT_FPS)]
    fps: u32,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Als Windows-Dienst eintragen und starten (als Administrator)
    #[command(name = "install-service")]
    Install,
    /// Windows-Dienst stoppen und austragen (als Administrator)
    #[command(name = "uninstall-service")]
    Uninstall,
    /// Wird vom Windows-Dienststeuerungs-Manager verwendet
    #[command(name = "run-service", hide = true)]
    Run,
}

fn main() {
    let cli = Cli::parse();
    if let Err(e) = run(cli) {
        eprintln!("Fehler: {e:#}");
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn run(_cli: Cli) -> Result<()> {
    anyhow::bail!("g19screen-service läuft nur unter Windows")
}

#[cfg(windows)]
fn run(cli: Cli) -> Result<()> {
    use std::sync::atomic::AtomicBool;

    match cli.command {
        Some(Command::Install) => service::install(),
        Some(Command::Uninstall) => service::uninstall(),
        Some(Command::Run) => service::run_as_service(),
        None => {
            println!("Konsolenbetrieb, beenden mit Strg+C.");
            static STOP: AtomicBool = AtomicBool::new(false);
            worker::run_loop(cli.fps, &STOP);
            Ok(())
        }
    }
}
