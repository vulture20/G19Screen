// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Rahmen für die Applets: Umschalten zwischen Desktop und Applets,
//! Blättern mit den Display-Tasten, Titelleiste und Seitenpunkte.
//!
//! Tastenbelegung:
//!
//! | Taste                 | Desktop             | Applets                  |
//! |-----------------------|---------------------|--------------------------|
//! | Home                  | zu den Applets      | zurück zum Desktop       |
//! | Menü                  | Einstellungen öffnen| Einstellungen öffnen     |
//! | Zurück (Abbrechen)    | –                   | nächstes Applet          |
//! | Pfeiltasten, OK       | –                   | an das Applet            |
//!
//! Optional wechseln die Applets automatisch (Rotation); jeder Tastendruck
//! startet die Wartezeit neu.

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
    /// Das Einstellungsfenster soll geöffnet werden.
    OpenSettings,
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
    rotation: Option<Duration>,
    last_switch: Instant,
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
            rotation: None,
            last_switch: Instant::now(),
        };
        if mode == Mode::Applets {
            host.set_mode(Mode::Applets);
        }
        host
    }

    /// Automatischer Wechsel zum nächsten Applet nach `interval`
    /// (`None` = aus).
    pub fn set_rotation(&mut self, interval: Option<Duration>) {
        self.rotation = interval.filter(|d| !d.is_zero());
        self.last_switch = Instant::now();
    }

    /// Wechselt bei eingeschalteter Rotation zum nächsten Applet, wenn es
    /// Zeit ist.
    pub fn poll(&mut self, now: Instant) {
        if self.mode != Mode::Applets {
            return;
        }
        if let Some(r) = self.rotation {
            if now.duration_since(self.last_switch) >= r {
                self.switch(1);
            }
        }
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// Kennung des angezeigten Applets.
    pub fn current_id(&self) -> Option<&'static str> {
        self.applets.get(self.current).map(|a| a.id())
    }

    /// Zeigt das Applet mit dieser Kennung, falls vorhanden.
    pub fn show(&mut self, id: &str) -> bool {
        let Some(i) = self.applets.iter().position(|a| a.id() == id) else {
            return false;
        };
        if i != self.current {
            let delta = i as isize - self.current as isize;
            self.switch(delta);
        }
        true
    }

    fn set_mode(&mut self, mode: Mode) -> HostEvent {
        if self.mode == mode || (mode == Mode::Applets && self.applets.is_empty()) {
            return HostEvent::None;
        }
        self.mode = mode;
        self.last_switch = Instant::now();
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
        self.last_switch = Instant::now();
        self.applets[self.current].on_visible(false);
        self.current = (self.current as isize + delta).rem_euclid(n as isize) as usize;
        self.applets[self.current].on_visible(true);
        self.dirty = true;
        HostEvent::Redraw
    }

    /// Verarbeitet neu gedrückte Tasten (nur die Flanken, nicht gehaltene).
    pub fn handle_keys(&mut self, pressed: Keys) -> HostEvent {
        if pressed.is_empty() {
            return HostEvent::None;
        }
        self.last_switch = Instant::now();
        if pressed.contains(Keys::L_MENU) {
            return HostEvent::OpenSettings;
        }
        if pressed.contains(Keys::L_HOME) {
            return match self.mode {
                Mode::Desktop => self.set_mode(Mode::Applets),
                Mode::Applets => self.set_mode(Mode::Desktop),
            };
        }
        if self.mode != Mode::Applets {
            return HostEvent::None;
        }
        if pressed.contains(Keys::L_CANCEL) {
            return self.switch(1);
        }
        let key = [
            (Keys::L_UP, AppletKey::Up),
            (Keys::L_DOWN, AppletKey::Down),
            (Keys::L_LEFT, AppletKey::Left),
            (Keys::L_RIGHT, AppletKey::Right),
            (Keys::L_OK, AppletKey::Ok),
        ]
        .into_iter()
        .find(|(k, _)| pressed.contains(*k))
        .map(|(_, a)| a);
        let Some(key) = key else {
            return HostEvent::None;
        };
        let consumed = self
            .applets
            .get_mut(self.current)
            .is_some_and(|a| a.on_key(key));
        if consumed {
            self.dirty = true;
            HostEvent::Redraw
        } else {
            HostEvent::None
        }
    }

    /// Fragt alle Applets nach ihren Wünschen: die erste gewünschte Farbe der
    /// Tastenbeleuchtung und holt ein Applet nach vorn, das darum bittet.
    /// Liefert die Farbe und ein Ereignis, falls die Anzeige wechselt.
    pub fn signals(&mut self) -> (Option<[u8; 3]>, HostEvent) {
        let mut backlight = None;
        let mut focus = None;
        for (i, a) in self.applets.iter_mut().enumerate() {
            let s = a.signals();
            backlight = backlight.or(s.backlight);
            if s.focus && focus.is_none() {
                focus = Some(i);
            }
        }
        let mut event = HostEvent::None;
        if let Some(i) = focus {
            if i != self.current {
                self.switch(i as isize - self.current as isize);
                event = HostEvent::Redraw;
            }
            if self.mode != Mode::Applets {
                event = self.set_mode(Mode::Applets);
            }
        }
        (backlight, event)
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
        let redraw = match self.last_draw {
            Some(t) => (t + interval).saturating_duration_since(now),
            None => Duration::ZERO,
        };
        match self.rotation {
            Some(r) if self.applets.len() > 1 => {
                redraw.min((self.last_switch + r).saturating_duration_since(now))
            }
            _ => redraw,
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

    struct Alarm(bool);
    impl Applet for Alarm {
        fn id(&self) -> &'static str {
            "alarm"
        }
        fn title(&self) -> String {
            "Alarm".into()
        }
        fn draw(&mut self, _: &mut Canvas, _: Area, _: DateTime<Local>) {}
        fn signals(&mut self) -> crate::Signals {
            crate::Signals {
                backlight: Some([255, 0, 0]),
                focus: std::mem::take(&mut self.0),
            }
        }
    }

    #[test]
    fn signals_bring_applet_to_front() {
        let mut h = Host::new(
            vec![Box::new(Dummy("a", 0)), Box::new(Alarm(true))],
            Mode::Desktop,
        );
        let (light, ev) = h.signals();
        assert_eq!(light, Some([255, 0, 0]));
        assert_eq!(ev, HostEvent::ModeChanged(Mode::Applets));
        assert_eq!(h.current_id(), Some("alarm"));
        let (_, ev) = h.signals();
        assert_eq!(ev, HostEvent::None);
    }

    #[test]
    fn home_toggles_mode() {
        let mut h = host();
        assert_eq!(
            h.handle_keys(Keys::L_HOME),
            HostEvent::ModeChanged(Mode::Applets)
        );
        assert_eq!(
            h.handle_keys(Keys::L_HOME),
            HostEvent::ModeChanged(Mode::Desktop)
        );
    }

    #[test]
    fn menu_opens_settings_everywhere() {
        let mut h = host();
        assert_eq!(h.handle_keys(Keys::L_MENU), HostEvent::OpenSettings);
        h.handle_keys(Keys::L_HOME);
        assert_eq!(h.handle_keys(Keys::L_MENU), HostEvent::OpenSettings);
    }

    #[test]
    fn back_cycles_applets() {
        let mut h = host();
        h.handle_keys(Keys::L_HOME);
        assert_eq!(h.current_id(), Some("a"));
        h.handle_keys(Keys::L_CANCEL);
        assert_eq!(h.current_id(), Some("b"));
        h.handle_keys(Keys::L_CANCEL);
        assert_eq!(h.current_id(), Some("a"));
    }

    #[test]
    fn arrows_and_ok_go_to_applet() {
        let mut h = host();
        assert_eq!(h.handle_keys(Keys::L_OK), HostEvent::None);
        h.handle_keys(Keys::L_HOME);
        assert_eq!(h.handle_keys(Keys::L_OK), HostEvent::Redraw);
        assert_eq!(h.handle_keys(Keys::L_LEFT), HostEvent::None);
        assert_eq!(h.current_id(), Some("a"));
    }

    #[test]
    fn rotation() {
        let mut h = host();
        h.set_rotation(Some(Duration::from_secs(10)));
        h.handle_keys(Keys::L_HOME);
        let start = Instant::now();
        h.poll(start + Duration::from_secs(5));
        assert_eq!(h.current_id(), Some("a"));
        h.poll(start + Duration::from_secs(11));
        assert_eq!(h.current_id(), Some("b"));
    }

    #[test]
    fn show_by_id() {
        let mut h = host();
        assert!(h.show("b"));
        assert_eq!(h.current_id(), Some("b"));
        assert!(!h.show("gibtsnicht"));
        assert_eq!(h.current_id(), Some("b"));
    }

    #[test]
    fn no_applets_stays_on_desktop() {
        let mut h = Host::new(vec![], Mode::Applets);
        assert_eq!(h.mode(), Mode::Desktop);
        assert_eq!(h.handle_keys(Keys::L_HOME), HostEvent::None);
    }

    #[test]
    fn render_works() {
        let mut h = host();
        h.handle_keys(Keys::L_HOME);
        let _ = h.render(Local::now());
        assert!(h.time_until_due(Instant::now()) > Duration::ZERO);
    }
}
