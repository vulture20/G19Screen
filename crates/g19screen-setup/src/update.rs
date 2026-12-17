// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! `g19screen-setup update`: Update-Suche in der Konsole.

use std::io::{self, Write};

use anyhow::Result;

pub struct Options {
    /// Nur nachsehen, nichts herunterladen.
    pub check_only: bool,
    /// Nicht nachfragen.
    pub yes: bool,
}

pub fn run(opts: Options) -> Result<()> {
    println!(
        "Installierte Version: {}",
        g19screen_update::current_version()
    );
    let info = g19screen_update::check()?;
    println!("Neueste Version:      {}", info.latest);
    if !info.is_newer() {
        println!("G19Screen ist aktuell.");
        return Ok(());
    }
    println!("Ein Update ist verfügbar: {}", info.url);
    if opts.check_only {
        return Ok(());
    }
    let name = info.installer_name().unwrap_or("Installer").to_string();
    if !opts.yes && !confirm(&format!("{name} herunterladen und installieren?"))? {
        println!("Abgebrochen.");
        return Ok(());
    }
    println!("Lade {name} herunter …");
    let mut last = 0;
    let path = g19screen_update::download(&info, |done, total| {
        let pct = (done * 100).checked_div(total).unwrap_or(0);
        if pct >= last + 10 {
            last = pct;
            print!("{pct} % ");
            let _ = io::stdout().flush();
        }
    })?;
    println!("\nGespeichert unter {}", path.display());
    g19screen_update::launch(&path)?;
    println!("Installer gestartet.");
    Ok(())
}

fn confirm(question: &str) -> Result<bool> {
    print!("{question} [J/n] ");
    io::stdout().flush()?;
    let mut answer = String::new();
    io::stdin().read_line(&mut answer)?;
    let answer = answer.trim().to_lowercase();
    Ok(answer.is_empty() || answer == "j" || answer == "ja" || answer == "y")
}
