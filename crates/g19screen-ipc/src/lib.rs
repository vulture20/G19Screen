// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Bildübergabe vom G19Screen-Treiber an den Hintergrunddienst.
//!
//! Der Treiber legt einen benannten Shared-Memory-Bereich
//! ([`MAPPING_NAME`]) und ein Ereignis ([`EVENT_NAME`]) an. Für jedes neue
//! Bild schreibt er Kopf und Pixel in den Speicher und löst das Ereignis aus.
//! Der Dienst wartet auf das Ereignis und liest das Bild.
//!
//! Damit der Dienst nie ein halb geschriebenes Bild liest, nutzt der Kopf
//! eine Sequenznummer („Seqlock“): Sie ist ungerade, während geschrieben wird,
//! und gerade, wenn das Bild vollständig ist.
//!
//! Die Speicherlogik ([`FrameWriter`], [`FrameReader`]) ist plattformunabhängig
//! und getestet. Die Windows-Anbindung steckt im Modul `windows_shm`.

use std::sync::atomic::{fence, AtomicU64, Ordering};

/// Name des Shared-Memory-Bereichs (globaler Namensraum, sitzungsübergreifend).
pub const MAPPING_NAME: &str = "Global\\G19ScreenFrame";

/// Name des Ereignisses „neues Bild verfügbar“.
pub const EVENT_NAME: &str = "Global\\G19ScreenFrameReady";

/// Kennung am Anfang des Bereichs: „G19F“.
pub const MAGIC: u32 = u32::from_le_bytes(*b"G19F");

/// Version des Speicherlayouts.
pub const VERSION: u32 = 1;

/// Größte unterstützte Bildbreite.
pub const MAX_WIDTH: u32 = 1024;

/// Größte unterstützte Bildhöhe.
pub const MAX_HEIGHT: u32 = 768;

/// Bytes pro Pixel (BGRA, 8 Bit je Kanal).
pub const BYTES_PER_PIXEL: u32 = 4;

/// Größe des Kopfes (inklusive Reserve).
pub const HEADER_SIZE: usize = 64;

/// Maximale Größe der Pixeldaten.
pub const MAX_DATA_SIZE: usize = (MAX_WIDTH * MAX_HEIGHT * BYTES_PER_PIXEL) as usize;

/// Gesamtgröße des Shared-Memory-Bereichs.
pub const MAPPING_SIZE: usize = HEADER_SIZE + MAX_DATA_SIZE;

// Byte-Offsets der Kopf-Felder
const OFF_MAGIC: usize = 0;
const OFF_VERSION: usize = 4;
const OFF_SEQ: usize = 8;
const OFF_WIDTH: usize = 16;
const OFF_HEIGHT: usize = 20;
const OFF_STRIDE: usize = 24;
const OFF_FRAME_NO: usize = 32;

/// Fehler beim Schreiben eines Bildes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IpcError {
    /// Das Bild ist größer als [`MAX_WIDTH`] × [`MAX_HEIGHT`].
    TooLarge { width: u32, height: u32 },
    /// Die Pixeldaten sind kürzer als `stride * height`.
    BufferTooSmall,
    /// Der Speicherbereich ist zu klein oder falsch ausgerichtet.
    BadMapping,
}

impl std::fmt::Display for IpcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            IpcError::TooLarge { width, height } => write!(f, "Bild zu groß: {width}×{height}"),
            IpcError::BufferTooSmall => f.write_str("Pixelpuffer zu klein"),
            IpcError::BadMapping => f.write_str("Shared-Memory-Bereich ungültig"),
        }
    }
}

impl std::error::Error for IpcError {}

/// Ein aus dem Shared Memory gelesenes Bild (BGRA, dicht gepackt).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FrameData {
    pub width: u32,
    pub height: u32,
    /// Laufende Bildnummer des Treibers.
    pub frame_no: u64,
    /// `width * height * 4` Bytes BGRA, Zeile für Zeile.
    pub pixels: Vec<u8>,
}

/// Gemeinsamer Zugriff auf einen Speicherbereich der Größe [`MAPPING_SIZE`].
struct Region {
    base: *mut u8,
}

impl Region {
    /// # Safety
    /// `base` muss auf mindestens [`MAPPING_SIZE`] gültige Bytes zeigen,
    /// 8-Byte-ausgerichtet sein und für die Lebensdauer gültig bleiben.
    unsafe fn new(base: *mut u8) -> Result<Self, IpcError> {
        if base.is_null() || !(base as usize).is_multiple_of(8) {
            return Err(IpcError::BadMapping);
        }
        Ok(Self { base })
    }

    fn seq(&self) -> &AtomicU64 {
        // SAFETY: Ausrichtung und Größe wurden in `new` geprüft.
        unsafe { &*self.base.add(OFF_SEQ).cast::<AtomicU64>() }
    }

    fn read_u32(&self, off: usize) -> u32 {
        // SAFETY: Offset liegt im Kopf.
        unsafe { self.base.add(off).cast::<u32>().read_volatile() }
    }

    fn write_u32(&self, off: usize, v: u32) {
        // SAFETY: Offset liegt im Kopf.
        unsafe { self.base.add(off).cast::<u32>().write_volatile(v) }
    }

    fn read_u64(&self, off: usize) -> u64 {
        // SAFETY: Offset liegt im Kopf.
        unsafe { self.base.add(off).cast::<u64>().read_volatile() }
    }

    fn write_u64(&self, off: usize, v: u64) {
        // SAFETY: Offset liegt im Kopf.
        unsafe { self.base.add(off).cast::<u64>().write_volatile(v) }
    }

    fn data(&self) -> *mut u8 {
        // SAFETY: Datenbereich beginnt hinter dem Kopf.
        unsafe { self.base.add(HEADER_SIZE) }
    }
}

/// Schreibende Seite (Treiber).
pub struct FrameWriter {
    region: Region,
    frame_no: u64,
}

// SAFETY: Der Bereich wird nur über atomare Sequenznummer synchronisiert beschrieben.
unsafe impl Send for FrameWriter {}

impl FrameWriter {
    /// Initialisiert den Bereich und liefert den Schreiber.
    ///
    /// # Safety
    /// `base` muss auf mindestens [`MAPPING_SIZE`] beschreibbare Bytes zeigen,
    /// 8-Byte-ausgerichtet sein und solange gültig bleiben wie der Schreiber.
    pub unsafe fn new(base: *mut u8) -> Result<Self, IpcError> {
        // SAFETY: vom Aufrufer zugesichert
        let region = unsafe { Region::new(base)? };
        region.write_u32(OFF_MAGIC, MAGIC);
        region.write_u32(OFF_VERSION, VERSION);
        region.seq().store(0, Ordering::Release);
        Ok(Self {
            region,
            frame_no: 0,
        })
    }

    /// Schreibt ein BGRA-Bild. `stride` ist die Zeilenlänge im Quellpuffer.
    pub fn write(
        &mut self,
        width: u32,
        height: u32,
        stride: usize,
        pixels: &[u8],
    ) -> Result<(), IpcError> {
        self.write_rows(width, height, |y, dst| {
            let start = y * stride;
            let row = pixels
                .get(start..start + dst.len())
                .ok_or(IpcError::BufferTooSmall)?;
            dst.copy_from_slice(row);
            Ok(())
        })
    }

    /// Schreibt ein Bild zeilenweise: `fill_row(y, ziel)` muss die Zeile `y`
    /// (`width * 4` Bytes BGRA) in `ziel` kopieren. So kann der Treiber direkt
    /// aus der gemappten Grafiktextur kopieren.
    pub fn write_rows(
        &mut self,
        width: u32,
        height: u32,
        mut fill_row: impl FnMut(usize, &mut [u8]) -> Result<(), IpcError>,
    ) -> Result<(), IpcError> {
        if width == 0 || height == 0 || width > MAX_WIDTH || height > MAX_HEIGHT {
            return Err(IpcError::TooLarge { width, height });
        }
        let row_len = (width * BYTES_PER_PIXEL) as usize;

        let seq = self.region.seq();
        // ungerade: Schreiben läuft
        seq.fetch_add(1, Ordering::AcqRel);
        fence(Ordering::Release);

        let mut result = Ok(());
        for y in 0..height as usize {
            // SAFETY: y * row_len + row_len <= MAX_DATA_SIZE, da Größe geprüft.
            let dst = unsafe {
                std::slice::from_raw_parts_mut(self.region.data().add(y * row_len), row_len)
            };
            if let Err(e) = fill_row(y, dst) {
                result = Err(e);
                break;
            }
        }

        if result.is_ok() {
            self.frame_no += 1;
            self.region.write_u32(OFF_WIDTH, width);
            self.region.write_u32(OFF_HEIGHT, height);
            self.region.write_u32(OFF_STRIDE, row_len as u32);
            self.region.write_u64(OFF_FRAME_NO, self.frame_no);
        } else {
            // Bild verwerfen: Größe 0 markiert „kein gültiges Bild“.
            self.region.write_u32(OFF_WIDTH, 0);
            self.region.write_u32(OFF_HEIGHT, 0);
        }

        fence(Ordering::Release);
        // gerade: Bild vollständig
        seq.fetch_add(1, Ordering::AcqRel);
        result
    }
}

/// Lesende Seite (Hintergrunddienst).
pub struct FrameReader {
    region: Region,
    last_frame_no: u64,
}

// SAFETY: Lesen erfolgt nur über die Seqlock-Prüfung.
unsafe impl Send for FrameReader {}

impl FrameReader {
    /// # Safety
    /// `base` muss auf mindestens [`MAPPING_SIZE`] lesbare Bytes zeigen,
    /// 8-Byte-ausgerichtet sein und solange gültig bleiben wie der Leser.
    pub unsafe fn new(base: *const u8) -> Result<Self, IpcError> {
        // SAFETY: vom Aufrufer zugesichert; es wird nur gelesen.
        let region = unsafe { Region::new(base.cast_mut())? };
        if region.read_u32(OFF_MAGIC) != MAGIC || region.read_u32(OFF_VERSION) != VERSION {
            return Err(IpcError::BadMapping);
        }
        Ok(Self {
            region,
            last_frame_no: 0,
        })
    }

    /// Liest das aktuelle Bild, falls es neuer ist als das zuletzt gelesene.
    /// `buf` wird wiederverwendet, um Speicheranforderungen zu sparen.
    pub fn read_new(&mut self, buf: &mut FrameData) -> bool {
        for _ in 0..8 {
            let s1 = self.region.seq().load(Ordering::Acquire);
            if !s1.is_multiple_of(2) {
                std::thread::yield_now();
                continue;
            }
            fence(Ordering::Acquire);

            let width = self.region.read_u32(OFF_WIDTH);
            let height = self.region.read_u32(OFF_HEIGHT);
            let frame_no = self.region.read_u64(OFF_FRAME_NO);
            if frame_no == self.last_frame_no
                || width == 0
                || height == 0
                || width > MAX_WIDTH
                || height > MAX_HEIGHT
            {
                return false;
            }
            let len = (width * height * BYTES_PER_PIXEL) as usize;
            buf.pixels.resize(len, 0);
            // SAFETY: len <= MAX_DATA_SIZE
            unsafe {
                std::ptr::copy_nonoverlapping(self.region.data(), buf.pixels.as_mut_ptr(), len)
            };

            fence(Ordering::Acquire);
            let s2 = self.region.seq().load(Ordering::Acquire);
            if s1 == s2 {
                buf.width = width;
                buf.height = height;
                buf.frame_no = frame_no;
                self.last_frame_no = frame_no;
                return true;
            }
        }
        false
    }
}

#[cfg(windows)]
pub mod key_pipe;
pub mod keys;
#[cfg(windows)]
pub mod windows_shm;

#[cfg(test)]
mod tests {
    use super::*;

    /// 8-Byte-ausgerichteter Testpuffer.
    fn region() -> Vec<u64> {
        vec![0u64; MAPPING_SIZE / 8]
    }

    #[test]
    fn roundtrip() {
        let mut mem = region();
        let base = mem.as_mut_ptr().cast::<u8>();
        let mut w = unsafe { FrameWriter::new(base) }.unwrap();
        let mut r = unsafe { FrameReader::new(base) }.unwrap();

        let mut buf = FrameData::default();
        assert!(!r.read_new(&mut buf), "noch kein Bild");

        let px: Vec<u8> = (0..320 * 240 * 4).map(|i| i as u8).collect();
        w.write(320, 240, 320 * 4, &px).unwrap();
        assert!(r.read_new(&mut buf));
        assert_eq!((buf.width, buf.height, buf.frame_no), (320, 240, 1));
        assert_eq!(buf.pixels, px);

        assert!(!r.read_new(&mut buf), "dasselbe Bild nicht zweimal");
    }

    #[test]
    fn stride_with_padding() {
        let mut mem = region();
        let base = mem.as_mut_ptr().cast::<u8>();
        let mut w = unsafe { FrameWriter::new(base) }.unwrap();
        let mut r = unsafe { FrameReader::new(base) }.unwrap();

        let stride = 2 * 4 + 8;
        let src = [
            1, 2, 3, 4, 5, 6, 7, 8, 0xEE, 0xEE, 0xEE, 0xEE, 0xEE, 0xEE, 0xEE, 0xEE, //
            9, 10, 11, 12, 13, 14, 15, 16,
        ];
        w.write(2, 2, stride, &src).unwrap();
        let mut buf = FrameData::default();
        assert!(r.read_new(&mut buf));
        assert_eq!(buf.pixels, (1..=16).collect::<Vec<u8>>());
    }

    #[test]
    fn rejects_oversized_and_short() {
        let mut mem = region();
        let base = mem.as_mut_ptr().cast::<u8>();
        let mut w = unsafe { FrameWriter::new(base) }.unwrap();
        assert_eq!(
            w.write(2000, 10, 8000, &[]),
            Err(IpcError::TooLarge {
                width: 2000,
                height: 10
            })
        );
        assert_eq!(w.write(4, 4, 16, &[0; 10]), Err(IpcError::BufferTooSmall));

        let mut r = unsafe { FrameReader::new(base) }.unwrap();
        let mut buf = FrameData::default();
        assert!(
            !r.read_new(&mut buf),
            "verworfenes Bild darf nicht gelesen werden"
        );
    }

    #[test]
    fn reader_rejects_uninitialised_region() {
        let mem = region();
        assert!(unsafe { FrameReader::new(mem.as_ptr().cast()) }.is_err());
    }
}
