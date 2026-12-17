// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Tastendrücke, Text und Programmstarts in der Windows-Sitzung.

use anyhow::{bail, Result};
use g19screen_config::action::{Key, Modifier, NamedKey, Shortcut};
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::{
        Foundation::HWND,
        UI::{
            Input::KeyboardAndMouse::*,
            Shell::ShellExecuteW,
            WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY, SW_SHOWNORMAL},
        },
    },
};

fn key_input(vk: VIRTUAL_KEY, up: bool, extended: bool) -> INPUT {
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    if extended {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn unicode_input(unit: u16, up: bool) -> INPUT {
    let mut flags = KEYEVENTF_UNICODE;
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(0),
                wScan: unit,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn send(inputs: &[INPUT]) -> Result<()> {
    if inputs.is_empty() {
        return Ok(());
    }
    // SAFETY: Feld mit gültigen INPUT-Strukturen.
    let sent = unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) };
    if sent as usize != inputs.len() {
        bail!(
            "Windows hat die Tastendrücke blockiert (z. B. weil ein Programm mit \
             Administratorrechten im Vordergrund ist)"
        );
    }
    Ok(())
}

/// Virtueller Tastencode und ob es eine „erweiterte“ Taste ist.
fn vk(key: Key) -> (VIRTUAL_KEY, bool) {
    use NamedKey::*;
    match key {
        Key::Char(c) => (VIRTUAL_KEY(c as u16), false),
        Key::F(n) => (VIRTUAL_KEY(VK_F1.0 + u16::from(n) - 1), false),
        Key::Named(n) => match n {
            Enter => (VK_RETURN, false),
            Escape => (VK_ESCAPE, false),
            Tab => (VK_TAB, false),
            Space => (VK_SPACE, false),
            Backspace => (VK_BACK, false),
            Delete => (VK_DELETE, true),
            Insert => (VK_INSERT, true),
            Home => (VK_HOME, true),
            End => (VK_END, true),
            PageUp => (VK_PRIOR, true),
            PageDown => (VK_NEXT, true),
            Left => (VK_LEFT, true),
            Right => (VK_RIGHT, true),
            Up => (VK_UP, true),
            Down => (VK_DOWN, true),
            PrintScreen => (VK_SNAPSHOT, true),
            Pause => (VK_PAUSE, false),
            Plus => (VK_OEM_PLUS, false),
            Minus => (VK_OEM_MINUS, false),
            Comma => (VK_OEM_COMMA, false),
            Period => (VK_OEM_PERIOD, false),
            MediaPlayPause => (VK_MEDIA_PLAY_PAUSE, true),
            MediaStop => (VK_MEDIA_STOP, true),
            MediaNext => (VK_MEDIA_NEXT_TRACK, true),
            MediaPrev => (VK_MEDIA_PREV_TRACK, true),
            VolumeUp => (VK_VOLUME_UP, true),
            VolumeDown => (VK_VOLUME_DOWN, true),
            VolumeMute => (VK_VOLUME_MUTE, true),
        },
    }
}

fn modifier_keys(m: Modifier) -> &'static [(VIRTUAL_KEY, bool)] {
    match m {
        Modifier::Ctrl => &[(VK_LCONTROL, false)],
        Modifier::Shift => &[(VK_LSHIFT, false)],
        Modifier::Alt => &[(VK_LMENU, false)],
        // AltGr meldet Windows als linkes Strg + rechtes Alt.
        Modifier::AltGr => &[(VK_LCONTROL, false), (VK_RMENU, true)],
        Modifier::Win => &[(VK_LWIN, true)],
    }
}

/// Drückt ein Tastenkürzel einmal (alle Tasten runter, dann wieder hoch).
pub fn send_shortcut(s: &Shortcut) -> Result<()> {
    let mods: Vec<(VIRTUAL_KEY, bool)> = s
        .modifiers
        .iter()
        .flat_map(|m| modifier_keys(*m).iter().copied())
        .collect();
    let (key, ext) = vk(s.key);
    let mut inputs = Vec::new();
    inputs.extend(mods.iter().map(|&(k, e)| key_input(k, false, e)));
    inputs.push(key_input(key, false, ext));
    inputs.push(key_input(key, true, ext));
    inputs.extend(mods.iter().rev().map(|&(k, e)| key_input(k, true, e)));
    send(&inputs)
}

/// Tippt Text Zeichen für Zeichen, unabhängig vom Tastaturlayout.
pub fn type_text(text: &str) -> Result<()> {
    let mut inputs = Vec::new();
    for c in text.chars() {
        if c == '\n' {
            inputs.push(key_input(VK_RETURN, false, false));
            inputs.push(key_input(VK_RETURN, true, false));
            continue;
        }
        if c == '\r' {
            continue;
        }
        let mut buf = [0u16; 2];
        for unit in c.encode_utf16(&mut buf) {
            inputs.push(unicode_input(*unit, false));
            inputs.push(unicode_input(*unit, true));
        }
    }
    send(&inputs)
}

/// Erlaubt dem nächsten gestarteten Programm, sein Fenster in den
/// Vordergrund zu bringen.
///
/// Windows lässt das nur Prozesse zu, die die letzte Eingabe erhalten haben.
/// Die G-Tasten kommen aber über den Dienst und nicht als Eingabe an, deshalb
/// öffneten sich Fenster sonst hinter dem aktiven Programm. Eine leere
/// Mauseingabe (keine Bewegung, keine Taste) macht den Tasten-Helfer zum
/// Empfänger der letzten Eingabe; danach darf er die Freigabe weitergeben.
fn allow_foreground() {
    let dummy = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT::default(),
        },
    };
    // SAFETY: gültige INPUT-Struktur; Fehler sind hier unkritisch.
    unsafe {
        SendInput(&[dummy], std::mem::size_of::<INPUT>() as i32);
        let _ = AllowSetForegroundWindow(ASFW_ANY);
    }
}

/// Öffnet ein Programm, eine Datei oder eine Webseite wie per Doppelklick.
pub fn launch(target: &str, args: Option<&str>) -> Result<()> {
    allow_foreground();
    let target = HSTRING::from(target);
    let args = args.map(HSTRING::from);
    // SAFETY: alle Zeichenketten leben bis zum Ende des Aufrufs.
    let result = unsafe {
        ShellExecuteW(
            HWND::default(),
            w!("open"),
            &target,
            args.as_ref().map_or(PCWSTR::null(), |a| PCWSTR(a.as_ptr())),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if result.0 as isize <= 32 {
        bail!(
            "„{target}“ konnte nicht geöffnet werden (Fehler {})",
            result.0 as isize
        );
    }
    Ok(())
}
