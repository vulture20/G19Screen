// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Applets für das 320×240-Display der G19.
//!
//! [`Host`](host::Host) verwaltet die Applets und das Umschalten zwischen
//! Desktop und Applets, [`Canvas`](canvas::Canvas) ist die Zeichenfläche.
//! Die Schrift Inter (SIL Open Font License 1.1) ist eingebettet, siehe
//! `fonts/OFL.txt`.

pub mod applet;
pub mod applets;
pub mod canvas;
pub mod host;
pub mod theme;

pub use applet::{Applet, AppletKey, Area, Signals};
pub use canvas::Canvas;
pub use host::{Host, HostEvent, Mode};
