// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende
//
// Diese Datei setzt das USB-Protokoll der Logitech G19 nach dem Vorbild von
// g19daemon (https://github.com/mortendynamite/g19daemon, GPL-3.0-or-later,
// Copyright (C) 2014 die g19daemon-Mitwirkenden) und libg19
// (Copyright (C) 2010-2012 James Geboski, GPL-3.0-or-later) in Rust um.
// Siehe THIRD_PARTY_NOTICES.md.

//! Plattformunabhängige Protokoll-Logik der Logitech G19.
//!
//! Diese Crate enthält keinerlei USB-Code. Sie beschreibt nur, *welche Bytes*
//! an die Tastatur gehen bzw. von ihr kommen:
//!
//! * [`frame`]: Umwandlung eines 320×240-Bildes in den Datenblock für das LCD.
//! * [`keys`]: Auswertung der Tasten-Reports (G-, M- und L-Tasten).
//! * [`control`]: Steuerbefehle (Display-Helligkeit, Tastenbeleuchtung, M-LEDs).
//!
//! Dadurch lässt sich die Logik ohne angeschlossene Hardware testen und später
//! unverändert im Windows-Treiber wiederverwenden.
//!
//! Das Protokoll stammt aus dem Projekt
//! [g19daemon](https://github.com/mortendynamite/g19daemon) (GPL-3.0-or-later, mit der AGPL-3.0 kompatibel).

#![forbid(unsafe_code)]

pub mod control;
pub mod frame;
pub mod keys;

/// USB-Hersteller-ID von Logitech.
pub const VENDOR_ID: u16 = 0x046D;

/// USB-Produkt-ID des G19-Teils mit LCD, G-/M-/L-Tasten und Beleuchtung.
pub const PRODUCT_ID_LCD: u16 = 0xC229;

/// USB-Produkt-ID des normalen Tastaturteils der G19 (wird von Windows bedient).
pub const PRODUCT_ID_KEYBOARD: u16 = 0xC228;

/// Breite des Displays in Pixeln.
pub const WIDTH: usize = 320;

/// Höhe des Displays in Pixeln.
pub const HEIGHT: usize = 240;

/// Bulk-OUT-Endpunkt, über den Bilddaten an das LCD gehen.
pub const ENDPOINT_LCD_OUT: u8 = 0x02;

/// Interrupt-IN-Endpunkt der L-Tasten (Tasten rund um das Display).
pub const ENDPOINT_LKEYS_IN: u8 = 0x81;

/// Interrupt-IN-Endpunkt der G- und M-Tasten.
pub const ENDPOINT_GKEYS_IN: u8 = 0x83;
