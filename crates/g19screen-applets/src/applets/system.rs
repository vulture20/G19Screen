// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Applet „System“: CPU-Last (gesamt und je Kern), Arbeitsspeicher,
//! Laufzeit und, falls Windows sie liefert, CPU-Temperatur.

use chrono::{DateTime, Local};
use g19screen_config::AppletSettings;

use super::de_number;
use crate::{
    applet::{Applet, Area},
    canvas::{Align, Canvas, TextStyle, Weight},
    theme,
};

pub const ID: &str = "system";

/// Momentaufnahme der Systemwerte.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SystemSample {
    /// Gesamtauslastung der CPU, 0–100.
    pub cpu: f32,
    /// Auslastung je logischem Kern, 0–100.
    pub cores: Vec<f32>,
    pub mem_used: u64,
    pub mem_total: u64,
    /// Sekunden seit dem Start.
    pub uptime: u64,
    /// CPU-Temperatur in °C, falls verfügbar.
    pub cpu_temp: Option<f32>,
}

/// Quelle für Systemwerte (austauschbar für Tests und Vorschaubilder).
pub trait SystemSource: Send {
    fn sample(&mut self) -> SystemSample;
}

/// Liest die Werte über das Crate `sysinfo`.
pub struct SysinfoSource {
    sys: Option<sysinfo::System>,
    components: Option<sysinfo::Components>,
}

impl SysinfoSource {
    pub fn new() -> Self {
        let mut sys = sysinfo::System::new().ok();
        if let Some(sys) = sys.as_mut() {
            sys.refresh_cpu_usage();
        }
        Self {
            sys,
            components: sysinfo::Components::new_with_refreshed_list().ok(),
        }
    }
}

impl Default for SysinfoSource {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemSource for SysinfoSource {
    fn sample(&mut self) -> SystemSample {
        let Some(sys) = self.sys.as_mut() else {
            return SystemSample::default();
        };
        sys.refresh_cpu_usage();
        sys.refresh_memory();
        let cpu_temp = self.components.as_mut().and_then(|list| {
            list.refresh(false);
            list.iter()
                .filter(|c| {
                    let l = c.label().to_lowercase();
                    l.contains("cpu") || l.contains("package") || l.contains("tctl")
                })
                .filter_map(|c| c.temperature())
                .filter(|t| t.is_finite() && *t > 0.0)
                .reduce(f32::max)
        });
        SystemSample {
            cpu: sys.global_cpu_usage(),
            cores: sys.cpus().iter().map(|c| c.usage()).collect(),
            mem_used: sys.used_memory(),
            mem_total: sys.total_memory(),
            uptime: sysinfo::System::uptime().unwrap_or(0),
            cpu_temp,
        }
    }
}

pub struct System<S> {
    source: S,
    sample: SystemSample,
    /// Balken je CPU-Kern zeigen.
    cores: bool,
}

impl<S: SystemSource> System<S> {
    pub fn new(source: S) -> Self {
        Self {
            source,
            sample: SystemSample::default(),
            cores: true,
        }
    }

    /// Übernimmt die Einstellungen aus `[applet.system]`.
    pub fn with_settings(mut self, s: &AppletSettings) -> Self {
        self.cores = s.bool("kerne");
        self
    }
}

/// Laufzeit kurz, z. B. „3 T 4 Std“ oder „2 Std 15 Min“.
pub fn format_uptime(secs: u64) -> String {
    let (d, h, m) = (secs / 86_400, secs / 3600 % 24, secs / 60 % 60);
    if d > 0 {
        format!("{d} T {h} Std")
    } else if h > 0 {
        format!("{h} Std {m} Min")
    } else {
        format!("{m} Min")
    }
}

fn gib(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0 * 1024.0)
}

impl<S: SystemSource> Applet for System<S> {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> String {
        "System".into()
    }

    fn update(&mut self) {
        self.sample = self.source.sample();
    }

    fn draw(&mut self, c: &mut Canvas, a: Area, _now: DateTime<Local>) {
        let s = &self.sample;
        let label = TextStyle::new(14.0, Weight::Regular, theme::MUTED);
        let value = TextStyle::new(20.0, Weight::SemiBold, theme::TEXT).align(Align::Right);
        let right = a.x + a.w;

        // CPU gesamt
        let mut y = a.y + 16.0;
        c.text(a.x, y, "CPU", label);
        if let Some(t) = s.cpu_temp {
            c.text(
                a.x + 40.0,
                y,
                &format!("{} °C", de_number(f64::from(t), 0)),
                label,
            );
        }
        c.text(
            right,
            y + 2.0,
            &format!("{} %", de_number(f64::from(s.cpu), 0)),
            value,
        );
        y += 10.0;
        let f = s.cpu / 100.0;
        c.bar(a.x, y, a.w, 8.0, f, theme::load_color(f), theme::TRACK);

        // Kerne als senkrechte Balken; ohne sie rückt der Rest zusammen
        // und die Abstände werden größer.
        y += 18.0;
        let core_h = if self.cores { 40.0 } else { 0.0 };
        let cores = if self.cores { s.cores.as_slice() } else { &[] };
        let n = s.cores.len().clamp(1, 64);
        let gap = if n > 24 { 2.0 } else { 3.0 };
        let w = ((a.w - gap * (n as f32 - 1.0)) / n as f32).max(1.0);
        for (i, load) in cores.iter().take(n).enumerate() {
            let x = a.x + i as f32 * (w + gap);
            let f = (load / 100.0).clamp(0.0, 1.0);
            c.rounded_rect(x, y, w, core_h, 2.0, theme::PANEL);
            let h = (core_h * f).max(2.0);
            c.rounded_rect(x, y + core_h - h, w, h, 2.0, theme::load_color(f));
        }

        // Arbeitsspeicher
        y += core_h + if self.cores { 26.0 } else { 36.0 };
        c.text(a.x, y, "RAM", label);
        let used = gib(s.mem_used);
        let total = gib(s.mem_total);
        c.text(
            right,
            y + 2.0,
            &format!("{} / {} GB", de_number(used, 1), de_number(total, 0)),
            value,
        );
        y += 10.0;
        let f = if s.mem_total > 0 {
            (s.mem_used as f64 / s.mem_total as f64) as f32
        } else {
            0.0
        };
        c.bar(
            a.x,
            y,
            a.w,
            8.0,
            f,
            theme::load_color(f).mix(theme::ACCENT2, 0.6),
            theme::TRACK,
        );

        // Laufzeit
        y += if self.cores { 32.0 } else { 44.0 };
        c.text(a.x, y, "Laufzeit", label);
        c.text(
            right,
            y,
            &format_uptime(s.uptime),
            TextStyle::new(14.0, Weight::Regular, theme::TEXT).align(Align::Right),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uptime_format() {
        assert_eq!(format_uptime(59), "0 Min");
        assert_eq!(format_uptime(2 * 3600 + 15 * 60), "2 Std 15 Min");
        assert_eq!(format_uptime(3 * 86_400 + 4 * 3600 + 5), "3 T 4 Std");
    }

    #[test]
    fn real_source_delivers_something() {
        let mut s = SysinfoSource::new();
        let sample = s.sample();
        assert!(sample.mem_total > 0);
        assert!(!sample.cores.is_empty());
    }
}
