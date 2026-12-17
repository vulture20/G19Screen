// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Ping an ein Ziel. Unter Windows ein echter ICMP-Echo über die
//! IP-Hilfsbibliothek (ohne Administratorrechte), sonst ersatzweise die
//! Dauer eines TCP-Verbindungsaufbaus (nur für Entwicklung und Tests).

use std::net::{IpAddr, Ipv4Addr, ToSocketAddrs};
use std::time::Duration;

/// Löst `target` auf, bevorzugt IPv4.
fn resolve(target: &str) -> Result<IpAddr, String> {
    if let Ok(ip) = target.parse::<IpAddr>() {
        return Ok(ip);
    }
    let addrs: Vec<IpAddr> = (target, 0)
        .to_socket_addrs()
        .map_err(|_| "Ziel unbekannt".to_string())?
        .map(|a| a.ip())
        .collect();
    addrs
        .iter()
        .find(|a| a.is_ipv4())
        .or(addrs.first())
        .copied()
        .ok_or_else(|| "Ziel unbekannt".into())
}

/// Laufzeit in Millisekunden oder ein kurzer Fehlertext.
pub fn ping(target: &str, timeout: Duration) -> Result<u32, String> {
    match resolve(target)? {
        IpAddr::V4(v4) => echo(v4, timeout),
        IpAddr::V6(_) => Err("nur IPv4".into()),
    }
}

#[cfg(windows)]
fn echo(ip: Ipv4Addr, timeout: Duration) -> Result<u32, String> {
    use windows::Win32::NetworkManagement::IpHelper::{
        IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho, ICMP_ECHO_REPLY,
    };

    let data = *b"G19Screen-Ping-32-Bytes-Nutzlast";
    let mut reply = vec![0u8; std::mem::size_of::<ICMP_ECHO_REPLY>() + data.len() + 8];
    unsafe {
        let handle = IcmpCreateFile().map_err(|_| "Ping nicht möglich".to_string())?;
        let n = IcmpSendEcho(
            handle,
            // IPAddr: Bytes in Netzwerk-Reihenfolge
            u32::from_ne_bytes(ip.octets()),
            data.as_ptr().cast(),
            data.len() as u16,
            None,
            reply.as_mut_ptr().cast(),
            reply.len() as u32,
            timeout.as_millis() as u32,
        );
        let _ = IcmpCloseHandle(handle);
        if n == 0 {
            return Err("keine Antwort".into());
        }
        let r = std::ptr::read_unaligned(reply.as_ptr().cast::<ICMP_ECHO_REPLY>());
        if r.Status == 0 {
            Ok(r.RoundTripTime)
        } else {
            Err("keine Antwort".into())
        }
    }
}

#[cfg(not(windows))]
fn echo(ip: Ipv4Addr, timeout: Duration) -> Result<u32, String> {
    use std::io::ErrorKind;
    use std::net::{SocketAddr, TcpStream};
    use std::time::Instant;

    let start = Instant::now();
    match TcpStream::connect_timeout(&SocketAddr::from((ip, 80)), timeout) {
        Ok(_) => Ok(start.elapsed().as_millis() as u32),
        Err(e) if e.kind() == ErrorKind::ConnectionRefused => {
            Ok(start.elapsed().as_millis() as u32)
        }
        Err(_) => Err("keine Antwort".into()),
    }
}
