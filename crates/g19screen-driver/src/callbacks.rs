// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende
//
// Nach dem Vorbild von virtual-display-rs (MIT, Copyright (c) 2024 Cherry).

//! Rückruffunktionen, die IddCx aufruft.

use std::{
    mem::{self, MaybeUninit},
    ptr::NonNull,
};

use log::{error, info};
use wdf_umdf_sys::{
    __BindgenBitfieldUnit, DISPLAYCONFIG_VIDEO_SIGNAL_INFO__bindgen_ty_1,
    DISPLAYCONFIG_VIDEO_SIGNAL_INFO__bindgen_ty_1__bindgen_ty_1, DISPLAYCONFIG_2DREGION,
    DISPLAYCONFIG_RATIONAL, DISPLAYCONFIG_SCANLINE_ORDERING, DISPLAYCONFIG_TARGET_MODE,
    DISPLAYCONFIG_VIDEO_SIGNAL_INFO, IDARG_IN_ADAPTER_INIT_FINISHED, IDARG_IN_COMMITMODES,
    IDARG_IN_GETDEFAULTDESCRIPTIONMODES, IDARG_IN_PARSEMONITORDESCRIPTION,
    IDARG_IN_QUERYTARGETMODES, IDARG_IN_SETSWAPCHAIN, IDARG_OUT_GETDEFAULTDESCRIPTIONMODES,
    IDARG_OUT_PARSEMONITORDESCRIPTION, IDARG_OUT_QUERYTARGETMODES, IDDCX_ADAPTER__,
    IDDCX_MONITOR_MODE, IDDCX_MONITOR_MODE_ORIGIN, IDDCX_MONITOR__, IDDCX_TARGET_MODE, NTSTATUS,
    WDFDEVICE, WDF_POWER_DEVICE_STATE,
};

use crate::context::{create_monitor, AdapterObject, DeviceContext, MonitorContext, ADAPTER};

/// Bildwiederholrate des Monitors.
pub const REFRESH_RATE: u32 = 60;

/// Angebotene Auflösungen. 320×240 ist die echte Auflösung der G19.
/// 640×480 dient als Rückfallebene, falls Windows kleinere Modi verwirft;
/// der Dienst skaliert dann auf 320×240 herunter.
pub const MODES: [(u32, u32); 2] = [(320, 240), (640, 480)];

pub extern "C-unwind" fn adapter_init_finished(
    adapter_object: *mut IDDCX_ADAPTER__,
    _p_in_args: *const IDARG_IN_ADAPTER_INIT_FINISHED,
) -> NTSTATUS {
    let Some(adapter_ptr) = NonNull::new(adapter_object) else {
        error!("Adapter-Zeiger war null");
        return NTSTATUS::STATUS_INVALID_ADDRESS;
    };

    if ADAPTER.set(AdapterObject(adapter_ptr)).is_err() {
        error!("Adapter war bereits gesetzt");
        return NTSTATUS::STATUS_ADAPTER_HARDWARE_ERROR;
    }

    match create_monitor() {
        Ok(()) => {
            info!("G19-Monitor angemeldet");
            NTSTATUS::STATUS_SUCCESS
        }
        Err(e) => {
            error!("Monitor konnte nicht angelegt werden: {e}");
            NTSTATUS::STATUS_DRIVER_INTERNAL_ERROR
        }
    }
}

pub extern "C-unwind" fn device_d0_entry(
    device: WDFDEVICE,
    _previous_state: WDF_POWER_DEVICE_STATE,
) -> NTSTATUS {
    // SAFETY: Kontext wurde in `driver_add` angelegt.
    unsafe {
        DeviceContext::get_mut(device.cast(), |context| {
            if let Err(e) = context.init_adapter() {
                error!("Adapter konnte nicht initialisiert werden: {e}");
            }
        })
        .into()
    }
}

fn additional_signal_info(
    v_sync_freq_divider: u32,
) -> DISPLAYCONFIG_VIDEO_SIGNAL_INFO__bindgen_ty_1 {
    DISPLAYCONFIG_VIDEO_SIGNAL_INFO__bindgen_ty_1 {
        // SAFETY: Bitfeld-Einheit und Struktur haben dieselbe Größe und Darstellung.
        AdditionalSignalInfo: unsafe {
            mem::transmute::<
                __BindgenBitfieldUnit<[u8; 4]>,
                DISPLAYCONFIG_VIDEO_SIGNAL_INFO__bindgen_ty_1__bindgen_ty_1,
            >(
                DISPLAYCONFIG_VIDEO_SIGNAL_INFO__bindgen_ty_1__bindgen_ty_1::new_bitfield_1(
                    255,
                    v_sync_freq_divider,
                    0,
                ),
            )
        },
    }
}

fn display_info(width: u32, height: u32, refresh_rate: u32) -> DISPLAYCONFIG_VIDEO_SIGNAL_INFO {
    let clock_rate = refresh_rate * (height + 4) * (height + 4) + 1000;

    DISPLAYCONFIG_VIDEO_SIGNAL_INFO {
        pixelRate: u64::from(clock_rate),
        hSyncFreq: DISPLAYCONFIG_RATIONAL {
            Numerator: clock_rate,
            Denominator: height + 4,
        },
        vSyncFreq: DISPLAYCONFIG_RATIONAL {
            Numerator: clock_rate,
            Denominator: (height + 4) * (height + 4),
        },
        activeSize: DISPLAYCONFIG_2DREGION {
            cx: width,
            cy: height,
        },
        totalSize: DISPLAYCONFIG_2DREGION {
            cx: width + 4,
            cy: height + 4,
        },
        __bindgen_anon_1: additional_signal_info(0),
        scanLineOrdering:
            DISPLAYCONFIG_SCANLINE_ORDERING::DISPLAYCONFIG_SCANLINE_ORDERING_PROGRESSIVE,
    }
}

fn target_mode(width: u32, height: u32, refresh_rate: u32) -> IDDCX_TARGET_MODE {
    let total_size = DISPLAYCONFIG_2DREGION {
        cx: width,
        cy: height,
    };

    IDDCX_TARGET_MODE {
        Size: mem::size_of::<IDDCX_TARGET_MODE>() as u32,
        TargetVideoSignalInfo: DISPLAYCONFIG_TARGET_MODE {
            targetVideoSignalInfo: DISPLAYCONFIG_VIDEO_SIGNAL_INFO {
                pixelRate: u64::from(refresh_rate) * u64::from(width) * u64::from(height),
                hSyncFreq: DISPLAYCONFIG_RATIONAL {
                    Numerator: refresh_rate * height,
                    Denominator: 1,
                },
                vSyncFreq: DISPLAYCONFIG_RATIONAL {
                    Numerator: refresh_rate,
                    Denominator: 1,
                },
                totalSize: total_size,
                activeSize: total_size,
                scanLineOrdering:
                    DISPLAYCONFIG_SCANLINE_ORDERING::DISPLAYCONFIG_SCANLINE_ORDERING_PROGRESSIVE,
                __bindgen_anon_1: additional_signal_info(1),
            },
        },
        ..Default::default()
    }
}

pub extern "C-unwind" fn parse_monitor_description(
    p_in_args: *const IDARG_IN_PARSEMONITORDESCRIPTION,
    p_out_args: *mut IDARG_OUT_PARSEMONITORDESCRIPTION,
) -> NTSTATUS {
    // SAFETY: Zeiger stammen von IddCx.
    let in_args = unsafe { &*p_in_args };
    // SAFETY: wie oben
    let out_args = unsafe { &mut *p_out_args };

    let count = MODES.len() as u32;
    out_args.MonitorModeBufferOutputCount = count;
    if in_args.MonitorModeBufferInputCount < count {
        // Ohne Puffer fragt IddCx nur nach der Anzahl.
        return if in_args.MonitorModeBufferInputCount > 0 {
            NTSTATUS::STATUS_BUFFER_TOO_SMALL
        } else {
            NTSTATUS::STATUS_SUCCESS
        };
    }

    // SAFETY: IddCx stellt mindestens `count` Einträge bereit.
    let out_modes = unsafe {
        std::slice::from_raw_parts_mut(
            in_args
                .pMonitorModes
                .cast::<MaybeUninit<IDDCX_MONITOR_MODE>>(),
            count as usize,
        )
    };
    for (&(w, h), out) in MODES.iter().zip(out_modes.iter_mut()) {
        out.write(IDDCX_MONITOR_MODE {
            Size: mem::size_of::<IDDCX_MONITOR_MODE>() as u32,
            Origin: IDDCX_MONITOR_MODE_ORIGIN::IDDCX_MONITOR_MODE_ORIGIN_MONITORDESCRIPTOR,
            MonitorVideoSignalInfo: display_info(w, h, REFRESH_RATE),
        });
    }

    // 320×240 ist die bevorzugte Auflösung.
    out_args.PreferredMonitorModeIdx = 0;
    NTSTATUS::STATUS_SUCCESS
}

pub extern "C-unwind" fn monitor_get_default_modes(
    _monitor_object: *mut IDDCX_MONITOR__,
    _p_in_args: *const IDARG_IN_GETDEFAULTDESCRIPTIONMODES,
    _p_out_args: *mut IDARG_OUT_GETDEFAULTDESCRIPTIONMODES,
) -> NTSTATUS {
    // Wird nur ohne EDID aufgerufen; wir liefern immer eine EDID.
    NTSTATUS::STATUS_NOT_IMPLEMENTED
}

pub extern "C-unwind" fn monitor_query_modes(
    _monitor_object: *mut IDDCX_MONITOR__,
    p_in_args: *const IDARG_IN_QUERYTARGETMODES,
    p_out_args: *mut IDARG_OUT_QUERYTARGETMODES,
) -> NTSTATUS {
    let count = MODES.len() as u32;
    // SAFETY: Zeiger stammen von IddCx.
    let out_args = unsafe { &mut *p_out_args };
    out_args.TargetModeBufferOutputCount = count;

    // SAFETY: wie oben
    let in_args = unsafe { &*p_in_args };
    if in_args.TargetModeBufferInputCount >= count {
        // SAFETY: IddCx stellt mindestens `count` Einträge bereit.
        let out_modes = unsafe {
            std::slice::from_raw_parts_mut(
                in_args
                    .pTargetModes
                    .cast::<MaybeUninit<IDDCX_TARGET_MODE>>(),
                count as usize,
            )
        };
        for (&(w, h), out) in MODES.iter().zip(out_modes.iter_mut()) {
            out.write(target_mode(w, h, REFRESH_RATE));
        }
    }

    NTSTATUS::STATUS_SUCCESS
}

pub extern "C-unwind" fn adapter_commit_modes(
    _adapter_object: *mut IDDCX_ADAPTER__,
    _p_in_args: *const IDARG_IN_COMMITMODES,
) -> NTSTATUS {
    NTSTATUS::STATUS_SUCCESS
}

pub extern "C-unwind" fn assign_swap_chain(
    monitor_object: *mut IDDCX_MONITOR__,
    p_in_args: *const IDARG_IN_SETSWAPCHAIN,
) -> NTSTATUS {
    // SAFETY: Zeiger stammt von IddCx.
    let p_in_args = unsafe { &*p_in_args };

    // SAFETY: Monitor-Kontext wurde in `create_monitor` angelegt.
    unsafe {
        MonitorContext::get_mut(monitor_object.cast(), |context| {
            context.assign_swap_chain(
                p_in_args.hSwapChain,
                p_in_args.RenderAdapterLuid,
                p_in_args.hNextSurfaceAvailable,
            );
        })
        .into()
    }
}

pub extern "C-unwind" fn unassign_swap_chain(monitor_object: *mut IDDCX_MONITOR__) -> NTSTATUS {
    // SAFETY: Monitor-Kontext wurde in `create_monitor` angelegt.
    unsafe {
        MonitorContext::get_mut(monitor_object.cast(), |context| {
            context.unassign_swap_chain();
        })
        .into()
    }
}
