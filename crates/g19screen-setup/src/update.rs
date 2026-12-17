// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Update-Funktion: fragt bei GitHub nach der neuesten Veröffentlichung,
//! lädt bei Bedarf den Installer herunter, prüft seine SHA-256-Summe und
//! startet ihn.

use std::io::{self, Read, Write};
use std::path::Path;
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

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    size: u64,
    /// z. B. „sha256:ab12…“, von GitHub selbst berechnet.
    digest: Option<String>,
}

pub struct Options {
    /// Nur nachsehen, nichts herunterladen.
    pub check_only: bool,
    /// Nicht nachfragen.
    pub yes: bool,
}

pub fn run(opts: Options) -> Result<()> {
    let current = Version::parse(env!("CARGO_PKG_VERSION"))?;
    println!("Installierte Version: {current}");

    let agent = agent();
    let release = latest_release(&agent)?;
    let latest = Version::parse(release.tag_name.trim_start_matches('v'))
        .with_context(|| format!("Unerwartete Versionsangabe „{}“", release.tag_name))?;
    println!("Neueste Version:      {latest}");

    if latest <= current {
        println!("G19Screen ist aktuell.");
        return Ok(());
    }
    println!("Ein Update ist verfügbar: {}", release.html_url);
    if opts.check_only {
        return Ok(());
    }

    let asset = release
        .assets
        .iter()
        .find(|a| a.name.starts_with(INSTALLER_PREFIX) && a.name.ends_with(".exe"))
        .ok_or_else(|| anyhow!("Die Veröffentlichung enthält keinen Installer"))?;

    if !opts.yes && !confirm(&format!("{} herunterladen und installieren?", asset.name))? {
        println!("Abgebrochen.");
        return Ok(());
    }

    let path = std::env::temp_dir().join(&asset.name);
    download(&agent, asset, &path)?;
    launch(&path)
}

fn agent() -> ureq::Agent {
    // „ring“ ist in rustls als veraltet markiert (keine Post-Quanten-Verfahren),
    // baut aber ohne CMake/NASM. Für den Abruf öffentlicher Release-Daten reicht das.
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let tls = ureq::tls::TlsConfig::builder()
        .unversioned_rustls_crypto_provider(provider)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .user_agent(concat!("g19screen-setup/", env!("CARGO_PKG_VERSION")))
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

fn download(agent: &ureq::Agent, asset: &Asset, path: &Path) -> Result<()> {
    println!("Lade {} herunter …", asset.name);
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
    println!("Gespeichert unter {}", path.display());
    Ok(())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn confirm(question: &str) -> Result<bool> {
    print!("{question} [J/n] ");
    io::stdout().flush()?;
    let mut answer = String::new();
    io::stdin().read_line(&mut answer)?;
    let answer = answer.trim().to_lowercase();
    Ok(answer.is_empty() || answer == "j" || answer == "ja" || answer == "y")
}

#[cfg(windows)]
fn launch(path: &Path) -> Result<()> {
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
    println!("Installer gestartet.");
    Ok(())
}

#[cfg(not(windows))]
fn launch(path: &Path) -> Result<()> {
    println!(
        "Installer liegt unter {} (nur unter Windows ausführbar).",
        path.display()
    );
    Ok(())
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
