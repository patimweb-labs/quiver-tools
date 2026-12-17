// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Die Metadaten des Personio-MCP und seines Authorization Servers
//! (RFC 9728 und RFC 8414).
//!
//! Fest verdrahtet ist nur die MCP-Adresse (`https://app.personio.com/mcp`).
//! Alles andere – Authorization- und Token-Endpunkt, die Scopes, die
//! PKCE-Verfahren, die erlaubten Client-Verfahren – steht in den Metadaten:
//!
//! ```text
//! MCP          https://app.personio.com/mcp
//! Ressource    https://app.personio.com/.well-known/oauth-protected-resource/mcp
//! Server       https://login.personio.com/.well-known/oauth-authorization-server
//! ```
//!
//! **Zwei Fassungen der Server-Metadaten.** Der Anmeldedienst
//! (`login.personio.com`, ein Auth0-Mandant) nennt eine Authorize-Adresse ohne
//! `audience`. Personio veröffentlicht am Ursprung der MCP-Adresse eine zweite
//! Fassung, deren Authorize-Adresse `?audience=https://app.personio.com/mcp`
//! trägt. Ohne diese Audience stellt der Anmeldedienst ein Token für die
//! falsche Ressource aus. Darum gilt: nennt der Ursprung der MCP-Adresse
//! denselben Token-Endpunkt, geht seine Fassung vor.

use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::Deserialize;
use url::Url;

/// Wie lange auf Metadaten gewartet wird.
pub const ZEITLIMIT: Duration = Duration::from_secs(20);

/// Die Scopes, wenn die Metadaten keine nennen: so stehen sie in Personios
/// geschützter Ressource (`scopes_supported`).
pub const SCOPES: [&str; 3] = ["openid", "offline_access", "mcp:access"];

/// Was an den Metadaten nicht stimmt.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MetadatenFehler {
    #[error("„{0}“ ist keine gültige MCP-Adresse (erwartet: https://host/…/mcp).")]
    UngueltigeAdresse(String),
    #[error("{url} ist nicht erreichbar: {ursache}")]
    NichtErreichbar { url: String, ursache: String },
    #[error("{url} antwortet mit Status {status} statt mit Metadaten.")]
    Status { url: String, status: u16 },
    #[error("Die Metadaten unter {url} sind nicht lesbar: {ursache}")]
    Unlesbar { url: String, ursache: String },
    #[error("Die Metadaten nennen keinen Authorization Server.")]
    KeinServer,
    #[error("Der Authorization Server „{0}“ ist keine gültige Adresse.")]
    UngueltigerServer(String),
    #[error("Der Authorization Server nennt keine Authorization-Adresse.")]
    KeinAuthorizeEndpunkt,
    #[error("Der Authorization Server nennt keinen Token-Endpunkt.")]
    KeinTokenEndpunkt,
    #[error(
        "Der Authorization Server bietet kein PKCE mit S256 an – ohne das wäre die Anmeldung unsicher."
    )]
    KeinS256,
    #[error(
        "Der Authorization Server erlaubt keine öffentlichen Clients (token_endpoint_auth_methods_supported nennt „none“ nicht)."
    )]
    KeinOeffentlicherClient,
}

/// Der geschützte Bereich (RFC 9728): wer autorisiert hier, und wofür.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct GeschuetzteRessource {
    #[serde(default)]
    pub resource: Option<String>,
    #[serde(default)]
    pub authorization_servers: Vec<String>,
    #[serde(default)]
    pub scopes_supported: Option<Vec<String>>,
}

/// Die Metadaten des Authorization Servers (RFC 8414), soweit wir sie brauchen.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ServerMetadaten {
    #[serde(default)]
    pub issuer: String,
    #[serde(default)]
    pub authorization_endpoint: String,
    #[serde(default)]
    pub token_endpoint: String,
    #[serde(default)]
    pub scopes_supported: Option<Vec<String>>,
    #[serde(default)]
    pub code_challenge_methods_supported: Option<Vec<String>>,
    #[serde(default)]
    pub token_endpoint_auth_methods_supported: Option<Vec<String>>,
}

/// Was der Ablauf braucht, aus beiden Dokumenten zusammengesetzt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Metadaten {
    /// Die MCP-Adresse, wie sie eingetragen ist (ohne Schrägstrich am Ende).
    pub mcp: Url,
    /// Der Authorization-Endpunkt, samt `audience`, falls die Metadaten ihn so
    /// nennen.
    pub authorization_endpoint: Url,
    /// Der Token-Endpunkt.
    pub token_endpoint: Url,
    /// Die Scopes, die der Authorize-Aufruf verlangt.
    pub scopes: Vec<String>,
}

/// Der Ursprung einer Adresse: Schema, Host, Port – ohne Pfad, Abfrage, Anker.
pub fn ursprung(url: &Url) -> Url {
    let mut ziel = url.clone();
    ziel.set_path("");
    ziel.set_query(None);
    ziel.set_fragment(None);
    ziel
}

/// Die Adresse der Metadaten des geschützten Bereichs zu einer MCP-Adresse
/// (RFC 9728 §3.1: der Pfad der Ressource wird angehängt).
pub fn ressourcen_adresse(mcp: &Url) -> Url {
    let mut ziel = ursprung(mcp);
    let pfad = mcp.path().trim_end_matches('/');
    ziel.set_path(&format!("/.well-known/oauth-protected-resource{pfad}"));
    ziel
}

/// Dieselbe Adresse ohne Pfad – der zweite Ort, den RFC 9728 §3.1 erlaubt.
pub fn ressourcen_adresse_ohne_pfad(mcp: &Url) -> Url {
    let mut ziel = ursprung(mcp);
    ziel.set_path("/.well-known/oauth-protected-resource");
    ziel
}

/// Die Adresse der Metadaten eines Authorization Servers (RFC 8414 §3).
pub fn server_adresse(issuer: &Url) -> Url {
    let mut ziel = ursprung(issuer);
    ziel.set_path("/.well-known/oauth-authorization-server");
    ziel
}

/// Holt die Metadaten: geschützte Ressource, dann Authorization Server.
pub async fn holen(http: &reqwest::Client, mcp: &Url) -> Result<Metadaten, MetadatenFehler> {
    let mut ziel = mcp.clone();
    ziel.set_query(None);
    ziel.set_fragment(None);
    if ziel.scheme() != "https" && ziel.scheme() != "http" {
        return Err(MetadatenFehler::UngueltigeAdresse(mcp.to_string()));
    }
    let pfad = ziel.path().trim_end_matches('/').to_string();
    ziel.set_path(&pfad);
    let ressourcen = match hol::<GeschuetzteRessource>(http, &ressourcen_adresse(&ziel)).await {
        Ok(ressourcen) => ressourcen,
        Err(erster) => {
            match hol::<GeschuetzteRessource>(http, &ressourcen_adresse_ohne_pfad(&ziel)).await {
                Ok(ressourcen) => ressourcen,
                Err(_) => return Err(erster),
            }
        }
    };

    let server = ressourcen
        .authorization_servers
        .first()
        .ok_or(MetadatenFehler::KeinServer)?;
    let as_adresse =
        Url::parse(server).map_err(|_| MetadatenFehler::UngueltigerServer(server.to_string()))?;

    let (vom_server, vom_ursprung) = (
        hol::<ServerMetadaten>(http, &server_adresse(&as_adresse)).await,
        hol::<ServerMetadaten>(http, &server_adresse(&ursprung(&ziel))).await,
    );
    let (dienst, erster_fehler) = match (vom_server, vom_ursprung) {
        (Ok(server), Ok(ursprung)) => (waehle_dienst(Some(server), Some(ursprung)), None),
        (Ok(server), Err(_)) => (waehle_dienst(Some(server), None), None),
        (Err(fehler), Ok(ursprung)) => (waehle_dienst(None, Some(ursprung)), Some(fehler)),
        (Err(fehler), Err(_)) => (None, Some(fehler)),
    };
    let dienst = match dienst {
        Some(dienst) => dienst,
        None => return Err(erster_fehler.unwrap_or(MetadatenFehler::KeinServer)),
    };

    if dienst
        .code_challenge_methods_supported
        .as_ref()
        .is_none_or(|verfahren| !verfahren.iter().any(|verfahren| verfahren == "S256"))
    {
        return Err(MetadatenFehler::KeinS256);
    }
    if let Some(verfahren) = &dienst.token_endpoint_auth_methods_supported {
        if !verfahren.iter().any(|verfahren| verfahren == "none") {
            return Err(MetadatenFehler::KeinOeffentlicherClient);
        }
    }

    let authorization_endpoint = Url::parse(&dienst.authorization_endpoint)
        .map_err(|_| MetadatenFehler::KeinAuthorizeEndpunkt)?;
    let token_endpoint =
        Url::parse(&dienst.token_endpoint).map_err(|_| MetadatenFehler::KeinTokenEndpunkt)?;
    let scopes = ressourcen
        .scopes_supported
        .filter(|liste| !liste.is_empty())
        .unwrap_or_else(|| SCOPES.iter().map(|scope| scope.to_string()).collect());

    Ok(Metadaten {
        mcp: ziel,
        authorization_endpoint,
        token_endpoint,
        scopes,
    })
}

/// Ein Dokument holen und lesen. Fehlertexte nennen die Adresse, nie einen Wert.
async fn hol<T: DeserializeOwned>(
    http: &reqwest::Client,
    adresse: &Url,
) -> Result<T, MetadatenFehler> {
    let antwort = http
        .get(adresse.as_str())
        .header("Accept", "application/json")
        .timeout(ZEITLIMIT)
        .send()
        .await
        .map_err(|fehler| MetadatenFehler::NichtErreichbar {
            url: adresse.to_string(),
            ursache: fehler.to_string(),
        })?;
    let status = antwort.status();
    if !status.is_success() {
        return Err(MetadatenFehler::Status {
            url: adresse.to_string(),
            status: status.as_u16(),
        });
    }
    let text = antwort
        .text()
        .await
        .map_err(|fehler| MetadatenFehler::Unlesbar {
            url: adresse.to_string(),
            ursache: fehler.to_string(),
        })?;
    serde_json::from_str(&text).map_err(|fehler| MetadatenFehler::Unlesbar {
        url: adresse.to_string(),
        ursache: fehler.to_string(),
    })
}

/// Prüft die beiden Fassungen der Server-Metadaten ohne Netz (Tests).
pub fn waehle_dienst(
    vom_server: Option<ServerMetadaten>,
    vom_ursprung: Option<ServerMetadaten>,
) -> Option<ServerMetadaten> {
    match (vom_server, vom_ursprung) {
        (Some(vom_as), Some(vom_ursprung))
            if !vom_ursprung.authorization_endpoint.is_empty()
                && (vom_as.token_endpoint.is_empty()
                    || vom_ursprung.token_endpoint == vom_as.token_endpoint) =>
        {
            Some(vom_ursprung)
        }
        (Some(vom_as), _) => Some(vom_as),
        (None, Some(vom_ursprung)) => Some(vom_ursprung),
        (None, None) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adresse(text: &str) -> Url {
        Url::parse(text).expect("Adresse")
    }

    #[test]
    fn die_metadaten_adressen_folgen_der_rfc() {
        let mcp = adresse("https://app.personio.com/mcp");
        assert_eq!(
            ressourcen_adresse(&mcp).as_str(),
            "https://app.personio.com/.well-known/oauth-protected-resource/mcp"
        );
        assert_eq!(
            ressourcen_adresse_ohne_pfad(&mcp).as_str(),
            "https://app.personio.com/.well-known/oauth-protected-resource"
        );
        assert_eq!(
            server_adresse(&adresse("https://login.personio.com/")).as_str(),
            "https://login.personio.com/.well-known/oauth-authorization-server"
        );
        // Ein Schrägstrich am Ende der MCP-Adresse ändert nichts.
        let mit = adresse("https://app.personio.com/mcp/");
        assert_eq!(ressourcen_adresse(&mit), ressourcen_adresse(&mcp));
    }

    #[test]
    fn der_ursprung_nennt_die_audience_fassung_wenn_der_dienst_derselbe_ist() {
        let as_doc = ServerMetadaten {
            authorization_endpoint: "https://login.personio.com/authorize".to_string(),
            token_endpoint: "https://login.personio.com/oauth/token".to_string(),
            ..Default::default()
        };
        let ursprung_doc = ServerMetadaten {
            authorization_endpoint:
                "https://login.personio.com/authorize?audience=https://app.personio.com/mcp"
                    .to_string(),
            token_endpoint: "https://login.personio.com/oauth/token".to_string(),
            ..Default::default()
        };
        let gewaehlt = waehle_dienst(Some(as_doc.clone()), Some(ursprung_doc.clone())).unwrap();
        assert_eq!(
            gewaehlt.authorization_endpoint,
            ursprung_doc.authorization_endpoint
        );

        // Anderer Token-Endpunkt: kein derselbe Dienst, die Fassung des Servers gilt.
        let fremd = ServerMetadaten {
            token_endpoint: "https://anders.example.test/token".to_string(),
            ..ursprung_doc
        };
        assert_eq!(
            waehle_dienst(Some(as_doc.clone()), Some(fremd))
                .unwrap()
                .authorization_endpoint,
            "https://login.personio.com/authorize"
        );
        // Nur eine Fassung da: sie gilt.
        assert_eq!(
            waehle_dienst(Some(as_doc), None)
                .unwrap()
                .authorization_endpoint,
            "https://login.personio.com/authorize"
        );
        assert!(waehle_dienst(None, None).is_none());
    }
}
