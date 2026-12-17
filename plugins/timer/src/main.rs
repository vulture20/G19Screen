// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! G19Screen-Plugin „Timer“: Countdown, Stoppuhr und Pomodoro. Läuft ein
//! Countdown oder eine Pomodoro-Phase ab, blinkt die Tastenbeleuchtung und
//! das Applet kommt auf Wunsch nach vorn.
//!
//! Tasten:
//! - Links/Rechts: Betriebsart wechseln (solange nichts läuft)
//! - OK: starten, anhalten, weiter; bei Alarm: Alarm beenden
//! - Hoch/Runter vor dem Start: Countdown-Dauer ändern
//! - Runter im angehaltenen Zustand: zurücksetzen
//! - Hoch: Stoppuhr Zwischenzeit; Pomodoro angehalten: Phase überspringen

#![cfg_attr(windows, windows_subsystem = "windows")]

use std::time::{Duration, Instant};

use g19screen_plugin::{Align, Call, Column, Context, Element, Event, Key, Screen};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Countdown,
    Stopwatch,
    Pomodoro,
}

impl Mode {
    const ALL: [Mode; 3] = [Mode::Countdown, Mode::Stopwatch, Mode::Pomodoro];

    fn name(self) -> &'static str {
        match self {
            Mode::Countdown => "Countdown",
            Mode::Stopwatch => "Stoppuhr",
            Mode::Pomodoro => "Pomodoro",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Work,
    Break,
    LongBreak,
}

impl Phase {
    fn name(self) -> &'static str {
        match self {
            Phase::Work => "Arbeiten",
            Phase::Break => "Kurze Pause",
            Phase::LongBreak => "Lange Pause",
        }
    }
}

/// Einstellungen in Sekunden.
#[derive(Debug, Clone, PartialEq)]
struct Settings {
    countdown: u64,
    work: u64,
    short_break: u64,
    long_break: u64,
    auto: bool,
    colour: String,
    alarm: u64,
    focus: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            countdown: 5 * 60,
            work: 25 * 60,
            short_break: 5 * 60,
            long_break: 15 * 60,
            auto: false,
            colour: "#ff0000".into(),
            alarm: 30,
            focus: true,
        }
    }
}

impl Settings {
    fn from(ctx: &Context) -> Self {
        let min = |k: &str, d: i64, lo: i64, hi: i64| ctx.number(k, d).clamp(lo, hi) as u64 * 60;
        let colour = ctx.text("alarm_farbe", "#ff0000");
        Self {
            countdown: min("countdown", 5, 1, 600),
            work: min("arbeit", 25, 5, 120),
            short_break: min("pause", 5, 1, 60),
            long_break: min("lange_pause", 15, 1, 60),
            auto: ctx.flag("automatisch", false),
            colour: if colour.starts_with('#') && colour.len() == 7 {
                colour
            } else {
                "#ff0000".into()
            },
            alarm: ctx.number("alarm_dauer", 30).clamp(5, 300) as u64,
            focus: ctx.flag("nach_vorn", true),
        }
    }
}

/// Eine laufende oder angehaltene Uhr.
#[derive(Debug, Clone, Copy, Default)]
struct Clock {
    /// Bis zum letzten Anhalten gelaufen.
    banked: Duration,
    /// Läuft seit.
    since: Option<Instant>,
}

impl Clock {
    fn elapsed(&self, now: Instant) -> Duration {
        self.banked
            + self
                .since
                .map_or(Duration::ZERO, |s| now.saturating_duration_since(s))
    }

    fn running(&self) -> bool {
        self.since.is_some()
    }

    fn started(&self) -> bool {
        self.running() || self.banked > Duration::ZERO
    }

    fn start(&mut self, now: Instant) {
        if self.since.is_none() {
            self.since = Some(now);
        }
    }

    fn pause(&mut self, now: Instant) {
        if let Some(s) = self.since.take() {
            self.banked += now.saturating_duration_since(s);
        }
    }
}

struct Timer {
    settings: Settings,
    mode: Mode,
    clock: Clock,
    /// Countdown-Dauer (mit Hoch/Runter änderbar).
    countdown: u64,
    phase: Phase,
    /// Abgeschlossene Arbeitsphasen.
    rounds: u32,
    laps: Vec<Duration>,
    /// Alarm seit.
    alarm: Option<Instant>,
    /// Text des Alarms.
    alarm_text: &'static str,
    /// Applet beim nächsten Senden nach vorn holen.
    focus: bool,
}

impl Timer {
    fn new(settings: Settings) -> Self {
        Self {
            countdown: settings.countdown,
            settings,
            mode: Mode::Countdown,
            clock: Clock::default(),
            phase: Phase::Work,
            rounds: 0,
            laps: Vec::new(),
            alarm: None,
            alarm_text: "",
            focus: false,
        }
    }

    fn apply(&mut self, settings: Settings) {
        if !self.clock.started() {
            self.countdown = settings.countdown;
        }
        self.settings = settings;
    }

    /// Länge der laufenden Phase.
    fn target(&self) -> Option<Duration> {
        Some(Duration::from_secs(match self.mode {
            Mode::Countdown => self.countdown,
            Mode::Stopwatch => return None,
            Mode::Pomodoro => match self.phase {
                Phase::Work => self.settings.work,
                Phase::Break => self.settings.short_break,
                Phase::LongBreak => self.settings.long_break,
            },
        }))
    }

    fn reset(&mut self) {
        self.clock = Clock::default();
        self.laps.clear();
        if self.mode == Mode::Pomodoro {
            self.phase = Phase::Work;
            self.rounds = 0;
        }
    }

    /// Pomodoro: zur nächsten Phase.
    fn next_phase(&mut self, now: Instant, start: bool) {
        self.phase = match self.phase {
            Phase::Work => {
                self.rounds += 1;
                if self.rounds.is_multiple_of(4) {
                    Phase::LongBreak
                } else {
                    Phase::Break
                }
            }
            Phase::Break | Phase::LongBreak => Phase::Work,
        };
        self.clock = Clock::default();
        if start {
            self.clock.start(now);
        }
    }

    /// Zeit weiterlaufen lassen; löst den Alarm aus.
    fn tick(&mut self, now: Instant) {
        if let Some(since) = self.alarm {
            if now.saturating_duration_since(since) >= Duration::from_secs(self.settings.alarm) {
                self.alarm = None;
            }
        }
        let Some(target) = self.target() else { return };
        if !self.clock.running() || self.clock.elapsed(now) < target {
            return;
        }
        self.alarm = Some(now);
        self.focus = self.settings.focus;
        match self.mode {
            Mode::Countdown => {
                self.alarm_text = "Zeit ist um!";
                self.clock = Clock::default();
            }
            Mode::Pomodoro => {
                self.alarm_text = match self.phase {
                    Phase::Work => "Zeit für eine Pause!",
                    Phase::Break | Phase::LongBreak => "Weiter geht's!",
                };
                let auto = self.settings.auto;
                self.next_phase(now, auto);
            }
            Mode::Stopwatch => {}
        }
    }

    fn key(&mut self, key: Key, now: Instant) {
        // Erst den Alarm beenden, mit jeder Taste
        if self.alarm.take().is_some() {
            return;
        }
        let started = self.clock.started();
        let running = self.clock.running();
        match key {
            Key::Ok => {
                if running {
                    self.clock.pause(now);
                } else {
                    self.clock.start(now);
                }
            }
            Key::Links | Key::Rechts if !started => {
                let i = Mode::ALL.iter().position(|m| *m == self.mode).unwrap_or(0);
                let n = Mode::ALL.len();
                let i = if key == Key::Rechts {
                    (i + 1) % n
                } else {
                    (i + n - 1) % n
                };
                self.mode = Mode::ALL[i];
                self.reset();
            }
            Key::Hoch | Key::Runter if self.mode == Mode::Countdown && !started => {
                // Schritte: bis 10 min je 1 min, bis 60 min je 5, darüber je 15
                let m = self.countdown / 60;
                let step = if key == Key::Hoch {
                    match m {
                        0..10 => 1,
                        10..60 => 5,
                        _ => 15,
                    }
                } else {
                    match m {
                        0..=10 => 1,
                        11..=60 => 5,
                        _ => 15,
                    }
                };
                let m = if key == Key::Hoch {
                    (m + step).min(600)
                } else {
                    m.saturating_sub(step).max(1)
                };
                self.countdown = m * 60;
            }
            Key::Runter if started && !running => self.reset(),
            Key::Hoch if self.mode == Mode::Stopwatch && running => {
                self.laps.push(self.clock.elapsed(now));
            }
            Key::Hoch if self.mode == Mode::Pomodoro && started && !running => {
                self.next_phase(now, false);
            }
            _ => {}
        }
    }

    fn screen(&mut self, now: Instant) -> Screen {
        let running = self.clock.running();
        let started = self.clock.started();
        let elapsed = self.clock.elapsed(now);
        let (shown, fraction) = match self.target() {
            Some(t) => {
                let left = t.saturating_sub(elapsed);
                // aufrunden, damit 0:00 erst am Ende erscheint
                let secs = left.as_secs() + u64::from(left.subsec_nanos() > 0);
                (
                    clock(secs),
                    Some(elapsed.as_secs_f32() / t.as_secs_f32().max(1.0)),
                )
            }
            None => (stopwatch(elapsed), None),
        };

        let mut inhalt = vec![];
        // Kopfzeile: Betriebsart, Pomodoro-Phase
        let label: String = match self.mode {
            Mode::Pomodoro => self.phase.name().into(),
            Mode::Countdown => "Countdown".into(),
            Mode::Stopwatch => "Stoppuhr".into(),
        };
        let state = if self.alarm.is_some() {
            ("Alarm", "warnung")
        } else if running {
            ("läuft", "akzent2")
        } else if started {
            ("angehalten", "warnung")
        } else {
            ("bereit", "grau")
        };
        inhalt.push(Element::Spalten {
            spalten: vec![
                Column {
                    breite: 0.7,
                    inhalt: vec![Element::styled(label, 14.0, true, Some("akzent"))],
                },
                Column {
                    breite: 0.3,
                    inhalt: vec![
                        Element::styled(state.0, 14.0, false, Some(state.1)).align(Align::Rechts)
                    ],
                },
            ],
        });
        inhalt.push(Element::space(6.0));
        if let Some(since) = self.alarm {
            let on = (now.saturating_duration_since(since).as_millis() / 400).is_multiple_of(2);
            inhalt.push(
                Element::styled(
                    self.alarm_text,
                    30.0,
                    true,
                    Some(if on { "warnung" } else { "text" }),
                )
                .align(Align::Mitte),
            );
            inhalt.push(Element::space(10.0));
            inhalt.push(Element::styled(shown, 34.0, true, Some("grau")).align(Align::Mitte));
        } else {
            inhalt.push(
                Element::styled(
                    shown,
                    if self.mode == Mode::Stopwatch {
                        52.0
                    } else {
                        64.0
                    },
                    true,
                    Some(if running { "text" } else { "grau" }),
                )
                .align(Align::Mitte),
            );
        }
        inhalt.push(Element::space(4.0));
        if let Some(f) = fraction {
            inhalt.push(Element::bar(
                f.clamp(0.0, 1.0),
                Some(
                    if self.mode == Mode::Pomodoro && self.phase != Phase::Work {
                        "akzent2"
                    } else {
                        "akzent"
                    },
                ),
            ));
        }
        if self.mode == Mode::Stopwatch {
            for (i, lap) in self.laps.iter().enumerate().rev().take(3) {
                inhalt.push(Element::value(
                    format!("Zwischenzeit {}", i + 1),
                    stopwatch(*lap),
                ));
            }
        }
        if self.mode == Mode::Pomodoro {
            let done = self.rounds % 4;
            let dots: String = (0..4).map(|i| if i < done { '●' } else { '○' }).collect();
            inhalt.push(Element::value(
                "Arbeitsphasen",
                format!("{dots}  ({} gesamt)", self.rounds),
            ));
        }
        inhalt.push(Element::space(4.0));
        inhalt.push(Element::styled(self.hint(), 12.0, false, Some("grau")).align(Align::Mitte));

        let alarm_on = self
            .alarm
            .map(|s| (now.saturating_duration_since(s).as_millis() / 400).is_multiple_of(2));
        Screen {
            titel: format!("Timer · {}", self.mode.name()),
            inhalt,
            beleuchtung: alarm_on.map(|on| {
                if on {
                    self.settings.colour.clone()
                } else {
                    "#000000".into()
                }
            }),
            zeigen: std::mem::take(&mut self.focus),
        }
    }

    fn hint(&self) -> &'static str {
        if self.alarm.is_some() {
            return "Beliebige Taste beendet den Alarm";
        }
        let started = self.clock.started();
        let running = self.clock.running();
        match (self.mode, started, running) {
            (Mode::Countdown, false, _) => "Hoch/Runter Dauer · OK Start · Links/Rechts Art",
            (_, false, _) => "OK Start · Links/Rechts Betriebsart",
            (Mode::Stopwatch, _, true) => "OK Anhalten · Hoch Zwischenzeit",
            (_, _, true) => "OK Anhalten",
            (Mode::Pomodoro, _, false) => "OK Weiter · Runter Zurücksetzen · Hoch Überspringen",
            (_, _, false) => "OK Weiter · Runter Zurücksetzen",
        }
    }
}

/// „mm:ss“ bzw. „h:mm:ss“.
fn clock(secs: u64) -> String {
    if secs >= 3600 {
        format!("{}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
    } else {
        format!("{:02}:{:02}", secs / 60, secs % 60)
    }
}

/// Stoppuhr mit Zehnteln.
fn stopwatch(d: Duration) -> String {
    let tenths = d.as_millis() / 100;
    let secs = (tenths / 10) as u64;
    format!("{},{}", clock(secs), tenths % 10)
}

fn main() {
    if std::env::args().any(|a| a == "--beispiel") {
        let now = Instant::now();
        let mut t = Timer::new(Settings::default());
        t.mode = Mode::Pomodoro;
        t.rounds = 2;
        t.clock.start(now - Duration::from_secs(25 * 60 - 754));
        println!("{}", serde_json::to_string(&t.screen(now)).expect("JSON"));
        return;
    }
    let mut timer = Timer::new(Settings::default());
    let mut last: Option<Screen> = None;
    let mut last_sent = Instant::now();
    g19screen_plugin::run(Duration::from_millis(200), move |ctx, call| {
        let now = Instant::now();
        match call {
            Call::Event(Event::Start { .. }) => {
                timer.apply(Settings::from(ctx));
                last = None;
            }
            Call::Event(Event::Taste { taste }) => timer.key(taste, now),
            Call::Event(_) | Call::Tick => {}
        }
        timer.tick(now);
        // Senden, wenn sichtbar oder Alarm; die Beleuchtung braucht
        // regelmäßige Bestätigung, auch wenn sich sonst nichts ändert.
        if ctx.visible || timer.alarm.is_some() || timer.focus || last.is_none() {
            let screen = timer.screen(now);
            let keep_alive =
                screen.beleuchtung.is_some() && last_sent.elapsed() >= Duration::from_secs(1);
            if last.as_ref() != Some(&screen) || keep_alive {
                ctx.show(&screen);
                last_sent = now;
                last = Some(screen);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t() -> Timer {
        Timer::new(Settings::default())
    }

    #[test]
    fn countdown_runs_out_and_alarms() {
        let t0 = Instant::now();
        let mut t = t();
        t.key(Key::Runter, t0);
        t.key(Key::Runter, t0);
        assert_eq!(t.countdown, 3 * 60);
        t.key(Key::Ok, t0);
        t.tick(t0 + Duration::from_secs(60));
        assert!(t.alarm.is_none());
        let s = t.screen(t0 + Duration::from_millis(60_500));
        assert!(serde_json::to_string(&s).unwrap().contains("02:00"));
        t.tick(t0 + Duration::from_secs(180));
        assert!(t.alarm.is_some());
        let s = t.screen(t0 + Duration::from_secs(180));
        assert_eq!(s.beleuchtung.as_deref(), Some("#ff0000"));
        assert!(s.zeigen);
        let s = t.screen(t0 + Duration::from_millis(180_400));
        assert_eq!(s.beleuchtung.as_deref(), Some("#000000"));
        assert!(!s.zeigen, "nur einmal nach vorn");
        // Taste beendet den Alarm; danach wieder bereit
        t.key(Key::Ok, t0 + Duration::from_secs(181));
        assert!(t.alarm.is_none());
        assert!(!t.clock.started());
        assert_eq!(t.screen(t0 + Duration::from_secs(181)).beleuchtung, None);
    }

    #[test]
    fn alarm_stops_by_itself() {
        let t0 = Instant::now();
        let mut t = t();
        t.countdown = 60;
        t.key(Key::Ok, t0);
        t.tick(t0 + Duration::from_secs(60));
        assert!(t.alarm.is_some());
        t.tick(t0 + Duration::from_secs(91));
        assert!(t.alarm.is_none());
    }

    #[test]
    fn countdown_steps() {
        let t0 = Instant::now();
        let mut t = t();
        t.countdown = 9 * 60;
        t.key(Key::Hoch, t0);
        t.key(Key::Hoch, t0);
        assert_eq!(t.countdown / 60, 15);
        t.key(Key::Runter, t0);
        t.key(Key::Runter, t0);
        assert_eq!(t.countdown / 60, 9);
        t.countdown = 60;
        t.key(Key::Runter, t0);
        assert_eq!(t.countdown, 60, "nicht unter 1 Minute");
    }

    #[test]
    fn stopwatch_pause_lap_reset() {
        let t0 = Instant::now();
        let mut t = t();
        t.key(Key::Rechts, t0);
        assert_eq!(t.mode, Mode::Stopwatch);
        t.key(Key::Ok, t0);
        t.key(Key::Hoch, t0 + Duration::from_millis(1500));
        t.key(Key::Ok, t0 + Duration::from_secs(3));
        // angehalten: Zeit steht
        assert_eq!(
            t.clock.elapsed(t0 + Duration::from_secs(10)),
            Duration::from_secs(3)
        );
        let s = serde_json::to_string(&t.screen(t0 + Duration::from_secs(10))).unwrap();
        assert!(s.contains("00:03,0") && s.contains("00:01,5"), "{s}");
        // Betriebsart wechselt nicht, solange etwas angefangen ist
        t.key(Key::Rechts, t0);
        assert_eq!(t.mode, Mode::Stopwatch);
        t.key(Key::Runter, t0);
        assert!(!t.clock.started() && t.laps.is_empty());
    }

    #[test]
    fn pomodoro_cycle() {
        let t0 = Instant::now();
        let mut t = t();
        t.key(Key::Links, t0);
        assert_eq!(t.mode, Mode::Pomodoro);
        let mut now = t0;
        for round in 1..=4 {
            t.key(Key::Ok, now);
            now += Duration::from_secs(25 * 60);
            t.tick(now);
            assert!(t.alarm.is_some());
            assert_eq!(t.rounds, round);
            let expected = if round == 4 {
                Phase::LongBreak
            } else {
                Phase::Break
            };
            assert_eq!(t.phase, expected);
            assert!(
                !t.clock.running(),
                "ohne Automatik wartet die nächste Phase"
            );
            t.key(Key::Ok, now); // Alarm aus
            t.key(Key::Ok, now); // Pause starten
            now += Duration::from_secs(if round == 4 { 15 * 60 } else { 5 * 60 });
            t.tick(now);
            assert_eq!(t.phase, Phase::Work);
            t.key(Key::Ok, now); // Alarm aus
        }
        // Automatik startet die nächste Phase sofort
        t.settings.auto = true;
        t.key(Key::Ok, now);
        now += Duration::from_secs(25 * 60);
        t.tick(now);
        assert!(t.clock.running());
    }

    #[test]
    fn sample_screen() {
        let now = Instant::now();
        let mut t = t();
        t.mode = Mode::Pomodoro;
        t.rounds = 2;
        t.clock.start(now - Duration::from_secs(25 * 60 - 754));
        let s = serde_json::to_string(&t.screen(now)).unwrap();
        assert!(s.contains("12:34"), "{s}");
        assert!(s.contains("●●○○"));
        let back: Screen = serde_json::from_str(&s).unwrap();
        assert_eq!(back.titel, "Timer · Pomodoro");
    }
}
