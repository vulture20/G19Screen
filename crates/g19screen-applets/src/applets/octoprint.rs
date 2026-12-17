// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Applet „OctoPrint“: Zustand, Fortschritt, Restzeit und Temperaturen des
//! 3D-Druckers über die REST-API von OctoPrint (`/api/job`, `/api/printer`).
//!
//! Abgefragt wird in einem eigenen Thread und nur, solange das Applet zu
//! sehen ist. So bremst ein langsamer oder ausgeschalteter Drucker nie das
//! Display.

use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use chrono::{DateTime, Local, TimeDelta};
use g19screen_config::AppletSettings;
use serde::Deserialize;

use super::de_number;
use crate::{
    applet::{Applet, Area},
    canvas::{Align, Canvas, TextStyle, Weight},
    theme::{self, Color},
};

pub const ID: &str = "octoprint";

/// Zugangsdaten und Abfrageabstand.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// z. B. `http://octopi.local`, ohne `/api`.
    pub url: String,
    pub api_key: String,
    pub interval: Duration,
    /// Zertifikat bei https:// prüfen (aus für selbst signierte).
    pub verify_certificate: bool,
}

impl Settings {
    pub fn from_applet(s: &AppletSettings) -> Self {
        Self {
            url: s.text("adresse").trim().trim_end_matches('/').to_string(),
            api_key: s.text("api_schluessel").trim().to_string(),
            interval: Duration::from_secs(s.number("intervall").clamp(2, 300) as u64),
            verify_certificate: !s.bool("zertifikat_ignorieren"),
        }
    }
}

/// Was der Drucker gerade macht.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PrinterStatus {
    /// Zustand laut OctoPrint, z. B. „Printing“, „Operational“, „Offline“.
    pub state: String,
    pub file: Option<String>,
    /// Fortschritt 0–100.
    pub progress: Option<f32>,
    /// Sekunden seit Druckbeginn.
    pub elapsed: Option<u64>,
    /// geschätzte Restsekunden.
    pub left: Option<u64>,
    /// (Ist, Soll) in °C.
    pub tool: Option<(f32, f32)>,
    pub bed: Option<(f32, f32)>,
}

/// Ergebnis der letzten Abfrage.
#[derive(Debug, Clone, PartialEq)]
pub enum Reading {
    /// Noch nichts abgefragt.
    Waiting,
    /// Adresse oder Schlüssel fehlen in den Einstellungen.
    NotConfigured,
    Ok(PrinterStatus),
    Error(String),
}

/// Quelle für Druckerdaten (austauschbar für Tests und Vorschaubilder).
pub trait PrinterSource: Send + 'static {
    fn fetch(&mut self, settings: &Settings) -> Result<PrinterStatus, String>;
}

pub struct OctoPrint {
    settings: Settings,
    reading: Arc<Mutex<Reading>>,
    visible: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl OctoPrint {
    pub fn new(settings: Settings, source: impl PrinterSource) -> Self {
        let configured = !settings.url.is_empty() && !settings.api_key.is_empty();
        let reading = Arc::new(Mutex::new(if configured {
            Reading::Waiting
        } else {
            Reading::NotConfigured
        }));
        let visible = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let worker = configured.then(|| {
            let (s, r, v, st) = (
                settings.clone(),
                reading.clone(),
                visible.clone(),
                stop.clone(),
            );
            thread::Builder::new()
                .name("octoprint".into())
                .spawn(move || poll(source, s, r, v, st))
                .expect("Thread starten")
        });
        Self {
            settings,
            reading,
            visible,
            stop,
            worker,
        }
    }

    pub fn with_settings(s: &AppletSettings) -> Self {
        Self::new(Settings::from_applet(s), HttpSource::new())
    }

    fn reading(&self) -> Reading {
        self.reading
            .lock()
            .map(|r| r.clone())
            .unwrap_or(Reading::Waiting)
    }
}

impl Drop for OctoPrint {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(w) = self.worker.take() {
            // höchstens eine laufende Abfrage abwarten (Zeitlimit 5 s)
            let _ = w.join();
        }
    }
}

/// Abfrageschleife: fragt ab, solange das Applet sichtbar ist, und sofort,
/// wenn es sichtbar wird.
fn poll(
    mut source: impl PrinterSource,
    settings: Settings,
    reading: Arc<Mutex<Reading>>,
    visible: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
) {
    let mut last: Option<Instant> = None;
    let mut was_visible = false;
    while !stop.load(Ordering::Relaxed) {
        let vis = visible.load(Ordering::Relaxed);
        let due = vis && (!was_visible || last.is_none_or(|t| t.elapsed() >= settings.interval));
        was_visible = vis;
        if due {
            last = Some(Instant::now());
            let r = match source.fetch(&settings) {
                Ok(s) => Reading::Ok(s),
                Err(e) => Reading::Error(e),
            };
            if let Ok(mut slot) = reading.lock() {
                *slot = r;
            }
        }
        thread::sleep(Duration::from_millis(200));
    }
}

/// Echte Abfrage über HTTP oder HTTPS.
#[derive(Default)]
pub struct HttpSource {
    /// Client, passend zur Zertifikatsprüfung erzeugt.
    agent: Option<(bool, ureq::Agent)>,
}

impl HttpSource {
    pub fn new() -> Self {
        Self::default()
    }

    fn agent(&mut self, verify: bool) -> &ureq::Agent {
        if self.agent.as_ref().is_none_or(|(v, _)| *v != verify) {
            let agent = g19screen_update::http_agent(g19screen_update::HttpOptions {
                status_as_error: false,
                verify_certificates: verify,
                timeout: Some(Duration::from_secs(5)),
            });
            self.agent = Some((verify, agent));
        }
        &self.agent.as_ref().expect("gerade gesetzt").1
    }

    fn get(&mut self, s: &Settings, path: &str) -> Result<(u16, String), String> {
        let mut resp = self
            .agent(s.verify_certificate)
            .get(format!("{}{path}", s.url))
            .header("X-Api-Key", &s.api_key)
            .call()
            .map_err(|e| match e {
                ureq::Error::Timeout(_) => "Keine Antwort (Zeitüberschreitung)".to_string(),
                ureq::Error::HostNotFound => "Adresse nicht gefunden".to_string(),
                e if e.to_string().contains("certificate") => {
                    "Zertifikat ungültig (selbst signiert? Siehe Einstellungen)".to_string()
                }
                ureq::Error::Io(e) if e.kind() == std::io::ErrorKind::ConnectionRefused => {
                    "Verbindung abgelehnt".to_string()
                }
                e => format!("Nicht erreichbar: {e}"),
            })?;
        let status = resp.status().as_u16();
        let body = resp
            .body_mut()
            .read_to_string()
            .map_err(|e| format!("Antwort unlesbar: {e}"))?;
        Ok((status, body))
    }
}

impl PrinterSource for HttpSource {
    fn fetch(&mut self, s: &Settings) -> Result<PrinterStatus, String> {
        if !s.url.starts_with("http://") && !s.url.starts_with("https://") {
            return Err("Adresse muss mit http:// oder https:// beginnen".into());
        }
        let (code, body) = self.get(s, "/api/job")?;
        match code {
            200 => {}
            401 | 403 => return Err("API-Schlüssel wird abgelehnt".into()),
            404 => return Err("Kein OctoPrint unter dieser Adresse".into()),
            c => return Err(format!("OctoPrint meldet Fehler {c}")),
        }
        let mut status = parse_job(&body)?;
        // 409: Drucker nicht verbunden, dann gibt es keine Temperaturen
        if let Ok((200, body)) = self.get(s, "/api/printer?exclude=sd,state") {
            if let Ok((tool, bed)) = parse_temps(&body) {
                status.tool = tool;
                status.bed = bed;
            }
        }
        Ok(status)
    }
}

#[derive(Deserialize)]
struct JobResponse {
    #[serde(default)]
    state: String,
    #[serde(default)]
    job: Job,
    #[serde(default)]
    progress: Progress,
}

#[derive(Deserialize, Default)]
struct Job {
    #[serde(default)]
    file: JobFile,
}

#[derive(Deserialize, Default)]
struct JobFile {
    name: Option<String>,
    display: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Progress {
    completion: Option<f64>,
    print_time: Option<f64>,
    print_time_left: Option<f64>,
}

pub fn parse_job(body: &str) -> Result<PrinterStatus, String> {
    let r: JobResponse =
        serde_json::from_str(body).map_err(|e| format!("Unerwartete Antwort: {e}"))?;
    let secs = |v: Option<f64>| v.filter(|v| *v >= 0.0).map(|v| v as u64);
    Ok(PrinterStatus {
        state: r.state,
        file: r.job.file.display.or(r.job.file.name),
        progress: r.progress.completion.map(|c| c.clamp(0.0, 100.0) as f32),
        elapsed: secs(r.progress.print_time),
        left: secs(r.progress.print_time_left),
        tool: None,
        bed: None,
    })
}

#[derive(Deserialize)]
struct PrinterResponse {
    #[serde(default)]
    temperature: std::collections::BTreeMap<String, Temp>,
}

#[derive(Deserialize)]
struct Temp {
    actual: Option<f64>,
    target: Option<f64>,
}

type TempPair = Option<(f32, f32)>;

pub fn parse_temps(body: &str) -> Result<(TempPair, TempPair), String> {
    let r: PrinterResponse = serde_json::from_str(body).map_err(|e| e.to_string())?;
    let get = |k: &str| {
        r.temperature
            .get(k)
            .and_then(|t| Some((t.actual? as f32, t.target.unwrap_or(0.0) as f32)))
    };
    Ok((get("tool0"), get("bed")))
}

/// Dauer kurz, z. B. „1:05 h“ oder „12 min“.
pub fn format_duration(secs: u64) -> String {
    let (h, m) = (secs / 3600, secs / 60 % 60);
    if h > 0 {
        format!("{h}:{m:02} h")
    } else {
        format!("{m} min")
    }
}

/// Deutscher Zustand und Farbe für den Punkt davor.
fn state_label(state: &str) -> (String, Color) {
    let s = state.to_lowercase();
    if s.starts_with("printing") {
        ("Druckt".into(), theme::ACCENT)
    } else if s.starts_with("pausing") || s.starts_with("paused") {
        ("Pausiert".into(), theme::WARN)
    } else if s.starts_with("cancelling") {
        ("Wird abgebrochen".into(), theme::WARN)
    } else if s.starts_with("finishing") {
        ("Schließt ab".into(), theme::ACCENT)
    } else if s.starts_with("operational") {
        ("Bereit".into(), theme::ACCENT2)
    } else if s.starts_with("offline") || s.starts_with("closed") {
        ("Drucker getrennt".into(), theme::MUTED)
    } else if s.starts_with("error") {
        ("Fehler".into(), theme::HOT)
    } else if s.is_empty() {
        ("Unbekannt".into(), theme::MUTED)
    } else {
        (state.to_string(), theme::MUTED)
    }
}

fn temp_text(t: (f32, f32)) -> String {
    if t.1 > 0.0 {
        format!(
            "{} / {} °C",
            de_number(f64::from(t.0), 0),
            de_number(f64::from(t.1), 0)
        )
    } else {
        format!("{} °C", de_number(f64::from(t.0), 0))
    }
}

impl Applet for OctoPrint {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> String {
        "OctoPrint".into()
    }

    fn interval(&self) -> Duration {
        Duration::from_secs(1)
    }

    fn on_visible(&mut self, visible: bool) {
        self.visible.store(visible, Ordering::Relaxed);
    }

    fn draw(&mut self, c: &mut Canvas, a: Area, now: DateTime<Local>) {
        // Falls der Rahmen on_visible nicht gemeldet hat (erstes Applet)
        self.visible.store(true, Ordering::Relaxed);
        let center = |c: &mut Canvas, lines: &[&str]| {
            let mut y = a.y + a.h / 2.0 - 10.0 * (lines.len() as f32 - 1.0);
            for (i, l) in lines.iter().enumerate() {
                let style = if i == 0 {
                    TextStyle::new(16.0, Weight::SemiBold, theme::TEXT)
                } else {
                    TextStyle::new(13.0, Weight::Regular, theme::MUTED)
                };
                let text = c.ellipsize(l, style.size, style.weight, a.w);
                c.text(a.x + a.w / 2.0, y, &text, style.align(Align::Center));
                y += 22.0;
            }
        };
        let s = match self.reading() {
            Reading::Waiting => return center(c, &["Verbinde …", &self.settings.url]),
            Reading::NotConfigured => {
                return center(
                    c,
                    &[
                        "Noch nicht eingerichtet",
                        "Adresse und API-Schlüssel in den",
                        "Applet-Einstellungen eintragen",
                    ],
                )
            }
            Reading::Error(e) => return center(c, &["Keine Verbindung", &e, &self.settings.url]),
            Reading::Ok(s) => s,
        };

        let label = TextStyle::new(14.0, Weight::Regular, theme::MUTED);
        let right = a.x + a.w;

        // Zustand
        let mut y = a.y + 14.0;
        let (state, color) = state_label(&s.state);
        c.circle(a.x + 5.0, y - 5.0, 5.0, color);
        c.text(
            a.x + 18.0,
            y,
            &state,
            TextStyle::new(15.0, Weight::SemiBold, theme::TEXT),
        );

        // Datei
        y += 24.0;
        let file = s.file.as_deref().unwrap_or("keine Datei gewählt");
        let file = c.ellipsize(file, 14.0, Weight::Regular, a.w);
        c.text(a.x, y, &file, label);

        // Fortschritt
        y += 40.0;
        let progress = s.progress.unwrap_or(0.0);
        c.text(
            a.x,
            y,
            &s.progress.map_or("–".into(), |p| {
                format!("{} %", de_number(f64::from(p), 0))
            }),
            TextStyle::new(32.0, Weight::SemiBold, theme::TEXT),
        );
        if let Some(left) = s.left.filter(|_| s.progress.is_some_and(|p| p < 100.0)) {
            let end = now + TimeDelta::seconds(left as i64);
            c.text(
                right,
                y - 18.0,
                &format!("noch {}", format_duration(left)),
                TextStyle::new(14.0, Weight::Regular, theme::TEXT).align(Align::Right),
            );
            c.text(
                right,
                y,
                &format!("fertig um {}", end.format("%H:%M")),
                label.align(Align::Right),
            );
        } else if let Some(el) = s.elapsed {
            c.text(
                right,
                y,
                &format!("seit {}", format_duration(el)),
                label.align(Align::Right),
            );
        }
        y += 12.0;
        c.bar(
            a.x,
            y,
            a.w,
            10.0,
            progress / 100.0,
            theme::ACCENT,
            theme::TRACK,
        );

        // Temperaturen
        y += 38.0;
        let value = TextStyle::new(16.0, Weight::SemiBold, theme::TEXT).align(Align::Right);
        for (name, t) in [("Düse", s.tool), ("Bett", s.bed)] {
            c.text(a.x, y, name, label);
            c.text(right, y, &t.map_or("–".into(), temp_text), value);
            y += 26.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_is_parsed() {
        let s = parse_job(
            r#"{"job":{"file":{"name":"benchy.gcode","display":"Benchy.gcode"}},
                "progress":{"completion":42.5,"printTime":600,"printTimeLeft":900},
                "state":"Printing"}"#,
        )
        .unwrap();
        assert_eq!(s.state, "Printing");
        assert_eq!(s.file.as_deref(), Some("Benchy.gcode"));
        assert_eq!(s.progress, Some(42.5));
        assert_eq!((s.elapsed, s.left), (Some(600), Some(900)));

        let idle = parse_job(
            r#"{"job":{"file":{"name":null}},"progress":{"completion":null,"printTime":null,"printTimeLeft":null},"state":"Operational"}"#,
        )
        .unwrap();
        assert_eq!(idle.file, None);
        assert_eq!(idle.progress, None);
    }

    #[test]
    fn temps_are_parsed() {
        let (tool, bed) = parse_temps(
            r#"{"temperature":{"tool0":{"actual":214.8,"target":215.0,"offset":0},
                "bed":{"actual":59.9,"target":60.0,"offset":0}}}"#,
        )
        .unwrap();
        assert_eq!(tool, Some((214.8, 215.0)));
        assert_eq!(bed, Some((59.9, 60.0)));
        assert_eq!(temp_text((20.4, 0.0)), "20 °C");
    }

    #[test]
    fn durations() {
        assert_eq!(format_duration(65 * 60), "1:05 h");
        assert_eq!(format_duration(12 * 60 + 5), "12 min");
    }

    #[test]
    fn address_needs_scheme() {
        let s = Settings {
            url: "octopi.local".into(),
            api_key: "x".into(),
            interval: Duration::from_secs(5),
            verify_certificate: true,
        };
        assert!(HttpSource::new()
            .fetch(&s)
            .unwrap_err()
            .contains("https://"));
    }

    struct Fake;
    impl PrinterSource for Fake {
        fn fetch(&mut self, _: &Settings) -> Result<PrinterStatus, String> {
            Ok(PrinterStatus {
                state: "Printing".into(),
                ..PrinterStatus::default()
            })
        }
    }

    #[test]
    fn polls_only_when_visible_and_stops() {
        let s = Settings {
            url: "http://x".into(),
            api_key: "k".into(),
            interval: Duration::from_secs(60),
            verify_certificate: true,
        };
        let mut o = OctoPrint::new(s.clone(), Fake);
        thread::sleep(Duration::from_millis(300));
        assert_eq!(o.reading(), Reading::Waiting);
        o.on_visible(true);
        let start = Instant::now();
        while o.reading() == Reading::Waiting && start.elapsed() < Duration::from_secs(3) {
            thread::sleep(Duration::from_millis(50));
        }
        assert!(matches!(o.reading(), Reading::Ok(_)));
        drop(o); // darf nicht hängen

        let none = OctoPrint::new(
            Settings {
                url: String::new(),
                ..s
            },
            Fake,
        );
        assert_eq!(none.reading(), Reading::NotConfigured);
    }

    /// Mini-Server, der auf jede Anfrage mit `status` und `body` antwortet
    /// und die Pfade samt API-Schlüssel mitschreibt.
    fn server(status: u16, body: &'static str) -> (String, Arc<Mutex<Vec<String>>>) {
        use std::io::{BufRead, BufReader, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                let path = line.split_whitespace().nth(1).unwrap_or("").to_string();
                let mut key = String::new();
                loop {
                    let mut h = String::new();
                    if reader.read_line(&mut h).unwrap() == 0 || h == "\r\n" {
                        break;
                    }
                    if let Some(v) = h.to_lowercase().strip_prefix("x-api-key:") {
                        key = v.trim().to_string();
                    }
                }
                log.lock().unwrap().push(format!("{path} {key}"));
                let mut s = stream;
                let _ = write!(
                    s,
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        (url, seen)
    }

    #[test]
    fn http_fetch_against_local_server() {
        let (url, seen) = server(
            200,
            r#"{"job":{"file":{"name":"a.gcode"}},"progress":{"completion":10},"state":"Printing"}"#,
        );
        let s = Settings {
            url,
            api_key: "geheim".into(),
            interval: Duration::from_secs(5),
            verify_certificate: true,
        };
        let st = HttpSource::new().fetch(&s).unwrap();
        assert_eq!(st.progress, Some(10.0));
        let seen = seen.lock().unwrap();
        assert_eq!(seen[0], "/api/job geheim");

        let (url, _) = server(403, "{}");
        let err = HttpSource::new()
            .fetch(&Settings { url, ..s.clone() })
            .unwrap_err();
        assert!(err.contains("API-Schlüssel"), "{err}");

        let err = HttpSource::new()
            .fetch(&Settings {
                url: "http://127.0.0.1:9".into(),
                ..s
            })
            .unwrap_err();
        assert!(!err.is_empty());
    }
}
