// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Vertrag über **alle** Programme: der Knopf „Verbindung testen“.
//!
//! mcp-quiver zeigt je Zugang einen Knopf, wenn der Bibliothekseintrag
//! `connectionTest` trägt (Aufgabe 42 dort). Der Client startet dafür dasselbe
//! Programm mit diesen Argumenten und genau einem Zugang in der Umgebung; die
//! ersten drei Zeilen der Ausgabe stehen im Fenster.
//!
//! Dieser Test hält die Entscheidung je Werkzeug fest (Tabelle unten): ein
//! Werkzeug mit Adresse, Konto oder Zertifikat trägt den Knopf, ein Werkzeug,
//! das nur auf Dateien dieses Geräts arbeitet, nicht. Wer ein Werkzeug
//! hinzufügt, muss sich hier entscheiden – ein fehlender Eintrag fällt auf, ein
//! falscher auch.

use quiver_tools_kern::{eintrag, Aufruf, Werkzeug, TESTEN};
use serde_json::{json, Value};

/// Ein Programm mit der Erwartung an seinen Eintrag.
struct Programm {
    /// Kennung des Eintrags (`quiver-<id>`).
    id: &'static str,
    /// Erwartet das Werkzeug einen Knopf „Verbindung testen“?
    knopf: bool,
    /// Warum (steht im Fehlertext, wenn die Erwartung nicht stimmt).
    warum: &'static str,
    eintrag: Value,
}

fn programme() -> Vec<Programm> {
    /// Ein Programm mit Eintrag aus dem Kern.
    fn bau<W: Werkzeug>(werkzeug: &W, knopf: bool, warum: &'static str) -> Programm {
        let id = werkzeug.name();
        Programm {
            id,
            knopf,
            warum,
            eintrag: serde_json::to_value(eintrag(werkzeug, None)).expect("Eintrag als JSON"),
        }
    }

    vec![
        bau(
            &quiver_abap::Abap,
            true,
            "ABAP meldet sich an einem SAP-System an (Adresse, Mandant, Benutzer, Zertifikat)",
        ),
        bau(
            &quiver_confluence::Confluence,
            true,
            "Confluence meldet sich mit Token an einer Site an",
        ),
        bau(
            &quiver_browser::BrowserWerkzeug,
            false,
            "der Browser hat keinen Zugang; „Einrichten“ und „Status“ hängen am Knopf (anmeldung)",
        ),
        bau(
            &quiver_devops::Devops,
            true,
            "DevOps prüft den PAT an einer Organisation",
        ),
        bau(
            &quiver_drawio::Drawio,
            false,
            "draw.io arbeitet nur in einem Ordner dieses Geräts; es gibt nichts zu verbinden",
        ),
        bau(
            &quiver_email::Email,
            true,
            "E-Mail meldet sich per IMAP und SMTP an (Server, Benutzer, Passwort, Zertifikat)",
        ),
        bau(
            &quiver_dynamics::Dynamics,
            true,
            "Dynamics fragt WhoAmI mit der Anmeldung (ohne Browser, Hinweis auf „Anmelden“)",
        ),
        bau(
            &quiver_excalidraw::Excalidraw,
            false,
            "Excalidraw arbeitet nur in einem Ordner dieses Geräts",
        ),
        bau(
            &quiver_jira::Jira,
            true,
            "Jira meldet sich mit Token an einer Site an",
        ),
        bau(
            &quiver_outline::Outline,
            true,
            "Outline ruft auth.info mit dem API-Schlüssel auf",
        ),
        bau(
            &quiver_skills::Skills,
            false,
            "die Skills sind einbettet; es gibt keine Adresse und kein Konto",
        ),
        bau(
            &quiver_ssh::Ssh,
            true,
            "SSH öffnet jede eingetragene Verbindung wirklich",
        ),
        bau(
            &quiver_tonfeder::Tonfeder,
            true,
            "Tonfeder fragt initialize und tools/list an der laufenden App (Adresse, Token)",
        ),
        bau(
            &quiver_powerbi::PowerBi,
            true,
            "Power BI holt die Werkzeuglisten der Microsoft-Server (ohne Browser)",
        ),
        bau(
            &quiver_personio::Personio,
            true,
            "Personio holt die Werkzeugliste des Personio-MCP (ohne Browser)",
        ),
        bau(&quiver_sap::Sap::Btp, true, "SAP-Lesezugriff ohne Browser"),
        bau(&quiver_sap::Sap::Cpi, true, "SAP-Lesezugriff ohne Browser"),
        bau(
            &quiver_web::Web,
            true,
            "Web probiert die eingestellte Suche (SearXNG oder Brave) einmal aus",
        ),
        // Der Eintrag von ZEP entsteht in seinem eigenen Modul (Anmeldevertrag
        // `anmeldung`); `connectionTest` kommt aus dem Kern.
        Programm {
            id: "zep",
            knopf: true,
            warum: "ZEP meldet sich am ZEP-MCP an (Adresse, Konto, Passwort)",
            eintrag: quiver_zep::eintrag(None),
        },
        bau(
            &quiver_zephyr::Zephyr,
            true,
            "Zephyr prüft das API-Token an der Basisadresse",
        ),
    ]
}

/// Jeder Eintrag sagt, ob es einen Knopf gibt – und mit welchen Argumenten.
#[test]
fn jeder_eintrag_traegt_oder_traegt_nicht_connection_test() {
    for programm in programme() {
        let feld = programm.eintrag.get("connectionTest");
        if programm.knopf {
            assert_eq!(
                feld,
                Some(&json!([TESTEN])),
                "{}: `connectionTest` fehlt oder ist falsch – {}",
                programm.id,
                programm.warum
            );
        } else {
            assert_eq!(
                feld, None,
                "{}: kein Knopf erwartet – {}",
                programm.id, programm.warum
            );
        }
    }
}

/// Das Argument im Eintrag ist das, was das Programm versteht: `testen`.
#[test]
fn der_eintrag_nennt_ein_argument_das_das_programm_kennt() {
    assert_eq!(TESTEN, "testen");
    assert_eq!(
        quiver_tools_kern::aufruf_aus_args([TESTEN.to_string()]),
        Aufruf::Testen
    );
    // Und nur den Namen: keine weiteren Argumente, die der Client nicht kennt.
    for programm in programme() {
        if let Some(argumente) = programm.eintrag.get("connectionTest") {
            assert_eq!(argumente, &json!(["testen"]), "{}", programm.id);
        }
    }
}

/// Ein Eintrag mit `connectionTest` bleibt für einen älteren Client lesbar: das
/// Feld steht in keinem `deny_unknown_fields`. (Der Beleg für `quiver_domain`
/// steht in `crates/kern/src/eintrag.rs`; hier geht es um das JSON selbst.)
#[test]
fn das_feld_steht_neben_den_bekannten_feldern() {
    for programm in programme() {
        let objekt = programm
            .eintrag
            .as_object()
            .expect("Eintrag ist ein Objekt");
        for pflicht in ["id", "version", "titel", "herkunft", "laufzeit"] {
            assert!(
                objekt.contains_key(pflicht),
                "{}: „{pflicht}“ fehlt",
                programm.id
            );
        }
    }
}
