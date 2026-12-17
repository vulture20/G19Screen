// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! `g19screen-service`: holt die Bilder des G19Screen-Monitors vom Treiber
//! und schickt sie per USB an das Display der G19.
//!
//! Vorerst läuft das Programm in einer Konsole. Mit Schritt 3 (Installer)
//! wird es als Windows-Dienst eingerichtet.

use anyhow::Result;
use clap::Parser;

#[derive(Parser)]
#[command(
    name = "g19screen-service",
    version,
    about = "Überträgt den G19Screen-Monitor auf das Display der Logitech G19"
)]
struct Cli {
    /// Höchstens so viele Bilder pro Sekunde an die G19 senden
    #[arg(long, default_value_t = 30)]
    fps: u32,
}

fn main() {
    let cli = Cli::parse();
    if let Err(e) = run(&cli) {
        eprintln!("Fehler: {e:#}");
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn run(_cli: &Cli) -> Result<()> {
    anyhow::bail!("g19screen-service läuft nur unter Windows")
}

#[cfg(windows)]
fn run(cli: &Cli) -> Result<()> {
    use std::time::{Duration, Instant};

    use g19_protocol::frame::{Frame, PixelFormat};
    use g19_usb::G19;
    use g19screen_ipc::{windows_shm::SharedFrameReader, FrameData};

    let min_interval = Duration::from_secs(1) / cli.fps.max(1);
    let retry = Duration::from_secs(1);

    println!("G19Screen-Dienst gestartet. Beenden mit Strg+C.");

    let mut g19: Option<G19> = None;
    let mut reader: Option<SharedFrameReader> = None;
    let mut buf = FrameData::default();
    let mut last_sent = Instant::now() - min_interval;
    let mut warned_driver = false;
    let mut warned_usb = false;
    let mut frames: u64 = 0;
    let mut stats_since = Instant::now();

    loop {
        // Verbindung zum Treiber
        let Some(r) = reader.as_mut() else {
            match SharedFrameReader::open() {
                Ok(r) => {
                    println!("Verbunden mit dem G19Screen-Treiber.");
                    reader = Some(r);
                    warned_driver = false;
                }
                Err(e) => {
                    if !warned_driver {
                        println!("Warte auf den G19Screen-Treiber ({e}) …");
                        warned_driver = true;
                    }
                    std::thread::sleep(retry);
                }
            }
            continue;
        };

        // Verbindung zur Tastatur
        if g19.is_none() {
            match G19::open(false) {
                Ok(d) => {
                    println!("G19 verbunden.");
                    g19 = Some(d);
                    warned_usb = false;
                }
                Err(e) => {
                    if !warned_usb {
                        println!("Warte auf die G19: {e:#}");
                        warned_usb = true;
                    }
                    std::thread::sleep(retry);
                    continue;
                }
            }
        }

        if !r.wait_frame(&mut buf, Duration::from_millis(500)) {
            continue;
        }

        // Bildrate begrenzen: ältere Bilder werden einfach übersprungen,
        // gesendet wird immer das neueste.
        let elapsed = last_sent.elapsed();
        if elapsed < min_interval {
            std::thread::sleep(min_interval - elapsed);
            let mut newer = FrameData::default();
            if r.wait_frame(&mut newer, Duration::ZERO) {
                buf = newer;
            }
        }

        let frame = match Frame::from_scaled(
            &buf.pixels,
            buf.width as usize,
            buf.height as usize,
            buf.width as usize * 4,
            PixelFormat::Bgra8,
        ) {
            Ok(f) => f,
            Err(e) => {
                eprintln!("Bild {}×{} nicht verwendbar: {e}", buf.width, buf.height);
                continue;
            }
        };

        if let Some(dev) = g19.as_ref() {
            if let Err(e) = dev.send_frame(&frame) {
                println!("Verbindung zur G19 verloren: {e:#}");
                g19 = None;
                continue;
            }
            last_sent = Instant::now();
            frames += 1;
        }

        if stats_since.elapsed() >= Duration::from_secs(10) {
            let fps = frames as f64 / stats_since.elapsed().as_secs_f64();
            println!("{fps:.1} Bilder/s, Quelle {}×{}", buf.width, buf.height);
            frames = 0;
            stats_since = Instant::now();
        }
    }
}
