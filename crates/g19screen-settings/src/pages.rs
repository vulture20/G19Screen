// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Die Seiten des Einstellungsfensters.

use eframe::egui::{self, RichText};

use crate::{
    model::{self, ActionKind, APPLETS},
    open, App, ACCENT, ERROR,
};

pub fn keys(app: &mut App, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        ui.label("Profil:");
        for m in 1..=3u8 {
            ui.selectable_value(&mut app.profile, m, RichText::new(format!("M{m}")).strong());
        }
        ui.add_space(8.0);
        ui.weak("Mit M1, M2 und M3 an der Tastatur wechselst du die Belegung.");
    });
    ui.add_space(8.0);

    // Kürzel aufnehmen
    if let Some(i) = app.recording {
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
            app.model.profile_mut(app.profile)[i].shortcut = s;
            app.recording = None;
        }
    }

    let profile = app.profile;
    egui::ScrollArea::vertical().show(ui, |ui| {
        egui::Grid::new("keys")
            .num_columns(3)
            .spacing([10.0, 8.0])
            .min_col_width(36.0)
            .show(ui, |ui| {
                for i in 0..12 {
                    let recording = app.recording == Some(i);
                    let entry = &mut app.model.profile_mut(profile)[i];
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
                                .desired_width(220.0);
                            if !valid {
                                edit = edit.text_color(ERROR);
                            }
                            ui.add(edit).on_hover_text(model::SHORTCUT_HELP);
                            if recording {
                                if ui.button("Abbrechen").clicked() {
                                    app.recording = None;
                                }
                                ui.label(RichText::new("Kombination drücken …").color(ACCENT));
                            } else if ui.button("Aufnehmen").clicked() {
                                app.recording = Some(i);
                            }
                        }
                        ActionKind::Text => {
                            ui.add(
                                egui::TextEdit::singleline(&mut entry.text)
                                    .hint_text("Text, der eingetippt wird")
                                    .desired_width(360.0),
                            );
                        }
                        ActionKind::Launch => {
                            ui.add(
                                egui::TextEdit::singleline(&mut entry.target)
                                    .hint_text("Programm, Datei oder https://…")
                                    .desired_width(220.0),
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

pub fn display(app: &mut App, ui: &mut egui::Ui) {
    let m = &mut app.model;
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
                    ui.color_edit_button_srgb(&mut m.backlight)
                        .on_hover_text("Farbe wählen");
                });
            });
            ui.end_row();

            ui.label("Helligkeit der Tasten");
            ui.add_enabled(
                m.backlight_on,
                egui::Slider::new(&mut m.backlight_brightness, 0..=100).suffix(" %"),
            );
            ui.end_row();
        });
    ui.add_space(16.0);
    ui.weak(
        "Ohne „festlegen“ lässt G19Screen die Tastenbeleuchtung, wie sie ist. \
         Die Beleuchtungstaste an der Tastatur schaltet sie weiterhin aus und ein.",
    );
    ui.add_space(16.0);
    ui.label(RichText::new("Tasten am Display").strong());
    egui::Grid::new("lkeys")
        .num_columns(2)
        .spacing([16.0, 4.0])
        .show(ui, |ui| {
            for (k, d) in [
                ("Home", "zwischen Desktop und Applets umschalten"),
                ("Menü", "dieses Fenster öffnen"),
                ("Zurück", "nächstes aktives Applet"),
                (
                    "Pfeiltasten, OK",
                    "Bedienung im Applet (Uhr: OK schaltet Sekunden um)",
                ),
            ] {
                ui.label(k);
                ui.weak(d);
                ui.end_row();
            }
        });
}

pub fn applets(app: &mut App, ui: &mut egui::Ui) {
    ui.weak("Aktive Applets erscheinen in dieser Reihenfolge. Am Display wechselst du mit Zurück.");
    ui.add_space(8.0);
    let m = &mut app.model;
    let mut swap = None;
    let mut remove = None;
    let n = m.applets.len();
    egui::Grid::new("applets")
        .num_columns(5)
        .spacing([12.0, 8.0])
        .show(ui, |ui| {
            for (i, (id, enabled)) in m.applets.iter_mut().enumerate() {
                let (title, desc) = APPLETS
                    .iter()
                    .find(|(a, _, _)| a == id)
                    .map_or((id.as_str(), "unbekanntes Applet"), |(_, t, d)| (*t, *d));
                ui.checkbox(enabled, RichText::new(title).strong())
                    .on_hover_text("aktiv");
                ui.weak(desc);
                if ui.add_enabled(i > 0, egui::Button::new("Hoch")).clicked() {
                    swap = Some((i, i - 1));
                }
                if ui
                    .add_enabled(i + 1 < n, egui::Button::new("Runter"))
                    .clicked()
                {
                    swap = Some((i, i + 1));
                }
                if ui.button("Entfernen").clicked() {
                    remove = Some(i);
                }
                ui.end_row();
            }
        });
    if let Some((a, b)) = swap {
        m.applets.swap(a, b);
    }
    if let Some(i) = remove {
        m.applets.remove(i);
    }
    if m.applets.is_empty() {
        ui.weak("Keine Applets hinzugefügt.");
    }

    ui.add_space(12.0);
    let addable: Vec<_> = m.addable_applets().collect();
    ui.horizontal(|ui| {
        ui.add_enabled_ui(!addable.is_empty(), |ui| {
            let selected = app
                .add_choice
                .filter(|c| addable.iter().any(|(id, _, _)| id == c))
                .or_else(|| addable.first().map(|a| a.0));
            app.add_choice = selected;
            let label = selected
                .and_then(|s| addable.iter().find(|a| a.0 == s))
                .map_or("—", |a| a.1);
            egui::ComboBox::from_id_salt("add")
                .selected_text(label)
                .show_ui(ui, |ui| {
                    for (id, title, _) in &addable {
                        ui.selectable_value(&mut app.add_choice, Some(*id), *title);
                    }
                });
            if ui.button("Hinzufügen").clicked() {
                if let Some(id) = app.add_choice {
                    app.model.applets.push((id.to_string(), true));
                }
            }
        });
        if addable.is_empty() {
            ui.weak("Alle verfügbaren Applets sind hinzugefügt.");
        }
    });

    ui.add_space(20.0);
    let m = &mut app.model;
    ui.horizontal(|ui| {
        let mut on = m.rotation > 0;
        if ui.checkbox(&mut on, "Automatisch wechseln alle").changed() {
            m.rotation = if on { 10 } else { 0 };
        }
        ui.add_enabled_ui(on, |ui| {
            let mut secs = m.rotation.max(3);
            if ui
                .add(egui::DragValue::new(&mut secs).range(3..=3600).suffix(" s"))
                .changed()
            {
                m.rotation = secs;
            }
        });
    });
    ui.weak("Jeder Tastendruck am Display startet die Wartezeit neu.");
}

pub fn info(ui: &mut egui::Ui) {
    let dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()));
    ui.heading(format!("G19Screen {}", env!("CARGO_PKG_VERSION")));
    ui.label("Das Display der Logitech G19 als Windows-Monitor, mit Applets und frei belegbaren G-Tasten.");
    ui.add_space(8.0);
    ui.label("Copyright © 2026 G19Screen-Mitwirkende (vulture20)");
    ui.horizontal(|ui| {
        ui.label("Lizenz:");
        ui.hyperlink_to(
            "GNU Affero General Public License 3.0 oder neuer",
            "https://www.gnu.org/licenses/agpl-3.0.html",
        );
    });
    ui.horizontal(|ui| {
        ui.label("Projektseite:");
        ui.hyperlink(env!("CARGO_PKG_REPOSITORY"));
    });
    ui.weak(
        "G19Screen ist freie Software ohne jede Gewährleistung. Du darfst sie unter den \
         Bedingungen der AGPL weitergeben und verändern.",
    );

    ui.add_space(14.0);
    ui.label(RichText::new("Credits und Fremdprojekte").strong());
    egui::Grid::new("credits")
        .num_columns(3)
        .spacing([14.0, 4.0])
        .show(ui, |ui| {
            for (name, license, what, url) in [
                (
                    "g19daemon",
                    "GPL-3.0-or-later",
                    "USB-Protokoll der G19",
                    "https://github.com/mortendynamite/g19daemon",
                ),
                (
                    "libg19 (James Geboski)",
                    "GPL-3.0-or-later",
                    "Bildkopf des Displays",
                    "",
                ),
                (
                    "virtual-display-rs",
                    "MIT",
                    "Grundlage des Anzeigetreibers",
                    "https://github.com/MolotovCherry/virtual-display-rs",
                ),
                (
                    "Inter",
                    "OFL-1.1",
                    "Schrift der Applets",
                    "https://github.com/rsms/inter",
                ),
                (
                    "egui / eframe",
                    "MIT oder Apache-2.0",
                    "dieses Fenster",
                    "https://github.com/emilk/egui",
                ),
            ] {
                if url.is_empty() {
                    ui.label(name);
                } else {
                    ui.hyperlink_to(name, url);
                }
                ui.weak(license);
                ui.weak(what);
                ui.end_row();
            }
        });
    ui.weak("Weitere Rust-Bibliotheken stehen unter MIT- oder Apache-2.0-Lizenz.");

    ui.add_space(10.0);
    ui.horizontal(|ui| {
        if let Some(dir) = &dir {
            for (label, file) in [
                ("Lizenztext", "LICENSE"),
                ("Hinweise zu Fremdprojekten", "THIRD_PARTY_NOTICES.md"),
                ("Änderungen", "CHANGELOG.md"),
            ] {
                let path = dir.join(file);
                if path.exists() && ui.button(label).clicked() {
                    open(&path.to_string_lossy());
                }
            }
        }
    });
    ui.add_space(10.0);
    ui.weak("Logitech und G19 sind Marken von Logitech. Dieses Projekt steht in keiner Verbindung zu Logitech.");
}
