// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Windows-Anbindung: benannter Shared Memory und Ereignis.

use std::time::Duration;

use windows::{
    core::{Error, HSTRING},
    Win32::{
        Foundation::{
            CloseHandle, LocalFree, BOOL, HANDLE, HLOCAL, INVALID_HANDLE_VALUE, WAIT_OBJECT_0,
        },
        Security::{
            Authorization::{
                ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
            },
            PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES,
        },
        System::{
            Memory::{
                CreateFileMappingW, MapViewOfFile, OpenFileMappingW, UnmapViewOfFile,
                FILE_MAP_ALL_ACCESS, FILE_MAP_READ, MEMORY_MAPPED_VIEW_ADDRESS, PAGE_READWRITE,
            },
            Threading::{
                CreateEventW, OpenEventW, SetEvent, WaitForSingleObject,
                SYNCHRONIZATION_SYNCHRONIZE,
            },
        },
    },
};

use crate::{
    FrameData, FrameReader, FrameWriter, IpcError, EVENT_NAME, MAPPING_NAME, MAPPING_SIZE,
};

/// Zugriffsrechte: System, Administratoren und LOCAL SERVICE (unter diesem
/// Konto läuft der Treiber) dürfen alles, angemeldete Benutzer nur lesen bzw.
/// auf das Ereignis warten.
const SDDL_MAPPING: &str = "D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;GA;;;LS)(A;;GR;;;IU)";
const SDDL_EVENT: &str = "D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;GA;;;LS)(A;;GRGX;;;IU)";

/// Fehler der Windows-Anbindung.
#[derive(Debug)]
pub enum ShmError {
    Windows(Error),
    Ipc(IpcError),
}

impl std::fmt::Display for ShmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ShmError::Windows(e) => write!(f, "Windows-Fehler: {e}"),
            ShmError::Ipc(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for ShmError {}

impl From<Error> for ShmError {
    fn from(e: Error) -> Self {
        ShmError::Windows(e)
    }
}

impl From<IpcError> for ShmError {
    fn from(e: IpcError) -> Self {
        ShmError::Ipc(e)
    }
}

struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: Handle gehört uns.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }
}

struct View(MEMORY_MAPPED_VIEW_ADDRESS);

impl Drop for View {
    fn drop(&mut self) {
        // SAFETY: View wurde von MapViewOfFile geliefert.
        let _ = unsafe { UnmapViewOfFile(self.0) };
    }
}

/// Sicherheitsbeschreibung aus einem SDDL-Text, wird beim Drop freigegeben.
pub(crate) struct SecurityDescriptor(PSECURITY_DESCRIPTOR);

impl SecurityDescriptor {
    pub(crate) fn from_sddl(sddl: &str) -> Result<Self, Error> {
        let mut sd = PSECURITY_DESCRIPTOR::default();
        // SAFETY: gültiger, nullterminierter String; Ausgabe wird mit LocalFree freigegeben.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                &HSTRING::from(sddl),
                SDDL_REVISION_1,
                &mut sd,
                None,
            )?;
        }
        Ok(Self(sd))
    }

    pub(crate) fn attributes(&self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: self.0 .0,
            bInheritHandle: BOOL(0),
        }
    }
}

// SAFETY: Die Beschreibung wird nach dem Anlegen nur noch gelesen und
// gehört allein diesem Wert.
unsafe impl Send for SecurityDescriptor {}

impl Drop for SecurityDescriptor {
    fn drop(&mut self) {
        // SAFETY: Speicher stammt von ConvertStringSecurityDescriptorToSecurityDescriptorW.
        unsafe {
            let _ = LocalFree(HLOCAL(self.0 .0));
        }
    }
}

/// Schreibende Seite im Treiber.
pub struct SharedFrameWriter {
    writer: FrameWriter,
    event: OwnedHandle,
    _view: View,
    _mapping: OwnedHandle,
}

// SAFETY: Handles und View dürfen von jedem Thread benutzt werden.
unsafe impl Send for SharedFrameWriter {}

impl SharedFrameWriter {
    /// Legt Speicherbereich und Ereignis an (oder öffnet sie, falls vorhanden).
    pub fn create() -> Result<Self, ShmError> {
        let sd_map = SecurityDescriptor::from_sddl(SDDL_MAPPING)?;
        let sd_evt = SecurityDescriptor::from_sddl(SDDL_EVENT)?;
        let sa_map = sd_map.attributes();
        let sa_evt = sd_evt.attributes();

        // SAFETY: Standardaufrufe der Win32-API mit gültigen Parametern.
        let mapping = OwnedHandle(unsafe {
            CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                Some(&sa_map),
                PAGE_READWRITE,
                0,
                MAPPING_SIZE as u32,
                &HSTRING::from(MAPPING_NAME),
            )?
        });
        // SAFETY: Handle ist gültig.
        let view = unsafe { MapViewOfFile(mapping.0, FILE_MAP_ALL_ACCESS, 0, 0, MAPPING_SIZE) };
        if view.Value.is_null() {
            return Err(Error::from_win32().into());
        }
        let view = View(view);
        // SAFETY: wie oben
        let event = OwnedHandle(unsafe {
            CreateEventW(Some(&sa_evt), false, false, &HSTRING::from(EVENT_NAME))?
        });
        // SAFETY: View ist MAPPING_SIZE groß, seitenausgerichtet und lebt so lange wie `self`.
        let writer = unsafe { FrameWriter::new(view.0.Value.cast())? };
        Ok(Self {
            writer,
            event,
            _view: view,
            _mapping: mapping,
        })
    }

    /// Schreibt ein Bild zeilenweise (siehe [`FrameWriter::write_rows`]) und
    /// benachrichtigt den Dienst.
    pub fn write_rows(
        &mut self,
        width: u32,
        height: u32,
        fill_row: impl FnMut(usize, &mut [u8]) -> Result<(), IpcError>,
    ) -> Result<(), ShmError> {
        self.writer.write_rows(width, height, fill_row)?;
        // SAFETY: Ereignis-Handle ist gültig.
        unsafe { SetEvent(self.event.0)? };
        Ok(())
    }
}

/// Lesende Seite im Dienst.
pub struct SharedFrameReader {
    reader: FrameReader,
    event: OwnedHandle,
    _view: View,
    _mapping: OwnedHandle,
}

// SAFETY: Handles und View dürfen von jedem Thread benutzt werden.
unsafe impl Send for SharedFrameReader {}

impl SharedFrameReader {
    /// Öffnet Speicherbereich und Ereignis des Treibers. Schlägt fehl, solange
    /// der Treiber nicht läuft.
    pub fn open() -> Result<Self, ShmError> {
        // SAFETY: Standardaufrufe der Win32-API.
        let mapping = OwnedHandle(unsafe {
            OpenFileMappingW(FILE_MAP_READ.0, false, &HSTRING::from(MAPPING_NAME))?
        });
        // SAFETY: Handle ist gültig.
        let view = unsafe { MapViewOfFile(mapping.0, FILE_MAP_READ, 0, 0, MAPPING_SIZE) };
        if view.Value.is_null() {
            return Err(Error::from_win32().into());
        }
        let view = View(view);
        // SAFETY: wie oben
        let event = OwnedHandle(unsafe {
            OpenEventW(
                SYNCHRONIZATION_SYNCHRONIZE,
                false,
                &HSTRING::from(EVENT_NAME),
            )?
        });
        // SAFETY: View ist MAPPING_SIZE groß und lebt so lange wie `self`.
        let reader = unsafe { FrameReader::new(view.0.Value.cast_const().cast())? };
        Ok(Self {
            reader,
            event,
            _view: view,
            _mapping: mapping,
        })
    }

    /// Wartet höchstens `timeout` auf ein neues Bild. Liefert `true`, wenn
    /// `buf` ein neues Bild enthält.
    pub fn wait_frame(&mut self, buf: &mut FrameData, timeout: Duration) -> bool {
        if self.reader.read_new(buf) {
            return true;
        }
        let ms = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX);
        // SAFETY: Ereignis-Handle ist gültig.
        let r = unsafe { WaitForSingleObject(self.event.0, ms) };
        r == WAIT_OBJECT_0 && self.reader.read_new(buf)
    }
}
