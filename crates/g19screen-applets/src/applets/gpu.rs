// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Applet „GPU“: Auslastung mit Verlauf, Grafikspeicher und, bei
//! NVIDIA-Karten, Temperatur, Leistung und Lüfter.
//!
//! Unter Windows kommen Name, Auslastung und Speicher von DXGI und den
//! Leistungsindikatoren („GPU Engine“, „GPU Adapter Memory“), so wie im
//! Task-Manager. Das klappt mit Karten aller Hersteller. Temperatur, Leistung
//! und Lüfter liefert nur NVIDIA über NVML (`nvml.dll`, kommt mit dem Treiber).

use std::{collections::VecDeque, time::Duration};

use chrono::{DateTime, Local};
use g19screen_config::AppletSettings;

use super::de_number;
use crate::{
    applet::{Applet, Area},
    canvas::{Align, Canvas, TextStyle, Weight},
    theme,
};

pub const ID: &str = "gpu";

/// So viele Messwerte zeigt der Verlauf.
const HISTORY: usize = 60;

/// Momentaufnahme einer Grafikkarte.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GpuSample {
    pub name: String,
    /// Auslastung 0–100 (höchste Auslastung über alle Engine-Typen).
    pub load: Option<f32>,
    pub mem_used: Option<u64>,
    pub mem_total: Option<u64>,
    /// Temperatur in °C.
    pub temp: Option<f32>,
    /// Leistungsaufnahme in Watt.
    pub power: Option<f32>,
    /// Lüfter in Prozent.
    pub fan: Option<u32>,
}

/// Quelle für GPU-Werte (austauschbar für Tests und Vorschaubilder).
pub trait GpuSource: Send {
    /// Werte der Karte `index` (0 = die mit dem meisten Grafikspeicher).
    /// `None`, wenn es die Karte nicht gibt.
    fn sample(&mut self, index: usize) -> Option<GpuSample>;
}

pub struct Gpu<S> {
    source: S,
    index: usize,
    sample: Option<GpuSample>,
    history: VecDeque<f32>,
}

impl<S: GpuSource> Gpu<S> {
    pub fn new(source: S) -> Self {
        Self {
            source,
            index: 0,
            sample: None,
            history: VecDeque::with_capacity(HISTORY),
        }
    }

    /// Übernimmt die Einstellungen aus `[applet.gpu]`.
    pub fn with_settings(mut self, s: &AppletSettings) -> Self {
        self.index = usize::try_from(s.number("karte").max(1) - 1).unwrap_or(0);
        self
    }
}

/// Kürzt Herstellernamen für die schmale Anzeige,
/// z. B. „NVIDIA GeForce RTX 4070“ → „GeForce RTX 4070“.
pub fn short_name(name: &str) -> &str {
    for prefix in ["NVIDIA ", "AMD ", "Intel(R) ", "Intel "] {
        if let Some(rest) = name.strip_prefix(prefix) {
            return rest.trim();
        }
    }
    name.trim()
}

fn gib(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0 * 1024.0)
}

impl<S: GpuSource> Applet for Gpu<S> {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> String {
        "GPU".into()
    }

    fn interval(&self) -> Duration {
        Duration::from_secs(1)
    }

    fn update(&mut self) {
        self.sample = self.source.sample(self.index);
        let load = self.sample.as_ref().and_then(|s| s.load).unwrap_or(0.0);
        if self.history.len() == HISTORY {
            self.history.pop_front();
        }
        self.history.push_back(load.clamp(0.0, 100.0));
    }

    fn on_visible(&mut self, visible: bool) {
        // Verlauf nur über die sichtbare Zeit, sonst entstehen Lücken
        if visible {
            self.history.clear();
        }
    }

    fn draw(&mut self, c: &mut Canvas, a: Area, _now: DateTime<Local>) {
        let Some(s) = &self.sample else {
            c.text(
                a.x + a.w / 2.0,
                a.y + a.h / 2.0,
                &format!("Keine Grafikkarte Nr. {} gefunden", self.index + 1),
                TextStyle::new(15.0, Weight::Regular, theme::MUTED).align(Align::Center),
            );
            return;
        };
        let label = TextStyle::new(14.0, Weight::Regular, theme::MUTED);
        let value = TextStyle::new(20.0, Weight::SemiBold, theme::TEXT).align(Align::Right);
        let right = a.x + a.w;

        // Name und Temperatur
        let mut y = a.y + 14.0;
        let temp = s.temp.map(|t| format!("{} °C", de_number(f64::from(t), 0)));
        let temp_w = temp
            .as_deref()
            .map_or(0.0, |t| c.measure(t, 16.0, Weight::SemiBold) + 12.0);
        let name = c.ellipsize(short_name(&s.name), 14.0, Weight::Regular, a.w - temp_w);
        c.text(
            a.x,
            y,
            &name,
            TextStyle::new(14.0, Weight::Regular, theme::TEXT),
        );
        if let Some(t) = &temp {
            let hot = s.temp.unwrap_or(0.0) / 90.0;
            c.text(
                right,
                y,
                t,
                TextStyle::new(16.0, Weight::SemiBold, theme::load_color(hot)).align(Align::Right),
            );
        }

        // Auslastung
        y += 28.0;
        c.text(a.x, y, "Last", label);
        let load = s.load.unwrap_or(0.0);
        c.text(
            right,
            y + 2.0,
            &s.load.map_or("–".into(), |l| {
                format!("{} %", de_number(f64::from(l), 0))
            }),
            value,
        );
        y += 10.0;
        let f = load / 100.0;
        c.bar(a.x, y, a.w, 8.0, f, theme::load_color(f), theme::TRACK);

        // Verlauf als Säulen, neuester Wert rechts
        y += 16.0;
        let graph_h = 44.0;
        c.rounded_rect(a.x, y, a.w, graph_h, 3.0, theme::PANEL);
        let col_w = a.w / HISTORY as f32;
        let offset = HISTORY - self.history.len();
        for (i, l) in self.history.iter().enumerate() {
            let f = l / 100.0;
            let h = (graph_h - 4.0) * f;
            if h >= 1.0 {
                let x = a.x + (offset + i) as f32 * col_w;
                c.rounded_rect(
                    x + 0.5,
                    y + graph_h - 2.0 - h,
                    (col_w - 1.0).max(1.0),
                    h,
                    1.0,
                    theme::load_color(f).mix(theme::ACCENT, 0.3),
                );
            }
        }

        // Grafikspeicher
        y += graph_h + 24.0;
        c.text(a.x, y, "Speicher", label);
        if let (Some(used), Some(total)) = (s.mem_used, s.mem_total) {
            c.text(
                right,
                y + 2.0,
                &format!(
                    "{} / {} GB",
                    de_number(gib(used), 1),
                    de_number(gib(total), 0)
                ),
                value,
            );
            y += 10.0;
            let f = if total > 0 {
                (used as f64 / total as f64) as f32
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
        } else {
            c.text(right, y + 2.0, "–", value);
            y += 10.0;
        }

        // Leistung und Lüfter (nur NVIDIA)
        let mut extra = Vec::new();
        if let Some(p) = s.power {
            extra.push(format!("{} W", de_number(f64::from(p), 0)));
        }
        if let Some(f) = s.fan {
            extra.push(format!("Lüfter {f} %"));
        }
        if !extra.is_empty() {
            y += 28.0;
            c.text(a.x, y, "Leistung", label);
            c.text(
                right,
                y,
                &extra.join("  ·  "),
                TextStyle::new(14.0, Weight::Regular, theme::TEXT).align(Align::Right),
            );
        }
    }
}

/// LUID-Teil eines Instanznamens, z. B. aus
/// `pid_123_luid_0x00000000_0x0000D1A5_phys_0_eng_0_engtype_3D`.
#[cfg_attr(not(windows), allow(dead_code))]
fn luid_of(instance: &str) -> Option<&str> {
    let start = instance.find("luid_")? + 5;
    let rest = &instance[start..];
    // zwei Hexzahlen mit „_“ dazwischen: 0x…_0x…
    let end = rest
        .match_indices('_')
        .nth(1)
        .map_or(rest.len(), |(i, _)| i);
    Some(&rest[..end])
}

/// Auslastung einer Karte aus den Werten der Engine-Instanzen wie im
/// Task-Manager: je Engine-Typ über alle Prozesse summiert, davon der
/// höchste Wert. `None`, wenn keine Instanz zur LUID gehört.
#[cfg_attr(not(windows), allow(dead_code))]
fn engine_loads(values: &[(String, f64)], luid: &str) -> Option<f32> {
    let mut engines: std::collections::HashMap<&str, f64> = std::collections::HashMap::new();
    for (instance, v) in values {
        if luid_of(instance) != Some(luid) {
            continue;
        }
        let kind = instance.split_once("engtype_").map_or("", |(_, t)| t);
        *engines.entry(kind).or_default() += v.max(0.0);
    }
    (!engines.is_empty()).then(|| engines.values().copied().fold(0.0, f64::max).min(100.0) as f32)
}

/// Echte Werte: unter Windows DXGI und Leistungsindikatoren plus NVML,
/// sonst nur NVML (NVIDIA).
pub struct SystemGpuSource {
    #[cfg(windows)]
    windows: Option<windows_gpu::WindowsGpus>,
    nvml: Option<nvml::Nvidia>,
}

impl SystemGpuSource {
    pub fn new() -> Self {
        Self {
            #[cfg(windows)]
            windows: windows_gpu::WindowsGpus::new(),
            nvml: nvml::Nvidia::new(),
        }
    }
}

impl Default for SystemGpuSource {
    fn default() -> Self {
        Self::new()
    }
}

impl GpuSource for SystemGpuSource {
    #[cfg(windows)]
    fn sample(&mut self, index: usize) -> Option<GpuSample> {
        let mut s = self.windows.as_mut()?.sample(index)?;
        if let Some(n) = self.nvml.as_ref() {
            n.add_extras(&mut s);
        }
        Some(s)
    }

    #[cfg(not(windows))]
    fn sample(&mut self, index: usize) -> Option<GpuSample> {
        self.nvml.as_ref()?.sample(index)
    }
}

/// NVIDIA-Werte über NVML. Fehlt `nvml.dll`, bleibt es bei `None`.
mod nvml {
    use nvml_wrapper::{enum_wrappers::device::TemperatureSensor, Device, Nvml};

    use super::GpuSample;

    pub struct Nvidia(Nvml);

    impl Nvidia {
        pub fn new() -> Option<Self> {
            Nvml::init().ok().map(Self)
        }

        fn devices(&self) -> Vec<Device<'_>> {
            let n = self.0.device_count().unwrap_or(0);
            let mut list: Vec<_> = (0..n)
                .filter_map(|i| self.0.device_by_index(i).ok())
                .collect();
            // wie unter Windows: größter Grafikspeicher zuerst
            list.sort_by_key(|d| std::cmp::Reverse(d.memory_info().map_or(0, |m| m.total)));
            list
        }

        fn extras(d: &Device<'_>, s: &mut GpuSample) {
            s.temp = d.temperature(TemperatureSensor::Gpu).ok().map(|t| t as f32);
            s.power = d.power_usage().ok().map(|mw| mw as f32 / 1000.0);
            s.fan = d.fan_speed(0).ok();
        }

        /// Ergänzt Temperatur, Leistung und Lüfter für die passende Karte.
        /// Auslastung und belegter Speicher kommen bei NVIDIA ebenfalls von
        /// NVML: Die Leistungsindikatoren liefern im Dienst (Sitzung 0) dafür
        /// oft nichts, und NVIDIA rechnet z. B. Compute-Last unter 3D ab.
        #[cfg_attr(not(windows), allow(dead_code))]
        pub fn add_extras(&self, s: &mut GpuSample) {
            let devices = self.devices();
            let found = devices
                .iter()
                .find(|d| d.name().is_ok_and(|n| n == s.name))
                .or_else(|| (devices.len() == 1 && s.name.contains("NVIDIA")).then(|| &devices[0]));
            if let Some(d) = found {
                Self::extras(d, s);
                if let Ok(u) = d.utilization_rates() {
                    s.load = Some(u.gpu as f32);
                }
                if let Ok(m) = d.memory_info() {
                    s.mem_used = Some(m.used);
                    s.mem_total = s.mem_total.or(Some(m.total));
                }
            }
        }

        /// Alle Werte über NVML (außerhalb von Windows).
        #[cfg_attr(windows, allow(dead_code))]
        pub fn sample(&self, index: usize) -> Option<GpuSample> {
            let devices = self.devices();
            let d = devices.get(index)?;
            let mem = d.memory_info().ok();
            let mut s = GpuSample {
                name: d.name().unwrap_or_else(|_| "NVIDIA".into()),
                load: d.utilization_rates().ok().map(|u| u.gpu as f32),
                mem_used: mem.as_ref().map(|m| m.used),
                mem_total: mem.as_ref().map(|m| m.total),
                ..GpuSample::default()
            };
            Self::extras(d, &mut s);
            Some(s)
        }
    }
}

#[cfg(windows)]
mod windows_gpu {
    use std::collections::HashMap;

    use windows::{
        core::{HSTRING, PCWSTR},
        Win32::{
            Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE},
            System::Performance::{
                PdhAddEnglishCounterW, PdhCalculateCounterFromRawValue, PdhCloseQuery,
                PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhGetRawCounterArrayW,
                PdhOpenQueryW, PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_VALID_DATA, PDH_FMT_COUNTERVALUE,
                PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_FMT_LARGE, PDH_MORE_DATA,
                PDH_RAW_COUNTER, PDH_RAW_COUNTER_ITEM_W,
            },
        },
    };

    use super::{engine_loads, luid_of, GpuSample};

    /// So oft wird bei `PDH_MORE_DATA` mit größerem Puffer wiederholt.
    const RETRIES: usize = 4;

    /// Eine Grafikkarte laut DXGI.
    struct Adapter {
        name: String,
        /// LUID wie in den Namen der Leistungsindikatoren, z. B.
        /// `0x00000000_0x0000d1a5`.
        luid: String,
        total: u64,
    }

    pub struct WindowsGpus {
        query: isize,
        engine: isize,
        memory: isize,
        adapters: Vec<Adapter>,
        /// Rohwerte der Engine-Instanzen aus der letzten Messung.
        engine_prev: HashMap<String, PDH_RAW_COUNTER>,
        /// Letzter PDH-Fehler beim Lesen der Engine-Werte (nur einmal melden).
        engine_error: u32,
    }

    // Die PDH-Handles gehören nur diesem Objekt und werden nur über &mut benutzt.
    unsafe impl Send for WindowsGpus {}

    impl WindowsGpus {
        pub fn new() -> Option<Self> {
            let adapters = adapters();
            let mut query = 0isize;
            let mut engine = 0isize;
            let mut memory = 0isize;
            // SAFETY: Ausgabezeiger zeigen auf lokale Variablen; Pfade sind
            // nullterminiert (HSTRING).
            unsafe {
                if PdhOpenQueryW(PCWSTR::null(), 0, &mut query) != 0 {
                    return None;
                }
                let e = PdhAddEnglishCounterW(
                    query,
                    &HSTRING::from(r"\GPU Engine(*)\Utilization Percentage"),
                    0,
                    &mut engine,
                );
                let m = PdhAddEnglishCounterW(
                    query,
                    &HSTRING::from(r"\GPU Adapter Memory(*)\Dedicated Usage"),
                    0,
                    &mut memory,
                );
                if e != 0 && m != 0 {
                    PdhCloseQuery(query);
                    return None;
                }
                // Erste Messung: Auslastung braucht zwei Zeitpunkte
                PdhCollectQueryData(query);
            }
            let mut gpus = Self {
                query,
                engine,
                memory,
                adapters,
                engine_prev: HashMap::new(),
                engine_error: 0,
            };
            gpus.engine_prev = gpus.read_engines();
            Some(gpus)
        }

        /// Rohwerte aller Engine-Instanzen der letzten Messung. Fehler
        /// werden einmal auf stderr gemeldet (Konsolenbetrieb).
        fn read_engines(&mut self) -> HashMap<String, PDH_RAW_COUNTER> {
            match read_raw(self.engine) {
                Ok(list) => {
                    self.engine_error = 0;
                    list.into_iter().collect()
                }
                Err(e) => {
                    if e != self.engine_error {
                        eprintln!("GPU: Engine-Zähler nicht lesbar (PDH 0x{e:08X})");
                        self.engine_error = e;
                    }
                    HashMap::new()
                }
            }
        }

        /// Auslastung je Engine-Instanz aus zwei Messungen. Instanzen, die
        /// neu sind oder sich nicht berechnen lassen (z. B. weil der Prozess
        /// gerade endet), fallen einzeln weg statt den ganzen Zähler zu
        /// verwerfen.
        fn engine_values(&mut self) -> Vec<(String, f64)> {
            let now = self.read_engines();
            let mut out = Vec::with_capacity(now.len());
            for (name, cur) in &now {
                let Some(prev) = self.engine_prev.get(name) else {
                    continue;
                };
                let mut v = PDH_FMT_COUNTERVALUE::default();
                // SAFETY: gültiger Zähler aus new(); Zeiger auf lokale Werte;
                // neuerer Wert zuerst, älterer als zweiter (laut Doku).
                let r = unsafe {
                    PdhCalculateCounterFromRawValue(self.engine, PDH_FMT_DOUBLE, cur, prev, &mut v)
                };
                if r == 0 && valid(v.CStatus) {
                    // SAFETY: mit PDH_FMT_DOUBLE angefordert
                    out.push((name.clone(), unsafe { v.Anonymous.doubleValue }));
                }
            }
            self.engine_prev = now;
            out
        }

        pub fn sample(&mut self, index: usize) -> Option<GpuSample> {
            // SAFETY: gültige Abfrage aus new()
            unsafe {
                PdhCollectQueryData(self.query);
            }
            // Immer lesen, damit die Vergleichswerte aktuell bleiben
            let engines = self.engine_values();
            let adapter = self.adapters.get(index)?;
            let load = engine_loads(&engines, &adapter.luid);

            let used: Vec<f64> = read(self.memory, true)
                .into_iter()
                .filter(|(i, _)| luid_of(i) == Some(adapter.luid.as_str()))
                .map(|(_, v)| v)
                .collect();
            // keine Instanz: unbekannt statt 0 GB
            let used = (!used.is_empty()).then(|| used.iter().sum::<f64>() as u64);

            Some(GpuSample {
                name: adapter.name.clone(),
                load,
                mem_used: used,
                mem_total: Some(adapter.total),
                ..GpuSample::default()
            })
        }
    }

    impl Drop for WindowsGpus {
        fn drop(&mut self) {
            // SAFETY: gültige Abfrage aus new(), wird nur hier geschlossen
            unsafe {
                PdhCloseQuery(self.query);
            }
        }
    }

    /// Echte Grafikkarten, größter Grafikspeicher zuerst. Software-Adapter
    /// und Adapter ohne eigenen Speicher (z. B. das G19-Display selbst)
    /// fallen weg.
    fn adapters() -> Vec<Adapter> {
        let mut list = Vec::new();
        // SAFETY: COM-Aufrufe nach Doku; Ergebnisse werden geprüft.
        unsafe {
            let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else {
                return list;
            };
            let mut i = 0;
            while let Ok(adapter) = factory.EnumAdapters1(i) {
                i += 1;
                let Ok(desc) = adapter.GetDesc1() else {
                    continue;
                };
                if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0
                    || desc.DedicatedVideoMemory == 0
                {
                    continue;
                }
                let len = desc
                    .Description
                    .iter()
                    .position(|c| *c == 0)
                    .unwrap_or(desc.Description.len());
                let luid = format!(
                    "0x{:08x}_0x{:08x}",
                    desc.AdapterLuid.HighPart as u32, desc.AdapterLuid.LowPart
                );
                if list.iter().any(|a: &Adapter| a.luid == luid) {
                    continue;
                }
                list.push(Adapter {
                    name: String::from_utf16_lossy(&desc.Description[..len]),
                    luid,
                    total: desc.DedicatedVideoMemory as u64,
                });
            }
        }
        list.sort_by_key(|a| std::cmp::Reverse(a.total));
        list
    }

    fn valid(status: u32) -> bool {
        status == PDH_CSTATUS_VALID_DATA || status == PDH_CSTATUS_NEW_DATA
    }

    /// Ruft eine PDH-Array-Funktion auf: zuerst mit leerem Puffer für die
    /// Größe, dann mit passendem Puffer. Kommen dazwischen Instanzen hinzu
    /// (`PDH_MORE_DATA`), wird mit dem neuen, größeren Wert wiederholt.
    ///
    /// `call(size, count, buf)` muss die PDH-Funktion mit diesen Argumenten
    /// aufrufen. Liefert den Puffer und die Anzahl Einträge.
    fn array<T: Default + Copy>(
        mut call: impl FnMut(&mut u32, &mut u32, Option<*mut T>) -> u32,
    ) -> Result<(Vec<T>, usize), u32> {
        let item = std::mem::size_of::<T>();
        let mut size = 0u32;
        let mut count = 0u32;
        let r = call(&mut size, &mut count, None);
        if r != PDH_MORE_DATA {
            // 0 heißt: keine Instanzen
            return if r == 0 { Ok((Vec::new(), 0)) } else { Err(r) };
        }
        for _ in 0..RETRIES {
            // Namen liegen hinter den Einträgen im selben Puffer
            let mut buf = vec![T::default(); (size as usize).div_ceil(item).max(1)];
            let r = call(&mut size, &mut count, Some(buf.as_mut_ptr()));
            match r {
                0 => {
                    let n = (count as usize).min(buf.len());
                    return Ok((buf, n));
                }
                PDH_MORE_DATA => {
                    // etwas Luft für weitere neue Instanzen
                    size = size.max((buf.len() * item) as u32) + 4096;
                }
                e => return Err(e),
            }
        }
        Err(PDH_MORE_DATA)
    }

    /// Rohwerte aller Instanzen eines Zählers (Namen klein geschrieben).
    fn read_raw(counter: isize) -> Result<Vec<(String, PDH_RAW_COUNTER)>, u32> {
        // SAFETY: Puffer kommt aus array() und ist so groß wie angegeben;
        // Namen zeigen in denselben Puffer und werden kopiert, solange er lebt.
        unsafe {
            let (buf, n) = array::<PDH_RAW_COUNTER_ITEM_W>(|size, count, buf| {
                PdhGetRawCounterArrayW(counter, size, count, buf)
            })?;
            Ok(buf[..n]
                .iter()
                .filter(|it| valid(it.RawValue.CStatus))
                .map(|it| {
                    let name = it.szName.to_string().unwrap_or_default().to_lowercase();
                    (name, it.RawValue)
                })
                .collect())
        }
    }

    /// Alle Instanzen eines Zählers mit Wert.
    fn read(counter: isize, large: bool) -> Vec<(String, f64)> {
        let format = if large { PDH_FMT_LARGE } else { PDH_FMT_DOUBLE };
        // SAFETY: wie read_raw()
        unsafe {
            let Ok((buf, n)) = array::<PDH_FMT_COUNTERVALUE_ITEM_W>(|size, count, buf| {
                PdhGetFormattedCounterArrayW(counter, format, size, count, buf)
            }) else {
                return Vec::new();
            };
            buf[..n]
                .iter()
                .filter(|it| valid(it.FmtValue.CStatus))
                .map(|it| {
                    let name = it.szName.to_string().unwrap_or_default().to_lowercase();
                    let v = if large {
                        it.FmtValue.Anonymous.largeValue as f64
                    } else {
                        it.FmtValue.Anonymous.doubleValue
                    };
                    (name, v)
                })
                .collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_shortened() {
        assert_eq!(short_name("NVIDIA GeForce RTX 4070"), "GeForce RTX 4070");
        assert_eq!(short_name("AMD Radeon RX 7800 XT"), "Radeon RX 7800 XT");
        assert_eq!(short_name("Intel(R) UHD Graphics 770"), "UHD Graphics 770");
        assert_eq!(short_name("Matrox"), "Matrox");
    }

    struct Fake(Option<GpuSample>);
    impl GpuSource for Fake {
        fn sample(&mut self, index: usize) -> Option<GpuSample> {
            (index == 0).then(|| self.0.clone()).flatten()
        }
    }

    #[test]
    fn history_is_bounded_and_index_from_settings() {
        let mut g = Gpu::new(Fake(Some(GpuSample {
            load: Some(150.0),
            ..GpuSample::default()
        })));
        for _ in 0..HISTORY + 10 {
            g.update();
        }
        assert_eq!(g.history.len(), HISTORY);
        assert!(g.history.iter().all(|l| *l == 100.0));

        let cfg: g19screen_config::Config =
            g19screen_config::Config::parse("[applet.gpu]\nkarte = 2\n").unwrap();
        let mut g = Gpu::new(Fake(None)).with_settings(&cfg.applet_settings("gpu").unwrap());
        assert_eq!(g.index, 1);
        g.update();
        assert!(g.sample.is_none());
    }

    #[test]
    fn engine_load_per_type_max() {
        let luid = "0x00000000_0x0000d1a5";
        let v = |n: &str, x: f64| (n.to_string(), x);
        let values = [
            v(
                "pid_1_luid_0x00000000_0x0000d1a5_phys_0_eng_0_engtype_3d",
                30.0,
            ),
            v(
                "pid_2_luid_0x00000000_0x0000d1a5_phys_0_eng_0_engtype_3d",
                25.0,
            ),
            v(
                "pid_2_luid_0x00000000_0x0000d1a5_phys_0_eng_3_engtype_videodecode",
                40.0,
            ),
            v(
                "pid_3_luid_0x00000000_0x0000beef_phys_0_eng_0_engtype_3d",
                90.0,
            ),
        ];
        assert_eq!(engine_loads(&values, luid), Some(55.0));
        assert_eq!(engine_loads(&values, "0x00000000_0x00000001"), None);
        // nie über 100 %
        let busy = [v(&values[0].0, 80.0), v(&values[1].0, 70.0)];
        assert_eq!(engine_loads(&busy, luid), Some(100.0));
    }

    #[test]
    fn luid_from_instance() {
        assert_eq!(
            luid_of("pid_123_luid_0x00000000_0x0000d1a5_phys_0_eng_0_engtype_3d"),
            Some("0x00000000_0x0000d1a5")
        );
        assert_eq!(
            luid_of("luid_0x00000000_0x0000d1a5_phys_0"),
            Some("0x00000000_0x0000d1a5")
        );
    }
}
