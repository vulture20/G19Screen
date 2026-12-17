// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Zeichenfläche in Displaygröße mit Formen (tiny-skia) und Text (ab_glyph).

use ab_glyph::{point, Font as _, FontRef, PxScale, ScaleFont};
use g19_protocol::{
    frame::{Frame, PixelFormat},
    HEIGHT as LCD_HEIGHT, WIDTH as LCD_WIDTH,
};
use tiny_skia::{
    FillRule, FilterQuality, Paint, PathBuilder, Pixmap, PixmapPaint, Rect, Transform,
};

use crate::theme::Color;

/// Schriftschnitte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weight {
    Regular,
    SemiBold,
}

static REGULAR: &[u8] = include_bytes!("../fonts/Inter-Regular.otf");
static SEMIBOLD: &[u8] = include_bytes!("../fonts/Inter-SemiBold.otf");

fn font(weight: Weight) -> FontRef<'static> {
    let bytes = match weight {
        Weight::Regular => REGULAR,
        Weight::SemiBold => SEMIBOLD,
    };
    FontRef::try_from_slice(bytes).expect("eingebettete Schrift ist gültig")
}

/// Horizontale Ausrichtung von Text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// Textstil.
#[derive(Debug, Clone, Copy)]
pub struct TextStyle {
    pub size: f32,
    pub weight: Weight,
    pub color: Color,
    pub align: Align,
}

impl TextStyle {
    pub const fn new(size: f32, weight: Weight, color: Color) -> Self {
        Self {
            size,
            weight,
            color,
            align: Align::Left,
        }
    }

    pub const fn align(mut self, align: Align) -> Self {
        self.align = align;
        self
    }
}

/// Ein Bild zum Zeichnen auf der [`Canvas`].
#[derive(Clone)]
pub struct Image(Pixmap);

impl Image {
    /// Aus PNG-Daten. `None` bei ungültigen Daten.
    pub fn from_png(data: &[u8]) -> Option<Self> {
        Pixmap::decode_png(data).ok().map(Self)
    }

    pub fn size(&self) -> (f32, f32) {
        (self.0.width() as f32, self.0.height() as f32)
    }
}

/// 320×240 große Zeichenfläche.
pub struct Canvas {
    pixmap: Pixmap,
}

impl Default for Canvas {
    fn default() -> Self {
        Self::new()
    }
}

impl Canvas {
    pub const WIDTH: f32 = LCD_WIDTH as f32;
    pub const HEIGHT: f32 = LCD_HEIGHT as f32;

    pub fn new() -> Self {
        Self {
            pixmap: Pixmap::new(LCD_WIDTH as u32, LCD_HEIGHT as u32).expect("Größe ist gültig"),
        }
    }

    /// Füllt alles mit einer Farbe.
    pub fn clear(&mut self, color: Color) {
        self.pixmap.fill(color.into());
    }

    /// Rechteck mit abgerundeten Ecken (Radius 0 = eckig).
    pub fn rounded_rect(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, color: Color) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let r = radius.min(w / 2.0).min(h / 2.0).max(0.0);
        let mut paint = Paint::default();
        paint.set_color(color.into());
        paint.anti_alias = true;
        if r == 0.0 {
            if let Some(rect) = Rect::from_xywh(x, y, w, h) {
                self.pixmap
                    .fill_rect(rect, &paint, Transform::identity(), None);
            }
            return;
        }
        // Viertelkreise als kubische Bézierkurven
        const K: f32 = 0.552_284_8;
        let k = r * K;
        let mut pb = PathBuilder::new();
        pb.move_to(x + r, y);
        pb.line_to(x + w - r, y);
        pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
        pb.line_to(x + w, y + h - r);
        pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
        pb.line_to(x + r, y + h);
        pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
        pb.line_to(x, y + r);
        pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
        pb.close();
        if let Some(path) = pb.finish() {
            self.pixmap.fill_path(
                &path,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }

    /// Bild, unter Beibehaltung des Seitenverhältnisses in das Feld
    /// `w` × `h` eingepasst. Gibt die tatsächlich belegte Breite zurück.
    pub fn image(&mut self, img: &Image, x: f32, y: f32, w: f32, h: f32) -> (f32, f32) {
        let (iw, ih) = img.size();
        if iw <= 0.0 || ih <= 0.0 || w <= 0.0 || h <= 0.0 {
            return (0.0, 0.0);
        }
        let scale = (w / iw).min(h / ih);
        let paint = PixmapPaint {
            quality: FilterQuality::Bilinear,
            ..PixmapPaint::default()
        };
        self.pixmap.draw_pixmap(
            0,
            0,
            img.0.as_ref(),
            &paint,
            Transform::from_scale(scale, scale).post_translate(x, y),
            None,
        );
        (iw * scale, ih * scale)
    }

    /// Kreis.
    pub fn circle(&mut self, cx: f32, cy: f32, r: f32, color: Color) {
        if let Some(path) = PathBuilder::from_circle(cx, cy, r) {
            let mut paint = Paint::default();
            paint.set_color(color.into());
            paint.anti_alias = true;
            self.pixmap.fill_path(
                &path,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }

    /// Waagerechter Balken mit Hintergrund, `fraction` von 0 bis 1.
    #[allow(clippy::too_many_arguments)]
    pub fn bar(&mut self, x: f32, y: f32, w: f32, h: f32, fraction: f32, fg: Color, bg: Color) {
        let r = h / 2.0;
        self.rounded_rect(x, y, w, h, r, bg);
        let f = fraction.clamp(0.0, 1.0);
        if f > 0.0 {
            self.rounded_rect(x, y, (w * f).max(h), h, r, fg);
        }
    }

    /// Breite eines Textes in Pixeln.
    pub fn measure(&self, text: &str, size: f32, weight: Weight) -> f32 {
        let font = font(weight);
        let scaled = font.as_scaled(PxScale::from(size));
        let mut width = 0.0;
        let mut prev = None;
        for c in text.chars() {
            let id = scaled.glyph_id(c);
            if let Some(p) = prev {
                width += scaled.kern(p, id);
            }
            width += scaled.h_advance(id);
            prev = Some(id);
        }
        width
    }

    /// Schreibt Text. `y` ist die Grundlinie, `x` hängt von der Ausrichtung
    /// ab (linker Rand, Mitte oder rechter Rand). Gibt die Breite zurück.
    pub fn text(&mut self, x: f32, y: f32, text: &str, style: TextStyle) -> f32 {
        let width = self.measure(text, style.size, style.weight);
        let mut caret = match style.align {
            Align::Left => x,
            Align::Center => x - width / 2.0,
            Align::Right => x - width,
        };
        let font = font(style.weight);
        let scale = PxScale::from(style.size);
        let scaled = font.as_scaled(scale);
        let (cr, cg, cb) = (style.color.r, style.color.g, style.color.b);
        let alpha = f32::from(style.color.a) / 255.0;
        let stride = self.pixmap.width() as i32;
        let (pw, ph) = (self.pixmap.width() as i32, self.pixmap.height() as i32);
        let data = self.pixmap.data_mut();

        let mut prev = None;
        for c in text.chars() {
            let id = scaled.glyph_id(c);
            if let Some(p) = prev {
                caret += scaled.kern(p, id);
            }
            let glyph = id.with_scale_and_position(scale, point(caret, y));
            caret += scaled.h_advance(id);
            prev = Some(id);

            let Some(outline) = font.outline_glyph(glyph) else {
                continue;
            };
            let bounds = outline.px_bounds();
            outline.draw(|gx, gy, coverage| {
                let px = bounds.min.x as i32 + gx as i32;
                let py = bounds.min.y as i32 + gy as i32;
                if px < 0 || py < 0 || px >= pw || py >= ph {
                    return;
                }
                let a = (coverage * alpha).clamp(0.0, 1.0);
                let i = ((py * stride + px) * 4) as usize;
                // Der Hintergrund ist immer deckend, daher genügt einfaches Mischen.
                for (j, c) in [cr, cg, cb].into_iter().enumerate() {
                    let dst = f32::from(data[i + j]);
                    data[i + j] = (dst + (f32::from(c) - dst) * a).round() as u8;
                }
                data[i + 3] = 255;
            });
        }
        width
    }

    /// Kürzt Text mit „…“, bis er in `max_width` passt.
    pub fn ellipsize(&self, text: &str, size: f32, weight: Weight, max_width: f32) -> String {
        if self.measure(text, size, weight) <= max_width {
            return text.to_string();
        }
        let mut chars: Vec<char> = text.chars().collect();
        while !chars.is_empty() {
            chars.pop();
            let candidate: String = chars.iter().collect::<String>() + "…";
            if self.measure(&candidate, size, weight) <= max_width {
                return candidate;
            }
        }
        "…".to_string()
    }

    /// Rohdaten als RGBA (deckend).
    pub fn rgba(&self) -> &[u8] {
        self.pixmap.data()
    }

    /// Wandelt die Zeichenfläche in ein G19-Bild.
    pub fn to_frame(&self) -> Frame {
        Frame::from_pixels(self.rgba(), LCD_WIDTH * 4, PixelFormat::Rgba8)
            .expect("Zeichenfläche hat Displaygröße")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme;

    #[test]
    fn text_changes_pixels() {
        let mut c = Canvas::new();
        c.clear(theme::BACKGROUND);
        let before = c.rgba().to_vec();
        let w = c.text(
            10.0,
            40.0,
            "G19",
            TextStyle::new(24.0, Weight::SemiBold, theme::TEXT),
        );
        assert!(w > 20.0);
        assert_ne!(before, c.rgba());
    }

    #[test]
    fn ellipsize_fits() {
        let c = Canvas::new();
        let s = c.ellipsize(
            "Ein sehr langer Text, der nicht passt",
            14.0,
            Weight::Regular,
            80.0,
        );
        assert!(s.ends_with('…'));
        assert!(c.measure(&s, 14.0, Weight::Regular) <= 80.0);
    }

    #[test]
    fn frame_has_lcd_size() {
        let mut c = Canvas::new();
        c.clear(theme::BACKGROUND);
        c.bar(10.0, 10.0, 100.0, 8.0, 0.5, theme::ACCENT, theme::PANEL);
        let _ = c.to_frame();
    }
}
