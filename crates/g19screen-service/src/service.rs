// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Betrieb als Windows-Dienst sowie Ein- und Austragen des Dienstes.

use std::{
    ffi::{OsStr, OsString},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};

use anyhow::{Context, Result};
use windows_service::{
    define_windows_service,
    service::{
        ServiceAccess, ServiceControl, ServiceControlAccept, ServiceErrorControl, ServiceExitCode,
        ServiceInfo, ServiceStartType, ServiceState, ServiceStatus, ServiceType,
    },
    service_control_handler::{self, ServiceControlHandlerResult},
    service_dispatcher,
    service_manager::{ServiceManager, ServiceManagerAccess},
};

use crate::logging::{self, log};

/// Interner Name des Dienstes.
pub const SERVICE_NAME: &str = "G19Screen";
const DISPLAY_NAME: &str = "G19Screen";
const DESCRIPTION: &str = "Überträgt den G19Screen-Monitor auf das Display der Logitech G19.";

/// Argument, mit dem der Dienststeuerungs-Manager das Programm startet.
pub const RUN_ARG: &str = "run-service";

define_windows_service!(ffi_service_main, service_main);

/// Wird vom Dienststeuerungs-Manager aufgerufen (`run-service`).
pub fn run_as_service() -> Result<()> {
    logging::set_service_mode();
    service_dispatcher::start(SERVICE_NAME, ffi_service_main)
        .context("Dienst konnte nicht gestartet werden")
}

fn service_main(_args: Vec<OsString>) {
    if let Err(e) = run_service() {
        log(&format!("Dienst beendet mit Fehler: {e:#}"));
    }
}

fn status(state: ServiceState) -> ServiceStatus {
    ServiceStatus {
        service_type: ServiceType::OWN_PROCESS,
        current_state: state,
        controls_accepted: if state == ServiceState::Running {
            ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN
        } else {
            ServiceControlAccept::empty()
        },
        exit_code: ServiceExitCode::Win32(0),
        checkpoint: 0,
        wait_hint: Duration::from_secs(5),
        process_id: None,
    }
}

fn run_service() -> Result<()> {
    let stop = Arc::new(AtomicBool::new(false));
    let stop_handler = stop.clone();
    let handler = move |control| match control {
        ServiceControl::Stop | ServiceControl::Shutdown => {
            stop_handler.store(true, Ordering::Relaxed);
            ServiceControlHandlerResult::NoError
        }
        ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
        _ => ServiceControlHandlerResult::NotImplemented,
    };
    let handle = service_control_handler::register(SERVICE_NAME, handler)?;
    handle.set_service_status(status(ServiceState::Running))?;

    crate::worker::run_loop(crate::DEFAULT_FPS, &stop);

    log("Dienst wird beendet.");
    handle.set_service_status(status(ServiceState::Stopped))?;
    Ok(())
}

/// Trägt den Dienst ein (Autostart) und startet ihn.
pub fn install() -> Result<()> {
    let manager = ServiceManager::local_computer(
        None::<&str>,
        ServiceManagerAccess::CONNECT | ServiceManagerAccess::CREATE_SERVICE,
    )
    .context("Dienstverwaltung nicht erreichbar (als Administrator ausführen?)")?;

    // Alten Eintrag ersetzen, z. B. bei einem Update an einen neuen Ort.
    let _ = uninstall_quiet(&manager);

    let info = ServiceInfo {
        name: SERVICE_NAME.into(),
        display_name: DISPLAY_NAME.into(),
        service_type: ServiceType::OWN_PROCESS,
        start_type: ServiceStartType::AutoStart,
        error_control: ServiceErrorControl::Normal,
        executable_path: std::env::current_exe()?,
        launch_arguments: vec![RUN_ARG.into()],
        dependencies: vec![],
        account_name: None, // LocalSystem
        account_password: None,
    };
    // Ein gerade gelöschter Dienst verschwindet erst, wenn alle Handles zu
    // sind; bis dahin meldet Windows „zum Löschen markiert“.
    let mut attempt = 0;
    let service = loop {
        match manager.create_service(&info, ServiceAccess::CHANGE_CONFIG | ServiceAccess::START) {
            Ok(service) => break service,
            Err(_) if attempt < 50 => {
                attempt += 1;
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(e) => return Err(e).context("Dienst konnte nicht eingetragen werden"),
        }
    };
    service.set_description(DESCRIPTION)?;
    service
        .start(&[] as &[&OsStr])
        .context("Dienst konnte nicht gestartet werden")?;
    println!("Dienst „{SERVICE_NAME}“ eingetragen und gestartet.");
    Ok(())
}

/// Stoppt den Dienst und trägt ihn aus.
pub fn uninstall() -> Result<()> {
    let manager = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)
        .context("Dienstverwaltung nicht erreichbar (als Administrator ausführen?)")?;
    if uninstall_quiet(&manager)? {
        println!("Dienst „{SERVICE_NAME}“ entfernt.");
    } else {
        println!("Dienst „{SERVICE_NAME}“ war nicht eingetragen.");
    }
    Ok(())
}

fn uninstall_quiet(manager: &ServiceManager) -> Result<bool> {
    let Ok(service) = manager.open_service(
        SERVICE_NAME,
        ServiceAccess::QUERY_STATUS | ServiceAccess::STOP | ServiceAccess::DELETE,
    ) else {
        return Ok(false);
    };
    if service.query_status()?.current_state != ServiceState::Stopped {
        let _ = service.stop();
        for _ in 0..50 {
            if service.query_status()?.current_state == ServiceState::Stopped {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    service.delete()?;
    Ok(true)
}
