// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Die Werkzeuge gegen die Dataverse-Attrappe.
//!
//! Jeder Fall prüft eine Wirkung: was bei Dataverse gefragt wurde (von der
//! Attrappe aufgezeichnet) und was beim Agenten ankommt. Ein echtes
//! Dynamics 365 ist nie im Spiel.

mod attrappe;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};

use attrappe::{
    Attrappe, BENUTZER, CHANCE, CHANCE_NAME, KUNDE, KUNDE_NAME, LEAD, LEAD_NAME, MAIL, TOKEN,
    TOKEN_NEU,
};
use m365_anmeldung::{AnmeldeFehler, Token};
use quiver_dynamics::client::Dataverse;
use quiver_dynamics::{Dynamics, DynamicsServer, Zugang};
use rmcp::model::CallToolResult;
use rmcp::ErrorData as McpError;
use serde_json::{json, Value};

fn griff<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|gift| gift.into_inner())
}

/// Eine Anmeldung, die ein festes Token liefert.
///
/// `verwerfen` wechselt auf [`TOKEN_NEU`] – damit ist prüfbar, dass der Client
/// nach einem `401` wirklich ein neues Token holt und einmal wiederholt.
struct TestAnmeldung {
    token: Mutex<String>,
    verworfen: AtomicUsize,
}

impl TestAnmeldung {
    fn neu() -> Self {
        Self {
            token: Mutex::new(TOKEN.to_string()),
            verworfen: AtomicUsize::new(0),
        }
    }
}

impl m365_anmeldung::Anmeldung for TestAnmeldung {
    async fn access_token(&self) -> Result<Token, AnmeldeFehler> {
        Ok(Token::Bereit(griff(&self.token).clone()))
    }

    fn verwerfen(&self) {
        *griff(&self.token) = TOKEN_NEU.to_string();
        self.verworfen.fetch_add(1, Ordering::SeqCst);
    }

    fn abmelden(&self) -> anyhow::Result<()> {
        Ok(())
    }
}

/// Der Zugang, wie quiver ihn aus der Umgebung liest.
fn zugang(adresse: &str, schreiben: bool) -> Zugang {
    let werte: BTreeMap<String, String> = [
        ("DYNAMICS_CLIENT_ID".to_string(), "test-client".to_string()),
        ("DYNAMICS_URL".to_string(), adresse.to_string()),
        ("DYNAMICS_TENANT".to_string(), "organizations".to_string()),
        (
            "DYNAMICS_SCHREIBEN".to_string(),
            if schreiben { "an" } else { "aus" }.to_string(),
        ),
    ]
    .into_iter()
    .collect();
    Zugang::mit_umgebung(&Dynamics, |name| werte.get(name).cloned())
}

/// Ein Server mit Client auf die Attrappe.
fn server(attrappe: &Attrappe, schreiben: bool) -> DynamicsServer<TestAnmeldung> {
    let client = Dataverse::neu(attrappe.api(), TestAnmeldung::neu()).expect("Client baut");
    DynamicsServer::<TestAnmeldung>::bereit(zugang(&attrappe.adresse, schreiben), client)
}

async fn aufruf<A: m365_anmeldung::Anmeldung + 'static>(
    server: &DynamicsServer<A>,
    name: &str,
    argumente: Value,
) -> Result<CallToolResult, McpError> {
    let objekt = argumente.as_object().cloned().unwrap_or_default();
    server.aufrufen(name, Some(objekt)).await
}

fn text(ergebnis: CallToolResult) -> String {
    ergebnis
        .content
        .iter()
        .filter_map(|inhalt| inhalt.as_text().map(|text| text.text.clone()))
        .collect::<Vec<_>>()
        .join("\n")
}

fn fehler_text(ergebnis: &McpError) -> String {
    ergebnis.message.to_string()
}

#[tokio::test]
async fn kunden_werden_gesucht_und_zeigen_die_id() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe, false);

    let antwort = text(
        aufruf(&server, "dynamics_kunden", json!({ "suche": "Contoso" }))
            .await
            .expect("Suche geht"),
    );
    assert!(antwort.contains(KUNDE_NAME), "{antwort}");
    assert!(antwort.contains("K-1001"), "{antwort}");
    assert!(antwort.contains(KUNDE), "die Id fehlt: {antwort}");
    assert!(antwort.starts_with("Kunden (1):"), "{antwort}");

    let gesehen = attrappe
        .aufzeichnung
        .erster("accounts")
        .expect("ein Aufruf");
    assert!(gesehen.feld("$select").unwrap().contains("accountnumber"));
    assert!(
        gesehen
            .feld("$filter")
            .unwrap()
            .contains("contains(name,'Contoso')"),
        "{:?}",
        gesehen.abfrage
    );
    assert_eq!(gesehen.feld("$top"), Some("20"));
    // Die formatierten Werte will das Werkzeug immer.
    assert!(gesehen.prefer.unwrap().contains("FormattedValue"));
    assert_eq!(gesehen.odata.as_deref(), Some("4.0"));
    // Das Token steht nur in der Kopfzeile.
    assert_eq!(gesehen.anmeldung.unwrap(), format!("Bearer {TOKEN}"));
}

#[tokio::test]
async fn ein_kunde_kommt_mit_seinen_feldern() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe, false);

    let antwort = text(
        aufruf(&server, "dynamics_kunde", json!({ "id": KUNDE }))
            .await
            .expect("Kunde geht"),
    );
    assert!(antwort.contains(KUNDE_NAME), "{antwort}");
    assert!(antwort.contains("Nummer: K-1001"), "{antwort}");
    assert!(antwort.contains("Ort: München"), "{antwort}");
}

#[tokio::test]
async fn ein_unbekannter_kunde_ist_ein_fehler_mit_der_meldung_von_dataverse() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe, false);

    let fehler = aufruf(
        &server,
        "dynamics_kunde",
        json!({ "id": "0f0f0f0f-1111-2222-3333-444444444444" }),
    )
    .await
    .expect_err("muss scheitern");
    assert!(
        fehler_text(&fehler).contains("Der Datensatz wurde nicht gefunden."),
        "{}",
        fehler_text(&fehler)
    );
}

#[tokio::test]
async fn eine_id_die_keine_guid_ist_kommt_nie_in_einen_pfad() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe, false);

    let fehler = aufruf(&server, "dynamics_kunde", json!({ "id": "../../accounts" }))
        .await
        .expect_err("muss scheitern");
    assert!(fehler_text(&fehler).contains("9-4-4-4-12") || fehler_text(&fehler).contains("Id"));
    // Und es ging keine Anfrage hinaus.
    assert_eq!(attrappe.aufzeichnung.anzahl("accounts"), 0);
}

#[tokio::test]
async fn kontakte_lassen_sich_auf_einen_kunden_einschraenken() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe, false);

    let antwort = text(
        aufruf(
            &server,
            "dynamics_kontakte",
            json!({ "suche": "Anna", "kunde": KUNDE }),
        )
        .await
        .expect("Kontakte gehen"),
    );
    assert!(antwort.contains("Anna Muster"), "{antwort}");
    assert!(antwort.contains("bei Contoso GmbH"), "{antwort}");

    let gesehen = attrappe
        .aufzeichnung
        .erster("contacts")
        .expect("ein Aufruf");
    let filter = gesehen.feld("$filter").unwrap();
    assert!(
        filter.contains(&format!("_parentcustomerid_value eq {KUNDE}")),
        "{filter}"
    );
    assert!(filter.contains("contains(fullname,'Anna')"), "{filter}");
}

#[tokio::test]
async fn verkaufschancen_zeigen_nur_offene_und_den_formatierten_betrag() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe, false);

    let antwort = text(
        aufruf(&server, "dynamics_verkaufschancen", json!({}))
            .await
            .expect("Chancen gehen"),
    );
    assert!(antwort.contains(CHANCE_NAME), "{antwort}");
    assert!(antwort.contains("12.500,00 €"), "{antwort}");
    assert!(antwort.contains("zum 31.12.2026"), "{antwort}");
    assert!(antwort.contains("Offen"), "{antwort}");

    let gesehen = attrappe
        .aufzeichnung
        .erster("opportunities")
        .expect("ein Aufruf");
    assert_eq!(gesehen.feld("$filter"), Some("statecode eq 0"));
    assert_eq!(gesehen.feld("$orderby"), Some("estimatedclosedate asc"));

    // Ohne `nur_offene` fällt der Statusfilter weg – dann kommt alles.
    let antwort = text(
        aufruf(
            &server,
            "dynamics_verkaufschancen",
            json!({ "nur_offene": false }),
        )
        .await
        .expect("Chancen gehen"),
    );
    assert!(antwort.contains(CHANCE_NAME), "{antwort}");
    let ohne_filter = attrappe
        .aufzeichnung
        .zu("opportunities")
        .pop()
        .expect("ein zweiter Aufruf");
    assert!(
        !ohne_filter
            .feld("$filter")
            .unwrap_or_default()
            .contains("statecode"),
        "{:?}",
        ohne_filter.abfrage
    );
}

#[tokio::test]
async fn eine_verkaufschance_kommt_mit_phase_und_datum() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe, false);

    let antwort = text(
        aufruf(&server, "dynamics_verkaufschance", json!({ "id": CHANCE }))
            .await
            .expect("Chance geht"),
    );
    assert!(antwort.contains(CHANCE_NAME), "{antwort}");
    assert!(antwort.contains("Phase: Vorschlag"), "{antwort}");
    assert!(antwort.contains("Kunde: Contoso GmbH"), "{antwort}");
}

#[tokio::test]
async fn leads_werden_gesucht() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe, false);

    let antwort = text(
        aufruf(&server, "dynamics_leads", json!({ "suche": "Anna" }))
            .await
            .expect("Leads gehen"),
    );
    assert!(antwort.contains(LEAD_NAME), "{antwort}");
    assert!(antwort.contains("Nordwind AG"), "{antwort}");
    assert!(antwort.contains("Neu"), "{antwort}");
    // Die Id steht in der Liste, damit der Agent weiterarbeiten kann.
    assert!(antwort.contains(LEAD), "{antwort}");
}

#[tokio::test]
async fn der_verlauf_braucht_einen_bezug() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe, false);

    let fehler = aufruf(&server, "dynamics_verlauf", json!({}))
        .await
        .expect_err("muss scheitern");
    assert!(
        fehler_text(&fehler).contains("kunde"),
        "{}",
        fehler_text(&fehler)
    );
    assert_eq!(attrappe.aufzeichnung.anzahl("activitypointers"), 0);

    let antwort = text(
        aufruf(&server, "dynamics_verlauf", json!({ "kunde": KUNDE }))
            .await
            .expect("Verlauf geht"),
    );
    assert!(antwort.contains("Anruf zur Anlage"), "{antwort}");
    assert!(antwort.contains("Telefonanruf"), "{antwort}");
    assert!(antwort.contains("Angebot senden"), "{antwort}");

    let gesehen = attrappe
        .aufzeichnung
        .erster("activitypointers")
        .expect("ein Aufruf");
    assert_eq!(
        gesehen.feld("$filter"),
        Some(format!("_regardingobjectid_value eq {KUNDE}").as_str())
    );
}

/// Ein Lookup-Filter ist eine Guid ohne Hochkommas – sonst antwortet
/// Dataverse (und die Attrappe) mit 400.
#[tokio::test]
async fn verkaufschancen_je_kunde_filtern_die_guid_ohne_hochkommas() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe, false);

    aufruf(
        &server,
        "dynamics_verkaufschancen",
        json!({ "kunde": KUNDE }),
    )
    .await
    .expect("Verkaufschancen je Kunde gehen");

    let gesehen = attrappe
        .aufzeichnung
        .erster("opportunities")
        .expect("ein Aufruf");
    let filter = gesehen.feld("$filter").unwrap();
    assert!(
        filter.contains(&format!("_customerid_value eq {KUNDE}")),
        "{filter}"
    );
    assert!(!filter.contains(&format!("'{KUNDE}'")), "{filter}");
}

/// Kunde **und** Verkaufschance: beide Verläufe (`or`), nicht keiner (`and`).
#[tokio::test]
async fn der_verlauf_zu_kunde_und_chance_verbindet_mit_oder() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe, false);

    aufruf(
        &server,
        "dynamics_verlauf",
        json!({ "kunde": KUNDE, "verkaufschance": CHANCE }),
    )
    .await
    .expect("Verlauf geht");

    let gesehen = attrappe
        .aufzeichnung
        .erster("activitypointers")
        .expect("ein Aufruf");
    assert_eq!(
        gesehen.feld("$filter"),
        Some(
            format!(
                "(_regardingobjectid_value eq {KUNDE} or _regardingobjectid_value eq {CHANCE})"
            )
            .as_str()
        )
    );
}

#[tokio::test]
async fn der_benutzer_zeigt_wirklich_wer_angemeldet_ist() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe, false);

    let antwort = text(
        aufruf(&server, "dynamics_benutzer", json!({}))
            .await
            .expect("WhoAmI geht"),
    );
    assert!(antwort.contains(BENUTZER), "{antwort}");
    assert!(antwort.contains(MAIL), "{antwort}");
    assert_eq!(attrappe.aufzeichnung.anzahl("WhoAmI"), 1);
    assert_eq!(attrappe.aufzeichnung.anzahl("systemusers"), 1);
}

#[tokio::test]
async fn ohne_schreiben_geht_keine_aendernde_anfrage_hinaus() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe, false);

    let antwort = text(
        aufruf(
            &server,
            "dynamics_notiz_anlegen",
            json!({ "titel": "Anruf", "text": "Rückruf vereinbart", "zu_kunde": KUNDE }),
        )
        .await
        .expect("Hinweis ist kein Fehler"),
    );
    assert!(antwort.contains("Schreiben erlauben"), "{antwort}");
    assert_eq!(attrappe.aufzeichnung.anzahl("annotations"), 0);
}

#[tokio::test]
async fn mit_schreiben_wird_eine_notiz_angelegt() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe, true);

    let antwort = text(
        aufruf(
            &server,
            "dynamics_notiz_anlegen",
            json!({ "titel": "Anruf", "text": "Rückruf vereinbart", "zu_kunde": KUNDE }),
        )
        .await
        .expect("Notiz geht"),
    );
    assert!(antwort.contains("Notiz angelegt"), "{antwort}");
    assert!(antwort.contains("Anruf"), "{antwort}");

    let gesehen = attrappe
        .aufzeichnung
        .erster("annotations")
        .expect("ein Aufruf");
    assert_eq!(gesehen.methode, "POST");
    let rumpf = gesehen.json();
    assert_eq!(rumpf["subject"], "Anruf");
    assert_eq!(rumpf["notetext"], "Rückruf vereinbart");
    assert_eq!(
        rumpf["objectid_account@odata.bind"],
        format!("/accounts({KUNDE})")
    );
}

#[tokio::test]
async fn eine_aufgabe_haengt_am_kunden_und_hat_ein_datum() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe, true);

    let antwort = text(
        aufruf(
            &server,
            "dynamics_aufgabe_anlegen",
            json!({
                "titel": "Angebot senden",
                "beschreibung": "Mit Preisliste",
                "faellig": "2026-12-01",
                "zu_kunde": KUNDE
            }),
        )
        .await
        .expect("Aufgabe geht"),
    );
    assert!(antwort.contains("Aufgabe angelegt"), "{antwort}");

    let rumpf = attrappe
        .aufzeichnung
        .erster("tasks")
        .expect("ein Aufruf")
        .json();
    assert_eq!(rumpf["subject"], "Angebot senden");
    assert_eq!(rumpf["scheduledend"], "2026-12-01T23:59:00Z");
    assert_eq!(
        rumpf["regardingobjectid_account@odata.bind"],
        format!("/accounts({KUNDE})")
    );
}

#[tokio::test]
async fn ein_abgelehntes_token_wird_einmal_erneuert() {
    let attrappe = Attrappe::starte().await;
    // Nur das neue Token gilt: der erste Aufruf mit dem alten bekommt 401.
    attrappe.nur_neues_token();
    let server = server(&attrappe, false);

    let antwort = text(
        aufruf(&server, "dynamics_benutzer", json!({}))
            .await
            .expect("nach der Erneuerung geht es"),
    );
    assert!(antwort.contains(BENUTZER), "{antwort}");
    // Zwei Anfragen: eine mit 401, eine mit dem neuen Token.
    assert_eq!(attrappe.aufzeichnung.anzahl("WhoAmI"), 2);
}

#[tokio::test]
async fn eine_schutzgrenze_wird_bei_lesenden_aufrufen_wiederholt() {
    let attrappe = Attrappe::starte().await;
    attrappe.zu_viele_anfragen(2);
    let server = server(&attrappe, false);

    let antwort = text(
        aufruf(&server, "dynamics_kunden", json!({ "suche": "Contoso" }))
            .await
            .expect("nach dem Warten geht es"),
    );
    assert!(antwort.contains(KUNDE_NAME), "{antwort}");
    assert_eq!(attrappe.aufzeichnung.anzahl("accounts"), 3);
}

#[tokio::test]
async fn der_status_oeffnet_keine_verbindung() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe, false);

    let antwort = text(
        aufruf(&server, "dynamics_status", json!({}))
            .await
            .expect("Status geht"),
    );
    assert!(antwort.contains(&attrappe.adresse), "{antwort}");
    assert!(antwort.contains("/api/data/v9.2"), "{antwort}");
    assert!(antwort.contains("Schreiben: aus"), "{antwort}");
    assert_eq!(attrappe.aufzeichnung.alle().len(), 0);
}

#[tokio::test]
async fn ein_unbekanntes_werkzeug_ist_ein_fehler() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe, false);
    let fehler = aufruf(&server, "dynamics_gibtsnicht", json!({}))
        .await
        .expect_err("muss scheitern");
    assert!(fehler_text(&fehler).contains("dynamics_gibtsnicht"));
}
