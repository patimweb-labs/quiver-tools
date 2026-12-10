// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Konfiguration aus der Umgebung und reine Adressregeln (SPEC §2, §3).
//!
//! quiver setzt die Felder des Bibliothekseintrags als Umgebung:
//! `DYNAMICS_CLIENT_ID`, `DYNAMICS_URL`, `DYNAMICS_TENANT`,
//! `DYNAMICS_SCHREIBEN`. Dazu kommen Werte, die der Admin nicht im Fenster
//! sieht: `DYNAMICS_AUTHORITY`, `DYNAMICS_VAULT` (alt: `DYNAMICS_TRESOR`), `DYNAMICS_BROWSER` und für
//! Sonderfälle `DYNAMICS_ACCESS_TOKEN`.
//!
//! Eine Dynamics-App-Adresse aus dem Browser (`…/main.aspx?appid=…`) ist kein
//! gültiges Werkzeugziel. Deshalb wird **nur der Ursprung** übernommen: Schema,
//! Host und Port. Pfad, Abfrage und Fragment fallen weg – daraus entsteht die
//! Organisations-URL, und daraus die Web-API.

use quiver_tools_kern::net::{self, AdressFehler};
use url::Url;

/// Präfix aller Umgebungsvariablen dieses Werkzeugs.
pub const PRAEFIX: &str = "DYNAMICS";

/// Mandant, wenn keiner eingetragen ist: das Konto entscheidet.
pub const STANDARD_TENANT: &str = "organizations";

/// Autorität (Entra-Anmeldedienst), wenn keine eingetragen ist.
pub const STANDARD_AUTHORITY: &str = "https://login.microsoftonline.com";

/// Der Pfad der Web API, angehängt an die Organisations-URL.
pub const STANDARD_API: &str = "/api/data/v9.2";

/// Wert einer Umgebungsvariablen; getrimmt, leere Werte gelten als nicht gesetzt.
pub fn wert(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|roh| roh.trim().to_string())
        .filter(|gekuerzt| !gekuerzt.is_empty())
}

/// Wert oder Standard – die reine Regel, damit sie ohne Umgebung prüfbar ist.
pub fn wert_oder(roh: Option<String>, standard: &str) -> String {
    roh.unwrap_or_else(|| standard.to_string())
}

/// Der Ursprung einer Dynamics-Adresse: `https://crm-neoimpulse.crm4.dynamics.com`.
///
/// Nimmt auch die volle App-Adresse aus dem Browser und wirft alles nach dem
/// Host weg. Geprüft wird der Ursprung mit derselben Regel wie bei jedem
/// anderen Werkzeug: `https` immer, `http` nur auf dem Loopback (Attrappe).
pub fn organisation(roh: &str) -> Result<String, AdressFehler> {
    let roh = roh.trim();
    let geparst = Url::parse(roh).map_err(|_| AdressFehler::Ungueltig {
        url: roh.to_string(),
    })?;
    let host = geparst.host_str().ok_or_else(|| AdressFehler::Ungueltig {
        url: roh.to_string(),
    })?;

    let mut ursprung = format!("{}://{host}", geparst.scheme());
    if let Some(port) = geparst.port() {
        ursprung.push(':');
        ursprung.push_str(&port.to_string());
    }
    // `adresse_erlaubt` prüft Schema, Benutzerteil und Loopback-Regel.
    net::adresse_erlaubt(&ursprung, false)?;
    Ok(ursprung)
}

/// Die Web-API zu einer Organisations-URL: `…/api/data/v9.2`.
pub fn api_basis(ursprung: &str) -> String {
    format!("{}{STANDARD_API}", ursprung.trim_end_matches('/'))
}

/// Die Scopes für Entra: die Organisations-URL ist die Audience.
///
/// Graph-Token helfen hier nicht: die Web API verlangt ein Token **für die
/// Organisation**, delegiert als der angemeldete User (`user_impersonation`).
pub fn scopes(ursprung: &str) -> Vec<String> {
    vec![
        format!("{}/user_impersonation", ursprung.trim_end_matches('/')),
        "offline_access".to_string(),
    ]
}

/// Der Mandant: eingetragen oder [`STANDARD_TENANT`].
pub fn mandant(roh: Option<&str>) -> String {
    match roh.map(str::trim).filter(|wert| !wert.is_empty()) {
        Some(wert) => wert.to_string(),
        None => STANDARD_TENANT.to_string(),
    }
}

/// Die Autorität: `DYNAMICS_AUTHORITY`, sonst [`STANDARD_AUTHORITY`].
pub fn authority() -> String {
    wert_oder(wert(&format!("{PRAEFIX}_AUTHORITY")), STANDARD_AUTHORITY)
        .trim_end_matches('/')
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn der_ursprung_wirft_pfad_und_abfrage_weg() {
        assert_eq!(
            organisation(
                "https://crm-neoimpulse.crm4.dynamics.com/main.aspx?appid=3530be26&forceUCI=1"
            )
            .unwrap(),
            "https://crm-neoimpulse.crm4.dynamics.com"
        );
        assert_eq!(
            organisation("https://contoso.crm.dynamics.com/").unwrap(),
            "https://contoso.crm.dynamics.com"
        );
        // Mit Port (Attrappe im Test).
        assert_eq!(
            organisation("http://127.0.0.1:8080/api/data/v9.2").unwrap(),
            "http://127.0.0.1:8080"
        );
    }

    #[test]
    fn unverschluesselt_ausser_loopback_wird_abgelehnt() {
        let fehler = organisation("http://crm.example.test").unwrap_err();
        assert!(matches!(fehler, AdressFehler::Unverschluesselt { .. }));
        assert!(matches!(
            organisation("kein-url"),
            Err(AdressFehler::Ungueltig { .. })
        ));
    }

    #[test]
    fn die_api_haengt_an_der_organisation() {
        assert_eq!(
            api_basis("https://contoso.crm.dynamics.com"),
            "https://contoso.crm.dynamics.com/api/data/v9.2"
        );
        assert_eq!(
            api_basis("https://contoso.crm.dynamics.com/"),
            "https://contoso.crm.dynamics.com/api/data/v9.2"
        );
    }

    #[test]
    fn der_scope_ist_die_organisation_nicht_graph() {
        let scopes = scopes("https://contoso.crm.dynamics.com");
        assert_eq!(
            scopes,
            vec![
                "https://contoso.crm.dynamics.com/user_impersonation".to_string(),
                "offline_access".to_string()
            ]
        );
        assert!(scopes
            .iter()
            .all(|scope| !scope.contains("graph.microsoft.com")));
    }

    #[test]
    fn der_mandant_faellt_auf_organizations_zurueck() {
        assert_eq!(mandant(None), "organizations");
        assert_eq!(mandant(Some("   ")), "organizations");
        assert_eq!(
            mandant(Some(" 3c8a65a5-573a-4e62-b56c-748f9c048488 ")).len(),
            36
        );
    }

    #[test]
    fn standards_stehen_in_der_spec() {
        assert_eq!(STANDARD_API, "/api/data/v9.2");
        assert_eq!(STANDARD_TENANT, "organizations");
        assert_eq!(STANDARD_AUTHORITY, "https://login.microsoftonline.com");
    }

    #[test]
    fn wert_oder_nimmt_standard_bei_leerem_wert() {
        assert_eq!(wert_oder(None, "x"), "x");
        assert_eq!(wert_oder(Some("y".to_string()), "x"), "y");
    }
}
