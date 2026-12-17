// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Windows-Anbindung der Tastenereignisse über die Named Pipe
//! [`PIPE_NAME`](crate::keys::PIPE_NAME).
//!
//! Der Dienst ist der Server und schickt jedes Ereignis an alle verbundenen
//! Tasten-Helfer. Ein Helfer pro angemeldetem Benutzer ist möglich.

use std::{
    sync::{mpsc, Arc, Mutex},
    thread,
};

use windows::{
    core::{Error, HSTRING},
    Win32::{
        Foundation::{CloseHandle, ERROR_PIPE_CONNECTED, GENERIC_READ, HANDLE},
        Storage::FileSystem::{
            CreateFileW, ReadFile, WriteFile, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_NONE,
            OPEN_EXISTING, PIPE_ACCESS_OUTBOUND,
        },
        System::Pipes::{
            ConnectNamedPipe, CreateNamedPipeW, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE,
            PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
        },
    },
};

use crate::{
    keys::{KeyEvent, PIPE_NAME},
    windows_shm::SecurityDescriptor,
};

/// System und Administratoren dürfen alles, angemeldete Benutzer nur lesen.
const SDDL_PIPE: &str = "D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;GR;;;IU)";

struct Pipe(HANDLE);

// SAFETY: Pipe-Handles dürfen von jedem Thread benutzt werden.
unsafe impl Send for Pipe {}

impl Drop for Pipe {
    fn drop(&mut self) {
        // SAFETY: Handle gehört uns.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

impl Pipe {
    fn write_all(&self, mut data: &[u8]) -> Result<(), Error> {
        while !data.is_empty() {
            let mut written = 0u32;
            // SAFETY: Puffer und Handle sind gültig.
            unsafe { WriteFile(self.0, Some(data), Some(&mut written), None) }?;
            data = &data[written as usize..];
        }
        Ok(())
    }
}

fn create_instance(sd: &SecurityDescriptor) -> Result<Pipe, Error> {
    let sa = sd.attributes();
    // SAFETY: Name und Sicherheitsattribute sind gültig.
    let handle = unsafe {
        CreateNamedPipeW(
            &HSTRING::from(PIPE_NAME),
            PIPE_ACCESS_OUTBOUND,
            PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            4096,
            0,
            0,
            Some(&sa),
        )
    };
    if handle.is_invalid() {
        return Err(Error::from_win32());
    }
    Ok(Pipe(handle))
}

/// Server im Dienst.
pub struct KeyEventServer {
    tx: mpsc::Sender<KeyEvent>,
}

impl KeyEventServer {
    /// Legt die Pipe an und startet zwei Hintergrund-Threads: einen, der
    /// Verbindungen annimmt, und einen, der Ereignisse verschickt.
    pub fn start() -> Result<Self, Error> {
        let sd = SecurityDescriptor::from_sddl(SDDL_PIPE)?;
        let first = create_instance(&sd)?;
        let clients: Arc<Mutex<Vec<Pipe>>> = Arc::default();

        let accept_clients = Arc::clone(&clients);
        thread::Builder::new()
            .name("g19-pipe-accept".into())
            .spawn(move || {
                let mut next = Some(first);
                loop {
                    let pipe = match next.take().map_or_else(|| create_instance(&sd), Ok) {
                        Ok(p) => p,
                        Err(_) => {
                            thread::sleep(std::time::Duration::from_secs(1));
                            continue;
                        }
                    };
                    // SAFETY: Handle ist gültig, blockierender Aufruf.
                    let connected = match unsafe { ConnectNamedPipe(pipe.0, None) } {
                        Ok(()) => true,
                        Err(e) => e.code() == ERROR_PIPE_CONNECTED.to_hresult(),
                    };
                    if connected {
                        if let Ok(mut list) = accept_clients.lock() {
                            list.push(pipe);
                        }
                    }
                }
            })
            .map_err(|_| Error::from_win32())?;

        let (tx, rx) = mpsc::channel::<KeyEvent>();
        thread::Builder::new()
            .name("g19-pipe-send".into())
            .spawn(move || {
                for ev in rx {
                    let line = ev.to_line();
                    if let Ok(mut list) = clients.lock() {
                        list.retain(|c| c.write_all(line.as_bytes()).is_ok());
                    }
                }
            })
            .map_err(|_| Error::from_win32())?;

        Ok(Self { tx })
    }

    /// Verschickt ein Ereignis an alle Helfer (blockiert nie).
    pub fn send(&self, ev: KeyEvent) {
        let _ = self.tx.send(ev);
    }

    /// Kanal zum Verschicken, z. B. für Plugin-Applets.
    pub fn sender(&self) -> mpsc::Sender<KeyEvent> {
        self.tx.clone()
    }
}

/// Client im Tasten-Helfer.
pub struct KeyEventClient {
    pipe: Pipe,
    buf: Vec<u8>,
}

impl KeyEventClient {
    /// Verbindet sich mit dem Dienst. Schlägt fehl, wenn er nicht läuft.
    pub fn connect() -> Result<Self, Error> {
        // SAFETY: Name ist gültig.
        let handle = unsafe {
            CreateFileW(
                &HSTRING::from(PIPE_NAME),
                GENERIC_READ.0,
                FILE_SHARE_NONE,
                None,
                OPEN_EXISTING,
                FILE_FLAGS_AND_ATTRIBUTES(0),
                None,
            )
        }?;
        Ok(Self {
            pipe: Pipe(handle),
            buf: Vec::new(),
        })
    }

    /// Wartet auf das nächste Ereignis. `Err`, wenn die Verbindung abreißt
    /// (z. B. weil der Dienst beendet wurde).
    pub fn next_event(&mut self) -> Result<KeyEvent, Error> {
        loop {
            if let Some(pos) = self.buf.iter().position(|&b| b == b'\n') {
                let line: Vec<u8> = self.buf.drain(..=pos).collect();
                let text = String::from_utf8_lossy(&line);
                if let Some(ev) = KeyEvent::parse(text.trim_end()) {
                    return Ok(ev);
                }
                continue;
            }
            let mut chunk = [0u8; 256];
            let mut read = 0u32;
            // SAFETY: Puffer und Handle sind gültig.
            unsafe { ReadFile(self.pipe.0, Some(&mut chunk), Some(&mut read), None) }?;
            if read == 0 {
                return Err(Error::from_win32());
            }
            self.buf.extend_from_slice(&chunk[..read as usize]);
        }
    }
}
