// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende
//
// Nach dem Vorbild von virtual-display-rs (MIT, Copyright (c) 2024 Cherry).

//! `DriverEntry` und das Anlegen des Geräts.

use log::{error, info};
use wdf_umdf::{
    IddCxDeviceInitConfig, IddCxDeviceInitialize, WdfDeviceCreate,
    WdfDeviceInitSetPnpPowerEventCallbacks, WdfDriverCreate,
};
use wdf_umdf_sys::{
    _DRIVER_OBJECT, _UNICODE_STRING, IDD_CX_CLIENT_CONFIG, NTSTATUS, WDFDEVICE_INIT, WDFDRIVER__,
    WDFOBJECT, WDF_DRIVER_CONFIG, WDF_OBJECT_ATTRIBUTES, WDF_PNPPOWER_EVENT_CALLBACKS,
};

use crate::callbacks::{
    adapter_commit_modes, adapter_init_finished, assign_swap_chain, device_d0_entry,
    monitor_get_default_modes, monitor_query_modes, parse_monitor_description, unassign_swap_chain,
};
use crate::context::DeviceContext;

/// Einstiegspunkt des Treibers (siehe `DRIVER_INITIALIZE`).
#[no_mangle]
extern "C-unwind" fn DriverEntry(
    driver_object: *mut _DRIVER_OBJECT,
    registry_path: *mut _UNICODE_STRING,
) -> NTSTATUS {
    crate::logger::init();
    crate::logger::set_panic_hook();
    info!("G19Screen-Treiber v{} startet", env!("CARGO_PKG_VERSION"));

    let mut attributes = WDF_OBJECT_ATTRIBUTES::init();
    let mut config = WDF_DRIVER_CONFIG::init(Some(driver_add));

    // SAFETY: Parameter stammen direkt vom Framework.
    unsafe {
        WdfDriverCreate(
            driver_object,
            registry_path,
            Some(&mut attributes),
            &mut config,
            None,
        )
    }
    .into()
}

extern "C-unwind" fn driver_add(
    _driver: *mut WDFDRIVER__,
    mut init: *mut WDFDEVICE_INIT,
) -> NTSTATUS {
    let mut callbacks = WDF_PNPPOWER_EVENT_CALLBACKS::init();
    callbacks.EvtDeviceD0Entry = Some(device_d0_entry);

    // SAFETY: `init` stammt vom Framework.
    unsafe {
        _ = WdfDeviceInitSetPnpPowerEventCallbacks(init, &mut callbacks);
    }

    let Some(mut config) = IDD_CX_CLIENT_CONFIG::init() else {
        error!("IDD_CX_CLIENT_CONFIG konnte nicht angelegt werden");
        return NTSTATUS::STATUS_NOT_FOUND;
    };

    config.EvtIddCxAdapterInitFinished = Some(adapter_init_finished);
    config.EvtIddCxParseMonitorDescription = Some(parse_monitor_description);
    config.EvtIddCxMonitorGetDefaultDescriptionModes = Some(monitor_get_default_modes);
    config.EvtIddCxMonitorQueryTargetModes = Some(monitor_query_modes);
    config.EvtIddCxAdapterCommitModes = Some(adapter_commit_modes);
    config.EvtIddCxMonitorAssignSwapChain = Some(assign_swap_chain);
    config.EvtIddCxMonitorUnassignSwapChain = Some(unassign_swap_chain);

    // SAFETY: `init` ist gültig.
    let init_data = unsafe { &mut *init };
    // SAFETY: `init_data` und `config` sind gültig.
    if let Err(e) = unsafe { IddCxDeviceInitConfig(init_data, &config) } {
        error!("IddCxDeviceInitConfig fehlgeschlagen: {e:?}");
        return e.into();
    }

    // SAFETY: Typinformation ist statisch.
    let mut attributes =
        WDF_OBJECT_ATTRIBUTES::init_context_type(unsafe { DeviceContext::get_type_info() });
    attributes.EvtCleanupCallback = Some(event_cleanup);

    let mut device = std::ptr::null_mut();
    // SAFETY: Parameter sind gültig.
    if let Err(e) = unsafe { WdfDeviceCreate(&mut init, Some(&mut attributes), &mut device) } {
        error!("WdfDeviceCreate fehlgeschlagen: {e:?}");
        return e.into();
    }

    // SAFETY: `device` wurde eben angelegt.
    if let Err(e) = unsafe { IddCxDeviceInitialize(device) } {
        error!("IddCxDeviceInitialize fehlgeschlagen: {e:?}");
        return e.into();
    }

    let context = DeviceContext::new(device);
    // SAFETY: frisches Objekt mit passendem Kontexttyp.
    unsafe { context.init(device as WDFOBJECT).into() }
}

unsafe extern "C-unwind" fn event_cleanup(wdf_object: WDFOBJECT) {
    // SAFETY: Kontext wurde in `driver_add` angelegt.
    _ = unsafe { DeviceContext::drop(wdf_object) };
}
