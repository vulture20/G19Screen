// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Zeichnet einen Plugin-Bildschirm (eine JSON-Zeile auf der Standardeingabe)
//! so, wie ihn die G19 zeigt, und speichert ihn als PNG:
//!
//! `mein-plugin --beispiel | cargo run -p g19screen-applets --example plugin_preview -- bild.png`

use std::io::Read;

use chrono::Local;
use g19screen_applets::{applets::plugin::PluginApplet, Applet, Host, Mode};

fn main() {
    let out = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "plugin.png".into());
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input).unwrap();
    let line = input.lines().rfind(|l| !l.trim().is_empty()).unwrap_or("");
    let screen = serde_json::from_str(line).expect("gültiger Plugin-Bildschirm");
    let mut applet = PluginApplet::new("vorschau", "Vorschau", None);
    applet.set_screen(screen);
    let applets: Vec<Box<dyn Applet>> = vec![Box::new(applet)];
    let mut host = Host::new(applets, Mode::Applets);
    host.render(Local::now());
    let img = image::RgbaImage::from_raw(320, 240, host.canvas().rgba().to_vec()).unwrap();
    img.save(&out).unwrap();
    println!("{out}");
}
