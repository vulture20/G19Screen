// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Windows-Benachrichtigung „Update verfügbar“.
//!
//! Legt ein G19Screen-Symbol im Infobereich der Taskleiste an und zeigt
//! daran eine Benachrichtigung. Windows 10 und 11 stellen sie als normale
//! Benachrichtigung dar. Ein Klick auf die Benachrichtigung oder das Symbol
//! öffnet die Seite „Updates“ der Einstellungen und entfernt das Symbol;
//! sonst bleibt es als Hinweis stehen, bis der Tasten-Helfer endet.

use std::sync::atomic::{AtomicIsize, Ordering};

use windows::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Shell::{
                Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP,
                NIIF_INFO, NIM_ADD, NIM_DELETE, NIM_SETVERSION, NIN_BALLOONUSERCLICK, NIN_SELECT,
                NOTIFYICONDATAW, NOTIFYICON_VERSION_4,
            },
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
                GetSystemMetrics, LoadIconW, LoadImageW, PostMessageW, PostQuitMessage,
                RegisterClassW, RegisterWindowMessageW, TranslateMessage, HICON, IDI_INFORMATION,
                IMAGE_ICON, LR_DEFAULTCOLOR, MSG, SM_CXSMICON, SM_CYSMICON, WINDOW_EX_STYLE,
                WM_CLOSE, WM_CONTEXTMENU, WM_DESTROY, WM_LBUTTONUP, WNDCLASSW, WS_OVERLAPPED,
            },
        },
    },
};

use crate::logging::log;

/// Nachricht, mit der das Symbol Klicks meldet.
const WM_TRAY: u32 = 0x8000 + 1; // WM_APP + 1

/// Auswahl per Tastatur (in windows-rs nicht enthalten: NIN_SELECT | NINF_KEY).
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;

/// Fenster der aktuellen Benachrichtigung (0 = keine).
static WINDOW: AtomicIsize = AtomicIsize::new(0);

/// Text der Benachrichtigung, für das erneute Anlegen nach einem Neustart
/// des Explorers.
struct Texts {
    tip: String,
    title: String,
    body: String,
}

/// Zeigt die Benachrichtigung für Version `version`. Eine ältere
/// Benachrichtigung wird ersetzt.
pub fn update_available(version: &str) {
    let texts = Texts {
        tip: format!("G19Screen {version} ist verfügbar"),
        title: format!("G19Screen {version} ist verfügbar"),
        body: "Klicke hier, um das Update in den Einstellungen zu installieren.".into(),
    };
    close();
    if let Err(e) = std::thread::Builder::new()
        .name("benachrichtigung".into())
        .spawn(move || {
            if let Err(e) = run(texts) {
                log(&format!("Benachrichtigung: {e:#}"));
            }
        })
    {
        log(&format!("Benachrichtigung nicht gestartet: {e}"));
    }
}

/// Entfernt eine offene Benachrichtigung samt Symbol.
pub fn close() {
    let old = WINDOW.swap(0, Ordering::SeqCst);
    if old != 0 {
        // SAFETY: Handle eines eigenen Fensters; ist es schon zerstört,
        // schlägt der Aufruf nur fehl.
        let _ = unsafe { PostMessageW(HWND(old as _), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }
}

fn copy(dst: &mut [u16], text: &str) {
    let units: Vec<u16> = text.encode_utf16().take(dst.len() - 1).collect();
    dst[..units.len()].copy_from_slice(&units);
    dst[units.len()] = 0;
}

fn icon() -> HICON {
    // SAFETY: Modul des eigenen Prozesses; Ressource 1 ist das von
    // winresource eingebettete Programmsymbol.
    unsafe {
        let module = GetModuleHandleW(PCWSTR::null()).ok();
        if let Some(m) = module {
            if let Ok(h) = LoadImageW(
                m,
                PCWSTR(1 as _),
                IMAGE_ICON,
                GetSystemMetrics(SM_CXSMICON),
                GetSystemMetrics(SM_CYSMICON),
                LR_DEFAULTCOLOR,
            ) {
                return HICON(h.0);
            }
        }
        LoadIconW(None, IDI_INFORMATION).unwrap_or_default()
    }
}

fn data(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        ..Default::default()
    }
}

/// Legt das Symbol an; mit `balloon` auch die Benachrichtigung.
fn add(hwnd: HWND, texts: &Texts, balloon: bool) -> bool {
    let mut nid = data(hwnd);
    nid.uFlags = NIF_ICON | NIF_TIP | NIF_MESSAGE | NIF_SHOWTIP;
    nid.uCallbackMessage = WM_TRAY;
    nid.hIcon = icon();
    copy(&mut nid.szTip, &texts.tip);
    if balloon {
        nid.uFlags |= NIF_INFO;
        nid.dwInfoFlags = NIIF_INFO;
        copy(&mut nid.szInfoTitle, &texts.title);
        copy(&mut nid.szInfo, &texts.body);
    }
    // SAFETY: vollständig ausgefüllte Struktur mit gültiger Größe.
    let ok = unsafe { Shell_NotifyIconW(NIM_ADD, &nid) }.as_bool();
    if ok {
        nid.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        // SAFETY: wie oben.
        let _ = unsafe { Shell_NotifyIconW(NIM_SETVERSION, &nid) };
    }
    ok
}

fn remove(hwnd: HWND) {
    let nid = data(hwnd);
    // SAFETY: wie oben.
    let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &nid) };
}

fn open_updates() {
    match std::env::current_exe() {
        Ok(exe) => {
            let exe = exe.with_file_name("g19screen-settings.exe");
            if let Err(e) = crate::input::launch(&exe.to_string_lossy(), Some("--updates")) {
                log(&format!("Einstellungen: {e:#}"));
            }
        }
        Err(e) => log(&format!("Einstellungen: {e}")),
    }
}

thread_local! {
    /// Texte und die Nachricht „TaskbarCreated“ für die Fensterprozedur.
    static STATE: std::cell::RefCell<Option<(Texts, u32)>> = const { std::cell::RefCell::new(None) };
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_TRAY => {
            let event = (lparam.0 as u32) & 0xffff;
            if matches!(
                event,
                NIN_BALLOONUSERCLICK | NIN_SELECT | NIN_KEYSELECT | WM_CONTEXTMENU | WM_LBUTTONUP
            ) {
                open_updates();
                // SAFETY: eigenes Fenster.
                let _ = unsafe { DestroyWindow(hwnd) };
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            // SAFETY: eigenes Fenster.
            let _ = unsafe { DestroyWindow(hwnd) };
            LRESULT(0)
        }
        WM_DESTROY => {
            remove(hwnd);
            let _ = WINDOW.compare_exchange(hwnd.0 as isize, 0, Ordering::SeqCst, Ordering::SeqCst);
            // SAFETY: ohne Vorbedingungen.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        _ => {
            // Explorer neu gestartet: Symbol (ohne erneute Benachrichtigung)
            // wieder anlegen.
            let readd = STATE.with(|s| {
                if let Some((texts, created)) = &*s.borrow() {
                    if *created != 0 && msg == *created {
                        add(hwnd, texts, false);
                        return true;
                    }
                }
                false
            });
            if readd {
                return LRESULT(0);
            }
            // SAFETY: unveränderte Weitergabe an Windows.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
    }
}

fn run(texts: Texts) -> anyhow::Result<()> {
    // SAFETY: Aufrufe mit gültigen, statischen Namen; das Fenster bleibt
    // unsichtbar und gehört diesem Thread.
    unsafe {
        let instance = GetModuleHandleW(PCWSTR::null())?;
        let class = w!("G19ScreenBenachrichtigung");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            lpszClassName: class,
            ..Default::default()
        };
        // Schlägt beim zweiten Mal fehl, weil die Klasse schon existiert.
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            w!("G19Screen"),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            instance,
            None,
        )?;
        let created = RegisterWindowMessageW(w!("TaskbarCreated"));
        if !add(hwnd, &texts, true) {
            let _ = DestroyWindow(hwnd);
            anyhow::bail!("Symbol im Infobereich konnte nicht angelegt werden");
        }
        STATE.with(|s| *s.borrow_mut() = Some((texts, created)));
        WINDOW.store(hwnd.0 as isize, Ordering::SeqCst);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        STATE.with(|s| *s.borrow_mut() = None);
    }
    Ok(())
}
