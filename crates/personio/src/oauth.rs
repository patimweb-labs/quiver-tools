// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Die OAuth-Aufrufe des Werkzeugs: Authorize-Adresse, Code-Tausch und
//! Erneuerung per Refresh-Token.
//!
//! Alle Endpunkte kommen aus [`crate::metadaten`]; hier steht kein fester
//! Anbieter. Fehlertexte nennen höchstens `error` und `error_description` des
//! Servers – nie ein Token.

use std::time::Duration;

use serde::Deserialize;
use url::Url;

use crate::pkce::Pkce;

/// Wie lange ein Token-Aufruf höchstens dauert.
pub const ZEITLIMIT: Duration = Duration::from_secs(20);

/// Was der Token-Endpunkt ausstellt. Enthält Geheimnisse → `Debug` ist von Hand.
#[derive(Clone, PartialEq, Eq)]
pub struct TokenAntwort {
    /// Das Access-Token; bleibt im Arbeitsspeicher.
    pub access: String,
    /// Das (neue) Refresh-Token; rotiert bei jedem Aufruf oft mit.
    pub refresh: Option<String>,
    /// Wie lange das Access-Token gilt.
    pub gueltig: Duration,
}

impl std::fmt::Debug for TokenAntwort {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TokenAntwort")
            .field("access", &"<geheim>")
            .field(
                "refresh",
                &if self.refresh.is_some() {
                    "<geheim>"
                } else {
                    "<keins>"
                },
            )
            .field("gueltig", &self.gueltig)
            .finish()
    }
}

/// Was beim Aufruf eines OAuth-Endpunkts schiefgehen kann.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum OauthFehler {
    /// Der Server hat den Vorgang abgelehnt (RFC 6749 §5.2).
    #[error("Der Anmeldedienst lehnt ab: {code}{hinweis}")]
    Abgelehnt { code: String, hinweis: String },
    #[error("{url} antwortet nicht: {ursache}")]
    NichtErreichbar { url: String, ursache: String },
    #[error("{url} antwortet mit Status {status}.")]
    Status { url: String, status: u16 },
    #[error("Die Antwort von {url} ist nicht lesbar: {ursache}")]
    Unlesbar { url: String, ursache: String },
}

impl OauthFehler {
    /// `invalid_grant`: Refresh-Token abgelehnt oder abgelaufen – neu anmelden.
    pub fn ist_invalid_grant(&self) -> bool {
        matches!(self, OauthFehler::Abgelehnt { code, .. } if code == "invalid_grant")
    }
}

/// Die Authorize-Adresse mit allen Parametern. Bestehende Parameter des
/// Endpunkts (bei Personio `audience`) bleiben erhalten.
pub fn authorize_url(
    endpunkt: &Url,
    client_id: &str,
    redirect_uri: &str,
    state: &str,
    pkce: &Pkce,
    scopes: &[String],
) -> Url {
    let mut ziel = endpunkt.clone();
    {
        let mut abfrage = ziel.query_pairs_mut();
        abfrage
            .append_pair("response_type", "code")
            .append_pair("client_id", client_id)
            .append_pair("redirect_uri", redirect_uri)
            .append_pair("state", state)
            .append_pair("code_challenge", pkce.challenge())
            .append_pair("code_challenge_method", "S256");
        if !scopes.is_empty() {
            abfrage.append_pair("scope", &scopes.join(" "));
        }
    }
    ziel
}

/// Den Code gegen ein Token tauschen (Authorization Code + PKCE, öffentlicher
/// Client ohne Secret).
pub async fn code_tauschen(
    http: &reqwest::Client,
    endpunkt: &Url,
    client_id: &str,
    code: &str,
    verifier: &str,
    redirect_uri: &str,
) -> Result<TokenAntwort, OauthFehler> {
    let felder = [
        ("grant_type", "authorization_code"),
        ("code", code),
        ("redirect_uri", redirect_uri),
        ("client_id", client_id),
        ("code_verifier", verifier),
    ];
    token_anfrage(http, endpunkt, &felder).await
}

/// Ein neues Access-Token über das Refresh-Token holen.
pub async fn erneuern(
    http: &reqwest::Client,
    endpunkt: &Url,
    client_id: &str,
    refresh: &str,
) -> Result<TokenAntwort, OauthFehler> {
    let felder = [
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh),
        ("client_id", client_id),
    ];
    token_anfrage(http, endpunkt, &felder).await
}

#[derive(Debug, Deserialize)]
struct Fehlerantwort {
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    error_description: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Antwort {
    #[serde(default)]
    access_token: Option<String>,
    #[serde(default)]
    refresh_token: Option<String>,
    #[serde(default)]
    expires_in: Option<u64>,
}

async fn token_anfrage(
    http: &reqwest::Client,
    endpunkt: &Url,
    felder: &[(&str, &str)],
) -> Result<TokenAntwort, OauthFehler> {
    let antwort = http
        .post(endpunkt.as_str())
        .header("Accept", "application/json")
        .timeout(ZEITLIMIT)
        .form(felder)
        .send()
        .await
        .map_err(|fehler| OauthFehler::NichtErreichbar {
            url: endpunkt.to_string(),
            ursache: fehler.to_string(),
        })?;
    let status = antwort.status();
    let text = antwort
        .text()
        .await
        .map_err(|fehler| OauthFehler::Unlesbar {
            url: endpunkt.to_string(),
            ursache: fehler.to_string(),
        })?;
    if !status.is_success() {
        if let Ok(fehler) = serde_json::from_str::<Fehlerantwort>(&text) {
            if let Some(code) = fehler.error.filter(|code| !code.is_empty()) {
                let hinweis = fehler
                    .error_description
                    .filter(|text| !text.is_empty())
                    .map(|text| format!(" – {text}"))
                    .unwrap_or_default();
                return Err(OauthFehler::Abgelehnt { code, hinweis });
            }
        }
        return Err(OauthFehler::Status {
            url: endpunkt.to_string(),
            status: status.as_u16(),
        });
    }
    let antwort: Antwort = serde_json::from_str(&text).map_err(|fehler| OauthFehler::Unlesbar {
        url: endpunkt.to_string(),
        ursache: fehler.to_string(),
    })?;
    let access = antwort
        .access_token
        .filter(|token| !token.is_empty())
        .ok_or_else(|| OauthFehler::Unlesbar {
            url: endpunkt.to_string(),
            ursache: "kein access_token in der Antwort".to_string(),
        })?;
    Ok(TokenAntwort {
        access,
        refresh: antwort.refresh_token.filter(|token| !token.is_empty()),
        gueltig: Duration::from_secs(antwort.expires_in.unwrap_or(3600)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn die_authorize_adresse_behaelt_die_audience() {
        let endpunkt = Url::parse(
            "https://login.personio.com/authorize?audience=https://app.personio.com/mcp",
        )
        .unwrap();
        let pkce = Pkce::neu();
        let url = authorize_url(
            &endpunkt,
            "client-1",
            "http://localhost:5000/callback",
            "state-1",
            &pkce,
            &["openid".to_string(), "mcp:access".to_string()],
        );
        let paare: std::collections::HashMap<_, _> = url.query_pairs().into_owned().collect();
        assert_eq!(
            paare.get("audience").map(String::as_str),
            Some("https://app.personio.com/mcp")
        );
        assert_eq!(paare.get("response_type").map(String::as_str), Some("code"));
        assert_eq!(paare.get("client_id").map(String::as_str), Some("client-1"));
        assert_eq!(
            paare.get("redirect_uri").map(String::as_str),
            Some("http://localhost:5000/callback")
        );
        assert_eq!(paare.get("state").map(String::as_str), Some("state-1"));
        assert_eq!(
            paare.get("code_challenge").map(String::as_str),
            Some(pkce.challenge())
        );
        assert_eq!(
            paare.get("code_challenge_method").map(String::as_str),
            Some("S256")
        );
        assert_eq!(
            paare.get("scope").map(String::as_str),
            Some("openid mcp:access")
        );
    }

    #[test]
    fn ohne_scopes_steht_kein_scope_in_der_adresse() {
        let endpunkt = Url::parse("https://login.personio.com/authorize").unwrap();
        let url = authorize_url(
            &endpunkt,
            "client-1",
            "http://localhost:5000/callback",
            "state-1",
            &Pkce::neu(),
            &[],
        );
        assert!(url.query_pairs().all(|(name, _)| name != "scope"));
    }

    #[test]
    fn debug_nennt_kein_token() {
        let antwort = TokenAntwort {
            access: "geheimer-access".to_string(),
            refresh: Some("geheimer-refresh".to_string()),
            gueltig: Duration::from_secs(60),
        };
        let text = format!("{antwort:?}");
        assert!(!text.contains("geheimer-access"));
        assert!(!text.contains("geheimer-refresh"));
    }
}
