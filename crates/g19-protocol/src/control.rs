// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende
//
// Diese Datei setzt das USB-Protokoll der Logitech G19 nach dem Vorbild von
// g19daemon (https://github.com/mortendynamite/g19daemon, GPL-3.0-or-later,
// Copyright (C) 2014 die g19daemon-Mitwirkenden) und libg19
// (Copyright (C) 2010-2012 James Geboski, GPL-3.0-or-later) in Rust um.
// Siehe THIRD_PARTY_NOTICES.md.

//! Steuerbefehle (USB-Control-Transfers) der G19.
//!
//! Die Funktionen liefern nur die Beschreibung eines Control-Transfers. Wer
//! ihn wie versendet (nusb, WinUSB, später der Treiber), entscheidet die
//! aufrufende Schicht.

/// Art des Requests (Bits 5–6 von `bmRequestType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestKind {
    /// Klassen-Request (hier: HID SET_REPORT).
    Class,
    /// Herstellerspezifischer Request.
    Vendor,
}

/// An welches Interface der Request geht.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// Das Interface mit dem LCD (Bulk-Endpunkt 0x02).
    LcdInterface,
    /// Das Interface mit den G-/M-Tasten (Endpunkt 0x83).
    KeysInterface,
}

/// Ein Control-Transfer vom Host zum Gerät.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlRequest {
    pub kind: RequestKind,
    pub target: Target,
    /// `bRequest`
    pub request: u8,
    /// `wValue`
    pub value: u16,
    /// Nutzdaten
    pub data: Vec<u8>,
}

/// HID-Request SET_REPORT.
const HID_SET_REPORT: u8 = 0x09;

/// Setzt die Helligkeit der Display-Hintergrundbeleuchtung (0–100).
pub fn lcd_brightness(percent: u8) -> ControlRequest {
    ControlRequest {
        kind: RequestKind::Vendor,
        target: Target::LcdInterface,
        request: 0x0A,
        value: 0x0000,
        data: vec![percent.min(100)],
    }
}

/// Setzt die Farbe der Tastenbeleuchtung.
pub fn key_backlight(r: u8, g: u8, b: u8) -> ControlRequest {
    ControlRequest {
        kind: RequestKind::Class,
        target: Target::KeysInterface,
        request: HID_SET_REPORT,
        // Feature-Report (3), Report-ID 7
        value: 0x0307,
        data: vec![0xFF, r, g, b],
    }
}

/// Schaltet die LEDs der Tasten M1, M2, M3 und MR.
pub fn mkey_leds(m1: bool, m2: bool, m3: bool, mr: bool) -> ControlRequest {
    let mut bits = 0u8;
    if m1 {
        bits |= 0x80;
    }
    if m2 {
        bits |= 0x40;
    }
    if m3 {
        bits |= 0x20;
    }
    if mr {
        bits |= 0x10;
    }
    ControlRequest {
        kind: RequestKind::Class,
        target: Target::KeysInterface,
        request: HID_SET_REPORT,
        // Feature-Report (3), Report-ID 5
        value: 0x0305,
        data: vec![0x10, bits],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brightness_is_clamped() {
        assert_eq!(lcd_brightness(250).data, vec![100]);
        assert_eq!(lcd_brightness(42).data, vec![42]);
    }

    #[test]
    fn backlight_payload() {
        let r = key_backlight(1, 2, 3);
        assert_eq!(r.data, vec![0xFF, 1, 2, 3]);
        assert_eq!(r.value, 0x0307);
        assert_eq!(r.request, 0x09);
    }

    #[test]
    fn mkey_bits() {
        assert_eq!(mkey_leds(true, false, true, false).data, vec![0x10, 0xA0]);
        assert_eq!(mkey_leds(false, false, false, true).data, vec![0x10, 0x10]);
    }
}
