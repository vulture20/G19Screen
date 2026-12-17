// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Seite „Updates“: sucht im Hintergrund nach einer neuen Version und
//! startet auf Wunsch den Installer.

use std::{
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc, Arc,
    },
    thread,
};

use eframe::egui::{self, RichText};
use g19screen_update::UpdateInfo;

use crate::{ACCENT, ERROR};

enum State {
    Idle,
    Checking(mpsc::Receiver<Result<UpdateInfo, String>>),
    Checked(UpdateInfo),
    Downloading {
        rx: mpsc::Receiver<Result<(), String>>,
        done: Arc<AtomicU64>,
        total: Arc<AtomicU64>,
    },
    Started,
    Failed(String),
}

enum Next {
    Check,
    Download(UpdateInfo),
}

pub struct Updater {
    state: State,
}

impl Default for Updater {
    fn default() -> Self {
        Self { state: State::Idle }
    }
}

impl Updater {
    fn start_check(&mut self, ctx: &egui::Context) {
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let _ = tx.send(g19screen_update::check().map_err(|e| format!("{e:#}")));
            ctx.request_repaint();
        });
        self.state = State::Checking(rx);
    }

    fn start_download(&mut self, info: UpdateInfo, ctx: &egui::Context) {
        let (tx, rx) = mpsc::channel();
        let done = Arc::new(AtomicU64::new(0));
        let total = Arc::new(AtomicU64::new(0));
        let (d, t, c) = (Arc::clone(&done), Arc::clone(&total), ctx.clone());
        thread::spawn(move || {
            let result = g19screen_update::download(&info, |a, b| {
                d.store(a, Ordering::Relaxed);
                t.store(b, Ordering::Relaxed);
                c.request_repaint();
            })
            .and_then(|path| g19screen_update::launch(&path))
            .map_err(|e| format!("{e:#}"));
            let _ = tx.send(result);
            c.request_repaint();
        });
        self.state = State::Downloading { rx, done, total };
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();

        // Ergebnisse der Hintergrund-Threads abholen
        match &self.state {
            State::Checking(rx) => {
                if let Ok(r) = rx.try_recv() {
                    self.state = match r {
                        Ok(info) => State::Checked(info),
                        Err(e) => State::Failed(e),
                    };
                }
            }
            State::Downloading { rx, .. } => {
                if let Ok(r) = rx.try_recv() {
                    self.state = match r {
                        Ok(()) => State::Started,
                        Err(e) => State::Failed(e),
                    };
                }
            }
            _ => {}
        }

        ui.heading("Updates");
        ui.add_space(4.0);
        ui.label(format!(
            "Installierte Version: {}",
            g19screen_update::current_version()
        ));
        ui.add_space(12.0);

        let mut action: Option<Next> = None;
        match &self.state {
            State::Idle => {
                if ui.button("Nach Updates suchen").clicked() {
                    action = Some(Next::Check);
                }
            }
            State::Checking(_) => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Frage GitHub nach der neuesten Version …");
                });
            }
            State::Checked(info) => {
                if info.is_newer() {
                    ui.label(
                        RichText::new(format!("Version {} ist verfügbar.", info.latest))
                            .color(ACCENT)
                            .strong(),
                    );
                    ui.hyperlink_to("Was ist neu? (Seite der Veröffentlichung)", &info.url);
                    ui.add_space(8.0);
                    if ui.button("Herunterladen und installieren").clicked() {
                        action = Some(Next::Download(info.clone()));
                    }
                    ui.weak(
                        "Der Installer fragt nach Administratorrechten, beendet G19Screen kurz \
                         und übernimmt alle Einstellungen.",
                    );
                } else {
                    ui.label(RichText::new("G19Screen ist aktuell.").color(ACCENT));
                    if ui.button("Erneut suchen").clicked() {
                        action = Some(Next::Check);
                    }
                }
            }
            State::Downloading { done, total, .. } => {
                let (d, t) = (done.load(Ordering::Relaxed), total.load(Ordering::Relaxed));
                let f = if t > 0 { d as f32 / t as f32 } else { 0.0 };
                ui.label("Lade den Installer herunter …");
                ui.add(egui::ProgressBar::new(f).show_percentage());
            }
            State::Started => {
                ui.label(RichText::new("Der Installer wurde gestartet.").color(ACCENT));
                ui.weak(
                    "Dieses Fenster schließt sich, damit der Installer die Dateien ersetzen kann.",
                );
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            State::Failed(e) => {
                ui.colored_label(ERROR, e);
                if ui.button("Erneut versuchen").clicked() {
                    action = Some(Next::Check);
                }
            }
        }
        match action {
            Some(Next::Check) => self.start_check(&ctx),
            Some(Next::Download(info)) => self.start_download(info, &ctx),
            None => {}
        }
    }
}
