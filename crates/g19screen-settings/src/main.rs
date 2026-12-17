// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! `g19screen-settings`: Einstellungsfenster für G19Screen.
//!
//! Bearbeitet `%ProgramData%\G19Screen\config.toml`: Belegung der G-Tasten
//! (drei Profile M1–M3), Helligkeit, Startansicht, Tastenbeleuchtung und
//! Applets. Dienst und Tasten-Helfer übernehmen Änderungen nach dem
//! Speichern von selbst.

#![cfg_attr(windows, windows_subsystem = "windows")]

mod model;

use eframe::egui::{self, Color32, RichText};
use g19screen_config::ConfigFile;
use model::{ActionKind, Model, APPLETS};

const ICON: &[u8] = include_bytes!("icon-256.png");

fn main() -> eframe::Result {
    let icon = image::load_from_memory(ICON).ok().map(|img| {
        let img = img.to_rgba8();
        egui::IconData {
            width: img.width(),
            height: img.height(),
            rgba: img.into_raw(),
        }
    });
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("G19Screen – Einstellungen")
        .with_inner_size([640.0, 600.0])
        .with_min_inner_size([560.0, 480.0]);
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Keys,
    Display,
    Applets,
}

enum Status {
    None,
    Ok(String),
    Error(String),
}

struct App {
    file: ConfigFile,
    model: Model,
    saved: Model,
    tab: Tab,
    profile: u8,
    /// G-Taste, für die gerade ein Kürzel aufgenommen wird.
    recording: Option<usize>,
    status: Status,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        cc.egui_ctx.set_visuals(egui::Visuals::dark());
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
        Self {
            file,
            saved: model.clone(),
            model,
            tab: Tab::Keys,
            profile: 1,
            recording: None,
            status,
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

    fn keys_tab(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Profil:");
            for m in 1..=3u8 {
                ui.selectable_value(
                    &mut self.profile,
                    m,
                    RichText::new(format!("M{m}")).strong(),
                );
            }
            ui.add_space(8.0);
            ui.weak("Mit M1, M2 und M3 an der Tastatur wechselst du zwischen drei Belegungen.");
        });
        ui.add_space(8.0);

        // Kürzel aufnehmen
        if let Some(i) = self.recording {
            let captured = ui.input(|input| {
                input.events.iter().find_map(|ev| match ev {
                    egui::Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } => model::shortcut_from_egui(*key, *modifiers),
                    _ => None,
                })
            });
            if let Some(s) = captured {
                self.model.profile_mut(self.profile)[i].shortcut = s;
                self.recording = None;
            }
        }

        let profile = self.profile;
        egui::ScrollArea::vertical().show(ui, |ui| {
            egui::Grid::new("keys")
                .num_columns(3)
                .spacing([10.0, 8.0])
                .min_col_width(40.0)
                .show(ui, |ui| {
                    for i in 0..12 {
                        let recording = self.recording == Some(i);
                        let entry = &mut self.model.profile_mut(profile)[i];
                        ui.label(RichText::new(format!("G{}", i + 1)).strong());
                        egui::ComboBox::from_id_salt(("kind", profile, i))
                            .width(150.0)
                            .selected_text(entry.kind.label())
                            .show_ui(ui, |ui| {
                                for k in ActionKind::ALL {
                                    ui.selectable_value(&mut entry.kind, k, k.label());
                                }
                            });
                        ui.horizontal(|ui| match entry.kind {
                            ActionKind::None => {
                                ui.weak("nicht belegt");
                            }
                            ActionKind::Shortcut => {
                                let valid = entry.shortcut.trim().is_empty()
                                    || entry.shortcut.parse::<g19screen_config::Shortcut>().is_ok();
                                let mut edit = egui::TextEdit::singleline(&mut entry.shortcut)
                                    .hint_text("z. B. Strg+Umschalt+M")
                                    .desired_width(200.0);
                                if !valid {
                                    edit = edit.text_color(Color32::from_rgb(0xf5, 0x5b, 0x5b));
                                }
                                ui.add(edit).on_hover_text(model::SHORTCUT_HELP);
                                if recording {
                                    if ui.button("Abbrechen").clicked() {
                                        self.recording = None;
                                    }
                                    ui.label(
                                        RichText::new("Kombination drücken …")
                                            .color(Color32::from_rgb(0x34, 0xd3, 0xc0)),
                                    );
                                } else if ui.button("Aufnehmen").clicked() {
                                    self.recording = Some(i);
                                }
                            }
                            ActionKind::Text => {
                                ui.add(
                                    egui::TextEdit::singleline(&mut entry.text)
                                        .hint_text("Text, der eingetippt wird")
                                        .desired_width(330.0),
                                );
                            }
                            ActionKind::Launch => {
                                ui.add(
                                    egui::TextEdit::singleline(&mut entry.target)
                                        .hint_text("Programm, Datei oder https://…")
                                        .desired_width(200.0),
                                );
                                #[cfg(windows)]
                                if ui.button("…").on_hover_text("Datei auswählen").clicked() {
                                    if let Some(p) = rfd::FileDialog::new().pick_file() {
                                        entry.target = p.display().to_string();
                                    }
                                }
                                ui.add(
                                    egui::TextEdit::singleline(&mut entry.args)
                                        .hint_text("Argumente (optional)")
                                        .desired_width(110.0),
                                );
                            }
                        });
                        ui.end_row();
                    }
                });
        });
    }

    fn display_tab(&mut self, ui: &mut egui::Ui) {
        let m = &mut self.model;
        egui::Grid::new("display")
            .num_columns(2)
            .spacing([16.0, 14.0])
            .show(ui, |ui| {
                ui.label("Helligkeit");
                ui.add(egui::Slider::new(&mut m.brightness, 0..=100).suffix(" %"));
                ui.end_row();

                ui.label("Nach dem Start zeigen");
                ui.horizontal(|ui| {
                    ui.radio_value(&mut m.start_applets, false, "Desktop");
                    ui.radio_value(&mut m.start_applets, true, "Applets");
                });
                ui.end_row();

                ui.label("Tastenbeleuchtung");
                ui.horizontal(|ui| {
                    ui.checkbox(&mut m.backlight_on, "festlegen");
                    ui.add_enabled_ui(m.backlight_on, |ui| {
                        ui.color_edit_button_srgb(&mut m.backlight);
                    });
                });
                ui.end_row();
            });
        ui.add_space(12.0);
        ui.weak(
            "Auf dem Desktop ändern die Tasten Oben/Unten neben dem Display die Helligkeit \
             sofort; der Wert hier gilt nach jedem Start. Ohne „festlegen“ bleibt die \
             Tastenbeleuchtung, wie sie ist.",
        );
    }

    fn applets_tab(&mut self, ui: &mut egui::Ui) {
        ui.weak("Ausgewählte Applets erscheinen in dieser Reihenfolge. Am Display blätterst du mit Links/Rechts.");
        ui.add_space(8.0);
        let list = &mut self.model.applets;
        let mut swap = None;
        let n = list.len();
        egui::Grid::new("applets")
            .num_columns(4)
            .spacing([12.0, 8.0])
            .show(ui, |ui| {
                for i in 0..n {
                    let (id, enabled) = &mut list[i];
                    let desc = APPLETS
                        .iter()
                        .find(|(a, _, _)| a == id)
                        .map_or(("Unbekannt", ""), |(_, t, d)| (*t, *d));
                    ui.checkbox(enabled, RichText::new(desc.0).strong());
                    ui.weak(desc.1);
                    if ui.add_enabled(i > 0, egui::Button::new("▲")).clicked() {
                        swap = Some((i, i - 1));
                    }
                    if ui.add_enabled(i + 1 < n, egui::Button::new("▼")).clicked() {
                        swap = Some((i, i + 1));
                    }
                    ui.end_row();
                }
            });
        if let Some((a, b)) = swap {
            list.swap(a, b);
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::Panel::top("tabs").show_inside(ui, |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                for (tab, name) in [
                    (Tab::Keys, "G-Tasten"),
                    (Tab::Display, "Anzeige"),
                    (Tab::Applets, "Applets"),
                ] {
                    ui.selectable_value(&mut self.tab, tab, RichText::new(name).size(16.0));
                }
            });
            ui.add_space(4.0);
        });

        let dirty = self.model != self.saved;
        egui::Panel::bottom("actions").show_inside(ui, |ui| {
            ui.add_space(6.0);
            match &self.status {
                Status::None => {}
                Status::Ok(t) => {
                    ui.colored_label(Color32::from_rgb(0x34, 0xd3, 0xc0), t);
                }
                Status::Error(t) => {
                    ui.colored_label(Color32::from_rgb(0xf5, 0x5b, 0x5b), t);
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
            ui.add_space(6.0);
        });

        egui::CentralPanel::default().show_inside(ui, |ui| {
            ui.add_space(6.0);
            match self.tab {
                Tab::Keys => self.keys_tab(ui),
                Tab::Display => self.display_tab(ui),
                Tab::Applets => self.applets_tab(ui),
            }
        });
    }
}
