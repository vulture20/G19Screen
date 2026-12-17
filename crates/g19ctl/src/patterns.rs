// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Testbilder für das Display.

use g19_protocol::{frame::Frame, HEIGHT, WIDTH};

/// Verfügbare Testmuster.
#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub enum Pattern {
    /// Acht senkrechte Farbbalken
    Bars,
    /// Farbverlauf (horizontal Rot, vertikal Grün)
    Gradient,
    /// Gitter mit weißem Rahmen und Diagonalen, prüft Ausrichtung und Ränder
    Grid,
}

/// Erzeugt das gewünschte Testbild.
pub fn render(pattern: Pattern) -> Frame {
    let mut f = Frame::new();
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let (r, g, b) = match pattern {
                Pattern::Bars => bar_color(x * 8 / WIDTH),
                Pattern::Gradient => (
                    (x * 255 / (WIDTH - 1)) as u8,
                    (y * 255 / (HEIGHT - 1)) as u8,
                    128,
                ),
                Pattern::Grid => grid_color(x, y),
            };
            f.set_pixel(x, y, r, g, b);
        }
    }
    f
}

/// Ein einfarbiges Bild.
pub fn solid(r: u8, g: u8, b: u8) -> Frame {
    let mut f = Frame::new();
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            f.set_pixel(x, y, r, g, b);
        }
    }
    f
}

fn bar_color(i: usize) -> (u8, u8, u8) {
    const BARS: [(u8, u8, u8); 8] = [
        (255, 255, 255),
        (255, 255, 0),
        (0, 255, 255),
        (0, 255, 0),
        (255, 0, 255),
        (255, 0, 0),
        (0, 0, 255),
        (0, 0, 0),
    ];
    BARS[i.min(7)]
}

fn grid_color(x: usize, y: usize) -> (u8, u8, u8) {
    let border = x == 0 || y == 0 || x == WIDTH - 1 || y == HEIGHT - 1;
    // Diagonalen von Ecke zu Ecke
    let diag = x * HEIGHT / WIDTH == y || (WIDTH - 1 - x) * HEIGHT / WIDTH == y;
    if border || diag {
        (255, 255, 255)
    } else if x.is_multiple_of(40) || y.is_multiple_of(40) {
        (0, 160, 255)
    } else if x < 40 && y < 40 {
        // Markierung oben links, damit eine Spiegelung sofort auffällt
        (255, 0, 0)
    } else {
        (0, 0, 0)
    }
}
