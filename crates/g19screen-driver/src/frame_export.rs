// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Kopiert Bilder aus der Swap-Chain in den Shared Memory für den Dienst.

use std::{
    ffi::c_void,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::{Duration, Instant},
};

use g19screen_ipc::{windows_shm::SharedFrameWriter, IpcError};
use log::{error, info, warn};
use windows::{
    core::Interface,
    Win32::Graphics::{
        Direct3D11::{
            ID3D11Texture2D, D3D11_CPU_ACCESS_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_READ,
            D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
        },
        Dxgi::{
            Common::{
                DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_B8G8R8A8_UNORM_SRGB, DXGI_SAMPLE_DESC,
            },
            IDXGIResource,
        },
    },
};

use crate::direct_3d_device::Direct3DDevice;

/// Höchstens so viele Bilder pro Sekunde werden kopiert. Mehr schafft die
/// USB-Verbindung der G19 ohnehin nicht.
const MAX_FPS: u32 = 30;

/// Der Schreiber wird nur einmal angelegt und über Swap-Chain-Wechsel hinweg
/// behalten, damit die Bildnummern fortlaufend bleiben.
static WRITER: Mutex<Option<SharedFrameWriter>> = Mutex::new(None);

/// Fehler beim Anlegen nur einmal protokollieren.
static CREATE_ERROR_LOGGED: AtomicBool = AtomicBool::new(false);

pub struct FrameExporter {
    staging: Option<(ID3D11Texture2D, u32, u32)>,
    last_copy: Option<Instant>,
    warned_format: bool,
}

impl FrameExporter {
    pub fn new() -> Self {
        Self {
            staging: None,
            last_copy: None,
            warned_format: false,
        }
    }

    /// Kopiert das aktuelle Bild, sofern seit dem letzten genug Zeit vergangen ist.
    ///
    /// # Safety
    /// `surface` muss der `pSurface`-Zeiger eines eben erworbenen
    /// Swap-Chain-Puffers sein.
    pub unsafe fn export(&mut self, device: &Direct3DDevice, surface: *mut c_void) {
        let interval = Duration::from_secs(1) / MAX_FPS;
        if self.last_copy.is_some_and(|t| t.elapsed() < interval) {
            return;
        }
        self.last_copy = Some(Instant::now());

        // SAFETY: vom Aufrufer zugesichert; geliehen, ohne Referenzzähler zu ändern.
        let Some(resource) = (unsafe { IDXGIResource::from_raw_borrowed(&surface) }) else {
            return;
        };
        if let Err(e) = self.copy(device, resource) {
            error!("Bild konnte nicht kopiert werden: {e}");
        }
    }

    fn copy(
        &mut self,
        device: &Direct3DDevice,
        resource: &IDXGIResource,
    ) -> windows::core::Result<()> {
        let texture: ID3D11Texture2D = resource.cast()?;
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: gültige Textur und Ausgabestruktur
        unsafe { texture.GetDesc(&mut desc) };

        if desc.Format != DXGI_FORMAT_B8G8R8A8_UNORM
            && desc.Format != DXGI_FORMAT_B8G8R8A8_UNORM_SRGB
        {
            if !self.warned_format {
                warn!("Nicht unterstütztes Bildformat {:?}", desc.Format);
                self.warned_format = true;
            }
            return Ok(());
        }

        let staging = match &self.staging {
            Some((t, w, h)) if *w == desc.Width && *h == desc.Height => t.clone(),
            _ => {
                let staging_desc = D3D11_TEXTURE2D_DESC {
                    Width: desc.Width,
                    Height: desc.Height,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: desc.Format,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    Usage: D3D11_USAGE_STAGING,
                    BindFlags: 0,
                    CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                    MiscFlags: 0,
                };
                let mut tex = None;
                // SAFETY: gültige Beschreibung
                unsafe {
                    device
                        .device
                        .CreateTexture2D(&staging_desc, None, Some(&mut tex))?
                };
                let tex = tex.ok_or_else(windows::core::Error::empty)?;
                info!("Bildgröße {}×{}", desc.Width, desc.Height);
                self.staging = Some((tex.clone(), desc.Width, desc.Height));
                tex
            }
        };

        let ctx = &device.device_context;
        // SAFETY: beide Texturen gehören zum selben Gerät und haben dasselbe Format.
        unsafe { ctx.CopyResource(&staging, &texture) };

        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: Staging-Textur ist CPU-lesbar.
        unsafe { ctx.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))? };

        let pitch = mapped.RowPitch as usize;
        let base = mapped.pData.cast::<u8>().cast_const();
        let (width, height) = (desc.Width, desc.Height);

        let result = with_writer(|writer| {
            writer.write_rows(width, height, |y, dst| {
                // SAFETY: Zeile y liegt innerhalb der gemappten Textur.
                let src = unsafe { std::slice::from_raw_parts(base.add(y * pitch), dst.len()) };
                dst.copy_from_slice(src);
                Ok::<(), IpcError>(())
            })
        });

        // SAFETY: wurde oben gemappt
        unsafe { ctx.Unmap(&staging, 0) };

        if let Some(Err(e)) = result {
            warn!("Bild konnte nicht übergeben werden: {e}");
        }
        Ok(())
    }
}

/// Führt `f` mit dem (bei Bedarf neu angelegten) Schreiber aus.
fn with_writer<R>(f: impl FnOnce(&mut SharedFrameWriter) -> R) -> Option<R> {
    let mut guard = WRITER.lock().ok()?;
    if guard.is_none() {
        match SharedFrameWriter::create() {
            Ok(w) => {
                info!("Shared Memory für den Dienst angelegt");
                *guard = Some(w);
            }
            Err(e) => {
                if !CREATE_ERROR_LOGGED.swap(true, Ordering::Relaxed) {
                    error!("Shared Memory konnte nicht angelegt werden: {e}");
                }
                return None;
            }
        }
    }
    guard.as_mut().map(f)
}
