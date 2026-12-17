// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! `g19ctl`: Testwerkzeug für das LCD und die Tasten der Logitech G19.

mod patterns;

use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use g19_protocol::{
    control,
    frame::{Frame, PixelFormat},
    HEIGHT, WIDTH,
};
use image::imageops::FilterType;
use nusb::MaybeFuture;

use g19_usb::{self as device, G19};

use crate::patterns::Pattern;

#[derive(Parser)]
#[command(
    name = "g19ctl",
    version,
    about = "Testwerkzeug für das Display und die Tasten der Logitech G19"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Zeigt, ob eine G19 gefunden wird, und listet ihre USB-Interfaces auf
    Info,
    /// Zeigt ein Testbild auf dem Display
    Test {
        #[arg(value_enum, default_value = "bars")]
        pattern: Pattern,
    },
    /// Füllt das Display mit einer Farbe (Werte 0–255)
    Fill { r: u8, g: u8, b: u8 },
    /// Zeigt eine Bilddatei (PNG, JPEG, BMP, GIF) auf dem Display
    Image {
        path: PathBuf,
        /// Bild verzerren statt mit schwarzen Rändern einpassen
        #[arg(long)]
        stretch: bool,
    },
    /// Setzt die Display-Helligkeit (0–100)
    Brightness { percent: u8 },
    /// Setzt die Farbe der Tastenbeleuchtung (Werte 0–255)
    Backlight { r: u8, g: u8, b: u8 },
    /// Zeigt gedrückte G-, M- und L-Tasten an, bis Strg+C gedrückt wird
    Keys {
        /// Zusätzlich die rohen USB-Reports als Hex-Bytes ausgeben (zur Fehlersuche)
        #[arg(long)]
        raw: bool,
    },
}

fn main() {
    if let Err(e) = run(Cli::parse()) {
        eprintln!("Fehler: {e:#}");
        std::process::exit(1);
    }
}

fn run(cli: Cli) -> Result<()> {
    match cli.command {
        Command::Info => info(),
        Command::Test { pattern } => G19::open(false)?.send_frame(&patterns::render(pattern)),
        Command::Fill { r, g, b } => G19::open(false)?.send_frame(&patterns::solid(r, g, b)),
        Command::Image { path, stretch } => {
            let frame = load_image(&path, stretch)?;
            G19::open(false)?.send_frame(&frame)
        }
        Command::Brightness { percent } => {
            G19::open(false)?.control(&control::lcd_brightness(percent))
        }
        Command::Backlight { r, g, b } => {
            G19::open(true)?.control(&control::key_backlight(r, g, b))
        }
        Command::Keys { raw } => {
            let g19 = G19::open(true)?;
            println!("Drücke Tasten an der G19. Beenden mit Strg+C.");
            let on_report = |ep: u8, data: &[u8]| {
                if raw {
                    let hex: Vec<String> = data.iter().map(|b| format!("{b:02x}")).collect();
                    println!("  [Endpunkt {ep:#04x}] {}", hex.join(" "));
                }
            };
            g19.watch_keys(on_report, |keys| {
                if keys.is_empty() {
                    println!("(keine Taste)");
                } else {
                    println!("{}", keys.names().collect::<Vec<_>>().join(" + "));
                }
                true
            })
        }
    }
}

fn info() -> Result<()> {
    let info = device::find()?;
    println!(
        "G19 gefunden: Bus {}, Adresse {}",
        info.bus_id(),
        info.device_address()
    );
    for i in info.interfaces() {
        println!(
            "  Interface {}: Klasse {:#04x}",
            i.interface_number(),
            i.class()
        );
    }
    match info.open().wait() {
        Ok(dev) => {
            println!("Endpunkte:");
            for i in device::describe(&dev)? {
                println!("  Interface {} (Klasse {:#04x}):", i.number, i.class);
                for (addr, kind, size) in &i.endpoints {
                    println!("    {addr:#04x} {kind:?} ({size} Bytes)");
                }
            }
            println!("Zugriff OK.");
        }
        Err(e) => {
            println!(
                "Gerät kann nicht geöffnet werden: {e}\n{}",
                device::DRIVER_HINT
            );
        }
    }
    Ok(())
}

fn load_image(path: &PathBuf, stretch: bool) -> Result<Frame> {
    let img = image::open(path).with_context(|| format!("Bild {} nicht lesbar", path.display()))?;
    let (w, h) = (WIDTH as u32, HEIGHT as u32);
    let rgb = if stretch {
        img.resize_exact(w, h, FilterType::Triangle).to_rgb8()
    } else {
        let fitted = img.resize(w, h, FilterType::Triangle).to_rgb8();
        let mut canvas = image::RgbImage::new(w, h);
        let x = (w - fitted.width()) / 2;
        let y = (h - fitted.height()) / 2;
        image::imageops::overlay(&mut canvas, &fitted, x.into(), y.into());
        canvas
    };
    Ok(Frame::from_pixels(
        rgb.as_raw(),
        WIDTH * 3,
        PixelFormat::Rgb8,
    )?)
}
