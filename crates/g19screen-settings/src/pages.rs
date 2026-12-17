// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Die Seiten des Einstellungsfensters.

use eframe::egui::{self, RichText};

use g19screen_config::{
    catalog::{self, SettingKind},
    toml::Value,
};

use crate::{
    model::{self, ActionKind},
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
    let mut settings = None;
    let n = m.applets.len();
    egui::Grid::new("applets")
        .num_columns(5)
        .spacing([10.0, 10.0])
        .show(ui, |ui| {
            for (i, (id, enabled)) in m.applets.iter_mut().enumerate() {
                let info = catalog::info(id);
                let (title, desc) = info.map_or((id.as_str(), "unbekanntes Applet"), |i| {
                    (i.name, i.description)
                });
                ui.vertical(|ui| {
                    ui.set_max_width(300.0);
                    ui.checkbox(enabled, RichText::new(title).strong())
                        .on_hover_text("aktiv");
                    ui.add(egui::Label::new(RichText::new(desc).small().weak()).wrap());
                });
                let has_settings = info.is_some_and(|i| !i.settings.is_empty());
                if ui
                    .add_enabled(has_settings, egui::Button::new("Einstellungen"))
                    .on_disabled_hover_text("Dieses Applet hat keine Einstellungen.")
                    .clicked()
                {
                    settings = info.map(|i| i.id);
                }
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
    if settings.is_some() {
        app.applet_dialog = settings;
    }
    let m = &mut app.model;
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
                .filter(|c| addable.iter().any(|a| a.id == *c))
                .or_else(|| addable.first().map(|a| a.id));
            app.add_choice = selected;
            let label = selected
                .and_then(|s| addable.iter().find(|a| a.id == s))
                .map_or("—", |a| a.name);
            egui::ComboBox::from_id_salt("add")
                .selected_text(label)
                .show_ui(ui, |ui| {
                    for a in &addable {
                        ui.selectable_value(&mut app.add_choice, Some(a.id), a.name)
                            .on_hover_text(a.description);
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

    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if let Some(dir) = g19screen_config::plugins::user_plugin_dir() {
            if ui
                .button("Ordner für eigene Plugins")
                .on_hover_text(dir.display().to_string())
                .clicked()
            {
                let _ = std::fs::create_dir_all(&dir);
                open(&dir.display().to_string());
            }
        }
        ui.weak("Neue Plugins erscheinen nach dem nächsten Öffnen dieses Fensters.");
    });
    for p in g19screen_config::plugins::problems() {
        ui.colored_label(ERROR, format!("Plugin übersprungen: {p}"));
    }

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
                (
                    "nvml-wrapper",
                    "MIT oder Apache-2.0",
                    "NVIDIA-Werte im Applet GPU",
                    "https://github.com/Cldfire/nvml-wrapper",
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

/// Fenster mit den Einstellungen eines Applets. Änderungen landen im Modell
/// und werden wie alles andere mit „Speichern“ übernommen.
pub fn applet_settings(app: &mut App, ctx: &egui::Context) {
    let Some(info) = app.applet_dialog.and_then(catalog::info) else {
        return;
    };
    let mut close = false;
    let modal = egui::Modal::new(egui::Id::unique("applet-settings")).show(ctx, |ui| {
        ui.set_width(420.0);
        ui.heading(format!("Einstellungen: {}", info.name));
        ui.weak(info.description);
        ui.add_space(12.0);
        let values = app
            .model
            .applet_settings
            .entry(info.id.to_string())
            .or_default();
        let max_height = (ctx.content_rect().height() - 260.0).max(160.0);
        egui::ScrollArea::vertical()
            .max_height(max_height)
            .show(ui, |ui| {
                egui::Grid::new("applet-settings-grid")
                    .num_columns(2)
                    .spacing([16.0, 10.0])
                    .show(ui, |ui| {
                        for s in info.settings {
                            let label = ui.label(s.label);
                            if !s.help.is_empty() {
                                label.on_hover_text(s.help);
                            }
                            let v = values
                                .entry(s.key.to_string())
                                .or_insert_with(|| s.default_value());
                            if s.sanitize(Some(v)) != *v {
                                *v = s.default_value();
                            }
                            setting_widget(ui, s, v);
                            ui.end_row();
                        }
                    });
                if info.id == crate::claude::APPLET {
                    ui.add_space(12.0);
                    app.claude.ui(ui);
                }
            });
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            if ui.button("Standardwerte").clicked() {
                app.model.reset_applet(info);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(RichText::new("Fertig").strong()).clicked() {
                    close = true;
                }
            });
        });
        ui.add_space(4.0);
        ui.weak("Wirksam nach „Speichern“ im Hauptfenster.");
    });
    if close || modal.should_close() {
        app.applet_dialog = None;
        app.claude.refresh();
    }
}

fn setting_widget(ui: &mut egui::Ui, s: &catalog::Setting, v: &mut Value) {
    let resp = match (s.kind, v) {
        (SettingKind::Bool { .. }, Value::Boolean(b)) => ui.checkbox(b, ""),
        (
            SettingKind::Number {
                min, max, suffix, ..
            },
            Value::Integer(n),
        ) => ui.add(egui::DragValue::new(n).range(min..=max).suffix(suffix)),
        (
            SettingKind::Text {
                placeholder,
                secret,
                ..
            },
            Value::String(t),
        ) => {
            // Bei Textfeldern kommt es auf das Format an: Hilfe sichtbar
            // darunter statt nur als Tooltip.
            ui.vertical(|ui| {
                let shown_id = ui.scope_id().with(("zeigen", s.key));
                let mut shown = ui.data(|d| d.get_temp::<bool>(shown_id).unwrap_or(false));
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(t)
                            .password(secret && !shown)
                            .hint_text(placeholder)
                            .desired_width(if secret { 200.0 } else { 260.0 }),
                    );
                    if secret
                        && ui
                            .small_button(if shown { "Verbergen" } else { "Zeigen" })
                            .clicked()
                    {
                        shown = !shown;
                        ui.data_mut(|d| d.insert_temp(shown_id, shown));
                    }
                });
                if !s.help.is_empty() {
                    ui.set_max_width(270.0);
                    ui.add(egui::Label::new(RichText::new(s.help).weak().small()).wrap());
                }
            })
            .response
        }
        (SettingKind::Choice { options, .. }, Value::String(t)) => {
            let shown = options
                .iter()
                .find(|(val, _)| val == t)
                .map_or(t.as_str(), |(_, name)| *name)
                .to_string();
            egui::ComboBox::from_id_salt(s.key)
                .selected_text(shown)
                .width(260.0)
                .show_ui(ui, |ui| {
                    for (val, name) in options {
                        if ui.selectable_label(t == val, *name).clicked() {
                            *t = (*val).to_string();
                        }
                    }
                })
                .response
        }
        _ => ui.label("—"),
    };
    if !s.help.is_empty() {
        resp.on_hover_text(s.help);
    }
}
