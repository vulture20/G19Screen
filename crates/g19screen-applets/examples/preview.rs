// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Schreibt Vorschaubilder aller Applets als PNG, ohne G19:
//! `cargo run -p g19screen-applets --example preview -- <Zielordner>`

use chrono::{Local, TimeZone};
use g19_protocol::keys::Keys;
use g19screen_applets::{
    applets::{
        clock::Clock,
        system::{System, SystemSample, SystemSource},
    },
    Applet, Host, Mode,
};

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
    let applets: Vec<Box<dyn Applet>> = vec![Box::new(Clock::new()), Box::new(System::new(Fake))];
    let names: Vec<_> = applets.iter().map(|a| a.id()).collect();
    let mut host = Host::new(applets, Mode::Applets);
    for (i, name) in names.iter().enumerate() {
        if i > 0 {
            host.handle_keys(Keys::L_CANCEL);
        }
        host.render(now);
        let img = image::RgbaImage::from_raw(320, 240, host.canvas().rgba().to_vec()).unwrap();
        let path = format!("{dir}/applet-{name}.png");
        img.save(&path).unwrap();
        println!("{path}");
    }
}
