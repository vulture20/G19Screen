// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende
//
// Aufbau und große Teile dieses Treibers stammen aus virtual-display-rs
// (https://github.com/MolotovCherry/virtual-display-rs, MIT,
// Copyright (c) 2024 Cherry). Siehe THIRD_PARTY_NOTICES.md.

//! G19Screen-Treiber: ein Indirect Display Driver (IddCx, UMDF), der einen
//! Monitor mit 320×240 Pixeln bei Windows anmeldet. Jedes Bild dieses
//! Monitors wird über Shared Memory (`g19screen-ipc`) an den
//! Hintergrunddienst übergeben, der es per USB an die G19 schickt.

#![cfg(windows)]
// Der Crate-Name bestimmt den DLL-Namen G19ScreenDriver.dll.
#![allow(non_snake_case)]

mod callbacks;
mod context;
mod direct_3d_device;
mod edid;
mod entry;
mod frame_export;
mod helpers;
mod logger;
mod swap_chain_processor;

use wdf_umdf_sys::{NTSTATUS, PUNICODE_STRING, PVOID};

//
// Einstiegspunkt des Frameworks. Er wird beim Laden des Treibers zuerst
// aufgerufen und ruft danach `DriverEntry` aus `entry.rs` auf.
//
#[link(
    name = "WdfDriverStubUm",
    kind = "static",
    modifiers = "+whole-archive"
)]
extern "C" {
    pub fn FxDriverEntryUm(
        LoaderInterface: PVOID,
        Context: PVOID,
        DriverObject: PVOID,
        RegistryPath: PUNICODE_STRING,
    ) -> NTSTATUS;
}
