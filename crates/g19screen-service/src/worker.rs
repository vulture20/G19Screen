// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Hauptschleife: zeigt entweder das Bild des virtuellen Monitors oder die
//! Applets und reagiert auf die Tasten neben dem Display.

use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

use g19_protocol::{
    control,
    frame::{Frame, PixelFormat},
    keys::Keys,
};
use g19_usb::G19;
use g19screen_applets::{
    applets::plugin::{Notify, Signal},
    HostEvent, Mode,
};
use g19screen_ipc::{
    key_pipe::KeyEventServer, keys::KeyEvent, windows_shm::SharedFrameReader, FrameData,
};

use g19screen_config::{Config, ConfigFile};

use crate::{applets, logging::log};

macro_rules! log {
    ($($t:tt)*) => { log(&format!($($t)*)) };
}

/// Kleinster Takt der Schleife; bestimmt, wie schnell Tasten wirken.
const TICK: Duration = Duration::from_millis(30);
/// So oft werden die Applets nach ihren Wünschen gefragt.
const SIGNALS: Duration = Duration::from_millis(200);
const RETRY: Duration = Duration::from_secs(2);
const CONFIG_CHECK: Duration = Duration::from_secs(2);

enum KeyMsg {
    State(Keys),
    Lost(String),
}

/// Geöffnete G19 mit Tasten-Thread.
struct Device {
    g19: Arc<G19>,
    has_keys: bool,
    keys_rx: mpsc::Receiver<KeyMsg>,
    keys_stop: Arc<AtomicBool>,
    keys_thread: Option<JoinHandle<()>>,
    keys_state: Keys,
}

impl Device {
    fn open() -> anyhow::Result<Self> {
        let (g19, has_keys) = match G19::open(true) {
            Ok(d) => (d, true),
            Err(e) => {
                log!("Tasten-Interface nicht verfügbar, nur Anzeige: {e:#}");
                (G19::open(false)?, false)
            }
        };
        let g19 = Arc::new(g19);
        let (tx, keys_rx) = mpsc::channel();
        let keys_stop = Arc::new(AtomicBool::new(false));
        let keys_thread = has_keys.then(|| {
            let g19 = Arc::clone(&g19);
            let stop = Arc::clone(&keys_stop);
            std::thread::spawn(move || {
                let result = g19.watch_keys_until(&stop, |k| tx.send(KeyMsg::State(k)).is_ok());
                if let Err(e) = result {
                    let _ = tx.send(KeyMsg::Lost(format!("{e:#}")));
                }
            })
        });
        Ok(Self {
            g19,
            has_keys,
            keys_rx,
            keys_stop,
            keys_thread,
            keys_state: Keys::NONE,
        })
    }

    /// Seit dem letzten Aufruf gedrückte und losgelassene Tasten. `Err`,
    /// wenn der Tasten-Thread die Verbindung verloren hat.
    fn key_changes(&mut self) -> Result<(Keys, Keys), String> {
        let (mut pressed, mut released) = (Keys::NONE, Keys::NONE);
        while let Ok(msg) = self.keys_rx.try_recv() {
            match msg {
                KeyMsg::State(k) => {
                    pressed |= Keys(k.0 & !self.keys_state.0);
                    released |= Keys(!k.0 & self.keys_state.0);
                    self.keys_state = k;
                }
                KeyMsg::Lost(e) => return Err(e),
            }
        }
        Ok((pressed, released))
    }

    fn show_profile(&self, profile: u8) {
        if !self.has_keys {
            return;
        }
        let req = control::mkey_leds(profile == 1, profile == 2, profile == 3, false);
        if let Err(e) = self.g19.control(&req) {
            log!("M-LEDs konnten nicht gesetzt werden: {e:#}");
        }
    }

    /// `light`: Farbe, die ein Applet gerade für die Tastenbeleuchtung wünscht.
    fn apply_settings(&self, cfg: &Config, light: Option<[u8; 3]>) {
        if let Err(e) = self
            .g19
            .control(&control::lcd_brightness(cfg.anzeige.helligkeit))
        {
            log!("Helligkeit konnte nicht gesetzt werden: {e:#}");
        }
        self.apply_backlight(cfg, light, false);
    }

    /// Setzt die Tastenbeleuchtung: Wunsch eines Applets, sonst die
    /// eingestellte Farbe. `restore`: auch ohne eingestellte Farbe etwas
    /// setzen (nach einem Wunsch eines Applets), dann Weiß.
    fn apply_backlight(&self, cfg: &Config, light: Option<[u8; 3]>, restore: bool) {
        if !self.has_keys {
            return;
        }
        let colour = light
            .or(cfg.tastatur.effective_color())
            .or(restore.then_some([255, 255, 255]));
        if let Some([r, g, b]) = colour {
            if let Err(e) = self.g19.control(&control::key_backlight(r, g, b)) {
                log!("Tastenbeleuchtung konnte nicht gesetzt werden: {e:#}");
            }
        }
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        self.keys_stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.keys_thread.take() {
            let _ = t.join();
        }
    }
}

const G_KEYS: [Keys; 12] = [
    Keys::G1,
    Keys::G2,
    Keys::G3,
    Keys::G4,
    Keys::G5,
    Keys::G6,
    Keys::G7,
    Keys::G8,
    Keys::G9,
    Keys::G10,
    Keys::G11,
    Keys::G12,
];

/// Meldet G-Tasten an den Tasten-Helfer und wertet M1–M3 aus.
fn forward_gkeys(
    dev: &Device,
    server: Option<&KeyEventServer>,
    profile: &mut u8,
    pressed: Keys,
    released: Keys,
) {
    for (m, key) in [(1, Keys::M1), (2, Keys::M2), (3, Keys::M3)] {
        if pressed.contains(key) && *profile != m {
            *profile = m;
            dev.show_profile(m);
            if let Some(s) = server {
                s.send(KeyEvent::Profile(m));
            }
        }
    }
    let Some(server) = server else { return };
    for (i, key) in G_KEYS.iter().enumerate() {
        let n = i as u8 + 1;
        if pressed.contains(*key) {
            server.send(KeyEvent::Down {
                key: n,
                profile: *profile,
            });
        }
        if released.contains(*key) {
            server.send(KeyEvent::Up {
                key: n,
                profile: *profile,
            });
        }
    }
}

/// Läuft, bis `stop` gesetzt wird. Fehler führen nie zum Abbruch: Treiber
/// und Tastatur werden so lange neu gesucht, bis sie wieder da sind.
pub fn run_loop(fps: u32, stop: &AtomicBool) {
    let min_interval = Duration::from_secs(1) / fps.max(1);
    log("G19Screen-Dienst gestartet.");

    let mut config_file = ConfigFile::standard();
    if let Err(e) = config_file.create_if_missing() {
        log!("{e:#}");
    }
    let mut cfg = match config_file.load() {
        Ok(c) => c,
        Err(e) => {
            log!("{e:#}. Verwende Standardwerte.");
            Config::default()
        }
    };
    log!("Einstellungen: {}", config_file.path().display());
    let mut profile: u8 = 1;
    let key_server = match KeyEventServer::start() {
        Ok(s) => Some(s),
        Err(e) => {
            log!("Tastenereignisse können nicht weitergegeben werden: {e}");
            None
        }
    };
    // Rückmeldungen der Plugin-Applets (Tasten, Sichtbarkeit) an den Tasten-Helfer
    let plugin_tx = key_server.as_ref().map(KeyEventServer::sender);
    let notify = || -> Option<Notify> {
        let tx = plugin_tx.clone()?;
        Some(Box::new(move |id: &str, sig: Signal| {
            let plugin = id.to_string();
            let _ = tx.send(match sig {
                Signal::Key(key) => KeyEvent::PluginKey { plugin, key },
                Signal::Visible(visible) => KeyEvent::PluginVisible { plugin, visible },
            });
        }))
    };
    let mut host = applets::build_host(&cfg, applets::start_mode(&cfg), log, notify);
    let mut last_config_check = Instant::now();
    // Wünsche der Applets (Tastenbeleuchtung, nach vorn holen)
    let mut light: Option<[u8; 3]> = None;
    let mut next_signals = Instant::now();

    let mut device: Option<Device> = None;
    let mut reader: Option<SharedFrameReader> = None;
    let mut buf = FrameData::default();
    let mut desktop: Option<Frame> = None;
    let mut last_sent = Instant::now() - min_interval;
    let mut next_device_try = Instant::now();
    let mut next_driver_try = Instant::now();
    let mut warned_driver = false;
    let mut warned_usb = false;
    let mut frames: u64 = 0;
    let mut stats_since = Instant::now();

    while !stop.load(Ordering::Relaxed) {
        let now = Instant::now();

        // Einstellungen neu laden
        if now - last_config_check >= CONFIG_CHECK {
            last_config_check = now;
            if config_file.changed() {
                match config_file.load() {
                    Ok(new) => {
                        log!("Einstellungen neu geladen.");
                        if applets::needs_rebuild(&cfg, &new) {
                            // beim angezeigten Applet bleiben, wenn es noch da ist
                            let shown = host.current_id();
                            host = applets::build_host(&new, host.mode(), log, notify);
                            if let Some(id) = shown {
                                host.show(id);
                            }
                        }
                        cfg = new;
                        if let Some(d) = device.as_ref() {
                            d.apply_settings(&cfg, light);
                        }
                    }
                    Err(e) => log!("{e:#}. Die bisherigen Einstellungen bleiben aktiv."),
                }
            }
        }

        // Verbindung zum Treiber (nur für den Desktop nötig)
        if reader.is_none() && now >= next_driver_try {
            match SharedFrameReader::open() {
                Ok(r) => {
                    log!("Verbunden mit dem G19Screen-Treiber.");
                    reader = Some(r);
                    warned_driver = false;
                }
                Err(e) => {
                    if !warned_driver {
                        log!("Warte auf den G19Screen-Treiber ({e}) …");
                        warned_driver = true;
                    }
                    next_driver_try = now + RETRY;
                }
            }
        }

        // Verbindung zur Tastatur
        if device.is_none() {
            if now < next_device_try {
                std::thread::sleep(TICK);
                continue;
            }
            match Device::open() {
                Ok(d) => {
                    log!("G19 verbunden.");
                    d.apply_settings(&cfg, light);
                    d.show_profile(profile);
                    device = Some(d);
                    warned_usb = false;
                    // Inhalt sofort neu senden
                    last_sent = Instant::now() - min_interval;
                    host.invalidate();
                }
                Err(e) => {
                    if !warned_usb {
                        log!("Warte auf die G19: {e:#}");
                        warned_usb = true;
                    }
                    next_device_try = now + RETRY;
                    continue;
                }
            }
        }
        let Some(dev) = device.as_mut() else { continue };

        // Tasten
        let (pressed, released) = match dev.key_changes() {
            Ok(p) => p,
            Err(e) => {
                log!("Verbindung zur G19 verloren: {e}");
                device = None;
                continue;
            }
        };
        forward_gkeys(dev, key_server.as_ref(), &mut profile, pressed, released);
        let pressed = Keys(pressed.0 & Keys::L_MASK.0);
        let mut resend_desktop = false;
        if !pressed.is_empty() {
            match host.handle_keys(pressed) {
                HostEvent::ModeChanged(Mode::Desktop) => resend_desktop = true,
                HostEvent::OpenSettings => {
                    if let Some(s) = key_server.as_ref() {
                        s.send(KeyEvent::OpenSettings);
                    }
                }
                HostEvent::ModeChanged(Mode::Applets) | HostEvent::Redraw | HostEvent::None => {}
            }
        }

        // Wünsche der Applets
        if now >= next_signals {
            next_signals = now + SIGNALS;
            // Ein Applet, das nach vorn will, schaltet auf die Applets um;
            // der Rahmen zeichnet dann von selbst neu.
            let (wanted, _) = host.signals();
            if wanted != light {
                dev.apply_backlight(&cfg, wanted, light.is_some());
                light = wanted;
            }
        }

        // Bild bestimmen
        host.poll(Instant::now());
        let frame = match host.mode() {
            Mode::Applets => {
                let wait = host.time_until_due(Instant::now());
                if wait > Duration::ZERO {
                    std::thread::sleep(wait.min(TICK));
                    continue;
                }
                Some(host.render(chrono::Local::now()))
            }
            Mode::Desktop => {
                let mut fresh = false;
                if let Some(r) = reader.as_mut() {
                    fresh = r.wait_frame(&mut buf, TICK);
                    // Bildrate begrenzen: es wird immer das neueste Bild gesendet.
                    let elapsed = last_sent.elapsed();
                    if fresh && elapsed < min_interval {
                        std::thread::sleep(min_interval - elapsed);
                        let mut newer = FrameData::default();
                        if r.wait_frame(&mut newer, Duration::ZERO) {
                            buf = newer;
                        }
                    }
                } else {
                    std::thread::sleep(TICK);
                }
                if fresh {
                    match Frame::from_scaled(
                        &buf.pixels,
                        buf.width as usize,
                        buf.height as usize,
                        buf.width as usize * 4,
                        PixelFormat::Bgra8,
                    ) {
                        Ok(f) => desktop = Some(f),
                        Err(e) => log!("Bild {}×{} nicht verwendbar: {e}", buf.width, buf.height),
                    }
                }
                if fresh || resend_desktop {
                    desktop.clone()
                } else {
                    None
                }
            }
        };

        let Some(frame) = frame else { continue };
        if let Err(e) = dev.g19.send_frame(&frame) {
            log!("Verbindung zur G19 verloren: {e:#}");
            device = None;
            continue;
        }
        last_sent = Instant::now();
        frames += 1;

        // Statistik nur in der Konsole, damit die Logdatei des Dienstes klein bleibt.
        if crate::logging::is_console() && stats_since.elapsed() >= Duration::from_secs(10) {
            let fps = frames as f64 / stats_since.elapsed().as_secs_f64();
            log!("{fps:.1} Bilder/s, Modus {:?}", host.mode());
            frames = 0;
            stats_since = Instant::now();
        }
    }
}
