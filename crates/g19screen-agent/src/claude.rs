// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Abfrage der Claude-Nutzung (Kontingent des Abos) für das Applet „Claude“.
//!
//! Es gibt dafür keine offizielle Schnittstelle. Benutzt wird derselbe
//! Endpunkt, den Claude Code für `/usage` aufruft, mit der Anmeldung, die
//! Claude Code in `%USERPROFILE%\.claude\.credentials.json` ablegt. Der
//! Schlüssel wird nur gelesen, nie gespeichert oder erneuert; ist er
//! abgelaufen, genügt es, Claude Code einmal zu starten.

use std::path::PathBuf;

use anyhow::{anyhow, bail, Context, Result};
use chrono::DateTime;
use g19screen_config::usage::{ClaudeUsage, Window};
use serde::Deserialize;

/// Kennung des Applets in `config.toml`.
pub const APPLET: &str = "claude";

const ENDPOINT: &str = "https://api.anthropic.com/api/oauth/usage";

/// Ort der Anmeldedaten von Claude Code (beachtet `CLAUDE_CONFIG_DIR`).
pub fn credentials_path() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("CLAUDE_CONFIG_DIR").filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(dir).join(".credentials.json"));
    }
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(
        PathBuf::from(home)
            .join(".claude")
            .join(".credentials.json"),
    )
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Credentials {
    claude_ai_oauth: Option<OAuth>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OAuth {
    access_token: String,
    /// Millisekunden seit 1970.
    expires_at: Option<i64>,
}

/// Holt den Zugangsschlüssel. `now_ms` für Tests.
pub fn parse_token(json: &str, now_ms: i64) -> Result<String> {
    let c: Credentials =
        serde_json::from_str(json).context("Anmeldedaten von Claude Code unlesbar")?;
    let o = c
        .claude_ai_oauth
        .ok_or_else(|| anyhow!("Claude Code ist nicht mit einem Claude-Abo angemeldet"))?;
    if o.expires_at.is_some_and(|e| e <= now_ms) {
        bail!("Anmeldung abgelaufen – Claude Code einmal starten");
    }
    Ok(o.access_token)
}

fn token() -> Result<String> {
    if let Some(t) = std::env::var("CLAUDE_CODE_OAUTH_TOKEN")
        .ok()
        .filter(|t| !t.is_empty())
    {
        return Ok(t);
    }
    let path = credentials_path().ok_or_else(|| anyhow!("Benutzerordner unbekannt"))?;
    let json = std::fs::read_to_string(&path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            anyhow!("Claude Code ist auf diesem PC nicht angemeldet")
        } else {
            anyhow!("{} unlesbar: {e}", path.display())
        }
    })?;
    parse_token(&json, chrono::Utc::now().timestamp_millis())
}

#[derive(Deserialize)]
struct Response {
    five_hour: Option<Limit>,
    seven_day: Option<Limit>,
    seven_day_opus: Option<Limit>,
}

#[derive(Deserialize)]
struct Limit {
    utilization: Option<f64>,
    resets_at: Option<String>,
}

impl Limit {
    fn window(&self) -> Option<Window> {
        Some(Window {
            prozent: self.utilization? as f32,
            zuruecksetzen: self
                .resets_at
                .as_deref()
                .and_then(|r| DateTime::parse_from_rfc3339(r).ok())
                .map(|d| d.timestamp()),
        })
    }
}

/// Wertet die Antwort des Endpunkts aus.
pub fn parse_usage(json: &str, now: i64) -> Result<ClaudeUsage> {
    let r: Response = serde_json::from_str(json).context("Unerwartete Antwort")?;
    let w = |l: &Option<Limit>| l.as_ref().and_then(Limit::window);
    Ok(ClaudeUsage {
        abgerufen: now,
        fuenf_stunden: w(&r.five_hour),
        woche: w(&r.seven_day),
        woche_opus: w(&r.seven_day_opus),
        fehler: None,
    })
}

/// Fragt die Nutzung ab. Fehler werden als lesbare Meldung zurückgegeben.
pub fn fetch() -> Result<ClaudeUsage> {
    let token = token()?;
    let agent = g19screen_update::http_agent(g19screen_update::HttpOptions {
        status_as_error: false,
        timeout: Some(std::time::Duration::from_secs(30)),
        ..Default::default()
    });
    let mut resp = agent
        .get(ENDPOINT)
        .header("Authorization", &format!("Bearer {token}"))
        .header("anthropic-beta", "oauth-2025-04-20")
        .header("Accept", "application/json")
        .call()
        .map_err(|e| anyhow!("Claude nicht erreichbar: {e}"))?;
    match resp.status().as_u16() {
        200 => {}
        401 | 403 => bail!("Anmeldung abgelehnt – Claude Code einmal starten"),
        429 => bail!("Zu viele Abfragen – später erneut"),
        c => bail!("Claude meldet Fehler {c}"),
    }
    let body = resp.body_mut().read_to_string()?;
    parse_usage(&body, chrono::Utc::now().timestamp())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_from_credentials() {
        let json = r#"{"claudeAiOauth":{"accessToken":"abc","refreshToken":"r","expiresAt":2000,"scopes":[]}}"#;
        assert_eq!(parse_token(json, 1000).unwrap(), "abc");
        assert!(parse_token(json, 3000)
            .unwrap_err()
            .to_string()
            .contains("abgelaufen"));
        assert!(parse_token("{}", 0).is_err());
        assert_eq!(
            parse_token(r#"{"claudeAiOauth":{"accessToken":"x"}}"#, 0).unwrap(),
            "x"
        );
    }

    #[test]
    fn usage_is_parsed() {
        let u = parse_usage(
            r#"{"five_hour":{"utilization":37.0,"resets_at":"2026-12-17T23:00:00.000000+00:00"},
                "seven_day":{"utilization":12.5,"resets_at":"2026-12-21T08:00:00+00:00"},
                "seven_day_opus":null,"extra_usage":{"is_enabled":false}}"#,
            42,
        )
        .unwrap();
        assert_eq!(u.abgerufen, 42);
        let f = u.fuenf_stunden.unwrap();
        assert_eq!(f.prozent, 37.0);
        assert_eq!(
            f.zuruecksetzen,
            Some(
                DateTime::parse_from_rfc3339("2026-12-17T23:00:00Z")
                    .unwrap()
                    .timestamp()
            )
        );
        assert_eq!(u.woche.unwrap().prozent, 12.5);
        assert!(u.woche_opus.is_none());
    }
}
