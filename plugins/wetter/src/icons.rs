// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Schlichte Wettersymbole, mit tiny-skia gezeichnet und als PNG verschickt.

use std::{cell::RefCell, collections::HashMap};

use base64::Engine as _;
use g19screen_plugin::{Align, Element};
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Stroke, Transform};

/// Farbe als (Rot, Grün, Blau).
type Rgb = (u8, u8, u8);

/// Kantenlänge, in der gezeichnet wird (G19Screen skaliert herunter).
const SIZE: f32 = 96.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
    Clear,
    PartlyCloudy,
    Cloudy,
    Fog,
    Rain,
    Snow,
    Thunder,
}

fn kind(code: u8) -> Kind {
    match code {
        0 | 1 => Kind::Clear,
        2 => Kind::PartlyCloudy,
        3 => Kind::Cloudy,
        45 | 48 => Kind::Fog,
        51..=67 | 80..=82 => Kind::Rain,
        71..=77 | 85 | 86 => Kind::Snow,
        95..=99 => Kind::Thunder,
        _ => Kind::Cloudy,
    }
}

const SUN: Rgb = (0xf5, 0xc5, 0x3b);
const MOON: Rgb = (0xd7, 0xdc, 0xe8);
const CLOUD: Rgb = (0xc9, 0xd1, 0xdf);
const DARK_CLOUD: Rgb = (0x8b, 0x95, 0xa8);
const RAIN: Rgb = (0x3b, 0x9c, 0xf5);
const SNOW: Rgb = (0xf0, 0xf4, 0xfa);
const BOLT: Rgb = (0xf5, 0xb5, 0x3b);

fn paint(c: Rgb) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(c.0, c.1, c.2, 0xff);
    p.anti_alias = true;
    p
}

fn circle(pm: &mut Pixmap, x: f32, y: f32, r: f32, c: Rgb) {
    if let Some(path) = PathBuilder::from_circle(x, y, r) {
        pm.fill_path(
            &path,
            &paint(c),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}

fn line(pm: &mut Pixmap, x1: f32, y1: f32, x2: f32, y2: f32, w: f32, c: Rgb) {
    let mut pb = PathBuilder::new();
    pb.move_to(x1, y1);
    pb.line_to(x2, y2);
    if let Some(path) = pb.finish() {
        let stroke = Stroke {
            width: w,
            line_cap: tiny_skia::LineCap::Round,
            ..Stroke::default()
        };
        pm.stroke_path(&path, &paint(c), &stroke, Transform::identity(), None);
    }
}

fn sun(pm: &mut Pixmap, cx: f32, cy: f32, r: f32) {
    for i in 0..8 {
        let a = i as f32 * std::f32::consts::FRAC_PI_4;
        let (s, c) = a.sin_cos();
        line(
            pm,
            cx + c * r * 1.35,
            cy + s * r * 1.35,
            cx + c * r * 1.75,
            cy + s * r * 1.75,
            r * 0.22,
            SUN,
        );
    }
    circle(pm, cx, cy, r, SUN);
}

fn moon(pm: &mut Pixmap, cx: f32, cy: f32, r: f32) {
    circle(pm, cx, cy, r, MOON);
    // Sichel: Hintergrundfarbe ausstanzen
    let mut p = paint((0, 0, 0));
    p.blend_mode = tiny_skia::BlendMode::Clear;
    if let Some(path) = PathBuilder::from_circle(cx + r * 0.45, cy - r * 0.3, r * 0.85) {
        pm.fill_path(&path, &p, FillRule::Winding, Transform::identity(), None);
    }
}

fn cloud(pm: &mut Pixmap, x: f32, y: f32, s: f32, c: Rgb) {
    // aus drei Kreisen und einem abgerundeten Boden
    circle(pm, x + 0.30 * s, y + 0.55 * s, 0.20 * s, c);
    circle(pm, x + 0.52 * s, y + 0.42 * s, 0.27 * s, c);
    circle(pm, x + 0.74 * s, y + 0.56 * s, 0.19 * s, c);
    let mut pb = PathBuilder::new();
    pb.push_rect(
        tiny_skia::Rect::from_xywh(x + 0.30 * s, y + 0.50 * s, 0.44 * s, 0.25 * s).unwrap(),
    );
    if let Some(path) = pb.finish() {
        pm.fill_path(
            &path,
            &paint(c),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
    circle(pm, x + 0.30 * s, y + 0.62 * s, 0.13 * s, c);
    circle(pm, x + 0.74 * s, y + 0.62 * s, 0.13 * s, c);
}

fn draw(kind: Kind, night: bool) -> Pixmap {
    let mut pm = Pixmap::new(SIZE as u32, SIZE as u32).expect("Größe gültig");
    let s = SIZE;
    match kind {
        Kind::Clear => {
            if night {
                moon(&mut pm, s * 0.5, s * 0.5, s * 0.28)
            } else {
                sun(&mut pm, s * 0.5, s * 0.5, s * 0.22)
            }
        }
        Kind::PartlyCloudy => {
            if night {
                moon(&mut pm, s * 0.36, s * 0.34, s * 0.2)
            } else {
                sun(&mut pm, s * 0.36, s * 0.34, s * 0.15)
            }
            cloud(&mut pm, s * 0.08, s * 0.2, s * 0.9, CLOUD);
        }
        Kind::Cloudy => {
            cloud(&mut pm, s * 0.2, s * 0.02, s * 0.75, DARK_CLOUD);
            cloud(&mut pm, s * 0.02, s * 0.16, s * 0.9, CLOUD);
        }
        Kind::Fog => {
            cloud(&mut pm, s * 0.05, s * 0.0, s * 0.9, DARK_CLOUD);
            for (i, w) in [0.7, 0.55, 0.7].iter().enumerate() {
                let y = s * (0.72 + i as f32 * 0.1);
                line(&mut pm, s * 0.15, y, s * (0.15 + w), y, s * 0.05, CLOUD);
            }
        }
        Kind::Rain | Kind::Thunder => {
            cloud(
                &mut pm,
                s * 0.05,
                s * 0.0,
                s * 0.9,
                if kind == Kind::Thunder {
                    DARK_CLOUD
                } else {
                    CLOUD
                },
            );
            if kind == Kind::Thunder {
                let mut pb = PathBuilder::new();
                pb.move_to(s * 0.52, s * 0.62);
                pb.line_to(s * 0.38, s * 0.82);
                pb.line_to(s * 0.5, s * 0.82);
                pb.line_to(s * 0.42, s * 0.98);
                pb.line_to(s * 0.64, s * 0.74);
                pb.line_to(s * 0.52, s * 0.74);
                pb.line_to(s * 0.6, s * 0.62);
                pb.close();
                if let Some(path) = pb.finish() {
                    pm.fill_path(
                        &path,
                        &paint(BOLT),
                        FillRule::Winding,
                        Transform::identity(),
                        None,
                    );
                }
            } else {
                for i in 0..3 {
                    let x = s * (0.32 + i as f32 * 0.18);
                    line(&mut pm, x, s * 0.72, x - s * 0.06, s * 0.9, s * 0.06, RAIN);
                }
            }
        }
        Kind::Snow => {
            cloud(&mut pm, s * 0.05, s * 0.0, s * 0.9, CLOUD);
            for (i, dy) in [0.0, 0.1, 0.0].iter().enumerate() {
                circle(
                    &mut pm,
                    s * (0.32 + i as f32 * 0.18),
                    s * (0.8 + dy),
                    s * 0.05,
                    SNOW,
                );
            }
        }
    }
    pm
}

thread_local! {
    static CACHE: RefCell<HashMap<(Kind, bool), String>> = RefCell::new(HashMap::new());
}

/// Symbol als PNG in Base64.
pub fn png_base64(code: u8, night: bool) -> String {
    let k = kind(code);
    CACHE.with(|c| {
        c.borrow_mut()
            .entry((k, night))
            .or_insert_with(|| {
                let png = draw(k, night).encode_png().unwrap_or_default();
                base64::engine::general_purpose::STANDARD.encode(png)
            })
            .clone()
    })
}

/// Bild-Element für einen Wettercode.
pub fn element(code: u8, night: bool, size: f32) -> Element {
    Element::Bild {
        png: png_base64(code, night),
        breite: size,
        hoehe: size,
        ausrichtung: Align::Links,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_kinds_render_to_png() {
        for code in [0, 2, 3, 45, 61, 71, 95] {
            for night in [false, true] {
                let b64 = png_base64(code, night);
                let png = base64::engine::general_purpose::STANDARD
                    .decode(b64)
                    .unwrap();
                assert!(Pixmap::decode_png(&png).is_ok());
            }
        }
    }
}
