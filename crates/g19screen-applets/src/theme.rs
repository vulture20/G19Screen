// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Farben, passend zum G19Screen-Icon.

/// RGBA-Farbe ohne Vormultiplikation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub const fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }

    /// Lineare Mischung zweier Farben, `t` von 0 (= self) bis 1 (= other).
    pub fn mix(self, other: Color, t: f32) -> Color {
        let t = t.clamp(0.0, 1.0);
        let m = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8;
        Color {
            r: m(self.r, other.r),
            g: m(self.g, other.g),
            b: m(self.b, other.b),
            a: m(self.a, other.a),
        }
    }
}

impl From<Color> for tiny_skia::Color {
    fn from(c: Color) -> Self {
        tiny_skia::Color::from_rgba8(c.r, c.g, c.b, c.a)
    }
}

pub const BACKGROUND: Color = Color::rgb(0x12, 0x15, 0x1c);
pub const PANEL: Color = Color::rgb(0x22, 0x28, 0x36);
pub const TRACK: Color = Color::rgb(0x2c, 0x33, 0x44);
pub const TEXT: Color = Color::rgb(0xec, 0xef, 0xf5);
pub const MUTED: Color = Color::rgb(0x8b, 0x95, 0xa8);
/// Türkis aus dem Icon.
pub const ACCENT: Color = Color::rgb(0x34, 0xd3, 0xc0);
/// Blau aus dem Icon.
pub const ACCENT2: Color = Color::rgb(0x3b, 0x6f, 0xf5);
pub const WARN: Color = Color::rgb(0xf5, 0xb5, 0x3b);
pub const HOT: Color = Color::rgb(0xf5, 0x5b, 0x5b);

/// Farbe für eine Auslastung von 0 bis 1: türkis, ab 70 % gelb, ab 90 % rot.
pub fn load_color(fraction: f32) -> Color {
    if fraction >= 0.9 {
        HOT
    } else if fraction >= 0.7 {
        WARN
    } else {
        ACCENT
    }
}
