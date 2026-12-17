// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! G19Screen-Plugin „Netzwerk“: Empfangen und Senden eines Adapters mit
//! Verlauf der letzten Minute, Ping an ein Ziel, lokale und auf Wunsch
//! öffentliche IP-Adresse.
//!
//! OK wechselt den Verlauf zwischen Empfangen und Senden.

#![cfg_attr(windows, windows_subsystem = "windows")]

mod ping;

use std::collections::VecDeque;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use g19screen_plugin::{Align, Call, Column, Context, Element, Event, Key, Screen};
use sysinfo::Networks;

/// Länge des Verlaufs in Sekunden.
const HISTORY: usize = 60;

/// Öffentliche IP so oft abfragen.
const PUBLIC_IP_EVERY: Duration = Duration::from_secs(600);

/// Ping so oft senden.
const PING_EVERY: Duration = Duration::from_secs(2);

/// Durchsatz lesbar: `bits` = Bit/s statt Byte/s.
fn rate(bytes_per_sec: f64, bits: bool) -> String {
    let (v, units) = if bits {
        (bytes_per_sec * 8.0, ["Bit/s", "kBit/s", "MBit/s", "GBit/s"])
    } else {
        (bytes_per_sec, ["B/s", "kB/s", "MB/s", "GB/s"])
    };
    let mut v = v.max(0.0);
    let mut i = 0;
    while v >= 1000.0 && i < units.len() - 1 {
        v /= 1000.0;
        i += 1;
    }
    let text = if i == 0 || v >= 100.0 {
        format!("{v:.0}")
    } else {
        format!("{v:.1}").replace('.', ",")
    };
    format!("{text} {}", units[i])
}

/// Werte auf 0 … 1 bezogen auf das Maximum (mindestens `floor`).
fn scale(values: &VecDeque<f64>, floor: f64) -> Vec<f32> {
    let max = values.iter().copied().fold(floor, f64::max);
    let mut out: Vec<f32> = values.iter().map(|v| (v / max) as f32).collect();
    // Links mit Nullen auffüllen, damit der Verlauf von rechts wächst.
    while out.len() < HISTORY {
        out.insert(0, 0.0);
    }
    out
}

/// Ping-Ergebnis als Text und Farbe.
fn ping_text(p: &Option<Result<u32, String>>) -> (String, String) {
    match p {
        None => ("…".into(), "grau".into()),
        Some(Ok(ms)) => (
            format!("{ms} ms"),
            format!("last:{:.2}", (*ms as f32 / 150.0).min(1.0)),
        ),
        Some(Err(e)) => (e.clone(), "warnung".into()),
    }
}

/// Was der Bildschirm zeigt.
#[derive(Debug, Clone, Default)]
struct View {
    adapter: String,
    rx: f64,
    tx: f64,
    rx_history: VecDeque<f64>,
    tx_history: VecDeque<f64>,
    show_tx: bool,
    bits: bool,
    ping_target: String,
    ping: Option<Result<u32, String>>,
    local_ip: Option<String>,
    public_ip: Option<Result<String, String>>,
}

fn screen(v: &View) -> Screen {
    let big = |label: &str, value: String, colour: &str, active: bool| Column {
        breite: 0.5,
        inhalt: vec![
            Element::styled(
                label,
                12.0,
                active,
                Some(if active { colour } else { "grau" }),
            ),
            Element::styled(value, 20.0, true, Some(colour)),
        ],
    };
    let (history, colour) = if v.show_tx {
        (&v.tx_history, "akzent2")
    } else {
        (&v.rx_history, "akzent")
    };
    // Untergrenze 10 kB/s, damit Grundrauschen nicht den Verlauf füllt.
    let graph = scale(history, 10_000.0);
    let peak = history.iter().copied().fold(0.0, f64::max);
    let mut inhalt = vec![
        Element::Spalten {
            spalten: vec![
                big("Empfangen", rate(v.rx, v.bits), "akzent", !v.show_tx),
                big("Senden", rate(v.tx, v.bits), "akzent2", v.show_tx),
            ],
        },
        Element::space(4.0),
        Element::Verlauf {
            werte: graph,
            hoehe: 54.0,
            farbe: Some(colour.into()),
        },
        Element::styled(
            format!("Spitze der letzten Minute: {}", rate(peak, v.bits)),
            11.0,
            false,
            Some("grau"),
        )
        .align(Align::Rechts),
        Element::space(4.0),
    ];
    if !v.ping_target.is_empty() {
        let (text, colour) = ping_text(&v.ping);
        inhalt.push(Element::Wert {
            name: format!("Ping {}", v.ping_target),
            wert: text,
            farbe: Some(colour),
        });
    }
    inhalt.push(Element::value(
        "Lokale IP",
        v.local_ip.clone().unwrap_or_else(|| "–".into()),
    ));
    if let Some(p) = &v.public_ip {
        inhalt.push(match p {
            Ok(ip) => Element::value("Öffentliche IP", ip.clone()),
            Err(e) => Element::Wert {
                name: "Öffentliche IP".into(),
                wert: e.clone(),
                farbe: Some("warnung".into()),
            },
        });
    }
    Screen {
        titel: if v.adapter.is_empty() {
            "Netzwerk".into()
        } else {
            format!("Netzwerk · {}", v.adapter)
        },
        inhalt,
        ..Default::default()
    }
}

/// Bevorzugte IP: IPv4 vor IPv6, keine Link-local-Adressen.
fn pick_ip(addrs: &[IpAddr]) -> Option<String> {
    let usable = |a: &&IpAddr| match a {
        IpAddr::V4(v) => !v.is_loopback() && !v.is_link_local() && !v.is_unspecified(),
        IpAddr::V6(v) => {
            !v.is_loopback() && !v.is_unspecified() && (v.segments()[0] & 0xffc0) != 0xfe80
        }
    };
    addrs
        .iter()
        .filter(usable)
        .find(|a| a.is_ipv4())
        .or_else(|| addrs.iter().find(usable))
        .map(|a| a.to_string())
}

/// Ergebnisse der Hintergrund-Threads.
#[derive(Default)]
struct Shared {
    ping_target: String,
    ping: Option<Result<u32, String>>,
    want_public: bool,
    public_ip: Option<Result<String, String>>,
}

fn public_ip() -> Result<String, String> {
    let agent = g19screen_update::http_agent(g19screen_update::HttpOptions {
        timeout: Some(Duration::from_secs(10)),
        ..Default::default()
    });
    let text = agent
        .get("https://api.ipify.org")
        .call()
        .map_err(|_| "nicht erreichbar".to_string())?
        .body_mut()
        .read_to_string()
        .map_err(|_| "Antwort unlesbar".to_string())?;
    let ip: IpAddr = text.trim().parse().map_err(|_| "Antwort unlesbar")?;
    Ok(ip.to_string())
}

/// Startet die Threads für Ping und öffentliche IP.
fn start_workers(shared: Arc<Mutex<Shared>>) {
    let s = shared.clone();
    std::thread::spawn(move || loop {
        let target = s.lock().map(|g| g.ping_target.clone()).unwrap_or_default();
        if !target.is_empty() {
            let r = ping::ping(&target, Duration::from_secs(1));
            if let Ok(mut g) = s.lock() {
                if g.ping_target == target {
                    g.ping = Some(r);
                }
            }
        }
        std::thread::sleep(PING_EVERY);
    });
    std::thread::spawn(move || {
        let mut last: Option<Instant> = None;
        loop {
            let want = shared.lock().map(|g| g.want_public).unwrap_or(false);
            if want && last.is_none_or(|t| t.elapsed() >= PUBLIC_IP_EVERY) {
                let r = public_ip();
                // Bei Fehlern nach einer Minute erneut versuchen.
                last = Some(if r.is_ok() {
                    Instant::now()
                } else {
                    Instant::now() - PUBLIC_IP_EVERY + Duration::from_secs(60)
                });
                if let Ok(mut g) = shared.lock() {
                    g.public_ip = Some(r);
                }
            } else if !want {
                last = None;
                if let Ok(mut g) = shared.lock() {
                    g.public_ip = None;
                }
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    });
}

struct State {
    networks: Networks,
    view: View,
    last_sample: Instant,
    shared: Arc<Mutex<Shared>>,
}

impl State {
    /// Liest den Durchsatz und schiebt ihn in den Verlauf.
    fn sample(&mut self, wanted: &str) {
        self.networks.refresh(true);
        let secs = self.last_sample.elapsed().as_secs_f64().max(0.2);
        self.last_sample = Instant::now();
        let wanted = wanted.trim().to_lowercase();
        let chosen = self
            .networks
            .iter()
            .filter(|(name, _)| {
                wanted.is_empty() || name.to_string_lossy().to_lowercase() == wanted
            })
            .max_by_key(|(_, d)| d.total_received() + d.total_transmitted());
        let (name, rx, tx, ip) = match chosen {
            Some((name, d)) => {
                let addrs: Vec<IpAddr> = d.ip_networks().iter().map(|n| n.addr).collect();
                (
                    name.to_string_lossy().into_owned(),
                    d.received() as f64 / secs,
                    d.transmitted() as f64 / secs,
                    pick_ip(&addrs),
                )
            }
            None => (
                if wanted.is_empty() {
                    String::new()
                } else {
                    format!("{wanted}?")
                },
                0.0,
                0.0,
                None,
            ),
        };
        let v = &mut self.view;
        if v.adapter != name {
            v.rx_history.clear();
            v.tx_history.clear();
        }
        v.adapter = name;
        v.rx = rx;
        v.tx = tx;
        v.local_ip = ip;
        for (h, x) in [(&mut v.rx_history, rx), (&mut v.tx_history, tx)] {
            h.push_back(x);
            while h.len() > HISTORY {
                h.pop_front();
            }
        }
    }

    fn apply_settings(&mut self, ctx: &Context) {
        self.view.bits = ctx.text("einheit", "bit") != "byte";
        let target = ctx.text("ping_ziel", "1.1.1.1").trim().to_string();
        let public = ctx.flag("oeffentliche_ip", false);
        self.view.ping_target = target.clone();
        if let Ok(mut g) = self.shared.lock() {
            if g.ping_target != target {
                g.ping = None;
            }
            g.ping_target = target;
            g.want_public = public;
        }
    }

    fn show(&mut self, ctx: &mut Context) {
        if let Ok(g) = self.shared.lock() {
            self.view.ping = g.ping.clone();
            self.view.public_ip = g.public_ip.clone();
        }
        ctx.show(&screen(&self.view));
    }
}

/// Beispiel für `--beispiel` und Tests.
fn sample_view() -> View {
    let rx: VecDeque<f64> = (0..HISTORY)
        .map(|i| {
            let t = i as f64;
            1.2e6 + 9e5 * (t / 6.0).sin() + if (20..32).contains(&i) { 4.5e6 } else { 0.0 }
        })
        .collect();
    let tx: VecDeque<f64> = rx.iter().map(|v| v / 8.0).collect();
    View {
        adapter: "Ethernet".into(),
        rx: *rx.back().unwrap_or(&0.0),
        tx: *tx.back().unwrap_or(&0.0),
        rx_history: rx,
        tx_history: tx,
        show_tx: false,
        bits: true,
        ping_target: "1.1.1.1".into(),
        ping: Some(Ok(14)),
        local_ip: Some("192.168.178.24".into()),
        public_ip: Some(Ok("203.0.113.42".into())),
    }
}

fn main() {
    if std::env::args().any(|a| a == "--beispiel") {
        println!(
            "{}",
            serde_json::to_string(&screen(&sample_view())).expect("JSON")
        );
        return;
    }
    let shared = Arc::new(Mutex::new(Shared::default()));
    start_workers(shared.clone());
    let mut state = State {
        networks: match Networks::new_with_refreshed_list() {
            Ok(n) => n,
            Err(e) => {
                eprintln!("Netzwerkadapter nicht lesbar: {e}");
                return;
            }
        },
        view: View::default(),
        last_sample: Instant::now(),
        shared,
    };
    let mut next = Instant::now();
    g19screen_plugin::run(Duration::from_millis(250), move |ctx, call| {
        match call {
            Call::Event(Event::Start { .. }) => {
                state.apply_settings(ctx);
                state.sample(&ctx.text("adapter", ""));
                state.show(ctx);
            }
            Call::Event(Event::Sichtbar { sichtbar: true }) => state.show(ctx),
            Call::Event(Event::Taste { taste: Key::Ok }) => {
                state.view.show_tx = !state.view.show_tx;
                state.show(ctx);
            }
            Call::Event(_) | Call::Tick => {}
        }
        // Jede Sekunde messen, auch unsichtbar, damit der Verlauf beim
        // Einblenden gefüllt ist; anzeigen nur, wenn sichtbar.
        if Instant::now() >= next {
            next = Instant::now() + Duration::from_secs(1);
            state.sample(&ctx.text("adapter", ""));
            if ctx.visible {
                state.show(ctx);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rates() {
        assert_eq!(rate(0.0, true), "0 Bit/s");
        assert_eq!(rate(125.0, true), "1,0 kBit/s");
        assert_eq!(rate(1_500_000.0, true), "12,0 MBit/s");
        assert_eq!(rate(1_500_000.0, false), "1,5 MB/s");
        assert_eq!(rate(250_000_000.0, false), "250 MB/s");
        assert_eq!(rate(999.0, false), "999 B/s");
    }

    #[test]
    fn scaling_pads_left() {
        let v: VecDeque<f64> = [0.0, 50.0, 100.0].into_iter().collect();
        let s = scale(&v, 10.0);
        assert_eq!(s.len(), HISTORY);
        assert_eq!(&s[HISTORY - 3..], &[0.0, 0.5, 1.0]);
        // Untergrenze: kleine Werte füllen den Verlauf nicht.
        let s = scale(&v, 1000.0);
        assert_eq!(s[HISTORY - 1], 0.1);
    }

    #[test]
    fn ip_choice() {
        let a: Vec<IpAddr> = ["fe80::1", "2001:db8::5", "192.168.1.2"]
            .iter()
            .map(|s| s.parse().unwrap())
            .collect();
        assert_eq!(pick_ip(&a).as_deref(), Some("192.168.1.2"));
        let a: Vec<IpAddr> = ["fe80::1", "2001:db8::5"]
            .iter()
            .map(|s| s.parse().unwrap())
            .collect();
        assert_eq!(pick_ip(&a).as_deref(), Some("2001:db8::5"));
        let a: Vec<IpAddr> = ["169.254.3.4"].iter().map(|s| s.parse().unwrap()).collect();
        assert_eq!(pick_ip(&a), None);
    }

    #[test]
    fn sample_screen() {
        let s = screen(&sample_view());
        let json = serde_json::to_string(&s).unwrap();
        assert!(json.contains("Netzwerk · Ethernet"));
        assert!(json.contains("14 ms"));
        assert!(json.contains("203.0.113.42"));
        let back: Screen = serde_json::from_str(&json).unwrap();
        assert_eq!(back, s);
    }

    #[test]
    fn ping_localhost() {
        // Unter Unix per TCP-Verbindungsaufbau; „abgelehnt“ zählt als Antwort.
        let r = ping::ping("127.0.0.1", Duration::from_secs(1));
        assert!(r.is_ok(), "{r:?}");
        let r = ping::ping("gibt-es-nicht.invalid", Duration::from_secs(1));
        assert!(r.is_err());
    }
}
