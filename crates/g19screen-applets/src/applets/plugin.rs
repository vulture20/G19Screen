// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Applet für ein Plugin: zeichnet den Bildschirm, den das Plugin über den
//! Tasten-Helfer in `%ProgramData%\G19Screen\plugins\<kennung>.json` ablegt,
//! und meldet Tasten und Sichtbarkeit zurück.

use std::{path::PathBuf, time::Duration, time::SystemTime};

use base64::Engine as _;
use chrono::{DateTime, Local};
use g19screen_plugin::{Align as PAlign, Element, Screen};

use crate::{
    applet::{Applet, AppletKey, Area, Signals},
    canvas::{Align, Canvas, Image, TextStyle, Weight},
    theme::{self, Color},
};

/// Rückmeldung an das Plugin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    /// Taste 0 hoch … 4 OK.
    Key(u8),
    Visible(bool),
}

/// Leitet Rückmeldungen weiter (im Dienst an den Tasten-Kanal).
pub type Notify = Box<dyn Fn(&str, Signal) + Send>;

pub struct PluginApplet {
    id: &'static str,
    name: String,
    file: PathBuf,
    notify: Option<Notify>,
    modified: Option<SystemTime>,
    state: State,
    /// Bildschirm fest gesetzt (Vorschau), Datei nicht lesen.
    fixed: bool,
    /// Stand der Datei, für den „zeigen“ schon beachtet wurde.
    focused: Option<SystemTime>,
}

/// So lange gilt eine Farbe der Tastenbeleuchtung ab dem Senden.
const BACKLIGHT_HOLD: Duration = Duration::from_secs(5);

enum State {
    Missing,
    Broken(String),
    Ready {
        screen: Screen,
        /// Bilder in Reihenfolge ihres Vorkommens, schon dekodiert.
        images: Vec<Option<Image>>,
    },
}

impl PluginApplet {
    /// `id` muss eine gültige Plugin-Kennung sein; `name` ist der Titel,
    /// solange das Plugin noch nichts geschickt hat.
    pub fn new(id: &str, name: &str, notify: Option<Notify>) -> Self {
        Self {
            id: Box::leak(id.to_string().into_boxed_str()),
            name: name.to_string(),
            file: g19screen_config::plugins::screen_file(id),
            notify,
            modified: None,
            state: State::Missing,
            fixed: false,
            focused: None,
        }
    }

    /// Für Tests und Vorschaubilder: Bildschirm direkt setzen.
    pub fn set_screen(&mut self, screen: Screen) {
        let images = decode_images(&screen.inhalt);
        self.state = State::Ready { screen, images };
        self.fixed = true;
    }

    /// Liest die Datei neu, wenn sie sich geändert hat.
    fn reload(&mut self) {
        if self.fixed {
            return;
        }
        let modified = std::fs::metadata(&self.file)
            .and_then(|m| m.modified())
            .ok();
        if modified == self.modified {
            return;
        }
        self.modified = modified;
        if modified.is_none() {
            self.state = State::Missing;
            return;
        }
        self.state = match std::fs::read_to_string(&self.file)
            .map_err(|e| e.to_string())
            .and_then(|t| serde_json::from_str::<Screen>(&t).map_err(|e| e.to_string()))
        {
            Ok(screen) => {
                let images = decode_images(&screen.inhalt);
                State::Ready { screen, images }
            }
            Err(e) => State::Broken(e),
        };
    }

    fn send(&self, s: Signal) {
        if let Some(n) = &self.notify {
            n(self.id, s);
        }
    }
}

fn decode_images(elements: &[Element]) -> Vec<Option<Image>> {
    let mut out = Vec::new();
    fn walk(els: &[Element], out: &mut Vec<Option<Image>>) {
        for e in els {
            match e {
                Element::Bild { png, .. } => out.push(
                    base64::engine::general_purpose::STANDARD
                        .decode(png.trim())
                        .ok()
                        .and_then(|b| Image::from_png(&b)),
                ),
                Element::Spalten { spalten } => {
                    for c in spalten {
                        walk(&c.inhalt, out);
                    }
                }
                _ => {}
            }
        }
    }
    walk(elements, &mut out);
    out
}

/// Farbe aus dem Protokoll.
pub fn parse_colour(c: Option<&str>, fallback: Color) -> Color {
    let Some(c) = c else { return fallback };
    match c {
        "text" => theme::TEXT,
        "grau" => theme::MUTED,
        "akzent" => theme::ACCENT,
        "akzent2" => theme::ACCENT2,
        "warnung" => theme::WARN,
        "heiss" => theme::HOT,
        _ => {
            if let Some(f) = c.strip_prefix("last:").and_then(|f| f.parse::<f32>().ok()) {
                return theme::load_color(f.clamp(0.0, 1.0));
            }
            let hex = c.strip_prefix('#').unwrap_or("");
            if hex.len() == 6 {
                if let Ok(v) = u32::from_str_radix(hex, 16) {
                    return Color::rgb((v >> 16) as u8, (v >> 8) as u8, v as u8);
                }
            }
            fallback
        }
    }
}

fn align(a: PAlign) -> Align {
    match a {
        PAlign::Links => Align::Left,
        PAlign::Mitte => Align::Center,
        PAlign::Rechts => Align::Right,
    }
}

/// Zeichnet Elemente untereinander und gibt die Höhe zurück.
fn layout(
    c: &mut Canvas,
    els: &[Element],
    a: Area,
    images: &[Option<Image>],
    next_image: &mut usize,
) -> f32 {
    let bottom = a.y + a.h;
    let mut y = a.y;
    for e in els {
        if y >= bottom {
            break;
        }
        match e {
            Element::Text {
                text,
                groesse,
                fett,
                farbe,
                ausrichtung,
            } => {
                let size = groesse.clamp(8.0, 96.0);
                let weight = if *fett {
                    Weight::SemiBold
                } else {
                    Weight::Regular
                };
                let t = c.ellipsize(text, size, weight, a.w);
                let al = align(*ausrichtung);
                let x = match al {
                    Align::Left => a.x,
                    Align::Center => a.x + a.w / 2.0,
                    Align::Right => a.x + a.w,
                };
                // Grundlinie: ca. 80 % der Schriftgröße unter der Oberkante
                c.text(
                    x,
                    y + size * 0.8,
                    &t,
                    TextStyle::new(size, weight, parse_colour(farbe.as_deref(), theme::TEXT))
                        .align(al),
                );
                y += size * 1.25;
            }
            Element::Wert { name, wert, farbe } => {
                let value_w = c.measure(wert, 16.0, Weight::SemiBold).min(a.w * 0.7);
                let n = c.ellipsize(name, 14.0, Weight::Regular, a.w - value_w - 8.0);
                c.text(
                    a.x,
                    y + 15.0,
                    &n,
                    TextStyle::new(14.0, Weight::Regular, theme::MUTED),
                );
                let v = c.ellipsize(wert, 16.0, Weight::SemiBold, a.w * 0.7);
                c.text(
                    a.x + a.w,
                    y + 15.0,
                    &v,
                    TextStyle::new(
                        16.0,
                        Weight::SemiBold,
                        parse_colour(farbe.as_deref(), theme::TEXT),
                    )
                    .align(Align::Right),
                );
                y += 24.0;
            }
            Element::Balken { anteil, farbe } => {
                let f = anteil.clamp(0.0, 1.0);
                let col = parse_colour(farbe.as_deref(), theme::ACCENT);
                c.bar(a.x, y + 2.0, a.w, 8.0, f, col, theme::TRACK);
                y += 16.0;
            }
            Element::Verlauf {
                werte,
                hoehe,
                farbe,
            } => {
                let h = hoehe.clamp(8.0, 200.0).min(bottom - y);
                c.rounded_rect(a.x, y, a.w, h, 3.0, theme::PANEL);
                let n = werte.len().clamp(1, 160);
                let col_w = a.w / n as f32;
                let start = werte.len().saturating_sub(n);
                for (i, v) in werte[start..].iter().enumerate() {
                    let f = v.clamp(0.0, 1.0);
                    let bh = (h - 4.0) * f;
                    if bh >= 1.0 {
                        let col = parse_colour(farbe.as_deref(), theme::load_color(f));
                        c.rounded_rect(
                            a.x + i as f32 * col_w + 0.5,
                            y + h - 2.0 - bh,
                            (col_w - 1.0).max(1.0),
                            bh,
                            1.0,
                            col,
                        );
                    }
                }
                y += h + 6.0;
            }
            Element::Bild {
                breite,
                hoehe,
                ausrichtung,
                ..
            } => {
                let img = images.get(*next_image).and_then(Option::as_ref);
                *next_image += 1;
                let (w, h) = (breite.clamp(1.0, a.w), hoehe.clamp(1.0, bottom - y));
                if let Some(img) = img {
                    let (iw, ih) = img.size();
                    let scale = (w / iw).min(h / ih);
                    let dw = iw * scale;
                    let x = match ausrichtung {
                        PAlign::Links => a.x,
                        PAlign::Mitte => a.x + (a.w - dw) / 2.0,
                        PAlign::Rechts => a.x + a.w - dw,
                    };
                    let (_, used_h) = c.image(img, x, y, w, h);
                    y += used_h + 6.0;
                    let _ = ih;
                } else {
                    c.rounded_rect(a.x, y, w, h, 4.0, theme::PANEL);
                    y += h + 6.0;
                }
            }
            Element::Abstand { hoehe } => y += hoehe.clamp(0.0, 240.0),
            Element::Spalten { spalten } => {
                let total: f32 = spalten.iter().map(|s| s.breite.max(0.0)).sum();
                let gap = 10.0;
                let usable = a.w - gap * (spalten.len().saturating_sub(1)) as f32;
                let mut x = a.x;
                let mut max_h: f32 = 0.0;
                for s in spalten {
                    let w = if total > 0.0 {
                        usable * s.breite.max(0.0) / total
                    } else {
                        0.0
                    };
                    let h = layout(
                        c,
                        &s.inhalt,
                        Area {
                            x,
                            y,
                            w,
                            h: bottom - y,
                        },
                        images,
                        next_image,
                    );
                    max_h = max_h.max(h);
                    x += w + gap;
                }
                y += max_h;
            }
        }
    }
    y - a.y
}

impl Applet for PluginApplet {
    fn id(&self) -> &'static str {
        self.id
    }

    fn title(&self) -> String {
        match &self.state {
            State::Ready { screen, .. } if !screen.titel.is_empty() => screen.titel.clone(),
            _ => self.name.clone(),
        }
    }

    fn interval(&self) -> Duration {
        Duration::from_millis(500)
    }

    fn update(&mut self) {
        self.reload();
    }

    fn draw(&mut self, c: &mut Canvas, a: Area, _now: DateTime<Local>) {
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
        match &self.state {
            State::Missing => center(
                c,
                &[
                    "Plugin startet …",
                    "Läuft der Tasten-Helfer? Fehler stehen",
                    "in agent.log.",
                ],
            ),
            State::Broken(e) => center(c, &["Plugin-Ausgabe fehlerhaft", e]),
            State::Ready { screen, images } => {
                let mut next = 0;
                layout(c, &screen.inhalt, a, images, &mut next);
            }
        }
    }

    fn on_key(&mut self, key: AppletKey) -> bool {
        let k = match key {
            AppletKey::Up => 0,
            AppletKey::Down => 1,
            AppletKey::Left => 2,
            AppletKey::Right => 3,
            AppletKey::Ok => 4,
        };
        self.send(Signal::Key(k));
        false
    }

    fn on_visible(&mut self, visible: bool) {
        self.send(Signal::Visible(visible));
    }

    fn signals(&mut self) -> Signals {
        self.reload();
        let State::Ready { screen, .. } = &self.state else {
            return Signals::default();
        };
        // Nur frisch gesendete Farben gelten, damit ein abgestürztes Plugin
        // die Beleuchtung nicht dauerhaft verstellt.
        let fresh = self
            .modified
            .and_then(|m| m.elapsed().ok())
            .is_some_and(|age| age < BACKLIGHT_HOLD);
        let backlight = if fresh {
            screen.beleuchtung.as_deref().and_then(backlight_colour)
        } else {
            None
        };
        let focus = screen.zeigen && self.modified.is_some() && self.focused != self.modified;
        if focus {
            self.focused = self.modified;
        }
        Signals { backlight, focus }
    }
}

/// Farbe für die Tastenbeleuchtung (Namen wie im Protokoll oder `#rrggbb`).
pub fn backlight_colour(c: &str) -> Option<[u8; 3]> {
    // Zwei verschiedene Ersatzfarben: unbekannte Angaben fallen auf.
    let a = parse_colour(Some(c), Color::rgb(1, 2, 3));
    let b = parse_colour(Some(c), Color::rgb(3, 2, 1));
    (a == b).then_some([a.r, a.g, a.b])
}

#[cfg(test)]
mod tests {
    use super::*;
    use g19screen_plugin::Column;
    use std::sync::{Arc, Mutex};

    #[test]
    fn backlight_colours() {
        assert_eq!(backlight_colour("#ff8000"), Some([255, 128, 0]));
        assert_eq!(
            backlight_colour("akzent"),
            Some([theme::ACCENT.r, theme::ACCENT.g, theme::ACCENT.b])
        );
        assert_eq!(backlight_colour("lila"), None);
    }

    #[test]
    fn signals_from_file() {
        let dir = std::env::temp_dir().join(format!("g19-signal-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("timer.json");
        let mut p = PluginApplet::new("timer", "Timer", None);
        p.file = file.clone();
        assert_eq!(p.signals(), Signals::default());
        std::fs::write(
            &file,
            r##"{"titel":"Timer","inhalt":[],"beleuchtung":"#ff0000","zeigen":true}"##,
        )
        .unwrap();
        let s = p.signals();
        assert_eq!(s.backlight, Some([255, 0, 0]));
        assert!(s.focus);
        // „zeigen“ nur einmal je Inhalt, die Farbe bleibt
        let s = p.signals();
        assert!(!s.focus);
        assert_eq!(s.backlight, Some([255, 0, 0]));
        // abgelaufene Farbe gilt nicht mehr
        p.modified = Some(SystemTime::now() - Duration::from_secs(10));
        p.state = State::Ready {
            screen: serde_json::from_str(r##"{"titel":"T","beleuchtung":"#ff0000"}"##).unwrap(),
            images: vec![],
        };
        let modified = p.modified;
        // reload sieht eine andere Zeit, daher Datei-Zeit nachstellen
        let f = std::fs::File::options().write(true).open(&file).unwrap();
        f.set_modified(modified.unwrap()).unwrap();
        assert_eq!(p.signals().backlight, None);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn colours() {
        assert_eq!(parse_colour(Some("akzent"), theme::TEXT), theme::ACCENT);
        assert_eq!(
            parse_colour(Some("#102030"), theme::TEXT),
            Color::rgb(0x10, 0x20, 0x30)
        );
        assert_eq!(parse_colour(Some("quatsch"), theme::MUTED), theme::MUTED);
        assert_eq!(parse_colour(None, theme::HOT), theme::HOT);
        assert_eq!(
            parse_colour(Some("last:0"), theme::TEXT),
            theme::load_color(0.0)
        );
    }

    #[test]
    fn keys_and_visibility_are_forwarded() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let s = seen.clone();
        let mut p = PluginApplet::new(
            "test-plugin",
            "Test",
            Some(Box::new(move |id, sig| {
                s.lock().unwrap().push((id.to_string(), sig))
            })),
        );
        p.on_visible(true);
        p.on_key(AppletKey::Ok);
        assert_eq!(
            *seen.lock().unwrap(),
            vec![
                ("test-plugin".to_string(), Signal::Visible(true)),
                ("test-plugin".to_string(), Signal::Key(4)),
            ]
        );
    }

    #[test]
    fn draws_all_elements() {
        // 1×1-PNG
        let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
        let mut p = PluginApplet::new("t", "T", None);
        p.set_screen(Screen {
            titel: "Titel".into(),
            inhalt: vec![
                Element::styled("Groß", 40.0, true, Some("akzent")),
                Element::value("Name", "Wert"),
                Element::bar(0.4, Some("last:0.4")),
                Element::Verlauf {
                    werte: vec![0.1, 0.9, 0.5],
                    hoehe: 30.0,
                    farbe: None,
                },
                Element::Spalten {
                    spalten: vec![
                        Column {
                            breite: 1.0,
                            inhalt: vec![Element::Bild {
                                png: png.into(),
                                breite: 40.0,
                                hoehe: 40.0,
                                ausrichtung: PAlign::Links,
                            }],
                        },
                        Column {
                            breite: 2.0,
                            inhalt: vec![Element::text("rechts")],
                        },
                    ],
                },
            ],
            ..Default::default()
        });
        assert_eq!(p.title(), "Titel");
        if let State::Ready { images, .. } = &p.state {
            assert!(images[0].is_some(), "PNG muss dekodiert werden");
        }
        p.draw(
            &mut Canvas::new(),
            Area {
                x: 12.0,
                y: 36.0,
                w: 296.0,
                h: 190.0,
            },
            Local::now(),
        );
    }
}
