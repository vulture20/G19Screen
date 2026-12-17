// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende
//
// Diese Datei setzt das USB-Protokoll der Logitech G19 nach dem Vorbild von
// g19daemon (https://github.com/mortendynamite/g19daemon, GPL-3.0-or-later,
// Copyright (C) 2014 die g19daemon-Mitwirkenden) und libg19
// (Copyright (C) 2010-2012 James Geboski, GPL-3.0-or-later) in Rust um.
// Siehe THIRD_PARTY_NOTICES.md.

//! Bildformat des G19-LCDs.
//!
//! Ein Bild wird als ein einziger Bulk-Transfer von [`FRAME_LEN`] Bytes
//! übertragen:
//!
//! 1. ein fester 512-Byte-Kopf ([`FRAME_HEADER`]),
//! 2. danach 320 × 240 Pixel im Format RGB565, Little Endian.
//!
//! Wichtig: Die Pixel liegen **spaltenweise** im Speicher, also erst alle 240
//! Pixel der Spalte x = 0 von oben nach unten, dann Spalte x = 1 usw.

use crate::{HEIGHT, WIDTH};

/// Länge des festen Kopfes vor den Pixeldaten.
pub const FRAME_HEADER_LEN: usize = 512;

/// Bytes pro Pixel (RGB565).
pub const BYTES_PER_PIXEL: usize = 2;

/// Gesamtlänge eines Bild-Transfers (154 112 Bytes).
pub const FRAME_LEN: usize = FRAME_HEADER_LEN + WIDTH * HEIGHT * BYTES_PER_PIXEL;

/// Der feste Kopf eines Bild-Transfers.
///
/// Die ersten 16 Bytes sind ein Kommando-Block, danach folgt eine aufsteigende
/// Bytefolge (`byte[i] = i mod 256`), die das Gerät so erwartet.
pub const FRAME_HEADER: [u8; FRAME_HEADER_LEN] = build_header();

const fn build_header() -> [u8; FRAME_HEADER_LEN] {
    let mut h = [0u8; FRAME_HEADER_LEN];
    let start: [u8; 16] = [
        0x10, 0x0F, 0x00, 0x58, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x3F, 0x01, 0xEF, 0x00,
        0x0F,
    ];
    let mut i = 0;
    while i < FRAME_HEADER_LEN {
        h[i] = if i < 16 { start[i] } else { i as u8 };
        i += 1;
    }
    h
}

/// Wandelt eine 8-Bit-RGB-Farbe in RGB565 um.
#[inline]
pub const fn rgb565(r: u8, g: u8, b: u8) -> u16 {
    ((r as u16 >> 3) << 11) | ((g as u16 >> 2) << 5) | (b as u16 >> 3)
}

/// Pixelformat eines Quellbildes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelFormat {
    /// 3 Bytes pro Pixel: Rot, Grün, Blau.
    Rgb8,
    /// 4 Bytes pro Pixel: Rot, Grün, Blau, Alpha.
    Rgba8,
    /// 4 Bytes pro Pixel: Blau, Grün, Rot, Alpha/X. So liefert Windows
    /// Desktop-Bilder (DXGI_FORMAT_B8G8R8A8), wichtig für den späteren Treiber.
    Bgra8,
}

impl PixelFormat {
    /// Anzahl Bytes pro Pixel.
    pub const fn bytes_per_pixel(self) -> usize {
        match self {
            PixelFormat::Rgb8 => 3,
            PixelFormat::Rgba8 | PixelFormat::Bgra8 => 4,
        }
    }

    #[inline]
    fn rgb(self, px: &[u8]) -> (u8, u8, u8) {
        match self {
            PixelFormat::Rgb8 | PixelFormat::Rgba8 => (px[0], px[1], px[2]),
            PixelFormat::Bgra8 => (px[2], px[1], px[0]),
        }
    }
}

/// Fehler beim Kodieren eines Bildes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FrameError {
    /// Der Puffer ist kleiner als `stride * HEIGHT` bzw. die Zeilenlänge zu kurz.
    BufferTooSmall { needed: usize, got: usize },
    /// Die Zeilenlänge (`stride`) ist kürzer als eine Bildzeile.
    StrideTooSmall { needed: usize, got: usize },
}

impl core::fmt::Display for FrameError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            FrameError::BufferTooSmall { needed, got } => {
                write!(f, "Bildpuffer zu klein: {got} Bytes, benötigt {needed}")
            }
            FrameError::StrideTooSmall { needed, got } => {
                write!(f, "Zeilenlänge zu klein: {got} Bytes, benötigt {needed}")
            }
        }
    }
}

impl std::error::Error for FrameError {}

/// Ein fertig kodierter Bild-Transfer für das LCD.
#[derive(Clone)]
pub struct Frame {
    data: Box<[u8; FRAME_LEN]>,
}

impl Default for Frame {
    fn default() -> Self {
        Self::new()
    }
}

impl core::fmt::Debug for Frame {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Frame").field("len", &FRAME_LEN).finish()
    }
}

impl Frame {
    /// Erzeugt ein schwarzes Bild.
    pub fn new() -> Self {
        let mut data: Box<[u8; FRAME_LEN]> = vec![0u8; FRAME_LEN]
            .into_boxed_slice()
            .try_into()
            .expect("Länge ist konstant");
        data[..FRAME_HEADER_LEN].copy_from_slice(&FRAME_HEADER);
        Self { data }
    }

    /// Kodiert ein 320×240-Bild.
    ///
    /// * `pixels`: Bilddaten, zeilenweise von oben nach unten.
    /// * `stride`: Bytes pro Zeile im Quellpuffer (bei dicht gepackten Daten
    ///   `WIDTH * format.bytes_per_pixel()`).
    pub fn from_pixels(
        pixels: &[u8],
        stride: usize,
        format: PixelFormat,
    ) -> Result<Self, FrameError> {
        let mut frame = Self::new();
        frame.update(pixels, stride, format)?;
        Ok(frame)
    }

    /// Überschreibt die Pixeldaten dieses Bildes (der Kopf bleibt erhalten).
    pub fn update(
        &mut self,
        pixels: &[u8],
        stride: usize,
        format: PixelFormat,
    ) -> Result<(), FrameError> {
        let bpp = format.bytes_per_pixel();
        let row_len = WIDTH * bpp;
        if stride < row_len {
            return Err(FrameError::StrideTooSmall {
                needed: row_len,
                got: stride,
            });
        }
        let needed = stride * (HEIGHT - 1) + row_len;
        if pixels.len() < needed {
            return Err(FrameError::BufferTooSmall {
                needed,
                got: pixels.len(),
            });
        }

        let out = &mut self.data[FRAME_HEADER_LEN..];
        let mut i = 0;
        for x in 0..WIDTH {
            for y in 0..HEIGHT {
                let off = y * stride + x * bpp;
                let (r, g, b) = format.rgb(&pixels[off..off + bpp]);
                let [lo, hi] = rgb565(r, g, b).to_le_bytes();
                out[i] = lo;
                out[i + 1] = hi;
                i += 2;
            }
        }
        Ok(())
    }

    /// Setzt ein einzelnes Pixel (für einfache Testmuster).
    pub fn set_pixel(&mut self, x: usize, y: usize, r: u8, g: u8, b: u8) {
        if x >= WIDTH || y >= HEIGHT {
            return;
        }
        let i = FRAME_HEADER_LEN + (x * HEIGHT + y) * BYTES_PER_PIXEL;
        let [lo, hi] = rgb565(r, g, b).to_le_bytes();
        self.data[i] = lo;
        self.data[i + 1] = hi;
    }

    /// Die zu sendenden Bytes (Kopf + Pixel).
    pub fn as_bytes(&self) -> &[u8] {
        &self.data[..]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_len_matches_g19daemon() {
        assert_eq!(FRAME_LEN, 154_112);
    }

    #[test]
    fn header_matches_reference() {
        assert_eq!(&FRAME_HEADER[..4], &[0x10, 0x0F, 0x00, 0x58]);
        assert_eq!(FRAME_HEADER[15], 0x0F);
        assert_eq!(FRAME_HEADER[16], 0x10);
        assert_eq!(FRAME_HEADER[255], 0xFF);
        assert_eq!(FRAME_HEADER[256], 0x00);
        assert_eq!(FRAME_HEADER[511], 0xFF);
    }

    #[test]
    fn rgb565_extremes() {
        assert_eq!(rgb565(0, 0, 0), 0x0000);
        assert_eq!(rgb565(255, 255, 255), 0xFFFF);
        assert_eq!(rgb565(255, 0, 0), 0xF800);
        assert_eq!(rgb565(0, 255, 0), 0x07E0);
        assert_eq!(rgb565(0, 0, 255), 0x001F);
    }

    #[test]
    fn pixels_are_column_major() {
        // Ein rotes Pixel bei (1, 0) muss direkt nach der kompletten Spalte 0 liegen.
        let mut rgb = vec![0u8; WIDTH * HEIGHT * 3];
        rgb[3] = 255;
        let f = Frame::from_pixels(&rgb, WIDTH * 3, PixelFormat::Rgb8).unwrap();
        let i = FRAME_HEADER_LEN + HEIGHT * 2;
        assert_eq!(&f.as_bytes()[i..i + 2], &0xF800u16.to_le_bytes());
        assert_eq!(
            &f.as_bytes()[FRAME_HEADER_LEN..FRAME_HEADER_LEN + 2],
            &[0, 0]
        );
    }

    #[test]
    fn bgra_with_padding_stride() {
        let stride = WIDTH * 4 + 64;
        let mut bgra = vec![0u8; stride * HEIGHT];
        // Pixel (0, 1) blau
        bgra[stride] = 255;
        let f = Frame::from_pixels(&bgra, stride, PixelFormat::Bgra8).unwrap();
        let i = FRAME_HEADER_LEN + 2;
        assert_eq!(&f.as_bytes()[i..i + 2], &0x001Fu16.to_le_bytes());
    }

    #[test]
    fn set_pixel_matches_encoder() {
        let mut a = Frame::new();
        a.set_pixel(10, 20, 0, 255, 0);
        let mut rgb = vec![0u8; WIDTH * HEIGHT * 3];
        let o = (20 * WIDTH + 10) * 3;
        rgb[o + 1] = 255;
        let b = Frame::from_pixels(&rgb, WIDTH * 3, PixelFormat::Rgb8).unwrap();
        assert_eq!(a.as_bytes(), b.as_bytes());
    }

    #[test]
    fn too_small_buffer_is_rejected() {
        let err = Frame::from_pixels(&[0; 10], WIDTH * 3, PixelFormat::Rgb8).unwrap_err();
        assert!(matches!(err, FrameError::BufferTooSmall { .. }));
    }
}
