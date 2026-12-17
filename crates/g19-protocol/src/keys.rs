// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende
//
// Diese Datei setzt das USB-Protokoll der Logitech G19 nach dem Vorbild von
// g19daemon (https://github.com/mortendynamite/g19daemon, GPL-3.0-or-later,
// Copyright (C) 2014 die g19daemon-Mitwirkenden) und libg19
// (Copyright (C) 2010-2012 James Geboski, GPL-3.0-or-later) in Rust um.
// Siehe THIRD_PARTY_NOTICES.md.

//! Tasten der G19.
//!
//! Die Tastatur meldet zwei Arten von Sondertasten über getrennte Endpunkte:
//!
//! * **G-/M-Tasten** (G1–G12, M1–M3, MR, Beleuchtung) über
//!   [`ENDPOINT_GKEYS_IN`](crate::ENDPOINT_GKEYS_IN). Der Report beginnt mit
//!   der Report-ID `0x02`.
//! * **L-Tasten** (die Tasten rund ums Display) über
//!   [`ENDPOINT_LKEYS_IN`](crate::ENDPOINT_LKEYS_IN), ein bis zwei Bytes ohne
//!   Report-ID.

/// Menge gedrückter Tasten als Bitmaske.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Keys(pub u32);

macro_rules! keys {
    ($($name:ident = $bit:expr, $label:expr;)*) => {
        impl Keys {
            $(
                #[doc = concat!("Taste ", $label)]
                pub const $name: Keys = Keys(1 << $bit);
            )*

            /// Alle bekannten Tasten mit Anzeigenamen.
            pub const ALL: &'static [(Keys, &'static str)] = &[$((Keys::$name, $label)),*];
        }
    };
}

keys! {
    G1 = 0, "G1";
    G2 = 1, "G2";
    G3 = 2, "G3";
    G4 = 3, "G4";
    G5 = 4, "G5";
    G6 = 5, "G6";
    G7 = 6, "G7";
    G8 = 7, "G8";
    G9 = 8, "G9";
    G10 = 9, "G10";
    G11 = 10, "G11";
    G12 = 11, "G12";
    M1 = 12, "M1";
    M2 = 13, "M2";
    M3 = 14, "M3";
    MR = 15, "MR";
    L_HOME = 16, "Home";
    L_CANCEL = 17, "Abbrechen";
    L_MENU = 18, "Menü";
    L_OK = 19, "OK";
    L_RIGHT = 20, "Rechts";
    L_LEFT = 21, "Links";
    L_DOWN = 22, "Unten";
    L_UP = 23, "Oben";
    LIGHT = 24, "Beleuchtung";
}

impl Keys {
    /// Keine Taste gedrückt.
    pub const NONE: Keys = Keys(0);

    /// Maske aller G- und M-Tasten (inkl. Beleuchtungstaste).
    pub const G_MASK: Keys = Keys(0x01FF_FFFF & !0x00FF_0000);

    /// Maske aller L-Tasten.
    pub const L_MASK: Keys = Keys(0x00FF_0000);

    /// `true`, wenn keine Taste gedrückt ist.
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// `true`, wenn alle Tasten aus `other` gedrückt sind.
    pub const fn contains(self, other: Keys) -> bool {
        self.0 & other.0 == other.0 && other.0 != 0
    }

    /// Namen aller gedrückten Tasten.
    pub fn names(self) -> impl Iterator<Item = &'static str> {
        Keys::ALL
            .iter()
            .filter(move |(k, _)| self.contains(*k))
            .map(|(_, n)| *n)
    }
}

impl core::ops::BitOr for Keys {
    type Output = Keys;
    fn bitor(self, rhs: Keys) -> Keys {
        Keys(self.0 | rhs.0)
    }
}

impl core::ops::BitOrAssign for Keys {
    fn bitor_assign(&mut self, rhs: Keys) {
        self.0 |= rhs.0;
    }
}

impl core::ops::BitAnd for Keys {
    type Output = Keys;
    fn bitand(self, rhs: Keys) -> Keys {
        Keys(self.0 & rhs.0)
    }
}

impl core::ops::Not for Keys {
    type Output = Keys;
    fn not(self) -> Keys {
        Keys(!self.0)
    }
}

/// Bit der Beleuchtungstaste im vierten Byte des G-Tasten-Reports.
const LIGHT_KEY_BIT: u8 = 0x08;

/// Wertet einen Report des G-Tasten-Endpunkts aus.
///
/// Liefert `None`, wenn der Report keine Tasten-Information enthält
/// (zu kurz oder falsche Report-ID). Ein Report mit `0x02 0x00 0x00` bedeutet
/// „alle G-/M-Tasten losgelassen“.
///
/// Aufbau (an einer echten G19 gemessen):
/// `02 <G1–G8> <G9–G12, M1–M3, MR> <Status>`. Im Statusbyte ist Bit `0x40`
/// im Ruhezustand immer gesetzt; die Beleuchtungstaste ist Bit `0x08`.
///
/// Zusätzlich sendet die Tastatur Reports mit der ID `0x03`, in denen die
/// G-Tasten als F1–F12 (HID-Codes `0x3A`–`0x45`) erscheinen. Diese werden
/// hier ignoriert.
pub fn parse_gkeys(report: &[u8]) -> Option<Keys> {
    if report.len() < 3 || report[0] != 0x02 {
        return None;
    }
    let mut keys = Keys(u32::from(report[1]) | (u32::from(report[2]) << 8));
    if report.len() > 3 && report[3] & LIGHT_KEY_BIT != 0 {
        keys |= Keys::LIGHT;
    }
    Some(keys)
}

/// Wertet einen Report des L-Tasten-Endpunkts aus.
pub fn parse_lkeys(report: &[u8]) -> Option<Keys> {
    report.first().map(|b| Keys(u32::from(*b) << 16))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gkeys_basic() {
        assert_eq!(parse_gkeys(&[0x02, 0x01, 0x00]), Some(Keys::G1));
        assert_eq!(parse_gkeys(&[0x02, 0x80, 0x08]), Some(Keys::G8 | Keys::G12));
        assert_eq!(parse_gkeys(&[0x02, 0x00, 0x10]), Some(Keys::M1));
        assert_eq!(parse_gkeys(&[0x02, 0x00, 0x80]), Some(Keys::MR));
        assert_eq!(parse_gkeys(&[0x02, 0x00, 0x00, 0x08]), Some(Keys::LIGHT));
        assert_eq!(parse_gkeys(&[0x02, 0x00, 0x00]), Some(Keys::NONE));
    }

    /// Echte Reports einer G19 (Hardwaretest vom 17.12.2026).
    #[test]
    fn gkeys_real_hardware_reports() {
        // Ruhezustand: Statusbit 0x40 ist gesetzt, darf aber keine Taste sein.
        assert_eq!(parse_gkeys(&[0x02, 0x00, 0x00, 0x40]), Some(Keys::NONE));
        assert_eq!(parse_gkeys(&[0x02, 0x01, 0x00, 0x40]), Some(Keys::G1));
        assert_eq!(parse_gkeys(&[0x02, 0x00, 0x08, 0x40]), Some(Keys::G12));
        assert_eq!(parse_gkeys(&[0x02, 0x00, 0x80, 0x40]), Some(Keys::MR));
        assert_eq!(parse_gkeys(&[0x02, 0x00, 0x00, 0x48]), Some(Keys::LIGHT));
        // F-Tasten-Report der G-Tasten wird ignoriert.
        assert_eq!(parse_gkeys(&[0x03, 0x3a, 0, 0, 0, 0, 0]), None);
    }

    #[test]
    fn lkeys_real_hardware_reports() {
        // Das zweite Byte ist immer 0x80 und gehört zu keiner Taste.
        assert_eq!(parse_lkeys(&[0x00, 0x80]), Some(Keys::NONE));
        assert_eq!(parse_lkeys(&[0x04, 0x80]), Some(Keys::L_MENU));
        assert_eq!(parse_lkeys(&[0x90, 0x80]), Some(Keys::L_RIGHT | Keys::L_UP));
    }

    #[test]
    fn gkeys_rejects_other_reports() {
        assert_eq!(parse_gkeys(&[0x01, 0x01, 0x00]), None);
        assert_eq!(parse_gkeys(&[0x02, 0x01]), None);
    }

    #[test]
    fn lkeys_basic() {
        assert_eq!(parse_lkeys(&[0x01]), Some(Keys::L_HOME));
        assert_eq!(parse_lkeys(&[0x80, 0x00]), Some(Keys::L_UP));
        assert_eq!(parse_lkeys(&[0x18]), Some(Keys::L_OK | Keys::L_RIGHT));
        assert_eq!(parse_lkeys(&[]), None);
    }

    #[test]
    fn masks_are_disjoint_and_complete() {
        assert_eq!(Keys::G_MASK.0 & Keys::L_MASK.0, 0);
        let all = Keys::ALL.iter().fold(Keys::NONE, |a, (k, _)| a | *k);
        assert_eq!(all.0, Keys::G_MASK.0 | Keys::L_MASK.0);
    }

    #[test]
    fn names() {
        let n: Vec<_> = (Keys::G1 | Keys::L_OK).names().collect();
        assert_eq!(n, vec!["G1", "OK"]);
    }
}
