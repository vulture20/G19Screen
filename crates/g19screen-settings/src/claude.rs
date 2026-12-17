// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Anmeldung bei Claude für das Applet „Claude-Nutzung“.
//!
//! Wie bei `claude login`: Der Browser öffnet die Anmeldeseite von Claude,
//! danach zeigt Claude einen Code, den man hier einfügt. Die Tokens landen
//! nur im eigenen Benutzerprofil (`%LOCALAPPDATA%\G19Screen`), nie in der
//! für alle lesbaren `config.toml`.

use std::sync::mpsc::{channel, Receiver};

use eframe::egui::{self, RichText};
use g19screen_claude::{self as claude, Login, Source};

use crate::{open, ACCENT, ERROR};

pub use claude::APPLET;

#[derive(Default)]
pub struct ClaudeLogin {
    source: Option<Source>,
    login: Option<Login>,
    code: String,
    busy: Option<Receiver<Result<(), String>>>,
    message: Option<(bool, String)>,
}

impl ClaudeLogin {
    /// Liest den Stand beim nächsten Anzeigen neu.
    pub fn refresh(&mut self) {
        self.source = None;
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        if let Some(rx) = &self.busy {
            match rx.try_recv() {
                Ok(result) => {
                    self.busy = None;
                    self.source = None;
                    match result {
                        Ok(()) => {
                            self.login = None;
                            self.code.clear();
                            self.message = Some((
                                true,
                                "Angemeldet. Die Nutzung erscheint in wenigen Sekunden auf dem G19."
                                    .into(),
                            ));
                        }
                        Err(e) => self.message = Some((false, e)),
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(200));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.busy = None,
            }
        }
        let source = self.source.get_or_insert_with(claude::source).clone();

        ui.separator();
        ui.strong("Anmeldung bei Claude");
        match source {
            Source::Own => {
                ui.colored_label(ACCENT, "G19Screen ist bei Claude angemeldet.");
            }
            Source::ClaudeCode => {
                ui.label(
                    "Benutzt die Anmeldung von Claude Code. Eine eigene Anmeldung \
                     funktioniert auch, wenn Claude Code nicht läuft.",
                );
            }
            Source::None => {
                ui.label(
                    "Nicht angemeldet. Melde dich mit deinem Claude-Konto (Pro oder Max) an, \
                     damit das Applet die Nutzung anzeigen kann.",
                );
            }
        }

        let busy = self.busy.is_some();
        ui.horizontal(|ui| {
            let label = if source == Source::Own {
                "Neu anmelden"
            } else {
                "Bei Claude anmelden"
            };
            if ui.add_enabled(!busy, egui::Button::new(label)).clicked() {
                match Login::start() {
                    Ok(login) => {
                        open(&login.url);
                        self.login = Some(login);
                        self.code.clear();
                        self.message = None;
                    }
                    Err(e) => self.message = Some((false, format!("{e:#}"))),
                }
            }
            if source == Source::Own
                && ui
                    .add_enabled(!busy, egui::Button::new("Abmelden"))
                    .clicked()
            {
                self.login = None;
                self.source = None;
                self.message = match claude::logout() {
                    Ok(()) => Some((true, "Abgemeldet.".into())),
                    Err(e) => Some((false, format!("{e:#}"))),
                };
            }
        });

        if let Some(login) = &self.login {
            ui.weak(
                "Im Browser anmelden und „Autorisieren“ wählen. Den angezeigten Code \
                 kopieren und hier einfügen:",
            );
            ui.horizontal(|ui| {
                let edit = ui.add_enabled(
                    !busy,
                    egui::TextEdit::singleline(&mut self.code)
                        .hint_text("Code aus dem Browser")
                        .desired_width(240.0),
                );
                let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let confirm = ui.add_enabled(
                    !busy && !self.code.trim().is_empty(),
                    egui::Button::new(RichText::new("Bestätigen").strong()),
                );
                if (confirm.clicked() || enter) && !busy && !self.code.trim().is_empty() {
                    let (tx, rx) = channel();
                    let login = login.clone();
                    let code = self.code.clone();
                    let ctx = ui.ctx().clone();
                    std::thread::spawn(move || {
                        let r = login
                            .finish(&code)
                            .map(|_| ())
                            .map_err(|e| format!("{e:#}"));
                        let _ = tx.send(r);
                        ctx.request_repaint();
                    });
                    self.busy = Some(rx);
                    self.message = None;
                }
                if busy {
                    ui.spinner();
                }
            });
            if ui.small_button("Seite erneut öffnen").clicked() {
                open(&login.url);
            }
        }

        if let Some((ok, text)) = &self.message {
            ui.colored_label(if *ok { ACCENT } else { ERROR }, text);
        }
        ui.weak(
            "Die Anmeldung gilt nur für dein Windows-Konto und wirkt sofort, ohne „Speichern“.",
        );
    }
}
