// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende
//
// Nach dem Vorbild von virtual-display-rs (MIT, Copyright (c) 2024 Cherry).

//! Geräte- und Monitor-Kontext.

use std::{
    mem::{self, size_of},
    ptr::{addr_of_mut, NonNull},
    sync::OnceLock,
};

use log::error;
use wdf_umdf::{
    IddCxAdapterInitAsync, IddCxMonitorArrival, IddCxMonitorCreate, WdfObjectDelete,
    WDF_DECLARE_CONTEXT_TYPE,
};
use wdf_umdf_sys::{
    DISPLAYCONFIG_VIDEO_OUTPUT_TECHNOLOGY, HANDLE, IDARG_IN_ADAPTER_INIT, IDARG_IN_MONITORCREATE,
    IDARG_OUT_ADAPTER_INIT, IDARG_OUT_MONITORARRIVAL, IDARG_OUT_MONITORCREATE, IDDCX_ADAPTER,
    IDDCX_ADAPTER_CAPS, IDDCX_ADAPTER__, IDDCX_ENDPOINT_DIAGNOSTIC_INFO, IDDCX_ENDPOINT_VERSION,
    IDDCX_FEATURE_IMPLEMENTATION, IDDCX_MONITOR, IDDCX_MONITOR_DESCRIPTION,
    IDDCX_MONITOR_DESCRIPTION_TYPE, IDDCX_MONITOR_INFO, IDDCX_SWAPCHAIN, IDDCX_TRANSMISSION_TYPE,
    LUID, WDFDEVICE, WDFOBJECT, WDF_OBJECT_ATTRIBUTES,
};
use windows::core::{w, GUID};

use crate::{direct_3d_device::Direct3DDevice, edid, swap_chain_processor::SwapChainProcessor};

/// Der IddCx-Adapter, gesetzt in `adapter_init_finished`.
pub static ADAPTER: OnceLock<AdapterObject> = OnceLock::new();

pub struct AdapterObject(pub NonNull<IDDCX_ADAPTER__>);
// SAFETY: Das Handle wird vom Framework verwaltet und ist threadübergreifend nutzbar.
unsafe impl Sync for AdapterObject {}
// SAFETY: wie oben
unsafe impl Send for AdapterObject {}

pub struct DeviceContext {
    device: WDFDEVICE,
    adapter: Option<IDDCX_ADAPTER>,
}

// SAFETY: Rohzeiger werden vom Framework verwaltet.
unsafe impl Send for DeviceContext {}
// SAFETY: wie oben
unsafe impl Sync for DeviceContext {}

/// Kontext eines Monitors. Das Feld `device` verlangt das Kontext-Makro.
pub struct MonitorContext {
    device: IDDCX_MONITOR,
    swap_chain_processor: Option<SwapChainProcessor>,
}

// SAFETY: Rohzeiger werden vom Framework verwaltet.
unsafe impl Send for MonitorContext {}
// SAFETY: wie oben
unsafe impl Sync for MonitorContext {}

WDF_DECLARE_CONTEXT_TYPE!(pub DeviceContext);
WDF_DECLARE_CONTEXT_TYPE!(pub MonitorContext);

/// Fehler beim Anlegen von Adapter oder Monitor. Bewusst ohne `Debug`,
/// damit die allgemeine `From`-Umwandlung unten möglich ist.
pub struct ContextError(String);

impl std::fmt::Display for ContextError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl<E: std::fmt::Debug> From<E> for ContextError {
    fn from(e: E) -> Self {
        ContextError(format!("{e:?}"))
    }
}

impl DeviceContext {
    pub fn new(device: WDFDEVICE) -> Self {
        Self {
            device,
            adapter: None,
        }
    }

    pub fn init_adapter(&mut self) -> Result<(), ContextError> {
        let mut version = IDDCX_ENDPOINT_VERSION {
            Size: size_of::<IDDCX_ENDPOINT_VERSION>() as u32,
            MajorVer: env!("CARGO_PKG_VERSION_MAJOR").parse::<u32>()?,
            MinorVer: env!("CARGO_PKG_VERSION_MINOR").parse::<u32>()?,
            Build: env!("CARGO_PKG_VERSION_PATCH").parse::<u32>()?,
            ..Default::default()
        };

        let mut adapter_caps = IDDCX_ADAPTER_CAPS {
            Size: size_of::<IDDCX_ADAPTER_CAPS>() as u32,
            MaxMonitorsSupported: 1,
            EndPointDiagnostics: IDDCX_ENDPOINT_DIAGNOSTIC_INFO {
                Size: size_of::<IDDCX_ENDPOINT_DIAGNOSTIC_INFO>() as u32,
                GammaSupport: IDDCX_FEATURE_IMPLEMENTATION::IDDCX_FEATURE_IMPLEMENTATION_NONE,
                TransmissionType: IDDCX_TRANSMISSION_TYPE::IDDCX_TRANSMISSION_TYPE_WIRED_OTHER,
                pEndPointFriendlyName: w!("G19Screen").as_ptr(),
                pEndPointManufacturerName: w!("G19Screen-Projekt").as_ptr(),
                pEndPointModelName: w!("G19 LCD").as_ptr(),
                pFirmwareVersion: addr_of_mut!(version).cast(),
                pHardwareVersion: addr_of_mut!(version).cast(),
            },
            ..Default::default()
        };

        // SAFETY: Typinformation ist statisch.
        let mut attr = WDF_OBJECT_ATTRIBUTES::init_context_type(unsafe { Self::get_type_info() });

        let adapter_init = IDARG_IN_ADAPTER_INIT {
            WdfDevice: self.device,
            pCaps: addr_of_mut!(adapter_caps).cast(),
            ObjectAttributes: addr_of_mut!(attr).cast(),
        };

        let mut adapter_init_out = IDARG_OUT_ADAPTER_INIT::default();
        // SAFETY: Parameter sind gültig.
        unsafe { IddCxAdapterInitAsync(&adapter_init, &mut adapter_init_out)? };

        self.adapter = Some(adapter_init_out.AdapterObject);
        // SAFETY: Adapter-Objekt wurde mit unserem Kontexttyp angelegt.
        unsafe { self.clone_into(adapter_init_out.AdapterObject as WDFOBJECT)? };

        Ok(())
    }
}

/// Legt den G19-Monitor an und meldet ihn bei Windows an.
pub fn create_monitor() -> Result<(), ContextError> {
    let adapter = ADAPTER
        .get()
        .ok_or_else(|| ContextError("Adapter fehlt".into()))?
        .0
        .as_ptr();

    // SAFETY: Typinformation ist statisch.
    let mut attr =
        WDF_OBJECT_ATTRIBUTES::init_context_type(unsafe { MonitorContext::get_type_info() });
    let mut edid = edid::generate();

    let mut monitor_info = IDDCX_MONITOR_INFO {
        Size: size_of::<IDDCX_MONITOR_INFO>() as u32,
        // SAFETY: windows-rs GUID und die erzeugte _GUID haben dasselbe Layout (repr C).
        MonitorContainerId: unsafe { mem::transmute::<GUID, wdf_umdf_sys::_GUID>(GUID::new()?) },
        MonitorType:
            DISPLAYCONFIG_VIDEO_OUTPUT_TECHNOLOGY::DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INDIRECT_WIRED,
        ConnectorIndex: 0,
        MonitorDescription: IDDCX_MONITOR_DESCRIPTION {
            Size: size_of::<IDDCX_MONITOR_DESCRIPTION>() as u32,
            Type: IDDCX_MONITOR_DESCRIPTION_TYPE::IDDCX_MONITOR_DESCRIPTION_TYPE_EDID,
            DataSize: edid.len() as u32,
            pData: edid.as_mut_ptr().cast(),
        },
    };

    let monitor_create = IDARG_IN_MONITORCREATE {
        ObjectAttributes: &mut attr,
        pMonitorInfo: &mut monitor_info,
    };

    let mut monitor_create_out = IDARG_OUT_MONITORCREATE::default();
    // SAFETY: Parameter sind gültig.
    unsafe { IddCxMonitorCreate(adapter, &monitor_create, &mut monitor_create_out)? };

    // SAFETY: frisches Monitor-Objekt mit passendem Kontexttyp.
    unsafe {
        MonitorContext::new(monitor_create_out.MonitorObject)
            .init(monitor_create_out.MonitorObject as WDFOBJECT)?;
    }

    // Windows mitteilen, dass der Monitor „eingesteckt“ ist.
    let mut arrival_out = IDARG_OUT_MONITORARRIVAL::default();
    // SAFETY: Monitor-Objekt ist gültig.
    unsafe { IddCxMonitorArrival(monitor_create_out.MonitorObject, &mut arrival_out)? };

    Ok(())
}

impl MonitorContext {
    pub fn new(device: IDDCX_MONITOR) -> Self {
        Self {
            device,
            swap_chain_processor: None,
        }
    }

    pub fn assign_swap_chain(
        &mut self,
        swap_chain: IDDCX_SWAPCHAIN,
        render_adapter: LUID,
        new_frame_event: HANDLE,
    ) {
        // alten Verarbeitungs-Thread beenden
        drop(self.swap_chain_processor.take());

        let luid = windows::Win32::Foundation::LUID {
            LowPart: render_adapter.LowPart,
            HighPart: render_adapter.HighPart,
        };

        match Direct3DDevice::init(luid) {
            Ok(device) => {
                let mut processor = SwapChainProcessor::new();
                processor.run(swap_chain, device, new_frame_event);
                self.swap_chain_processor = Some(processor);
            }
            Err(e) => {
                error!("Direct3D konnte nicht initialisiert werden: {e:?}");
                // Swap-Chain löschen, damit Windows eine neue anlegt und es erneut versucht.
                // SAFETY: Swap-Chain-Handle stammt von IddCx.
                unsafe {
                    let _ = WdfObjectDelete(swap_chain.cast());
                }
            }
        }
    }

    pub fn unassign_swap_chain(&mut self) {
        self.swap_chain_processor.take();
    }

    #[allow(dead_code)]
    pub fn monitor(&self) -> IDDCX_MONITOR {
        self.device
    }
}
