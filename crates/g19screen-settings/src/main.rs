// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! `g19screen-settings`: Einstellungsfenster für G19Screen.
//!
//! Bearbeitet `%ProgramData%\G19Screen\config.toml` (Belegung der G-Tasten,
//! Anzeige, Applets), sucht nach Updates und zeigt Lizenzen und Credits.
//! Dienst und Tasten-Helfer übernehmen Änderungen nach dem Speichern von
//! selbst.

#![cfg_attr(windows, windows_subsystem = "windows")]

mod claude;
mod model;
mod pages;
mod update;

use eframe::egui::{self, Color32, RichText};
use g19screen_config::ConfigFile;
use model::Model;

const ICON: &[u8] = include_bytes!("icon-256.png");
pub const TITLE: &str = "G19Screen – Einstellungen";

pub const ACCENT: Color32 = Color32::from_rgb(0x34, 0xd3, 0xc0);
pub const ERROR: Color32 = Color32::from_rgb(0xf5, 0x5b, 0x5b);

fn main() -> eframe::Result {
    #[cfg(windows)]
    let _instance = match single_instance() {
        Some(guard) => guard,
        None => return Ok(()),
    };

    let icon = image::load_from_memory(ICON).ok().map(|img| {
        let img = img.to_rgba8();
        egui::IconData {
            width: img.width(),
            height: img.height(),
            rgba: img.into_raw(),
        }
    });
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(TITLE)
        .with_inner_size([720.0, 620.0])
        .with_min_inner_size([620.0, 480.0]);
    if let Some(icon) = icon {
        viewport = viewport.with_icon(icon);
    }
    eframe::run_native(
        "G19Screen-Einstellungen",
        eframe::NativeOptions {
            viewport,
            ..Default::default()
        },
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}

/// Läuft schon ein Fenster, wird es nach vorn geholt und `None` geliefert.
#[cfg(windows)]
fn single_instance() -> Option<windows::Win32::Foundation::HANDLE> {
    use windows::{
        core::{w, HSTRING, PCWSTR},
        Win32::{
            Foundation::{GetLastError, ERROR_ALREADY_EXISTS},
            System::Threading::CreateMutexW,
            UI::WindowsAndMessaging::{FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE},
        },
    };
    // SAFETY: gültiger, statischer Name.
    let mutex = unsafe { CreateMutexW(None, false, w!("Local\\G19ScreenSettings")) }.ok()?;
    // SAFETY: direkt nach CreateMutexW gelesen.
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        // SAFETY: Fenstertitel ist gültig.
        if let Ok(hwnd) = unsafe { FindWindowW(PCWSTR::null(), &HSTRING::from(TITLE)) } {
            // SAFETY: Handle stammt von FindWindowW.
            unsafe {
                let _ = ShowWindow(hwnd, SW_RESTORE);
                let _ = SetForegroundWindow(hwnd);
            }
        }
        return None;
    }
    Some(mutex)
}

/// Öffnet eine Webseite oder Datei mit dem zugehörigen Programm.
///
/// Unter Windows per `ShellExecuteW` statt über `explorer.exe`: Explorer
/// verwirft lange Adressen mit `&` und `%` (wie die Anmeldeseite von Claude)
/// und öffnet dann nur den Ordner „Dokumente“.
pub fn open(target: &str) {
    #[cfg(windows)]
    {
        use windows::{
            core::{w, HSTRING, PCWSTR},
            Win32::{
                Foundation::HWND,
                UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
            },
        };
        let target = HSTRING::from(target);
        // SAFETY: alle Zeichenketten leben bis zum Ende des Aufrufs.
        unsafe {
            ShellExecuteW(
                HWND::default(),
                w!("open"),
                &target,
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );
        }
    }
    #[cfg(not(windows))]
    let _ = std::process::Command::new("xdg-open").arg(target).spawn();
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Keys,
    Display,
    Applets,
    Updates,
    Info,
}

pub enum Status {
    None,
    Ok(String),
    Error(String),
}

pub struct App {
    pub file: ConfigFile,
    pub model: Model,
    pub saved: Model,
    pub tab: Tab,
    pub profile: u8,
    /// G-Taste, für die gerade ein Kürzel aufgenommen wird.
    pub recording: Option<usize>,
    pub status: Status,
    pub updater: update::Updater,
    /// Ausgewähltes Applet in „Hinzufügen“.
    pub add_choice: Option<&'static str>,
    /// Applet, dessen Einstellungen gerade offen sind.
    pub applet_dialog: Option<&'static str>,
    /// Anmeldung für das Applet „Claude-Nutzung“.
    pub claude: claude::ClaudeLogin,
    /// Fenster beim Start einmal in den Vordergrund geholt.
    focused: bool,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        cc.egui_ctx.set_theme(egui::Theme::Dark);
        cc.egui_ctx.all_styles_mut(|style| {
            style.spacing.item_spacing = egui::vec2(10.0, 8.0);
            style.spacing.button_padding = egui::vec2(10.0, 4.0);
            for (text_style, size) in [
                (egui::TextStyle::Body, 15.0),
                (egui::TextStyle::Button, 15.0),
                (egui::TextStyle::Small, 12.0),
                (egui::TextStyle::Heading, 22.0),
            ] {
                if let Some(font) = style.text_styles.get_mut(&text_style) {
                    font.size = size;
                }
            }
        });

        let mut file = ConfigFile::standard();
        let (model, status) = match file.load() {
            Ok(cfg) => (Model::from_config(&cfg), Status::None),
            Err(e) => (
                Model::default(),
                Status::Error(format!(
                    "{e:#}\nEs werden Standardwerte angezeigt. Speichern ersetzt die fehlerhaften Werte."
                )),
            ),
        };
        // Aus der Benachrichtigung „Update verfügbar“ gestartet
        let show_updates = std::env::args().skip(1).any(|a| a == "--updates");
        let mut updater = update::Updater::default();
        if show_updates {
            updater.start_check(&cc.egui_ctx);
        }
        Self {
            file,
            saved: model.clone(),
            model,
            tab: if show_updates {
                Tab::Updates
            } else {
                Tab::Keys
            },
            profile: 1,
            recording: None,
            status,
            updater,
            add_choice: None,
            applet_dialog: None,
            claude: claude::ClaudeLogin::default(),
            focused: false,
        }
    }

    fn save(&mut self) {
        match self.model.to_config() {
            Ok(cfg) => match self.file.save(&cfg) {
                Ok(()) => {
                    self.saved = self.model.clone();
                    self.status = Status::Ok(
                        "Gespeichert. G19Screen übernimmt die Änderungen in wenigen Sekunden."
                            .into(),
                    );
                }
                Err(e) => self.status = Status::Error(format!("{e:#}")),
            },
            Err(e) => self.status = Status::Error(e),
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if !self.focused {
            // per G19-Menütaste gestartet: nicht hinter dem aktiven Fenster öffnen
            self.focused = true;
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        egui::Panel::top("tabs").show(ui, |ui| {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                for (tab, name) in [
                    (Tab::Keys, "G-Tasten"),
                    (Tab::Display, "Anzeige"),
                    (Tab::Applets, "Applets"),
                    (Tab::Updates, "Updates"),
                    (Tab::Info, "Info"),
                ] {
                    ui.selectable_value(&mut self.tab, tab, RichText::new(name).size(16.0));
                }
            });
            ui.add_space(6.0);
        });

        let editing = matches!(self.tab, Tab::Keys | Tab::Display | Tab::Applets);
        if editing {
            let dirty = self.model != self.saved;
            egui::Panel::bottom("actions").show(ui, |ui| {
                ui.add_space(8.0);
                match &self.status {
                    Status::None => {}
                    Status::Ok(t) => {
                        ui.colored_label(ACCENT, t);
                    }
                    Status::Error(t) => {
                        ui.colored_label(ERROR, t);
                    }
                }
                ui.horizontal(|ui| {
                    ui.weak(self.file.path().display().to_string());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add_enabled(
                                dirty,
                                egui::Button::new(RichText::new("Speichern").strong()),
                            )
                            .clicked()
                        {
                            self.save();
                        }
                        if ui
                            .add_enabled(dirty, egui::Button::new("Verwerfen"))
                            .clicked()
                        {
                            self.model = self.saved.clone();
                            self.recording = None;
                            self.status = Status::None;
                        }
                    });
                });
                ui.add_space(8.0);
            });
        }

        egui::CentralPanel::default().show(ui, |ui| {
            ui.add_space(8.0);
            if self.tab == Tab::Keys {
                // hat einen eigenen Scrollbereich für die Tastenliste
                pages::keys(self, ui);
                return;
            }
            egui::ScrollArea::vertical()
                .id_salt(("seite", self.tab as u8))
                .auto_shrink([false, false])
                .show(ui, |ui| match self.tab {
                    Tab::Keys => {}
                    Tab::Display => pages::display(self, ui),
                    Tab::Applets => pages::applets(self, ui),
                    Tab::Updates => {
                        self.updater.ui(ui);
                        update::automatic(self, ui);
                    }
                    Tab::Info => pages::info(ui),
                });
        });
        if self.tab == Tab::Applets {
            let ctx = ui.ctx().clone();
            pages::applet_settings(self, &ctx);
        }
    }
}
