// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Hauptschleife: Bilder vom Treiber holen und an die G19 senden.

use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use g19_protocol::frame::{Frame, PixelFormat};
use g19_usb::G19;
use g19screen_ipc::{windows_shm::SharedFrameReader, FrameData};

use crate::logging::log;

macro_rules! log {
    ($($t:tt)*) => { log(&format!($($t)*)) };
}

/// Läuft, bis `stop` gesetzt wird. Fehler führen nie zum Abbruch: Treiber
/// und Tastatur werden so lange neu gesucht, bis sie wieder da sind.
pub fn run_loop(fps: u32, stop: &AtomicBool) {
    let min_interval = Duration::from_secs(1) / fps.max(1);
    let retry = Duration::from_secs(1);

    log("G19Screen-Dienst gestartet.");

    let mut g19: Option<G19> = None;
    let mut reader: Option<SharedFrameReader> = None;
    let mut buf = FrameData::default();
    let mut last_sent = Instant::now() - min_interval;
    let mut warned_driver = false;
    let mut warned_usb = false;
    let mut frames: u64 = 0;
    let mut stats_since = Instant::now();

    while !stop.load(Ordering::Relaxed) {
        // Verbindung zum Treiber
        let Some(r) = reader.as_mut() else {
            match SharedFrameReader::open() {
                Ok(r) => {
                    log!("Verbunden mit dem G19Screen-Treiber.");
                    reader = Some(r);
                    warned_driver = false;
                }
                Err(e) => {
                    if !warned_driver {
                        log!("Warte auf den G19Screen-Treiber ({e}) …");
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
                    log!("G19 verbunden.");
                    g19 = Some(d);
                    warned_usb = false;
                }
                Err(e) => {
                    if !warned_usb {
                        log!("Warte auf die G19: {e:#}");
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
                log!("Bild {}×{} nicht verwendbar: {e}", buf.width, buf.height);
                continue;
            }
        };

        if let Some(dev) = g19.as_ref() {
            if let Err(e) = dev.send_frame(&frame) {
                log!("Verbindung zur G19 verloren: {e:#}");
                g19 = None;
                continue;
            }
            last_sent = Instant::now();
            frames += 1;
        }

        // Statistik nur in der Konsole, damit die Logdatei des Dienstes klein bleibt.
        if crate::logging::is_console() && stats_since.elapsed() >= Duration::from_secs(10) {
            let fps = frames as f64 / stats_since.elapsed().as_secs_f64();
            log!("{fps:.1} Bilder/s, Quelle {}×{}", buf.width, buf.height);
            frames = 0;
            stats_since = Instant::now();
        }
    }
}
