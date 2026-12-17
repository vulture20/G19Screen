// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copyright (C) 2026 G19Screen-Mitwirkende

//! Claude-Nutzung (Kontingent des Abos) für das Applet „Claude“.
//!
//! Es gibt dafür keine offizielle Schnittstelle. Benutzt wird derselbe
//! Endpunkt, den Claude Code für `/usage` aufruft.
//!
//! Anmeldung: G19Screen meldet sich wie Claude Code per OAuth mit PKCE bei
//! claude.ai an und bekommt ein **eigenes** Token-Paar. OAuth-Refresh-Tokens
//! rotieren bei jeder Erneuerung; teilten sich G19Screen und Claude Code ein
//! Paar, würde der eine den anderen abmelden. Das eigene Paar liegt nur im
//! Benutzerprofil (`%LOCALAPPDATA%\G19Screen\claude-anmeldung.json`), der
//! Tasten-Helfer erneuert es selbst. Ohne eigene Anmeldung wird ersatzweise
//! die Anmeldung von Claude Code gelesen (ohne sie zu erneuern).
//!
//! Vorgehen und Parameter wie im Projekt m5stack-claude-usage desselben
//! Autors.

use std::path::PathBuf;
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use base64::Engine as _;
use chrono::{DateTime, Utc};
use g19screen_config::usage::{ClaudeUsage, Window};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Kennung des Applets in `config.toml`.
pub const APPLET: &str = "claude";

const USAGE_URL: &str = "https://api.anthropic.com/api/oauth/usage";
const OAUTH_BETA: &str = "oauth-2025-04-20";
const CLIENT_ID: &str = "9d1c250a-e61b-44d9-88ed-5944d1962f5e";
const AUTHORIZE_URL: &str = "https://claude.ai/oauth/authorize";
const TOKEN_URL: &str = "https://platform.claude.com/v1/oauth/token";
const REDIRECT_URI: &str = "https://platform.claude.com/oauth/code/callback";
const SCOPES: &str = "org:create_api_key user:profile user:inference";

/// So lange vor Ablauf wird erneuert.
const REFRESH_MARGIN_MS: i64 = 5 * 60 * 1000;

/// Eigenes Token-Paar (Format wie beim M5Stack-Projekt).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tokens {
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: Option<String>,
    /// Ablauf in Millisekunden seit 1970, 0 = unbekannt.
    #[serde(default)]
    pub expires_at: i64,
}

impl Tokens {
    fn needs_refresh(&self, now_ms: i64) -> bool {
        self.refresh_token.is_some()
            && (self.access_token.is_empty()
                || (self.expires_at > 0 && now_ms + REFRESH_MARGIN_MS >= self.expires_at))
    }
}

/// Ort der eigenen Anmeldung (nur im Benutzerprofil).
pub fn token_file() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("HOME"))
        .map(|d| {
            PathBuf::from(d)
                .join("G19Screen")
                .join("claude-anmeldung.json")
        })
}

/// Liest die eigene Anmeldung; `Ok(None)`, wenn keine da ist.
pub fn load_tokens() -> Result<Option<Tokens>> {
    let Some(p) = token_file() else {
        return Ok(None);
    };
    match std::fs::read_to_string(&p) {
        Ok(t) => Ok(Some(
            serde_json::from_str(&t).with_context(|| format!("{} unlesbar", p.display()))?,
        )),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("{} unlesbar", p.display())),
    }
}

/// Speichert die eigene Anmeldung atomar.
pub fn save_tokens(t: &Tokens) -> Result<()> {
    let p = token_file().ok_or_else(|| anyhow!("Benutzerordner unbekannt"))?;
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = p.with_extension("json.neu");
    std::fs::write(&tmp, serde_json::to_string_pretty(t)?)
        .with_context(|| format!("{} nicht schreibbar", tmp.display()))?;
    std::fs::rename(&tmp, &p).with_context(|| format!("{} nicht schreibbar", p.display()))
}

/// Meldet G19Screen ab (löscht die eigene Anmeldung).
pub fn logout() -> Result<()> {
    if let Some(p) = token_file() {
        match std::fs::remove_file(&p) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e).with_context(|| format!("{} nicht löschbar", p.display())),
        }
    }
    Ok(())
}

fn b64url(data: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(data)
}

fn random(n: usize) -> Result<Vec<u8>> {
    let mut buf = vec![0u8; n];
    getrandom::getrandom(&mut buf).map_err(|e| anyhow!("Zufallszahlen nicht verfügbar: {e}"))?;
    Ok(buf)
}

fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Eine begonnene Anmeldung: Adresse für den Browser und die Geheimnisse
/// für den Tausch des Codes.
#[derive(Debug, Clone)]
pub struct Login {
    verifier: String,
    state: String,
    /// Im Browser zu öffnen.
    pub url: String,
}

impl Login {
    pub fn start() -> Result<Self> {
        let verifier = b64url(&random(32)?);
        let challenge = b64url(&Sha256::digest(verifier.as_bytes()));
        let state = b64url(&random(32)?);
        let params = [
            ("code", "true"),
            ("client_id", CLIENT_ID),
            ("response_type", "code"),
            ("redirect_uri", REDIRECT_URI),
            ("scope", SCOPES),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
            ("state", &state),
        ];
        let query: Vec<String> = params
            .iter()
            .map(|(k, v)| format!("{k}={}", encode(v)))
            .collect();
        Ok(Self {
            url: format!("{AUTHORIZE_URL}?{}", query.join("&")),
            verifier,
            state,
        })
    }

    /// Tauscht den angezeigten Code („code#state“) gegen Tokens und
    /// speichert sie.
    pub fn finish(&self, pasted: &str) -> Result<Tokens> {
        let pasted = pasted.trim();
        if pasted.is_empty() {
            bail!("Bitte den angezeigten Code einfügen");
        }
        let (code, got_state) = pasted.split_once('#').unwrap_or((pasted, ""));
        if !got_state.is_empty() && got_state != self.state {
            bail!("Der Code gehört zu einer anderen Anmeldung – bitte neu beginnen");
        }
        let body = serde_json::json!({
            "grant_type": "authorization_code",
            "code": code,
            "state": if got_state.is_empty() { self.state.as_str() } else { got_state },
            "client_id": CLIENT_ID,
            "redirect_uri": REDIRECT_URI,
            "code_verifier": self.verifier,
        });
        let t = token_request(&body)?;
        save_tokens(&t)?;
        Ok(t)
    }
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    #[serde(default)]
    refresh_token: Option<String>,
    #[serde(default)]
    expires_in: Option<i64>,
}

/// Fehlertext aus `{"error":{"message":..}}`, `{"error_description":..}`
/// oder `{"error":".."}`.
fn error_text(code: u16, body: &str) -> String {
    let v: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
    v["error"]["message"]
        .as_str()
        .or(v["error_description"].as_str())
        .or(v["error"].as_str())
        .map(str::to_string)
        .unwrap_or_else(|| format!("HTTP {code}"))
}

fn agent() -> g19screen_update::ureq::Agent {
    g19screen_update::http_agent(g19screen_update::HttpOptions {
        status_as_error: false,
        timeout: Some(Duration::from_secs(30)),
        ..Default::default()
    })
}

fn token_request(body: &serde_json::Value) -> Result<Tokens> {
    let mut resp = agent()
        .post(TOKEN_URL)
        .header("Content-Type", "application/json")
        .header("Accept", "application/json")
        .send(body.to_string())
        .map_err(|e| anyhow!("Anmeldeserver nicht erreichbar: {e}"))?;
    let code = resp.status().as_u16();
    let text = resp.body_mut().read_to_string().unwrap_or_default();
    if code != 200 {
        bail!("Anmeldung abgelehnt: {}", error_text(code, &text));
    }
    parse_token_response(&text, Utc::now().timestamp_millis())
}

fn parse_token_response(text: &str, now_ms: i64) -> Result<Tokens> {
    let r: TokenResponse =
        serde_json::from_str(text).context("Antwort des Anmeldeservers unlesbar")?;
    Ok(Tokens {
        access_token: r.access_token,
        refresh_token: r.refresh_token,
        expires_at: r.expires_in.map_or(0, |s| now_ms + s * 1000),
    })
}

/// Erneuert die eigene Anmeldung und speichert das neue Paar sofort
/// (der alte Refresh-Token ist danach ungültig).
fn refresh(t: &Tokens) -> Result<Tokens> {
    let rt = t
        .refresh_token
        .as_deref()
        .ok_or_else(|| anyhow!("Kein Refresh-Token"))?;
    let body = serde_json::json!({
        "grant_type": "refresh_token",
        "refresh_token": rt,
        "client_id": CLIENT_ID,
    });
    let mut new =
        token_request(&body).map_err(|e| anyhow!("{e} – in den Einstellungen neu anmelden"))?;
    // Ohne neuen Refresh-Token gilt der alte weiter.
    if new.refresh_token.is_none() {
        new.refresh_token = t.refresh_token.clone();
    }
    save_tokens(&new)?;
    Ok(new)
}

// --- Ersatz: Anmeldung von Claude Code (nur lesen) ---------------------------

/// Ort der Anmeldedaten von Claude Code (beachtet `CLAUDE_CONFIG_DIR`).
pub fn claude_code_credentials() -> Option<PathBuf> {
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
    claude_ai_oauth: Option<CredOAuth>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CredOAuth {
    access_token: String,
    expires_at: Option<i64>,
}

/// Zugangsschlüssel aus den Anmeldedaten von Claude Code. `now_ms` für Tests.
pub fn parse_claude_code_token(json: &str, now_ms: i64) -> Result<String> {
    let c: Credentials =
        serde_json::from_str(json).context("Anmeldedaten von Claude Code unlesbar")?;
    let o = c
        .claude_ai_oauth
        .ok_or_else(|| anyhow!("Claude Code ist nicht mit einem Claude-Abo angemeldet"))?;
    if o.expires_at.is_some_and(|e| e <= now_ms) {
        bail!("Anmeldung von Claude Code abgelaufen – in den Einstellungen anmelden");
    }
    Ok(o.access_token)
}

fn claude_code_token() -> Result<Option<String>> {
    if let Some(t) = std::env::var("CLAUDE_CODE_OAUTH_TOKEN")
        .ok()
        .filter(|t| !t.is_empty())
    {
        return Ok(Some(t));
    }
    let Some(path) = claude_code_credentials() else {
        return Ok(None);
    };
    match std::fs::read_to_string(&path) {
        Ok(json) => parse_claude_code_token(&json, Utc::now().timestamp_millis()).map(Some),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(anyhow!("{} unlesbar: {e}", path.display())),
    }
}

/// Woher die Anmeldung kommt (für die Anzeige in den Einstellungen).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Own,
    ClaudeCode,
    None,
}

/// Welche Anmeldung genutzt würde.
pub fn source() -> Source {
    if matches!(load_tokens(), Ok(Some(_))) {
        Source::Own
    } else if claude_code_credentials().is_some_and(|p| p.exists())
        || std::env::var("CLAUDE_CODE_OAUTH_TOKEN").is_ok_and(|t| !t.is_empty())
    {
        Source::ClaudeCode
    } else {
        Source::None
    }
}

// --- Abfrage -----------------------------------------------------------------

#[derive(Deserialize)]
struct Limit {
    #[serde(default)]
    utilization: Option<serde_json::Value>,
    #[serde(default)]
    resets_at: Option<String>,
}

impl Limit {
    fn window(&self) -> Option<Window> {
        // Zahl, zur Sicherheit auch als Text
        let p = match self.utilization.as_ref()? {
            serde_json::Value::Number(n) => n.as_f64()?,
            serde_json::Value::String(s) => s.parse().ok()?,
            _ => return None,
        };
        Some(Window {
            prozent: p as f32,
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
    let v: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(json).context("Unerwartete Antwort")?;
    let w = |key: &str| {
        v.get(key)
            .and_then(|x| serde_json::from_value::<Limit>(x.clone()).ok())
            .and_then(|l| l.window())
    };
    let u = ClaudeUsage {
        abgerufen: now,
        fuenf_stunden: w("five_hour"),
        woche: w("seven_day"),
        woche_opus: w("seven_day_opus"),
        fehler: None,
    };
    if u.fuenf_stunden.is_none() && u.woche.is_none() {
        let keys: Vec<&str> = v.keys().map(String::as_str).collect();
        bail!("Antwort ohne bekannte Werte (Felder: {})", keys.join(", "));
    }
    Ok(u)
}

enum Auth {
    Own(Tokens),
    ClaudeCode(String),
}

fn get_usage(token: &str) -> Result<(u16, String)> {
    let mut resp = agent()
        .get(USAGE_URL)
        .header("Authorization", &format!("Bearer {token}"))
        .header("anthropic-beta", OAUTH_BETA)
        .header("Accept", "application/json")
        .call()
        .map_err(|e| anyhow!("Claude nicht erreichbar: {e}"))?;
    let code = resp.status().as_u16();
    let body = resp.body_mut().read_to_string().unwrap_or_default();
    Ok((code, body))
}

/// Fragt die Nutzung ab, erneuert dabei die eigene Anmeldung bei Bedarf.
/// Fehler kommen als lesbare Meldung zurück.
pub fn fetch() -> Result<ClaudeUsage> {
    let now_ms = Utc::now().timestamp_millis();
    let auth = match load_tokens()? {
        Some(t) if t.needs_refresh(now_ms) => Auth::Own(refresh(&t)?),
        Some(t) => Auth::Own(t),
        None => match claude_code_token()? {
            Some(t) => Auth::ClaudeCode(t),
            None => bail!("Nicht angemeldet – in den Einstellungen des Applets anmelden"),
        },
    };
    let token = match &auth {
        Auth::Own(t) => t.access_token.clone(),
        Auth::ClaudeCode(t) => t.clone(),
    };
    let (mut code, mut body) = get_usage(&token)?;
    // Abgelehnt: eigene Anmeldung einmal erneuern und erneut versuchen.
    if code == 401 {
        if let Auth::Own(t) = &auth {
            if t.refresh_token.is_some() {
                let new = refresh(t)?;
                (code, body) = get_usage(&new.access_token)?;
            }
        }
    }
    match code {
        200 => {}
        401 | 403 => bail!(
            "Anmeldung abgelehnt ({}) – in den Einstellungen neu anmelden",
            error_text(code, &body)
        ),
        429 => bail!("Zu viele Abfragen – später erneut"),
        c => bail!("Claude meldet Fehler {c}: {}", error_text(c, &body)),
    }
    parse_usage(&body, Utc::now().timestamp())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_code_token_from_credentials() {
        let json = r#"{"claudeAiOauth":{"accessToken":"abc","refreshToken":"r","expiresAt":2000,"scopes":[]}}"#;
        assert_eq!(parse_claude_code_token(json, 1000).unwrap(), "abc");
        assert!(parse_claude_code_token(json, 3000)
            .unwrap_err()
            .to_string()
            .contains("abgelaufen"));
        assert!(parse_claude_code_token("{}", 0).is_err());
    }

    #[test]
    fn usage_is_parsed() {
        let u = parse_usage(
            r#"{"five_hour":{"utilization":37.0,"resets_at":"2026-12-17T23:00:00.000000+00:00"},
                "seven_day":{"utilization":"12.5","resets_at":"2026-12-21T08:00:00+00:00"},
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
        let e = parse_usage(r#"{"something_new":{"x":1}}"#, 0).unwrap_err();
        assert!(e.to_string().contains("something_new"));
    }

    #[test]
    fn login_url_and_state_check() {
        let l = Login::start().unwrap();
        assert!(l
            .url
            .starts_with("https://claude.ai/oauth/authorize?code=true&client_id="));
        assert!(l.url.contains("code_challenge_method=S256"));
        assert!(l
            .url
            .contains("scope=org%3Acreate_api_key%20user%3Aprofile%20user%3Ainference"));
        assert!(l.url.contains(&format!("state={}", l.state)));
        assert_eq!(l.verifier.len(), 43);
        let e = l.finish("abc#falsch").unwrap_err();
        assert!(e.to_string().contains("anderen Anmeldung"));
        assert!(l.finish("  ").is_err());
    }

    #[test]
    fn pkce_challenge_matches_rfc7636() {
        // Beispiel aus RFC 7636, Anhang B
        let v = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(
            b64url(&Sha256::digest(v.as_bytes())),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn token_response_and_refresh_need() {
        let t = parse_token_response(
            r#"{"access_token":"a","refresh_token":"r","expires_in":3600,"token_type":"Bearer"}"#,
            1_000,
        )
        .unwrap();
        assert_eq!(t.expires_at, 3_601_000);
        assert!(!t.needs_refresh(1_000));
        assert!(t.needs_refresh(3_601_000 - 60_000));
        let no_refresh = Tokens {
            refresh_token: None,
            ..t.clone()
        };
        assert!(!no_refresh.needs_refresh(i64::MAX / 2));
        assert_eq!(
            error_text(
                400,
                r#"{"error":"invalid_grant","error_description":"Refresh token expired"}"#
            ),
            "Refresh token expired"
        );
        assert_eq!(error_text(500, "kaputt"), "HTTP 500");
    }

    #[test]
    fn tokens_roundtrip_in_m5stack_format() {
        let t: Tokens = serde_json::from_str(
            r#"{"accessToken":"a","refreshToken":"r","expiresAt":1800000000000}"#,
        )
        .unwrap();
        assert_eq!(t.refresh_token.as_deref(), Some("r"));
        let back: Tokens = serde_json::from_str(&serde_json::to_string(&t).unwrap()).unwrap();
        assert_eq!(back, t);
    }
}
