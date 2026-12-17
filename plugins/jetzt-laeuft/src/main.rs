// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! G19Screen-Plugin „Jetzt läuft“: zeigt, was gerade in Windows abgespielt
//! wird (alle Programme, die sich in die Medientasten von Windows einklinken:
//! Spotify, Browser, Mediaplayer, VLC …), mit Cover und Fortschritt.
//!
//! Tasten: OK Pause/weiter, Links/Rechts voriger/nächster Titel,
//! Hoch/Runter zwischen mehreren Programmen wechseln.

#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod media;

use std::collections::HashMap;
use std::io::Cursor;
use std::time::Duration;

use base64::Engine as _;
use g19screen_plugin::{Align, Call, Column, Context, Element, Event, Key, Screen};

/// Zustand der Wiedergabe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Playing,
    Paused,
    Stopped,
}

/// Was ein Programm gerade abspielt.
#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    /// Kennung des Programms (AppUserModelID).
    pub app: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub status: Status,
    /// Position und Länge in Sekunden, falls das Programm sie meldet.
    pub position: Option<f64>,
    pub length: Option<f64>,
    /// Cover in den Originalbytes (JPEG, PNG oder BMP).
    pub cover: Option<Vec<u8>>,
}

/// Befehl an das Programm.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    PlayPause,
    Next,
    Previous,
}

/// Quelle der Wiedergabe-Informationen.
pub trait Player {
    /// Alle Programme mit Wiedergabe und der Index des aktuellen.
    fn sessions(&mut self) -> Result<(Vec<Track>, Option<usize>), String>;
    /// Befehl an das Programm mit der Kennung `app`.
    fn command(&mut self, app: &str, cmd: Command) -> Result<(), String>;
}

/// Lesbarer Name zur Kennung eines Programms.
fn app_name(id: &str) -> String {
    // „Firma.App_hash!App“ → „App“, „C:\…\vlc.exe“ → „vlc“
    let tail = id.rsplit('!').next().unwrap_or(id);
    let tail = tail.rsplit(['\\', '/']).next().unwrap_or(tail);
    let tail = tail.strip_suffix(".exe").unwrap_or(tail);
    let tail = tail.strip_suffix(".EXE").unwrap_or(tail);
    let lower = id.to_lowercase();
    let known = [
        ("spotify", "Spotify"),
        ("zunemusic", "Medienwiedergabe"),
        ("zunevideo", "Filme & TV"),
        ("msedge", "Microsoft Edge"),
        ("chrome", "Google Chrome"),
        ("firefox", "Firefox"),
        // Firefox meldet sich mit diesem Kürzel
        ("308046b0af4a39cb", "Firefox"),
        ("vlc", "VLC"),
        ("foobar2000", "foobar2000"),
        ("itunes", "iTunes"),
        ("applemusic", "Apple Music"),
        ("opera", "Opera"),
        ("brave", "Brave"),
    ];
    for (key, name) in known {
        if lower.contains(key) {
            return name.into();
        }
    }
    let last = tail.rsplit('.').next().unwrap_or(tail);
    if last.is_empty() {
        id.into()
    } else {
        last.into()
    }
}

/// „m:ss“ oder „h:mm:ss“.
fn clock(secs: f64) -> String {
    let s = secs.max(0.0).round() as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// Cover auf 120 × 120 verkleinern und als PNG in Base64 liefern.
fn cover_png(bytes: &[u8]) -> Option<String> {
    let img = image::load_from_memory(bytes).ok()?;
    let img = img.thumbnail(120, 120).to_rgb8();
    let mut out = Vec::new();
    img.write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
        .ok()?;
    Some(base64::engine::general_purpose::STANDARD.encode(out))
}

/// Bildschirm für einen Titel.
fn screen(t: &Track, cover: Option<&str>, index: usize, count: usize, controls: bool) -> Screen {
    let mut info = vec![Element::styled(
        if t.title.is_empty() {
            "Unbekannter Titel"
        } else {
            t.title.as_str()
        },
        17.0,
        true,
        None,
    )];
    if !t.artist.is_empty() {
        info.push(Element::styled(&t.artist, 15.0, false, Some("akzent")));
    }
    if !t.album.is_empty() {
        info.push(Element::styled(&t.album, 13.0, false, Some("grau")));
    }
    info.push(Element::space(6.0));
    let status = match t.status {
        Status::Playing => ("Läuft", "akzent2"),
        Status::Paused => ("Pausiert", "warnung"),
        Status::Stopped => ("Angehalten", "grau"),
    };
    info.push(Element::styled(status.0, 13.0, true, Some(status.1)));
    let source = if count > 1 {
        format!("{} ({}/{})", app_name(&t.app), index + 1, count)
    } else {
        app_name(&t.app)
    };
    info.push(Element::styled(source, 12.0, false, Some("grau")));

    let mut inhalt = vec![Element::space(4.0)];
    match cover {
        Some(png) => inhalt.push(Element::Spalten {
            spalten: vec![
                Column {
                    breite: 0.36,
                    inhalt: vec![Element::Bild {
                        png: png.into(),
                        breite: 104.0,
                        hoehe: 104.0,
                        ausrichtung: Align::Links,
                    }],
                },
                Column {
                    breite: 0.64,
                    inhalt: info,
                },
            ],
        }),
        None => inhalt.extend(info),
    }

    if let (Some(pos), Some(len)) = (t.position, t.length) {
        if len > 0.0 {
            inhalt.push(Element::space(10.0));
            inhalt.push(Element::bar(
                (pos / len).clamp(0.0, 1.0) as f32,
                Some("akzent"),
            ));
            inhalt.push(Element::Spalten {
                spalten: vec![
                    Column {
                        breite: 0.5,
                        inhalt: vec![Element::styled(clock(pos), 13.0, false, Some("grau"))],
                    },
                    Column {
                        breite: 0.5,
                        inhalt: vec![Element::styled(clock(len), 13.0, false, Some("grau"))
                            .align(Align::Rechts)],
                    },
                ],
            });
        }
    }
    if controls {
        inhalt.push(Element::space(4.0));
        inhalt.push(
            Element::styled("OK Pause · Links/Rechts Titel", 12.0, false, Some("grau"))
                .align(Align::Mitte),
        );
    }
    Screen {
        titel: "Jetzt läuft".into(),
        inhalt,
        ..Default::default()
    }
}

fn message(lines: &[&str]) -> Screen {
    let mut inhalt = vec![Element::space(60.0)];
    for (i, l) in lines.iter().enumerate() {
        inhalt.push(
            Element::styled(
                *l,
                if i == 0 { 16.0 } else { 13.0 },
                i == 0,
                (i > 0).then_some("grau"),
            )
            .align(Align::Mitte),
        );
    }
    Screen {
        titel: "Jetzt läuft".into(),
        inhalt,
        ..Default::default()
    }
}

struct State<P> {
    player: P,
    /// Gewähltes Programm (Kennung); `None` = das, was Windows als aktuell meldet.
    chosen: Option<String>,
    /// Cover je Titel, damit nicht jede Sekunde neu verkleinert wird.
    covers: HashMap<(String, String, String), Option<String>>,
    /// Zuletzt gesendeter Bildschirm.
    last: Option<Screen>,
}

impl<P: Player> State<P> {
    fn current(&mut self) -> Result<Option<(Vec<Track>, usize)>, String> {
        let (tracks, current) = self.player.sessions()?;
        if tracks.is_empty() {
            return Ok(None);
        }
        let index = self
            .chosen
            .as_ref()
            .and_then(|c| tracks.iter().position(|t| &t.app == c))
            .or(current)
            .unwrap_or(0);
        Ok(Some((tracks, index)))
    }

    fn refresh(&mut self, ctx: &mut Context) {
        let show_cover = ctx.flag("cover", true);
        let controls = ctx.flag("steuern", true);
        let screen = match self.current() {
            Err(e) => {
                eprintln!("{e}");
                message(&["Keine Verbindung zu Windows", &e])
            }
            Ok(None) => message(&["Keine Wiedergabe", "Starte Musik oder ein Video."]),
            Ok(Some((tracks, index))) => {
                let t = &tracks[index];
                let cover = if show_cover {
                    let key = (t.app.clone(), t.title.clone(), t.artist.clone());
                    if !self.covers.contains_key(&key) {
                        if self.covers.len() > 20 {
                            self.covers.clear();
                        }
                        let png = t.cover.as_deref().and_then(cover_png);
                        self.covers.insert(key.clone(), png);
                    }
                    self.covers.get(&key).cloned().flatten()
                } else {
                    None
                };
                screen(t, cover.as_deref(), index, tracks.len(), controls)
            }
        };
        if self.last.as_ref() != Some(&screen) {
            ctx.show(&screen);
            self.last = Some(screen);
        }
    }

    fn key(&mut self, ctx: &mut Context, key: Key) {
        if !ctx.flag("steuern", true) {
            return;
        }
        let Ok(Some((tracks, index))) = self.current() else {
            return;
        };
        let cmd = match key {
            Key::Ok => Some(Command::PlayPause),
            Key::Rechts => Some(Command::Next),
            Key::Links => Some(Command::Previous),
            Key::Hoch | Key::Runter => {
                let n = tracks.len();
                let next = if key == Key::Runter {
                    (index + 1) % n
                } else {
                    (index + n - 1) % n
                };
                self.chosen = Some(tracks[next].app.clone());
                None
            }
        };
        if let Some(cmd) = cmd {
            if let Err(e) = self.player.command(&tracks[index].app, cmd) {
                eprintln!("{e}");
            }
            // Programme melden den neuen Zustand mit kurzer Verzögerung.
            std::thread::sleep(Duration::from_millis(150));
        }
        self.refresh(ctx);
    }
}

/// Beispiel für `--beispiel` und Tests.
fn sample() -> (Track, Option<String>) {
    let mut img = image::RgbImage::new(120, 120);
    for (x, y, p) in img.enumerate_pixels_mut() {
        *p = image::Rgb([
            (40 + x) as u8,
            (60 + y / 2) as u8,
            (200 - (x + y) / 3) as u8,
        ]);
    }
    let mut bytes = Vec::new();
    img.write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
        .expect("PNG");
    let t = Track {
        app: "Spotify.exe".into(),
        title: "Nachtfahrt".into(),
        artist: "Die Beispiele".into(),
        album: "Probeaufnahmen".into(),
        status: Status::Playing,
        position: Some(127.0),
        length: Some(354.0),
        cover: Some(bytes),
    };
    let png = cover_png(t.cover.as_deref().unwrap_or_default());
    (t, png)
}

#[cfg(not(windows))]
struct Unsupported;

#[cfg(not(windows))]
impl Player for Unsupported {
    fn sessions(&mut self) -> Result<(Vec<Track>, Option<usize>), String> {
        Err("nur unter Windows verfügbar".into())
    }

    fn command(&mut self, _: &str, _: Command) -> Result<(), String> {
        Err("nur unter Windows verfügbar".into())
    }
}

fn main() {
    // `jetzt-laeuft --beispiel`: ein Bildschirm mit Beispieldaten.
    if std::env::args().any(|a| a == "--beispiel") {
        let (t, png) = sample();
        println!(
            "{}",
            serde_json::to_string(&screen(&t, png.as_deref(), 0, 1, true)).expect("JSON")
        );
        return;
    }
    #[cfg(windows)]
    let player = match media::Windows::new() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{e}");
            let mut ctx_screen = Some(message(&["Keine Verbindung zu Windows", &e]));
            g19screen_plugin::run(Duration::from_secs(60), move |ctx, _| {
                if let Some(s) = ctx_screen.take() {
                    ctx.show(&s);
                }
            });
            return;
        }
    };
    #[cfg(not(windows))]
    let player = Unsupported;
    let mut state = State {
        player,
        chosen: None,
        covers: HashMap::new(),
        last: None,
    };
    g19screen_plugin::run(Duration::from_secs(1), move |ctx, call| match call {
        Call::Event(Event::Start { .. }) => {
            state.last = None;
            state.refresh(ctx);
        }
        Call::Event(Event::Sichtbar { sichtbar: true }) => state.refresh(ctx),
        Call::Event(Event::Taste { taste }) => state.key(ctx, taste),
        Call::Event(_) => {}
        // Jede Sekunde, aber nur solange das Applet zu sehen ist; beim
        // Einblenden wird sofort abgefragt.
        Call::Tick => {
            if ctx.visible {
                state.refresh(ctx);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_names() {
        assert_eq!(app_name("Spotify.exe"), "Spotify");
        assert_eq!(
            app_name("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"),
            "Medienwiedergabe"
        );
        assert_eq!(app_name("308046B0AF4A39CB"), "Firefox");
        assert_eq!(app_name("MSEdge"), "Microsoft Edge");
        assert_eq!(app_name("C:\\Tools\\MusicBee.exe"), "MusicBee");
        assert_eq!(app_name("Contoso.Player_abc!App"), "App");
    }

    #[test]
    fn clocks() {
        assert_eq!(clock(0.0), "0:00");
        assert_eq!(clock(127.4), "2:07");
        assert_eq!(clock(3725.0), "1:02:05");
        assert_eq!(clock(-3.0), "0:00");
    }

    #[test]
    fn sample_screen() {
        let (t, png) = sample();
        assert!(png.is_some(), "Cover lässt sich umwandeln");
        let s = screen(&t, png.as_deref(), 1, 2, true);
        let json = serde_json::to_string(&s).unwrap();
        assert!(json.contains("Nachtfahrt"));
        assert!(json.contains("Spotify (2/2)"));
        assert!(json.contains("2:07") && json.contains("5:54"));
        let back: Screen = serde_json::from_str(&json).unwrap();
        assert_eq!(back, s);
    }

    struct Fake {
        tracks: Vec<Track>,
        commands: Vec<(String, Command)>,
    }

    impl Player for Fake {
        fn sessions(&mut self) -> Result<(Vec<Track>, Option<usize>), String> {
            Ok((self.tracks.clone(), Some(0)))
        }

        fn command(&mut self, app: &str, cmd: Command) -> Result<(), String> {
            self.commands.push((app.into(), cmd));
            Ok(())
        }
    }

    #[test]
    fn keys_switch_and_control() {
        let (a, _) = sample();
        let mut b = a.clone();
        b.app = "vlc.exe".into();
        let mut state = State {
            player: Fake {
                tracks: vec![a, b],
                commands: vec![],
            },
            chosen: None,
            covers: HashMap::new(),
            last: None,
        };
        let mut ctx = Context::default();
        state.key(&mut ctx, Key::Runter);
        assert_eq!(state.chosen.as_deref(), Some("vlc.exe"));
        state.key(&mut ctx, Key::Ok);
        state.key(&mut ctx, Key::Rechts);
        assert_eq!(
            state.player.commands,
            vec![
                ("vlc.exe".to_string(), Command::PlayPause),
                ("vlc.exe".to_string(), Command::Next)
            ]
        );
        let last = serde_json::to_string(state.last.as_ref().unwrap()).unwrap();
        assert!(last.contains("VLC (2/2)"));
    }
}
