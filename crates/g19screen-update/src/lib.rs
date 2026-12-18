// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Update-Funktion für `g19screen-setup update` und das Einstellungsfenster:
//! fragt bei GitHub nach der neuesten Veröffentlichung, lädt bei Bedarf den
//! Installer herunter, prüft seine SHA-256-Summe und startet ihn.

/// Versionsangaben, z. B. für [`UpdateInfo::latest`].
pub use semver;
/// Die HTTP-Bibliothek, z. B. für die Fehlerarten von [`http_agent`].
pub use ureq;

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{anyhow, bail, Context, Result};
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};

/// GitHub-Repository („Besitzer/Name“), aus `repository` in Cargo.toml.
const REPO: &str = {
    let url = env!("CARGO_PKG_REPOSITORY");
    match url.split_at_checked("https://github.com/".len()) {
        Some((_, repo)) => repo,
        None => panic!("repository muss eine GitHub-URL sein"),
    }
};

/// Dateiname des Installers in einer Veröffentlichung beginnt damit.
const INSTALLER_PREFIX: &str = "G19Screen-Setup-";

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Debug, Clone, Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    size: u64,
    /// z. B. „sha256:ab12…“, von GitHub selbst berechnet.
    digest: Option<String>,
}

/// Ergebnis einer Update-Suche.
#[derive(Debug, Clone)]
pub struct UpdateInfo {
    pub current: Version,
    pub latest: Version,
    /// Seite der Veröffentlichung auf GitHub.
    pub url: String,
    installer: Option<Asset>,
}

impl UpdateInfo {
    /// `true`, wenn eine neuere Version vorliegt.
    pub fn is_newer(&self) -> bool {
        self.latest > self.current
    }

    /// Dateiname des Installers, falls die Veröffentlichung einen enthält.
    pub fn installer_name(&self) -> Option<&str> {
        self.installer.as_ref().map(|a| a.name.as_str())
    }
}

/// Installierte Version.
pub fn current_version() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).expect("Version in Cargo.toml ist gültig")
}

/// Fragt GitHub nach der neuesten Veröffentlichung.
pub fn check() -> Result<UpdateInfo> {
    let release = latest_release(&agent())?;
    let latest = Version::parse(release.tag_name.trim_start_matches('v'))
        .with_context(|| format!("Unerwartete Versionsangabe „{}“", release.tag_name))?;
    let installer = release
        .assets
        .into_iter()
        .find(|a| a.name.starts_with(INSTALLER_PREFIX) && a.name.ends_with(".exe"));
    Ok(UpdateInfo {
        current: current_version(),
        latest,
        url: release.html_url,
        installer,
    })
}

/// Lädt den Installer in den Temp-Ordner und prüft Größe und SHA-256.
/// `progress` erhält geladene und gesamte Bytes.
pub fn download(info: &UpdateInfo, progress: impl FnMut(u64, u64)) -> Result<PathBuf> {
    let asset = info
        .installer
        .as_ref()
        .ok_or_else(|| anyhow!("Die Veröffentlichung enthält keinen Installer"))?;
    let path = std::env::temp_dir().join(&asset.name);
    download_asset(&agent(), asset, &path, progress)?;
    Ok(path)
}

fn agent() -> ureq::Agent {
    http_agent(HttpOptions::default())
}

/// Einstellungen für [`http_agent`].
#[derive(Debug, Clone, Copy)]
pub struct HttpOptions {
    /// Antworten wie 401 oder 429 als Fehler liefern (sonst als normale Antwort).
    pub status_as_error: bool,
    /// Zertifikate prüfen. Nur für selbst signierte Zertifikate im Heimnetz
    /// abschalten.
    pub verify_certificates: bool,
    /// Höchstdauer der ganzen Anfrage (für kleine Abfragen; nicht für Downloads).
    pub timeout: Option<std::time::Duration>,
}

impl Default for HttpOptions {
    fn default() -> Self {
        Self {
            status_as_error: true,
            verify_certificates: true,
            timeout: None,
        }
    }
}

/// HTTP(S)-Client von G19Screen: rustls mit „ring“ und den Mozilla-Wurzelzertifikaten.
pub fn http_agent(opts: HttpOptions) -> ureq::Agent {
    // „ring“ ist in rustls als veraltet markiert (keine Post-Quanten-Verfahren),
    // baut aber ohne CMake/NASM.
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let tls = ureq::tls::TlsConfig::builder()
        .unversioned_rustls_crypto_provider(provider)
        .disable_verification(!opts.verify_certificates)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .user_agent(concat!("g19screen/", env!("CARGO_PKG_VERSION")))
        .http_status_as_error(opts.status_as_error)
        .timeout_connect(Some(std::time::Duration::from_secs(10)))
        .timeout_global(opts.timeout)
        .build()
        .into()
}

fn latest_release(agent: &ureq::Agent) -> Result<Release> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    match agent
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .call()
    {
        Ok(mut resp) => Ok(resp.body_mut().read_json()?),
        Err(ureq::Error::StatusCode(404)) => bail!(
            "Keine Veröffentlichung gefunden. Das Repository {REPO} ist entweder noch \
             nicht öffentlich oder hat noch keine Version veröffentlicht."
        ),
        Err(e) => Err(e).context("GitHub ist nicht erreichbar"),
    }
}

fn download_asset(
    agent: &ureq::Agent,
    asset: &Asset,
    path: &Path,
    mut progress: impl FnMut(u64, u64),
) -> Result<()> {
    let mut resp = agent
        .get(&asset.browser_download_url)
        .call()
        .context("Download fehlgeschlagen")?;
    let mut reader = resp
        .body_mut()
        .with_config()
        .limit(asset.size.saturating_add(1024))
        .reader();

    let mut file = std::fs::File::create(path)
        .with_context(|| format!("{} kann nicht angelegt werden", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let n = reader.read(&mut buf).context("Download abgebrochen")?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        file.write_all(&buf[..n])?;
        total += n as u64;
        progress(total, asset.size);
    }
    file.flush()?;
    drop(file);

    let check = || -> Result<()> {
        if total != asset.size {
            bail!("Download unvollständig ({total} von {} Bytes)", asset.size);
        }
        if let Some(expected) = asset
            .digest
            .as_deref()
            .and_then(|d| d.strip_prefix("sha256:"))
        {
            let actual = hex(&hasher.finalize());
            if !actual.eq_ignore_ascii_case(expected) {
                bail!("Prüfsumme stimmt nicht (erwartet {expected}, erhalten {actual})");
            }
        }
        Ok(())
    };
    if let Err(e) = check() {
        let _ = std::fs::remove_file(path);
        return Err(e);
    }
    Ok(())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Startet den heruntergeladenen Installer (Windows fragt nach
/// Administratorrechten).
#[cfg(windows)]
pub fn launch(path: &Path) -> Result<()> {
    use windows::{
        core::{w, HSTRING, PCWSTR},
        Win32::{
            Foundation::HWND,
            UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
        },
    };
    // ShellExecute statt CreateProcess, damit Windows nach Administratorrechten
    // fragen kann.
    // SAFETY: alle Zeichenketten leben bis zum Ende des Aufrufs.
    let result = unsafe {
        ShellExecuteW(
            HWND::default(),
            w!("open"),
            &HSTRING::from(path.as_os_str()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if result.0 as isize <= 32 {
        bail!(
            "Installer konnte nicht gestartet werden ({})",
            path.display()
        );
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn launch(path: &Path) -> Result<()> {
    bail!(
        "Installer liegt unter {} (nur unter Windows ausführbar).",
        path.display()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repo_from_manifest() {
        assert_eq!(REPO, "vulture20/G19Screen");
    }

    #[test]
    fn parses_release_json() {
        let json = r#"{
            "tag_name": "v0.2.0",
            "html_url": "https://github.com/vulture20/G19Screen/releases/tag/v0.2.0",
            "assets": [{
                "name": "G19Screen-Setup-0.2.0.exe",
                "browser_download_url": "https://example.invalid/x.exe",
                "size": 123,
                "digest": "sha256:00"
            }]
        }"#;
        let r: Release = serde_json::from_str(json).unwrap();
        assert_eq!(r.assets[0].size, 123);
        assert!(
            Version::parse(r.tag_name.trim_start_matches('v')).unwrap() > Version::new(0, 1, 0)
        );
    }
}
