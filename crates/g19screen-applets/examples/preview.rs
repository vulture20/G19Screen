// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Schreibt Vorschaubilder aller Applets als PNG, ohne G19:
//! `cargo run -p g19screen-applets --example preview -- <Zielordner>`

use chrono::{Local, TimeZone};
use g19_protocol::keys::Keys;
use g19screen_applets::{
    applets::{
        claude::{Claude, UsageSource},
        clock::Clock,
        gpu::{Gpu, GpuSample, GpuSource},
        octoprint::{OctoPrint, PrinterSource, PrinterStatus, Settings},
        system::{System, SystemSample, SystemSource},
    },
    Applet, Host, Mode,
};

/// Grafikkarte mit wechselnder Last für einen schönen Verlauf.
struct FakeGpu(u32);
impl GpuSource for FakeGpu {
    fn sample(&mut self, _index: usize) -> Option<GpuSample> {
        self.0 += 1;
        let t = self.0 as f32;
        let load = (55.0 + 30.0 * (t / 6.0).sin() + 10.0 * (t / 1.7).cos()).clamp(0.0, 100.0);
        Some(GpuSample {
            name: "NVIDIA GeForce RTX 4070".into(),
            load: Some(load),
            mem_used: Some(5_300_000_000),
            mem_total: Some(12_884_901_888),
            temp: Some(63.0),
            power: Some(142.0),
            fan: Some(41),
        })
    }
}

struct FakeUsage;
impl UsageSource for FakeUsage {
    fn read(&mut self) -> Result<Option<g19screen_config::usage::ClaudeUsage>, String> {
        use g19screen_config::usage::{ClaudeUsage, Window};
        let now = Local.with_ymd_and_hms(2026, 12, 17, 19, 42, 31).unwrap();
        let monday = Local.with_ymd_and_hms(2026, 12, 21, 8, 0, 0).unwrap();
        Ok(Some(ClaudeUsage {
            abgerufen: now.timestamp() - 120,
            fuenf_stunden: Some(Window {
                prozent: 62.0,
                zuruecksetzen: Some(now.timestamp() + 2 * 3600 + 13 * 60),
            }),
            woche: Some(Window {
                prozent: 28.0,
                zuruecksetzen: Some(monday.timestamp()),
            }),
            woche_opus: None,
            fehler: None,
        }))
    }
}

struct FakePrinter;
impl PrinterSource for FakePrinter {
    fn fetch(&mut self, _: &Settings) -> Result<PrinterStatus, String> {
        Ok(PrinterStatus {
            state: "Printing".into(),
            file: Some("Halterung_G19_v3.gcode".into()),
            progress: Some(63.0),
            elapsed: Some(2 * 3600 + 5 * 60),
            left: Some(3600 + 12 * 60),
            tool: Some((214.8, 215.0)),
            bed: Some((60.1, 60.0)),
        })
    }
}

struct Fake;
impl SystemSource for Fake {
    fn sample(&mut self) -> SystemSample {
        SystemSample {
            cpu: 37.0,
            cores: vec![
                22.0, 64.0, 12.0, 88.0, 35.0, 41.0, 9.0, 97.0, 30.0, 52.0, 18.0, 71.0, 25.0, 44.0,
                6.0, 60.0,
            ],
            mem_used: 13_400_000_000,
            mem_total: 34_300_000_000,
            uptime: 3 * 86_400 + 4 * 3600,
            cpu_temp: Some(54.0),
        }
    }
}

fn main() {
    let dir = std::env::args().nth(1).unwrap_or_else(|| ".".into());
    std::fs::create_dir_all(&dir).unwrap();
    let now = Local.with_ymd_and_hms(2026, 12, 17, 19, 42, 31).unwrap();
    let applets: Vec<Box<dyn Applet>> = vec![
        Box::new(Clock::new()),
        Box::new(System::new(Fake)),
        Box::new(Gpu::new(FakeGpu(0))),
        Box::new(OctoPrint::new(
            Settings {
                url: "http://octopi.local".into(),
                api_key: "x".into(),
                interval: std::time::Duration::from_secs(5),
                verify_certificate: true,
            },
            FakePrinter,
        )),
        Box::new(Claude::new(FakeUsage)),
    ];
    let names: Vec<_> = applets.iter().map(|a| a.id()).collect();
    let mut host = Host::new(applets, Mode::Applets);
    for (i, name) in names.iter().enumerate() {
        if i > 0 {
            host.handle_keys(Keys::L_CANCEL);
        }
        // Verlauf füllen
        let rounds = if *name == "gpu" { 60 } else { 1 };
        for _ in 0..rounds {
            host.render(now);
        }
        if *name == "octoprint" {
            // Abfrage läuft im Hintergrund
            std::thread::sleep(std::time::Duration::from_millis(500));
            host.render(now);
        }
        let img = image::RgbaImage::from_raw(320, 240, host.canvas().rgba().to_vec()).unwrap();
        let path = format!("{dir}/applet-{name}.png");
        img.save(&path).unwrap();
        println!("{path}");
    }
}
