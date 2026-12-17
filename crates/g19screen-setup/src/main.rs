// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! `g19screen-setup`: legt das virtuelle Gerät `Root\G19ScreenDriver` an und
//! installiert den Treiber dafür, bzw. entfernt es wieder. Entspricht
//! `devcon install` / `devcon remove`, braucht aber kein Windows Driver Kit.
//!
//! Muss als Administrator ausgeführt werden.

use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand};

/// Hardware-ID aus der INF-Datei.
#[cfg_attr(not(windows), allow(dead_code))]
const HARDWARE_ID: &str = "Root\\G19ScreenDriver";

#[derive(Parser)]
#[command(
    name = "g19screen-setup",
    version,
    about = "Installiert, entfernt oder aktualisiert G19Screen"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Gerät anlegen und Treiber aus der INF-Datei installieren
    Install {
        /// Pfad zu G19ScreenDriver.inf
        #[arg(default_value = "G19ScreenDriver.inf")]
        inf: PathBuf,
    },
    /// Alle G19Screen-Geräte entfernen
    Uninstall,
    /// Nach einer neuen Version suchen und sie installieren
    Update {
        /// Nur nachsehen, nichts herunterladen
        #[arg(long)]
        check: bool,
        /// Ohne Rückfrage herunterladen und den Installer starten
        #[arg(short, long)]
        yes: bool,
        /// Am Ende auf die Eingabetaste warten (für die Startmenü-Verknüpfung)
        #[arg(long, hide = true)]
        pause: bool,
    },
}

mod update;

fn main() {
    let cli = Cli::parse();
    let mut pause_at_end = false;
    let result = match cli.command {
        Command::Update { check, yes, pause } => {
            pause_at_end = pause;
            update::run(update::Options {
                check_only: check,
                yes,
            })
        }
        command => run(command),
    };
    if let Err(e) = &result {
        eprintln!("Fehler: {e:#}");
    }
    if pause_at_end {
        println!("\nWeiter mit der Eingabetaste …");
        let _ = std::io::stdin().read_line(&mut String::new());
    }
    if result.is_err() {
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn run(_command: Command) -> Result<()> {
    anyhow::bail!("g19screen-setup läuft nur unter Windows")
}

#[cfg(windows)]
fn run(command: Command) -> Result<()> {
    match command {
        Command::Install { inf } => win::install(&inf),
        Command::Uninstall => win::uninstall(),
        Command::Update { .. } => unreachable!("wird in main behandelt"),
    }
}

#[cfg(windows)]
mod win {
    use std::path::Path;

    use anyhow::{bail, Context, Result};
    use windows::{
        core::{GUID, HSTRING, PCWSTR},
        Win32::{
            Devices::DeviceAndDriverInstallation::{
                DiUninstallDevice, SetupDiCallClassInstaller, SetupDiCreateDeviceInfoList,
                SetupDiCreateDeviceInfoW, SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo,
                SetupDiGetClassDevsW, SetupDiGetDeviceRegistryPropertyW, SetupDiGetINFClassW,
                SetupDiSetDeviceRegistryPropertyW, UpdateDriverForPlugAndPlayDevicesW,
                DICD_GENERATE_ID, DIF_REGISTERDEVICE, DIGCF_ALLCLASSES, HDEVINFO,
                INSTALLFLAG_FORCE, SPDRP_HARDWAREID, SP_DEVINFO_DATA,
            },
            Foundation::{BOOL, HWND},
        },
    };

    use super::HARDWARE_ID;

    struct DevInfoList(HDEVINFO);

    impl Drop for DevInfoList {
        fn drop(&mut self) {
            // SAFETY: Liste gehört uns.
            let _ = unsafe { SetupDiDestroyDeviceInfoList(self.0) };
        }
    }

    /// UTF-16-Mehrfachstring („REG_MULTI_SZ“) mit doppelter Null am Ende.
    fn multi_sz(s: &str) -> Vec<u8> {
        s.encode_utf16()
            .chain([0, 0])
            .flat_map(u16::to_le_bytes)
            .collect()
    }

    pub fn install(inf: &Path) -> Result<()> {
        let inf = std::fs::canonicalize(inf)
            .with_context(|| format!("INF-Datei {} nicht gefunden", inf.display()))?;
        // canonicalize liefert \\?\-Pfade, die SetupAPI nicht mag.
        let inf_str = inf
            .to_string_lossy()
            .trim_start_matches(r"\\?\")
            .to_string();
        let inf_h = HSTRING::from(inf_str.as_str());

        let existing = find_devices()?;
        if existing.len() > 1 {
            bail!(
                "Mehrere G19Screen-Geräte gefunden ({}), bitte zuerst `uninstall` ausführen",
                existing.len()
            );
        }
        if !existing.is_empty() {
            println!("G19Screen-Gerät existiert bereits, aktualisiere nur den Treiber.");
        } else {
            let mut class_guid = GUID::zeroed();
            let mut class_name = [0u16; 64];
            // SAFETY: Puffer sind gültig.
            unsafe { SetupDiGetINFClassW(&inf_h, &mut class_guid, &mut class_name, None) }
                .context("Klasse der INF-Datei nicht lesbar")?;

            // SAFETY: Standardaufrufe der SetupAPI.
            let list = DevInfoList(unsafe {
                SetupDiCreateDeviceInfoList(Some(&class_guid), HWND::default())
            }?);
            let mut dev = SP_DEVINFO_DATA {
                cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32,
                ..Default::default()
            };
            // SAFETY: wie oben
            unsafe {
                SetupDiCreateDeviceInfoW(
                    list.0,
                    PCWSTR(class_name.as_ptr()),
                    &class_guid,
                    PCWSTR::null(),
                    HWND::default(),
                    DICD_GENERATE_ID,
                    Some(&mut dev),
                )
            }
            .context("Geräteeintrag konnte nicht angelegt werden")?;

            let hwid = multi_sz(HARDWARE_ID);
            // SAFETY: wie oben
            unsafe {
                SetupDiSetDeviceRegistryPropertyW(list.0, &mut dev, SPDRP_HARDWAREID, Some(&hwid))
            }
            .context("Hardware-ID konnte nicht gesetzt werden")?;
            // SAFETY: wie oben
            unsafe { SetupDiCallClassInstaller(DIF_REGISTERDEVICE, list.0, Some(&dev)) }
                .context("Gerät konnte nicht registriert werden")?;
            println!("Gerät {HARDWARE_ID} angelegt.");
        }

        let mut reboot = BOOL(0);
        // SAFETY: Parameter sind gültig.
        unsafe {
            UpdateDriverForPlugAndPlayDevicesW(
                HWND::default(),
                &HSTRING::from(HARDWARE_ID),
                &inf_h,
                INSTALLFLAG_FORCE,
                Some(&mut reboot),
            )
        }
        .context(
            "Treiber konnte nicht installiert werden. Ist das Zertifikat als vertrauenswürdig eingetragen? (siehe README)",
        )?;

        println!("Treiber installiert.");
        if reboot.as_bool() {
            println!("Windows verlangt einen Neustart.");
        }
        Ok(())
    }

    pub fn uninstall() -> Result<()> {
        let devices = find_devices()?;
        if devices.is_empty() {
            println!("Kein G19Screen-Gerät gefunden.");
            return Ok(());
        }
        // SAFETY: Standardaufruf der SetupAPI.
        let list = DevInfoList(unsafe {
            SetupDiGetClassDevsW(None, PCWSTR::null(), HWND::default(), DIGCF_ALLCLASSES)
        }?);
        let mut removed = 0;
        for index in devices {
            let mut dev = SP_DEVINFO_DATA {
                cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32,
                ..Default::default()
            };
            // SAFETY: Index stammt aus derselben Aufzählung.
            if unsafe { SetupDiEnumDeviceInfo(list.0, index, &mut dev) }.is_ok() {
                // SAFETY: gültiger Geräteeintrag
                unsafe { DiUninstallDevice(HWND::default(), list.0, &dev, 0, None) }
                    .context("Gerät konnte nicht entfernt werden")?;
                removed += 1;
            }
        }
        println!("{removed} G19Screen-Gerät(e) entfernt.");
        Ok(())
    }

    /// Indizes aller Geräte mit unserer Hardware-ID in der Liste aller Geräte.
    fn find_devices() -> Result<Vec<u32>> {
        // SAFETY: Standardaufruf der SetupAPI.
        let list = DevInfoList(unsafe {
            SetupDiGetClassDevsW(None, PCWSTR::null(), HWND::default(), DIGCF_ALLCLASSES)
        }?);
        let mut found = Vec::new();
        let mut buf = vec![0u8; 1024];
        for index in 0.. {
            let mut dev = SP_DEVINFO_DATA {
                cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32,
                ..Default::default()
            };
            // SAFETY: gültige Liste
            if unsafe { SetupDiEnumDeviceInfo(list.0, index, &mut dev) }.is_err() {
                break;
            }
            buf.fill(0);
            // SAFETY: Puffer ist gültig.
            if unsafe {
                SetupDiGetDeviceRegistryPropertyW(
                    list.0,
                    &dev,
                    SPDRP_HARDWAREID,
                    None,
                    Some(&mut buf),
                    None,
                )
            }
            .is_err()
            {
                continue;
            }
            let wide: Vec<u16> = buf
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes(*c))
                .collect();
            let ids = String::from_utf16_lossy(&wide);
            if ids
                .split('\0')
                .any(|id| id.eq_ignore_ascii_case(HARDWARE_ID))
            {
                found.push(index);
            }
        }
        if found.len() > 1 {
            bail!(
                "Mehrere G19Screen-Geräte gefunden ({}), bitte zuerst `uninstall` ausführen",
                found.len()
            );
        }
        Ok(found)
    }
}
