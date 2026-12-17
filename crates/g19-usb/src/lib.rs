// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende
//
// Diese Datei setzt das USB-Protokoll der Logitech G19 nach dem Vorbild von
// g19daemon (https://github.com/mortendynamite/g19daemon, GPL-3.0-or-later,
// Copyright (C) 2014 die g19daemon-Mitwirkenden) und libg19
// (Copyright (C) 2010-2012 James Geboski, GPL-3.0-or-later) in Rust um.
// Siehe THIRD_PARTY_NOTICES.md.

//! USB-Zugriff auf die G19 über die Bibliothek `nusb`.
//!
//! Unter Windows muss für die beiden Interfaces der G19 (Produkt-ID C229)
//! der WinUSB-Treiber eingetragen sein, z. B. mit Zadig. Unter Linux löst
//! `nusb` einen eventuell gebundenen Kernel-Treiber automatisch.

use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use anyhow::{anyhow, bail, Context, Result};
use g19_protocol::{
    control::{ControlRequest, RequestKind, Target},
    frame::Frame,
    keys::{parse_gkeys, parse_lkeys, Keys},
    ENDPOINT_GKEYS_IN, ENDPOINT_LCD_OUT, ENDPOINT_LKEYS_IN, PRODUCT_ID_LCD, VENDOR_ID,
};
use nusb::{
    descriptors::TransferType,
    transfer::{Bulk, ControlOut, ControlType, In, Interrupt, Out, Recipient},
    Device, DeviceInfo, Interface, MaybeFuture,
};

const TIMEOUT: Duration = Duration::from_millis(1000);

/// Hinweis, der bei Zugriffsfehlern ausgegeben wird.
pub const DRIVER_HINT: &str = "\
Tipp: Unter Windows braucht die G19 (USB-ID 046D:C229) für ihre Interfaces den \
WinUSB-Treiber. Diesen trägst du mit Zadig ein (siehe README, Abschnitt \
„WinUSB einrichten“). Unter Linux fehlen eventuell die Rechte (udev-Regel).";

/// Beschreibung eines gefundenen Interfaces.
#[derive(Debug, Clone)]
pub struct InterfaceSummary {
    pub number: u8,
    pub class: u8,
    pub endpoints: Vec<(u8, TransferType, usize)>,
}

/// Sucht die G19 (LCD-Teil) unter den angeschlossenen USB-Geräten.
pub fn find() -> Result<DeviceInfo> {
    nusb::list_devices()
        .wait()
        .context("USB-Geräte konnten nicht aufgelistet werden")?
        .find(|d| d.vendor_id() == VENDOR_ID && d.product_id() == PRODUCT_ID_LCD)
        .ok_or_else(|| {
            anyhow!("Keine G19 gefunden (USB-ID 046D:C229). Ist die Tastatur angeschlossen?")
        })
}

/// Liest die Interfaces und Endpunkte der aktiven Konfiguration.
pub fn describe(device: &Device) -> Result<Vec<InterfaceSummary>> {
    let config = device
        .active_configuration()
        .map_err(|e| anyhow!("Aktive USB-Konfiguration nicht lesbar: {e}"))?;
    Ok(config
        .interfaces()
        .map(|intf| {
            let alt = intf.first_alt_setting();
            InterfaceSummary {
                number: intf.interface_number(),
                class: alt.class(),
                endpoints: alt
                    .endpoints()
                    .map(|ep| (ep.address(), ep.transfer_type(), ep.max_packet_size()))
                    .collect(),
            }
        })
        .collect())
}

fn interface_with_endpoint(summary: &[InterfaceSummary], address: u8) -> Option<u8> {
    summary
        .iter()
        .find(|i| i.endpoints.iter().any(|(a, _, _)| *a == address))
        .map(|i| i.number)
}

/// Eine geöffnete G19.
pub struct G19 {
    lcd: Interface,
    keys: Option<Interface>,
}

impl G19 {
    /// Öffnet die erste gefundene G19 und belegt die benötigten Interfaces.
    ///
    /// `with_keys`: auch das Interface der G-/M-Tasten belegen (für Tasten,
    /// Beleuchtung und M-LEDs).
    pub fn open(with_keys: bool) -> Result<Self> {
        let info = find()?;
        let device = info
            .open()
            .wait()
            .with_context(|| format!("G19 konnte nicht geöffnet werden.\n{DRIVER_HINT}"))?;
        let summary = describe(&device)?;

        let lcd_no = interface_with_endpoint(&summary, ENDPOINT_LCD_OUT)
            .ok_or_else(|| anyhow!("Kein Interface mit dem LCD-Endpunkt 0x02 gefunden"))?;
        let lcd = claim(&device, lcd_no)?;

        let keys = if with_keys {
            match interface_with_endpoint(&summary, ENDPOINT_GKEYS_IN) {
                Some(n) if n == lcd_no => Some(lcd.clone()),
                Some(n) => Some(claim(&device, n)?),
                None => bail!("Kein Interface mit dem Tasten-Endpunkt 0x83 gefunden"),
            }
        } else {
            None
        };

        Ok(Self { lcd, keys })
    }

    /// Sendet ein Bild an das Display.
    pub fn send_frame(&self, frame: &Frame) -> Result<()> {
        let mut ep = self
            .lcd
            .endpoint::<Bulk, Out>(ENDPOINT_LCD_OUT)
            .context("LCD-Endpunkt 0x02 nicht verfügbar")?;
        ep.transfer_blocking(frame.as_bytes().to_vec().into(), TIMEOUT)
            .status
            .context("Bild konnte nicht gesendet werden")?;
        Ok(())
    }

    /// Führt einen Steuerbefehl aus.
    pub fn control(&self, req: &ControlRequest) -> Result<()> {
        let intf = match req.target {
            Target::LcdInterface => &self.lcd,
            Target::KeysInterface => self
                .keys
                .as_ref()
                .ok_or_else(|| anyhow!("Tasten-Interface wurde nicht geöffnet"))?,
        };
        intf.control_out(
            ControlOut {
                control_type: match req.kind {
                    RequestKind::Class => ControlType::Class,
                    RequestKind::Vendor => ControlType::Vendor,
                },
                recipient: Recipient::Interface,
                request: req.request,
                value: req.value,
                index: u16::from(intf.interface_number()),
                data: &req.data,
            },
            TIMEOUT,
        )
        .wait()
        .context("Steuerbefehl fehlgeschlagen")?;
        Ok(())
    }

    /// Liest Tastendrücke und ruft `on_change` bei jeder Änderung auf.
    /// `on_report` erhält zusätzlich jeden Roh-Report mit seinem Endpunkt.
    /// Läuft, bis `on_change` `false` zurückgibt.
    pub fn watch_keys(
        &self,
        on_report: impl FnMut(u8, &[u8]),
        on_change: impl FnMut(Keys) -> bool,
    ) -> Result<()> {
        self.watch_keys_inner(None, on_report, on_change)
    }

    /// Wie [`watch_keys`](Self::watch_keys), endet aber zusätzlich spätestens
    /// etwa 50 ms nachdem `stop` gesetzt wurde. Für einen eigenen Tasten-Thread.
    pub fn watch_keys_until(
        &self,
        stop: &AtomicBool,
        on_change: impl FnMut(Keys) -> bool,
    ) -> Result<()> {
        self.watch_keys_inner(Some(stop), |_, _| {}, on_change)
    }

    fn watch_keys_inner(
        &self,
        stop: Option<&AtomicBool>,
        mut on_report: impl FnMut(u8, &[u8]),
        mut on_change: impl FnMut(Keys) -> bool,
    ) -> Result<()> {
        let keys_intf = self
            .keys
            .as_ref()
            .ok_or_else(|| anyhow!("Tasten-Interface wurde nicht geöffnet"))?;
        let mut g_ep = keys_intf.endpoint::<Interrupt, In>(ENDPOINT_GKEYS_IN)?;
        let mut l_ep = self.lcd.endpoint::<Interrupt, In>(ENDPOINT_LKEYS_IN)?;

        let g_len = g_ep.max_packet_size();
        let l_len = l_ep.max_packet_size();
        g_ep.submit(g_ep.allocate(g_len));
        l_ep.submit(l_ep.allocate(l_len));

        let mut g_state = Keys::NONE;
        let mut l_state = Keys::NONE;
        let poll = Duration::from_millis(20);

        loop {
            if stop.is_some_and(|s| s.load(Ordering::Relaxed)) {
                g_ep.cancel_all();
                l_ep.cancel_all();
                return Ok(());
            }
            let mut changed = false;

            if let Some(c) = g_ep.wait_next_complete(poll) {
                c.status.context("Lesen der G-Tasten fehlgeschlagen")?;
                on_report(ENDPOINT_GKEYS_IN, &c.buffer[..c.actual_len]);
                if let Some(k) = parse_gkeys(&c.buffer[..c.actual_len]) {
                    changed |= k != g_state;
                    g_state = k;
                }
                let mut buf = c.buffer;
                buf.clear();
                buf.set_requested_len(g_len);
                g_ep.submit(buf);
            }

            if let Some(c) = l_ep.wait_next_complete(poll) {
                c.status.context("Lesen der L-Tasten fehlgeschlagen")?;
                on_report(ENDPOINT_LKEYS_IN, &c.buffer[..c.actual_len]);
                if let Some(k) = parse_lkeys(&c.buffer[..c.actual_len]) {
                    changed |= k != l_state;
                    l_state = k;
                }
                let mut buf = c.buffer;
                buf.clear();
                buf.set_requested_len(l_len);
                l_ep.submit(buf);
            }

            if changed && !on_change(g_state | l_state) {
                g_ep.cancel_all();
                l_ep.cancel_all();
                return Ok(());
            }
        }
    }
}

fn claim(device: &Device, number: u8) -> Result<Interface> {
    device
        .detach_and_claim_interface(number)
        .wait()
        .with_context(|| {
            format!("Interface {number} der G19 konnte nicht belegt werden.\n{DRIVER_HINT}")
        })
}
