// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Rahmen für die Applets: Umschalten zwischen Desktop und Applets,
//! Blättern mit den Display-Tasten, Titelleiste und Seitenpunkte.
//!
//! Tastenbelegung:
//!
//! | Taste            | Desktop                 | Applets                         |
//! |------------------|-------------------------|---------------------------------|
//! | Menü             | zu den Applets          | zurück zum Desktop              |
//! | Links / Rechts   | –                       | vorheriges / nächstes Applet    |
//! | Oben / Unten     | Helligkeit + / −        | an das Applet                   |
//! | OK               | –                       | an das Applet                   |
//! | Abbrechen        | –                       | an das Applet, sonst Desktop    |
//! | Home             | –                       | zurück zum Desktop              |

use std::time::{Duration, Instant};

use chrono::{DateTime, Local};
use g19_protocol::{frame::Frame, keys::Keys};

use crate::{
    applet::{Applet, AppletKey, Area},
    canvas::{Align, Canvas, TextStyle, Weight},
    theme,
};

/// Was gerade auf dem Display zu sehen ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Das Bild des virtuellen Monitors.
    Desktop,
    /// Die Applets.
    Applets,
}

/// Ergebnis eines Tastendrucks für den Dienst.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostEvent {
    /// Nichts weiter zu tun.
    None,
    /// Das aktuelle Applet sollte sofort neu gezeichnet werden.
    Redraw,
    /// Der Modus hat gewechselt.
    ModeChanged(Mode),
    /// Display-Helligkeit um so viele Prozentpunkte ändern.
    Brightness(i8),
}

const HEADER_H: f32 = 30.0;
const FOOTER_H: f32 = 16.0;
const MARGIN: f32 = 12.0;

/// Verwaltet die Applets.
pub struct Host {
    applets: Vec<Box<dyn Applet>>,
    current: usize,
    mode: Mode,
    canvas: Canvas,
    last_draw: Option<Instant>,
    dirty: bool,
}

impl Host {
    pub fn new(applets: Vec<Box<dyn Applet>>, mode: Mode) -> Self {
        let mut host = Self {
            applets,
            current: 0,
            mode: Mode::Desktop,
            canvas: Canvas::new(),
            last_draw: None,
            dirty: true,
        };
        if mode == Mode::Applets {
            host.set_mode(Mode::Applets);
        }
        host
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// Kennung des angezeigten Applets.
    pub fn current_id(&self) -> Option<&'static str> {
        self.applets.get(self.current).map(|a| a.id())
    }

    fn set_mode(&mut self, mode: Mode) -> HostEvent {
        if self.mode == mode || (mode == Mode::Applets && self.applets.is_empty()) {
            return HostEvent::None;
        }
        self.mode = mode;
        if let Some(a) = self.applets.get_mut(self.current) {
            a.on_visible(mode == Mode::Applets);
        }
        self.dirty = true;
        HostEvent::ModeChanged(mode)
    }

    fn switch(&mut self, delta: isize) -> HostEvent {
        let n = self.applets.len();
        if n < 2 {
            return HostEvent::None;
        }
        self.applets[self.current].on_visible(false);
        self.current = (self.current as isize + delta).rem_euclid(n as isize) as usize;
        self.applets[self.current].on_visible(true);
        self.dirty = true;
        HostEvent::Redraw
    }

    /// Verarbeitet neu gedrückte Tasten (nur die Flanken, nicht gehaltene).
    pub fn handle_keys(&mut self, pressed: Keys) -> HostEvent {
        if pressed.contains(Keys::L_MENU) {
            return match self.mode {
                Mode::Desktop => self.set_mode(Mode::Applets),
                Mode::Applets => self.set_mode(Mode::Desktop),
            };
        }
        match self.mode {
            Mode::Desktop => {
                if pressed.contains(Keys::L_UP) {
                    HostEvent::Brightness(10)
                } else if pressed.contains(Keys::L_DOWN) {
                    HostEvent::Brightness(-10)
                } else {
                    HostEvent::None
                }
            }
            Mode::Applets => {
                if pressed.contains(Keys::L_HOME) {
                    return self.set_mode(Mode::Desktop);
                }
                if pressed.contains(Keys::L_LEFT) {
                    return self.switch(-1);
                }
                if pressed.contains(Keys::L_RIGHT) {
                    return self.switch(1);
                }
                let key = if pressed.contains(Keys::L_UP) {
                    AppletKey::Up
                } else if pressed.contains(Keys::L_DOWN) {
                    AppletKey::Down
                } else if pressed.contains(Keys::L_OK) {
                    AppletKey::Ok
                } else if pressed.contains(Keys::L_CANCEL) {
                    AppletKey::Cancel
                } else {
                    return HostEvent::None;
                };
                let consumed = self
                    .applets
                    .get_mut(self.current)
                    .is_some_and(|a| a.on_key(key));
                if consumed {
                    self.dirty = true;
                    HostEvent::Redraw
                } else if key == AppletKey::Cancel {
                    self.set_mode(Mode::Desktop)
                } else {
                    HostEvent::None
                }
            }
        }
    }

    /// Erzwingt beim nächsten Mal ein Neuzeichnen (z. B. nach Neuverbindung).
    pub fn invalidate(&mut self) {
        self.dirty = true;
    }

    /// Zeit bis zum nächsten fälligen Neuzeichnen.
    pub fn time_until_due(&self, now: Instant) -> Duration {
        if self.mode != Mode::Applets {
            return Duration::MAX;
        }
        if self.dirty {
            return Duration::ZERO;
        }
        let interval = self
            .applets
            .get(self.current)
            .map_or(Duration::from_secs(1), |a| a.interval());
        match self.last_draw {
            Some(t) => (t + interval).saturating_duration_since(now),
            None => Duration::ZERO,
        }
    }

    /// Zeichnet das aktuelle Applet mit Rahmen.
    pub fn render(&mut self, now: DateTime<Local>) -> Frame {
        self.last_draw = Some(Instant::now());
        self.dirty = false;
        let canvas = &mut self.canvas;
        canvas.clear(theme::BACKGROUND);

        let Some(applet) = self.applets.get_mut(self.current) else {
            canvas.text(
                Canvas::WIDTH / 2.0,
                Canvas::HEIGHT / 2.0,
                "Keine Applets aktiviert",
                TextStyle::new(16.0, Weight::Regular, theme::MUTED).align(Align::Center),
            );
            return canvas.to_frame();
        };
        applet.update();

        // Titelleiste
        let title = applet.title();
        let clock = now.format("%H:%M").to_string();
        let clock_w = canvas.measure(&clock, 15.0, Weight::Regular);
        let title = canvas.ellipsize(
            &title,
            16.0,
            Weight::SemiBold,
            Canvas::WIDTH - 3.0 * MARGIN - clock_w,
        );
        canvas.text(
            MARGIN,
            21.0,
            &title,
            TextStyle::new(16.0, Weight::SemiBold, theme::TEXT),
        );
        if applet.id() != crate::applets::clock::ID {
            canvas.text(
                Canvas::WIDTH - MARGIN,
                21.0,
                &clock,
                TextStyle::new(15.0, Weight::Regular, theme::MUTED).align(Align::Right),
            );
        }
        canvas.rounded_rect(MARGIN, HEADER_H - 1.0, 28.0, 2.0, 1.0, theme::ACCENT);

        // Inhalt
        let area = Area {
            x: MARGIN,
            y: HEADER_H + 8.0,
            w: Canvas::WIDTH - 2.0 * MARGIN,
            h: Canvas::HEIGHT - HEADER_H - 8.0 - FOOTER_H - 4.0,
        };
        applet.draw(canvas, area, now);

        // Seitenpunkte
        let n = self.applets.len();
        if n > 1 {
            let (dot, active, gap) = (5.0, 14.0, 6.0);
            let total = active + (n - 1) as f32 * dot + (n - 1) as f32 * gap;
            let mut x = (Canvas::WIDTH - total) / 2.0;
            let y = Canvas::HEIGHT - FOOTER_H / 2.0 - dot / 2.0 - 2.0;
            for i in 0..n {
                let (w, c) = if i == self.current {
                    (active, theme::ACCENT)
                } else {
                    (dot, theme::TRACK)
                };
                canvas.rounded_rect(x, y, w, dot, dot / 2.0, c);
                x += w + gap;
            }
        }

        canvas.to_frame()
    }

    /// Zugriff auf die Zeichenfläche des letzten Bildes (für Vorschaubilder).
    pub fn canvas(&self) -> &Canvas {
        &self.canvas
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dummy(&'static str, u32);
    impl Applet for Dummy {
        fn id(&self) -> &'static str {
            self.0
        }
        fn title(&self) -> String {
            self.0.into()
        }
        fn draw(&mut self, _: &mut Canvas, _: Area, _: DateTime<Local>) {}
        fn on_key(&mut self, key: AppletKey) -> bool {
            if key == AppletKey::Ok {
                self.1 += 1;
                true
            } else {
                false
            }
        }
    }

    fn host() -> Host {
        Host::new(
            vec![Box::new(Dummy("a", 0)), Box::new(Dummy("b", 0))],
            Mode::Desktop,
        )
    }

    #[test]
    fn menu_toggles_mode() {
        let mut h = host();
        assert_eq!(
            h.handle_keys(Keys::L_MENU),
            HostEvent::ModeChanged(Mode::Applets)
        );
        assert_eq!(
            h.handle_keys(Keys::L_MENU),
            HostEvent::ModeChanged(Mode::Desktop)
        );
    }

    #[test]
    fn brightness_only_on_desktop() {
        let mut h = host();
        assert_eq!(h.handle_keys(Keys::L_UP), HostEvent::Brightness(10));
        h.handle_keys(Keys::L_MENU);
        assert_eq!(h.handle_keys(Keys::L_UP), HostEvent::None);
    }

    #[test]
    fn left_right_wrap() {
        let mut h = host();
        h.handle_keys(Keys::L_MENU);
        assert_eq!(h.current_id(), Some("a"));
        h.handle_keys(Keys::L_LEFT);
        assert_eq!(h.current_id(), Some("b"));
        h.handle_keys(Keys::L_RIGHT);
        assert_eq!(h.current_id(), Some("a"));
    }

    #[test]
    fn cancel_falls_back_to_desktop() {
        let mut h = host();
        h.handle_keys(Keys::L_MENU);
        assert_eq!(h.handle_keys(Keys::L_OK), HostEvent::Redraw);
        assert_eq!(
            h.handle_keys(Keys::L_CANCEL),
            HostEvent::ModeChanged(Mode::Desktop)
        );
    }

    #[test]
    fn no_applets_stays_on_desktop() {
        let mut h = Host::new(vec![], Mode::Applets);
        assert_eq!(h.mode(), Mode::Desktop);
        assert_eq!(h.handle_keys(Keys::L_MENU), HostEvent::None);
    }

    #[test]
    fn render_works() {
        let mut h = host();
        h.handle_keys(Keys::L_MENU);
        let _ = h.render(Local::now());
        assert!(h.time_until_due(Instant::now()) > Duration::ZERO);
    }
}
