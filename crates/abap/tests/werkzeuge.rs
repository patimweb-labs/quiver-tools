// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Die Werkzeuge gegen die ADT-Attrappe (SPEC §7, Aufgabe 07).
//!
//! Jeder Fall prüft eine Wirkung: was im SAP-System gefragt wurde (aufgezeichnet
//! von der Attrappe) und was beim Agenten ankommt. Ein echtes SAP-System ist nie
//! im Spiel.

mod attrappe;

use attrappe::{Attrappe, BENUTZER, PASSWORT};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use quiver_abap::systeme::Sammlung;
use quiver_abap::{Abap, AbapServer};
use quiver_tools_kern::zugaenge::Zugang as Eintrag;
use quiver_tools_kern::Zugang;
use rmcp::model::CallToolResult;
use rmcp::ErrorData as McpError;
use serde_json::{json, Value};

/// Ein System für die Attrappe; das Passwort ist erfunden.
///
/// Der Schalter `schreiben` steht auf `an`, damit die schreibenden Werkzeuge
/// geprüft werden können; die lesenden Tests ändern daran nichts.
fn eintrag(adresse: &str, name: &str, passwort: &str) -> Eintrag {
    eintrag_mit(adresse, name, passwort, true)
}

/// Ein System mit gewähltem Schalter `schreiben`.
fn eintrag_mit(adresse: &str, name: &str, passwort: &str, schreiben: bool) -> Eintrag {
    eintrag_mit_schaltern(adresse, name, passwort, schreiben, schreiben)
}

/// Ein System mit **beiden** Schaltern einzeln gewählt: „Schreiben“ und
/// „Ausführen“ hängen nicht aneinander.
fn eintrag_mit_schaltern(
    adresse: &str,
    name: &str,
    passwort: &str,
    schreiben: bool,
    ausfuehren: bool,
) -> Eintrag {
    let an_aus = |an: bool| if an { "an" } else { "aus" };
    Eintrag {
        name: name.to_string(),
        werte: [
            ("user", BENUTZER),
            ("url", adresse),
            ("client", "100"),
            ("language", "DE"),
            ("password", passwort),
            ("write", an_aus(schreiben)),
            ("execute", an_aus(ausfuehren)),
        ]
        .into_iter()
        .map(|(feld, wert)| (feld.to_string(), wert.to_string()))
        .collect(),
    }
}

/// Ein Server mit genau einem System.
fn server(adresse: &str) -> AbapServer {
    server_mit_passwort(adresse, PASSWORT)
}

/// Ein Server, auf dem Schreiben **aus** ist.
fn server_ohne_schreiben(adresse: &str) -> AbapServer {
    AbapServer::mit(
        Zugang::mit_umgebung(&Abap, |_| None),
        Ok(
            Sammlung::aus_zugaengen(vec![eintrag_mit(adresse, "dev-100", PASSWORT, false)])
                .unwrap(),
        ),
    )
}

fn server_mit_passwort(adresse: &str, passwort: &str) -> AbapServer {
    AbapServer::mit(
        Zugang::mit_umgebung(&Abap, |_| None),
        Ok(Sammlung::aus_zugaengen(vec![eintrag(adresse, "dev-100", passwort)]).unwrap()),
    )
}

/// Ein Server mit genau einem System und beiden Schaltern einzeln.
fn server_mit_schaltern(adresse: &str, schreiben: bool, ausfuehren: bool) -> AbapServer {
    AbapServer::mit(
        Zugang::mit_umgebung(&Abap, |_| None),
        Ok(Sammlung::aus_zugaengen(vec![eintrag_mit_schaltern(
            adresse, "dev-100", PASSWORT, schreiben, ausfuehren,
        )])
        .unwrap()),
    )
}

/// Zwei Systeme, beide auf dieselbe Attrappe.
fn server_mit_zwei_systemen(adresse: &str) -> AbapServer {
    AbapServer::mit(
        Zugang::mit_umgebung(&Abap, |_| None),
        Ok(Sammlung::aus_zugaengen(vec![
            eintrag(adresse, "dev-100", PASSWORT),
            eintrag(adresse, "qas-200", PASSWORT),
        ])
        .unwrap()),
    )
}

/// Ein Server, dessen System einen Arbeitsordner für Quelltextdateien hat
/// (Feld `source_folder`, Paket C/B4).
fn server_mit_ordner(adresse: &str, ordner: &std::path::Path) -> AbapServer {
    let mut eintrag = eintrag(adresse, "dev-100", PASSWORT);
    eintrag.werte.insert(
        "source_folder".to_string(),
        ordner.to_str().unwrap().to_string(),
    );
    AbapServer::mit(
        Zugang::mit_umgebung(&Abap, |_| None),
        Ok(Sammlung::aus_zugaengen(vec![eintrag]).unwrap()),
    )
}

/// Ein eigener Ordner je Test – ohne zusätzliche Abhängigkeit.
struct Testordner(std::path::PathBuf);

impl Testordner {
    fn neu() -> Testordner {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static ZAEHLER: AtomicUsize = AtomicUsize::new(0);
        let pfad = std::env::temp_dir().join(format!(
            "quiver-abap-werkzeuge-{}-{}",
            std::process::id(),
            ZAEHLER.fetch_add(1, Ordering::SeqCst)
        ));
        std::fs::create_dir_all(&pfad).unwrap();
        Testordner(pfad)
    }

    fn pfad(&self) -> &std::path::Path {
        &self.0
    }

    fn schreibe(&self, name: &str, inhalt: &[u8]) -> std::path::PathBuf {
        let ziel = self.0.join(name);
        if let Some(eltern) = ziel.parent() {
            std::fs::create_dir_all(eltern).unwrap();
        }
        std::fs::write(&ziel, inhalt).unwrap();
        ziel
    }
}

impl Drop for Testordner {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

async fn aufruf(
    server: &AbapServer,
    name: &str,
    argumente: Value,
) -> Result<CallToolResult, McpError> {
    let objekt = argumente.as_object().cloned().unwrap_or_default();
    server.aufrufen(name, Some(objekt)).await
}

/// Der Text einer Antwort.
fn text(ergebnis: CallToolResult) -> String {
    ergebnis.content[0]
        .as_text()
        .expect("keine Textantwort")
        .text
        .clone()
}

async fn antwort(server: &AbapServer, name: &str, argumente: Value) -> String {
    text(
        aufruf(server, name, argumente)
            .await
            .expect("unerwarteter Fehler"),
    )
}

// ------------------------------------------------------- Zugang und Anmeldung

#[tokio::test]
async fn status_zeigt_die_systeme_ohne_passwort() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let text = antwort(&server, "abap_status", json!({})).await;
    assert!(text.contains("dev-100"), "{text}");
    assert!(text.contains(BENUTZER), "{text}");
    assert!(text.contains("Mandant 100"), "{text}");
    assert!(!text.contains(PASSWORT), "{text}");
    // `abap_status` öffnet keine Verbindung.
    assert!(attrappe.aufzeichnung.alle().is_empty());
}

/// Ein System mit `http://` ohne Freigabe fällt nicht aus der Liste: es steht
/// mit Grund und Abhilfe da, die anderen bleiben nutzbar – und keine Anfrage
/// geht über die unerlaubte Adresse.
#[tokio::test]
async fn ein_gesperrtes_system_wird_gezeigt_und_nicht_angesprochen() {
    let attrappe = Attrappe::starte().await;
    let mut ohne_freigabe = eintrag("http://10.0.0.5:8000", "alt-100", PASSWORT);
    ohne_freigabe
        .werte
        .insert("allow_insecure".to_string(), "aus".to_string());
    let server = AbapServer::mit(
        Zugang::mit_umgebung(&Abap, |_| None),
        Ok(Sammlung::aus_zugaengen(vec![
            eintrag(&attrappe.adresse, "dev-100", PASSWORT),
            ohne_freigabe,
        ])
        .unwrap()),
    );

    let text = antwort(&server, "abap_status", json!({})).await;
    assert!(text.starts_with("2 SAP-System(e):"), "{text}");
    assert!(text.contains("dev-100"), "{text}");
    assert!(text.contains("alt-100"), "{text}");
    assert!(text.contains("Gesperrt:"), "{text}");
    assert!(text.contains("Unverschlüsselt erlauben"), "{text}");
    assert!(text.contains("1 von 2 System(en) gesperrt"), "{text}");
    assert!(!text.contains(PASSWORT), "{text}");

    // Das andere System bleibt benutzbar.
    let text = antwort(
        &server,
        "abap_test_connection",
        json!({ "system": "dev-100" }),
    )
    .await;
    assert!(text.contains("Anmeldung an dev-100 erfolgreich"), "{text}");

    // Das gesperrte antwortet mit dem Grund, ohne eine Anfrage zu schicken.
    let vorher = attrappe.aufzeichnung.alle().len();
    let fehler = aufruf(
        &server,
        "abap_test_connection",
        json!({ "system": "alt-100" }),
    )
    .await
    .unwrap_err();
    assert!(fehler.message.contains("gesperrt"), "{}", fehler.message);
    assert!(fehler.message.contains("https://"), "{}", fehler.message);
    assert_eq!(attrappe.aufzeichnung.alle().len(), vorher);
}

#[tokio::test]
async fn test_connection_meldet_sich_an_und_zaehlt_die_bereiche() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let text = antwort(&server, "abap_test_connection", json!({})).await;
    assert!(text.contains("Anmeldung an dev-100 erfolgreich"), "{text}");
    assert!(text.contains("ADT-Bereiche (2): Objekte, Daten"), "{text}");
    assert!(!text.contains(PASSWORT), "{text}");

    // Erst das CSRF-Token, dann die Discovery.
    assert_eq!(attrappe.token_holt(), 1);
    assert_eq!(attrappe.aufzeichnung.anzahl("core/discovery"), 1);
    let erster = attrappe.aufzeichnung.erster("compatibility/graph").unwrap();
    assert_eq!(erster.csrf.as_deref(), Some("fetch"));
    assert_eq!(erster.feld("sap-client"), Some("100"));
    assert_eq!(erster.feld("sap-language"), Some("DE"));
}

#[tokio::test]
async fn ein_falsches_passwort_wird_nicht_wiederholt() {
    let attrappe = Attrappe::starte().await;
    let server = server_mit_passwort(&attrappe.adresse, "falsch-4711");

    let fehler = aufruf(&server, "abap_search", json!({ "query": "ZCL_DEMO" }))
        .await
        .unwrap_err();
    assert!(fehler.message.contains("abgelehnt"), "{}", fehler.message);
    assert!(fehler.message.contains("dev-100"), "{}", fehler.message);
    assert!(
        !fehler.message.contains("falsch-4711"),
        "{}",
        fehler.message
    );

    // Genau ein Anmeldeversuch – SAP sperrt sonst den Benutzer.
    assert_eq!(attrappe.aufzeichnung.anzahl("compatibility/graph"), 1);
    assert_eq!(attrappe.aufzeichnung.anzahl("informationsystem/search"), 0);
}

#[tokio::test]
async fn ein_abgelehntes_csrf_token_wird_einmal_wiederholt() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    attrappe.csrf_erneuern();
    let text = antwort(&server, "abap_search", json!({ "query": "ZCL_DEMO" })).await;
    assert!(text.contains("ZCL_DEMO"), "{text}");

    // Ein Token beim Anmelden, ein zweites nach dem 403.
    assert_eq!(attrappe.token_holt(), 2);
    // Der Aufruf ging zweimal raus: einmal abgelehnt, einmal erfolgreich.
    assert_eq!(attrappe.aufzeichnung.anzahl("informationsystem/search"), 2);
}

#[tokio::test]
async fn eine_adt_ausnahme_kommt_als_meldung_an() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let fehler = aufruf(&server, "abap_search", json!({ "query": "ZFEHLER" }))
        .await
        .unwrap_err();
    assert!(
        fehler.message.contains("ExceptionResourceNotFound"),
        "{}",
        fehler.message
    );
    assert!(
        fehler
            .message
            .contains("Die Suche hat kein Ergebnis geliefert."),
        "{}",
        fehler.message
    );
    assert!(!fehler.message.contains(PASSWORT), "{}", fehler.message);
}

#[tokio::test]
async fn mehrere_systeme_verlangen_einen_namen() {
    let attrappe = Attrappe::starte().await;
    let server = server_mit_zwei_systemen(&attrappe.adresse);

    let fehler = aufruf(&server, "abap_search", json!({ "query": "ZCL_DEMO" }))
        .await
        .unwrap_err();
    assert!(
        fehler.message.contains("mehrere Systeme"),
        "{}",
        fehler.message
    );

    let text = antwort(
        &server,
        "abap_search",
        json!({ "query": "ZCL_DEMO", "system": "qas-200" }),
    )
    .await;
    assert!(text.contains("ZCL_DEMO"), "{text}");
}

#[tokio::test]
async fn ohne_systeme_kommt_der_hinweis_und_kein_fehler() {
    let server = AbapServer::mit(
        Zugang::mit_umgebung(&Abap, |_| None),
        Ok(Sammlung::default()),
    );
    let text = antwort(&server, "abap_read", json!({ "name": "ZCL_DEMO" })).await;
    assert!(text.contains("Zugang fehlt"), "{text}");
    assert!(text.contains("Tools → ABAP"), "{text}");
}

// -------------------------------------------------------------- Lesen

#[tokio::test]
async fn die_suche_gibt_treffer_und_uri_zurueck() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let text = antwort(
        &server,
        "abap_search",
        json!({ "query": "ZCL_*", "objectType": "CLAS/OC", "max": 5 }),
    )
    .await;
    assert!(text.contains("2 Objekt(e) für „ZCL_*“"), "{text}");
    assert!(text.contains("ZCL_DEMO | type=CLAS/OC"), "{text}");
    assert!(text.contains("/sap/bc/adt/oo/classes/zcl_demo"), "{text}");

    let aufruf = attrappe
        .aufzeichnung
        .erster("informationsystem/search")
        .unwrap();
    assert_eq!(aufruf.feld("operation"), Some("quickSearch"));
    assert_eq!(aufruf.feld("query"), Some("ZCL_*"));
    assert_eq!(aufruf.feld("objectType"), Some("CLAS"));
    assert_eq!(aufruf.feld("maxResults"), Some("5"));
    // Die Anmeldung läuft über Basic-Auth, das Passwort steht nur dort.
    assert!(aufruf
        .anmeldung
        .as_deref()
        .unwrap_or_default()
        .starts_with("Basic "));
    assert!(aufruf.cookie.unwrap_or_default().contains("SAP_SESSIONID"));
}

#[tokio::test]
async fn die_objektstruktur_nennt_includes_und_quelltext() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let text = antwort(
        &server,
        "abap_object_structure",
        json!({ "name": "ZCL_DEMO" }),
    )
    .await;
    assert!(text.contains("Name: ZCL_DEMO"), "{text}");
    assert!(text.contains("Verantwortlich: DEVELOPER"), "{text}");
    assert!(text.contains("Includes: definitions, main"), "{text}");
    assert!(
        text.contains("Quelltext: /sap/bc/adt/oo/classes/zcl_demo/includes/implementations"),
        "{text}"
    );
}

#[tokio::test]
async fn der_quelltext_wird_gelesen_und_gekuerzt() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let text = antwort(&server, "abap_read", json!({ "name": "ZCL_DEMO" })).await;
    assert!(text.contains("CLASS zcl_demo DEFINITION"), "{text}");
    assert!(text.contains("Zeile(n)"), "{text}");

    let text = antwort(
        &server,
        "abap_read",
        json!({ "name": "ZCL_DEMO", "max_zeichen": 40 }),
    )
    .await;
    assert!(text.contains("GEKÜRZT"), "{text}");
    // Der Hinweis steht vorn, nennt die Grenze und die Gesamtlänge.
    assert!(text.contains("max_zeichen=40"), "{text}");
    assert!(text.contains("Zeichen fehlen"), "{text}");
    assert!(
        text.find("GEKÜRZT").unwrap() < text.find("CLASS zcl_demo").unwrap(),
        "{text}"
    );
}

#[tokio::test]
async fn eine_objekt_url_geht_vor_dem_namen() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let text = antwort(
        &server,
        "abap_read",
        json!({ "objectUrl": "/sap/bc/adt/oo/classes/zcl_demo" }),
    )
    .await;
    assert!(text.contains("ZCL_DEMO"), "{text}");
    // Ohne Suche: die Struktur kommt direkt.
    assert_eq!(attrappe.aufzeichnung.anzahl("informationsystem/search"), 0);
}

#[tokio::test]
async fn ein_unbekannter_name_ist_ein_parameterfehler() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let fehler = aufruf(&server, "abap_read", json!({ "name": "ZNIX" }))
        .await
        .unwrap_err();
    assert!(
        fehler.message.contains("Kein Objekt gefunden"),
        "{}",
        fehler.message
    );
}

#[tokio::test]
async fn wo_verwendet_liest_die_liste() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let text = antwort(&server, "abap_where_used", json!({ "name": "ZCL_DEMO" })).await;
    assert!(text.contains("2 Verwendung(en)"), "{text}");
    assert!(text.contains("ZREPORT (PROG/P)"), "{text}");
    // Ein Verweis ohne Typ bekommt ihn aus dem Pfad – kein `?`.
    assert!(
        text.contains("/sap/bc/adt/ddic/tables/ztable (TABL/DT)"),
        "{text}"
    );
    assert!(!text.contains('?'), "{text}");
    // Die eigene Klasse samt Implementationen ist keine Verwendung.
    assert!(!text.contains("- ZCL_DEMO (CLAS/OC)"), "{text}");
    assert!(
        text.contains("1 eigene(r) Bestandteil(e) des Objekts ausgelassen"),
        "{text}"
    );

    // Mit `include_self` steht sie da.
    let text = antwort(
        &server,
        "abap_where_used",
        json!({ "name": "ZCL_DEMO", "includeSelf": true }),
    )
    .await;
    assert!(text.contains("3 Verwendung(en)"), "{text}");
    assert!(text.contains("- ZCL_DEMO (CLAS/OC)"), "{text}");
    assert!(!text.contains("ausgelassen"), "{text}");

    let aufruf = attrappe
        .aufzeichnung
        .erster("usageReferences")
        .expect("kein Aufruf");
    assert_eq!(aufruf.methode, "POST");
    assert_eq!(
        aufruf.feld("uri"),
        Some("/sap/bc/adt/oo/classes/zcl_demo/includes/implementations")
    );
    assert!(
        aufruf.rumpf.contains("usageReferenceRequest"),
        "{}",
        aufruf.rumpf
    );
}

#[tokio::test]
async fn die_objektarten_kommen_mit_typ_und_verwendung() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let text = antwort(&server, "abap_object_types", json!({})).await;
    assert!(text.contains("2 Objektart(en)"), "{text}");
    assert!(
        text.contains("- CLAS (CLAS/OC) — Klasse [search, whereUsed]"),
        "{text}"
    );

    let aufruf = attrappe
        .aufzeichnung
        .erster("informationsystem/objecttypes")
        .unwrap();
    assert_eq!(aufruf.feld("maxItemCount"), Some("999"));
    assert_eq!(aufruf.feld("data"), Some("usedByProvider"));
}

#[tokio::test]
async fn der_paketinhalt_wird_gelesen() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let text = antwort(
        &server,
        "abap_node_contents",
        json!({ "parentType": "DEVC/K", "parentName": "$TMP" }),
    )
    .await;
    // Der leere Platzhalterknoten fällt weg, die Beschreibungen sitzen an
    // ihrem Objekt: kein Versatz um eine Zeile.
    assert!(text.contains("2 Objekt(e)"), "{text}");
    assert!(
        text.contains("- ZCL_DEMO  [CLAS/OC] (Demo-Klasse)"),
        "{text}"
    );
    // Ohne eigenen Kurztext gilt die Beschriftung der eigenen Objektart.
    assert!(text.contains("- ZREPORT  [PROG/P] (Programme)"), "{text}");
    assert!(!text.contains("-   ["), "{text}");

    let aufruf = attrappe.aufzeichnung.erster("nodestructure").unwrap();
    assert_eq!(aufruf.methode, "POST");
    assert_eq!(aufruf.feld("parent_type"), Some("DEVC/K"));
    assert_eq!(aufruf.feld("parent_name"), Some("$TMP"));
    assert_eq!(aufruf.feld("withShortDescriptions"), Some("true"));
}

#[tokio::test]
async fn eine_tabelle_wird_abgefragt_und_ausgerichtet() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let text = antwort(
        &server,
        "abap_table",
        json!({ "table": "sflight", "max_zeilen": 5000, "filter": "CARRID = 'LH'" }),
    )
    .await;
    assert!(text.contains("CARRID | CONNID"), "{text}");
    assert!(text.contains("AA     | 0017"), "{text}");
    assert!(text.contains("2 Zeile(n)."), "{text}");

    let aufruf = attrappe.aufzeichnung.erster("datapreview/ddic").unwrap();
    assert_eq!(aufruf.methode, "POST");
    assert_eq!(aufruf.feld("ddicEntityName"), Some("SFLIGHT"));
    // 5000 wird auf 1000 gekappt.
    assert_eq!(aufruf.feld("rowNumber"), Some("1000"));
    assert_eq!(aufruf.rumpf, "WHERE CARRID = 'LH'");
}

#[tokio::test]
async fn eine_freie_abfrage_geht_an_den_sql_endpunkt() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let text = antwort(
        &server,
        "abap_query",
        json!({ "sql": "SELECT carrid, connid FROM sflight" }),
    )
    .await;
    assert!(text.contains("2 Zeile(n)."), "{text}");

    let aufruf = attrappe
        .aufzeichnung
        .erster("datapreview/freestyle")
        .unwrap();
    assert_eq!(aufruf.rumpf, "SELECT carrid, connid FROM sflight");
    // Ohne Angabe: 100 Zeilen.
    assert_eq!(aufruf.feld("rowNumber"), Some("100"));
}

#[tokio::test]
async fn der_syntaxcheck_schickt_den_quelltext_base64() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let text = antwort(&server, "abap_syntax_check", json!({ "name": "ZCL_DEMO" })).await;
    assert!(text.contains("[W] Zeile 3"), "{text}");
    assert!(
        text.contains("Die Methode RUN wird nie aufgerufen."),
        "{text}"
    );

    let aufruf = attrappe.aufzeichnung.erster("checkruns").unwrap();
    assert_eq!(aufruf.feld("reporters"), Some("abapCheckRun"));
    assert!(
        aufruf.rumpf.contains(&BASE64.encode(
            "CLASS zcl_demo DEFINITION PUBLIC FINAL CREATE PUBLIC.\n  PUBLIC SECTION.\n    METHODS run.\n    METHODS pruefen IMPORTING wert TYPE i RETURNING VALUE(ergebnis) TYPE abap_bool.\nENDCLASS.\n\nCLASS zcl_demo IMPLEMENTATION.\n  METHOD run.\n    WRITE 'Hallo Attrappe'.\n  ENDMETHOD.\n\n  METHOD pruefen.\n    IF wert > 0.\n      ergebnis = abap_true.\n    ELSE.\n      ergebnis = abap_false.\n    ENDIF.\n  ENDMETHOD.\nENDCLASS.\n"
        )),
        "{}",
        aufruf.rumpf
    );
}

#[tokio::test]
async fn ein_uebergebener_quelltext_wird_geprueft_statt_des_gespeicherten() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    antwort(
        &server,
        "abap_syntax_check",
        json!({ "name": "ZCL_DEMO", "source": "REPORT zreport." }),
    )
    .await;

    let aufruf = attrappe.aufzeichnung.erster("checkruns").unwrap();
    assert!(
        aufruf.rumpf.contains(&BASE64.encode("REPORT zreport.")),
        "{}",
        aufruf.rumpf
    );
    // Der gespeicherte Quelltext wurde nicht geholt.
    assert_eq!(attrappe.aufzeichnung.anzahl("includes/implementations"), 0);
}

#[tokio::test]
async fn unit_tests_zeigen_methoden_und_fehlschlaege() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let text = antwort(
        &server,
        "abap_unit_test",
        json!({ "name": "ZCL_DEMO", "critical": true }),
    )
    .await;
    assert!(
        text.starts_with("2 Testmethode(n), 1 fehlgeschlagen."),
        "{text}"
    );
    assert!(text.contains("  - TEST_GUT: bestanden"), "{text}");
    assert!(text.contains("  - TEST_SCHLECHT: fehlgeschlagen"), "{text}");
    assert!(text.contains("Erwartet 1, war 2"), "{text}");

    let aufruf = attrappe.aufzeichnung.erster("abapunit/testruns").unwrap();
    assert!(
        aufruf.rumpf.contains("critical=\"true\""),
        "{}",
        aufruf.rumpf
    );
    assert!(
        aufruf
            .rumpf
            .contains("adtcore:uri=\"/sap/bc/adt/oo/classes/zcl_demo\""),
        "{}",
        aufruf.rumpf
    );
}

#[tokio::test]
async fn atc_startet_einen_lauf_und_liest_die_befunde() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let text = antwort(&server, "abap_atc", json!({ "name": "ZCL_DEMO" })).await;
    assert!(text.contains("1 ATC-Befund(e)"), "{text}");
    assert!(
        text.contains("[P1] ZCL_DEMO (CLAS/OC): Sicherheitsprüfung"),
        "{text}"
    );
    assert!(text.contains("(Zeile 42)"), "{text}");

    let lauf = attrappe.aufzeichnung.erster("atc/runs").unwrap();
    assert_eq!(lauf.feld("worklistId"), Some("DEFAULT"));
    let liste = attrappe
        .aufzeichnung
        .erster("atc/worklists/WL4711")
        .unwrap();
    assert_eq!(liste.feld("includeExemptedFindings"), Some("false"));
}

#[tokio::test]
async fn dumps_traces_und_auswertung() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let text = antwort(&server, "abap_dumps", json!({})).await;
    assert!(text.contains("1 Kurzspeicherauszug"), "{text}");
    assert!(
        text.contains("- 2026-01-01 12:00 [20260101-120000-1]: PERFORM_NOT_FOUND"),
        "{text}"
    );
    assert!(text.contains("(ABAP runtime error)"), "{text}");
    assert!(
        text.contains("  Benutzer=DEVELOPER · Programm=ZREPORT"),
        "{text}"
    );
    // Der HTML-Auszug kommt als Text an, gekürzt.
    assert!(
        text.contains("  Text: Kategorie · ABAP programming error"),
        "{text}"
    );
    assert!(!text.contains('<'), "{text}");
    // Der Zeiger zum Weiterblättern steht in der Antwort.
    assert!(text.contains("`from=20260101120000`"), "{text}");

    // Ohne Filter: `$top` ja, `$query` nein.
    let aufruf = attrappe.aufzeichnung.erster("runtime/dumps").unwrap();
    assert_eq!(aufruf.feld("$top"), Some("20"));
    assert_eq!(aufruf.feld("$query"), None);

    let text = antwort(&server, "abap_traces", json!({})).await;
    assert!(text.contains("1 Aufzeichnung(en)"), "{text}");
    assert!(
        text.contains("- Aufzeichnung 1 (ZREPORT) [Aktiv] 12s — id=/sap/bc/adt/runtime/traces/abaptraces/T0001"),
        "{text}"
    );
    // Ohne Benutzer gilt der angemeldete.
    assert_eq!(
        attrappe
            .aufzeichnung
            .erster("runtime/traces/abaptraces")
            .unwrap()
            .feld("user"),
        Some("DEVELOPER")
    );

    let text = antwort(&server, "abap_trace_hitlist", json!({ "traceId": "T0001" })).await;
    assert!(
        text.contains("Aussagen (aggregierter Aufrufbaum):"),
        "{text}"
    );
    assert!(
        text.contains("CALL METHOD — Aufrufe=3, brutto=1.5 ms"),
        "{text}"
    );
    assert!(
        text.contains("LOOP über flight — Aufrufe=7, brutto=42.5 ms (61 %)"),
        "{text}"
    );
    assert_eq!(
        attrappe.aufzeichnung.anzahl("T0001/statements"),
        1,
        "die Aussagen wurden geholt"
    );
}

/// Der Filter geht als SAP-Syntax hinaus (`$query`), die Grenze als `$top`.
#[tokio::test]
async fn dumps_filter_und_grenze_gehen_als_sap_syntax_hinaus() {
    let attrappe = Attrappe::starte().await;
    let einer = server(&attrappe.adresse);

    let text = antwort(
        &einer,
        "abap_dumps",
        json!({
            "user": "developer",
            "runtime_error": "PERFORM_NOT_FOUND",
            "limit": 500
        }),
    )
    .await;
    assert!(text.contains("1 Kurzspeicherauszug"), "{text}");
    let gesehen = attrappe.aufzeichnung.erster("runtime/dumps").unwrap();
    assert_eq!(
        gesehen.feld("$query"),
        Some("and ( equals ( user , DEVELOPER ) , equals ( runtimeError , PERFORM_NOT_FOUND ) )")
    );
    // 500 wird auf 100 gekappt.
    assert_eq!(gesehen.feld("$top"), Some("100"));

    // Ein zweiter Aufruf mit allen Feldern und dem Zeiger zum Weiterblättern.
    let zweite = Attrappe::starte().await;
    let server2 = server(&zweite.adresse);
    antwort(
        &server2,
        "abap_dumps",
        json!({
            "exception": "CX_SY_DYN_CALL_ILLEGAL_FORM",
            "package": "ZPKG",
            "component": "BC-ABA",
            "responsible": "DEVELOPER",
            "object_name": "ZREPORT",
            "from": "20260101120000"
        }),
    )
    .await;
    let gesehen = zweite.aufzeichnung.erster("runtime/dumps").unwrap();
    assert_eq!(
        gesehen.feld("$query"),
        Some(
            "and ( equals ( exception , CX_SY_DYN_CALL_ILLEGAL_FORM ) , equals ( package , ZPKG ) , \
             equals ( component , BC-ABA ) , equals ( responsible , DEVELOPER ) , equals ( \
             objectName , ZREPORT ) )"
        )
    );
    assert_eq!(gesehen.feld("from"), Some("20260101120000"));

    // Ein Wert mit Klammer würde die Abfrage umbauen – keine Anfrage.
    let vorher = attrappe.aufzeichnung.anzahl("runtime/dumps");
    let fehler = aufruf(
        &einer,
        "abap_dumps",
        json!({ "user": "A ) , equals ( user , B" }),
    )
    .await
    .unwrap_err();
    assert!(fehler.message.contains("SAP-Syntax"), "{}", fehler.message);
    assert_eq!(attrappe.aufzeichnung.anzahl("runtime/dumps"), vorher);

    // Der alte freie `query`-Filter erklärt sich, statt still zu wirken.
    let fehler = aufruf(&einer, "abap_dumps", json!({ "query": "ZREPORT" }))
        .await
        .unwrap_err();
    assert!(
        fehler.message.contains("runtime_error"),
        "{}",
        fehler.message
    );
    assert_eq!(attrappe.aufzeichnung.anzahl("runtime/dumps"), vorher);
}

/// `abap_dump`: Kopfdaten, Zusammenfassung (HTML → Text) und Volltext.
#[tokio::test]
async fn ein_dump_kommt_in_drei_teilen() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let text = antwort(&server, "abap_dump", json!({ "id": "20260101-120000-1" })).await;
    // Ohne `part` kommt die Zusammenfassung – als Text, nicht als HTML.
    assert!(text.contains("Dump 20260101-120000-1 – summary:"), "{text}");
    assert!(text.contains("PERFORM_NOT_FOUND"), "{text}");
    assert!(!text.contains('<'), "{text}");
    assert!(attrappe
        .aufzeichnung
        .erster("/runtime/dump/20260101-120000-1/summary")
        .is_some());

    let text = antwort(
        &server,
        "abap_dump",
        json!({ "id": "20260101-120000-1", "part": "header" }),
    )
    .await;
    assert!(text.contains("Dump: 20260101-120000-1"), "{text}");
    assert!(text.contains("  Zeit: 2026-01-01 12:00"), "{text}");
    assert!(
        text.contains("  Laufzeitfehler: PERFORM_NOT_FOUND"),
        "{text}"
    );
    assert!(
        text.contains("  Exception: CX_SY_DYN_CALL_ILLEGAL_FORM"),
        "{text}"
    );
    assert!(text.contains("  Programm: ZREPORT"), "{text}");
    assert!(text.contains("  Benutzer: DEVELOPER"), "{text}");
    // Für den Kopfteil kein `text/plain` – die Attrappe lehnt das ab.
    let gesehen = attrappe
        .aufzeichnung
        .zu("/runtime/dump/20260101-120000-1")
        .into_iter()
        .find(|aufruf| !aufruf.pfad.ends_with("/summary"))
        .unwrap();
    assert_ne!(gesehen.annahme(), Some("text/plain".to_string()));

    let text = antwort(
        &server,
        "abap_dump",
        json!({ "id": "20260101-120000-1", "part": "formatted", "maxChars": 60 }),
    )
    .await;
    assert!(text.contains(" – formatted:"), "{text}");
    // Der Kasten aus `|` ist weg.
    assert!(!text.contains('|'), "{text}");
    assert!(
        text.contains("Zeichen weggelassen (max_chars=60)"),
        "{text}"
    );

    let fehler = aufruf(&server, "abap_dump", json!({ "id": "a/b" }))
        .await
        .unwrap_err();
    assert!(
        fehler.message.contains("Dump-Kennung"),
        "{}",
        fehler.message
    );
    let fehler = aufruf(&server, "abap_dump", json!({})).await.unwrap_err();
    assert!(fehler.message.contains("id"), "{}", fehler.message);
    let fehler = aufruf(
        &server,
        "abap_dump",
        json!({ "id": "20260101-120000-1", "part": "gibtsnicht" }),
    )
    .await
    .unwrap_err();
    assert!(fehler.message.contains("header"), "{}", fehler.message);
}

/// SAP liefert manchmal eine Zeile mehr, als `rowNumber` verlangt.
#[tokio::test]
async fn eine_tabelle_haelt_die_zeilengrenze_ein() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let text = antwort(
        &server,
        "abap_table",
        json!({ "table": "e070", "max_zeilen": 3 }),
    )
    .await;
    assert!(text.contains("3 Zeile(n)."), "{text}");
    assert!(text.contains("DEVK900123"), "{text}");
    assert!(!text.contains("DEVK900126"), "{text}");
    let gesehen = attrappe.aufzeichnung.erster("datapreview/ddic").unwrap();
    assert_eq!(gesehen.feld("rowNumber"), Some("3"));
}

#[tokio::test]
async fn transporte_und_ein_auftrag_im_detail() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    // Ohne `status`: die offenen Aufträge, auch die unter einer Ebene Projekt.
    let text = antwort(&server, "abap_transports", json!({})).await;
    assert!(text.contains("2 Auftrag/Aufträge"), "{text}");
    assert!(text.contains("Workbench:"), "{text}");
    assert!(text.contains("DEVK900123 [D] Demo-Auftrag"), "{text}");
    assert!(text.contains("DEVK900124 [D] Auftrag im Projekt"), "{text}");
    let gesehen = attrappe
        .aufzeichnung
        .erster("cts/transportrequests")
        .unwrap();
    assert_eq!(gesehen.feld("targets"), Some("true"));
    // Ohne `user` gilt der angemeldete Benutzer.
    assert_eq!(gesehen.feld("user"), Some("DEVELOPER"));

    // `status: all` zeigt beide Gruppen, `released` nur die freigegebenen.
    let text = antwort(&server, "abap_transports", json!({ "status": "all" })).await;
    assert!(text.contains("3 Auftrag/Aufträge"), "{text}");
    assert!(text.contains("DEVK900125 [R] Schon freigegeben"), "{text}");

    let text = antwort(
        &server,
        "abap_transports",
        json!({ "status": "released", "user": "*" }),
    )
    .await;
    assert!(text.contains("1 Auftrag/Aufträge"), "{text}");
    assert!(text.contains("DEVK900125"), "{text}");
    assert!(!text.contains("DEVK900123"), "{text}");
    assert_eq!(
        attrappe
            .aufzeichnung
            .zu("cts/transportrequests")
            .last()
            .unwrap()
            .feld("user"),
        Some("*")
    );

    let fehler = aufruf(&server, "abap_transports", json!({ "status": "quatsch" }))
        .await
        .unwrap_err();
    assert!(fehler.message.contains("modifiable"), "{}", fehler.message);

    let text = antwort(
        &server,
        "abap_transport_details",
        json!({ "transportNumber": "devk900123" }),
    )
    .await;
    assert!(text.contains("Transport: DEVK900123"), "{text}");
    assert!(text.contains("Inhaber: DEVELOPER"), "{text}");
    assert!(text.contains("  - ZCL_DEMO (CLAS/OC)"), "{text}");
}

#[tokio::test]
async fn textelemente_werden_gelesen_und_404_ist_leer() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let text = antwort(&server, "abap_text_elements", json!({ "name": "ZCL_DEMO" })).await;
    assert!(
        text.contains("2 Textelement(e) der Art „symbols“ für ZCL_DEMO"),
        "{text}"
    );
    assert!(text.contains("- 001 = Anzahl (max 30)"), "{text}");

    // Ein Objekt ohne Selectionstexte antwortet mit 404 – das ist kein Fehler.
    let text = antwort(
        &server,
        "abap_text_elements",
        json!({ "name": "ZCL_DEMO", "category": "selections" }),
    )
    .await;
    assert!(
        text.contains("Keine Textelemente der Art „selections“"),
        "{text}"
    );

    let fehler = aufruf(
        &server,
        "abap_text_elements",
        json!({ "name": "ZCL_DEMO", "category": "quatsch" }),
    )
    .await
    .unwrap_err();
    assert!(fehler.message.contains("symbols"), "{}", fehler.message);
}

// ------------------------------------------------------------ Schreiben

/// Der Quelltext, den die Tests schreiben.
const NEUER_QUELLTEXT: &str = "CLASS zcl_demo DEFINITION PUBLIC FINAL CREATE PUBLIC.\n  PUBLIC SECTION.\n    METHODS run.\n    METHODS lesen IMPORTING name TYPE string EXPORTING wert TYPE string.\nENDCLASS.\n\nCLASS zcl_demo IMPLEMENTATION.\n  METHOD run.\n    WRITE 'Hallo Attrappe'.\n  ENDMETHOD.\n\n  METHOD lesen.\n    wert = name.\n  ENDMETHOD.\nENDCLASS.";

#[tokio::test]
async fn sperren_schreiben_und_entsperren_laufen_in_einer_sitzung() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    // 1) Sperren.
    let text = antwort(&server, "abap_lock", json!({ "name": "ZCL_DEMO" })).await;
    assert!(text.contains("ZCL_DEMO ist gesperrt"), "{text}");
    assert!(text.contains("Lock-Handle: LH1"), "{text}");
    assert!(text.contains("nicht nötig (lokales Objekt)"), "{text}");
    assert!(text.contains("abap_unlock"), "{text}");

    let lock = attrappe
        .aufzeichnung
        .zu_mit("oo/classes/zcl_demo", "POST")
        .pop()
        .expect("kein LOCK");
    assert_eq!(lock.methode, "POST");
    assert_eq!(lock.feld("_action"), Some("LOCK"));
    assert_eq!(lock.feld("accessMode"), Some("MODIFY"));
    assert!(lock.ist_stateful(), "die Sperre braucht eine Sitzung");
    assert_eq!(attrappe.offene_locks(), 1);

    // 2) Schreiben mit dem Handle – die Sperre bleibt stehen.
    let text = antwort(
        &server,
        "abap_write",
        json!({ "name": "ZCL_DEMO", "source": NEUER_QUELLTEXT, "lockHandle": "LH1" }),
    )
    .await;
    assert!(text.contains("Quelltext geschrieben"), "{text}");
    assert!(text.contains("Lock bleibt"), "{text}");
    assert!(text.contains("abap_activate"), "{text}");
    assert_eq!(attrappe.offene_locks(), 1, "die Sperre bleibt stehen");
    assert_eq!(attrappe.unlocks(), 0);

    let put = attrappe
        .aufzeichnung
        .zu_mit("oo/classes/zcl_demo", "PUT")
        .pop()
        .expect("kein PUT");
    assert_eq!(
        put.pfad,
        "/sap/bc/adt/oo/classes/zcl_demo/includes/implementations"
    );
    assert_eq!(put.feld("lockHandle"), Some("LH1"));
    // Zeilenenden gehen als genau ein `\r\n` hinaus (Regel 5 der Vorgabe).
    assert_eq!(
        put.rumpf,
        NEUER_QUELLTEXT.replace("\n", "\r\n"),
        "{:?}",
        put.rumpf
    );
    assert!(put.ist_stateful(), "das Schreiben gehört zur Sitzung");
    // Dieselbe Sitzung wie die Sperre.
    assert_eq!(put.cookie, lock.cookie);

    // 3) Freigeben.
    let text = antwort(
        &server,
        "abap_unlock",
        json!({ "name": "ZCL_DEMO", "lockHandle": "LH1" }),
    )
    .await;
    assert!(text.contains("ZCL_DEMO ist freigegeben"), "{text}");
    assert_eq!(attrappe.offene_locks(), 0);
    assert_eq!(attrappe.unlocks(), 1);
}

#[tokio::test]
async fn schreiben_ohne_handle_sperrt_schreibt_und_gibt_frei() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let text = antwort(
        &server,
        "abap_write",
        json!({
            "name": "ZCL_DEMO",
            "source": NEUER_QUELLTEXT,
            "transport": "DEVK900123"
        }),
    )
    .await;
    assert!(text.contains("Quelltext geschrieben"), "{text}");
    assert!(text.contains("Lock freigegeben"), "{text}");
    assert_eq!(attrappe.offene_locks(), 0);
    assert_eq!(attrappe.unlocks(), 1);

    let sperren = attrappe.aufzeichnung.zu_mit("zcl_demo", "POST");
    assert_eq!(
        sperren
            .iter()
            .filter(|aufruf| aufruf.feld("_action") == Some("LOCK"))
            .count(),
        1
    );
    let puts = attrappe.aufzeichnung.zu_mit("zcl_demo", "PUT");
    assert_eq!(puts.len(), 1);
    assert_eq!(puts[0].feld("corrNr"), Some("DEVK900123"));
    let entsperren = attrappe.aufzeichnung.zu_mit("zcl_demo", "POST");
    assert!(entsperren
        .iter()
        .any(|aufruf| aufruf.feld("_action") == Some("UNLOCK")));
}

#[tokio::test]
async fn ein_gescheitertes_schreiben_gibt_die_sperre_trotzdem_frei() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    attrappe.put_scheitert();
    let fehler = aufruf(
        &server,
        "abap_write",
        json!({ "name": "ZCL_DEMO", "source": NEUER_QUELLTEXT }),
    )
    .await
    .unwrap_err();
    assert!(
        fehler.message.contains("nicht speichern"),
        "{}",
        fehler.message
    );
    assert!(!fehler.message.contains(PASSWORT), "{}", fehler.message);

    // Wie `finally` in der Vorlage: entsperrt, obwohl das Schreiben scheiterte.
    assert_eq!(attrappe.unlocks(), 1);
    assert_eq!(attrappe.offene_locks(), 0);
    assert_eq!(attrappe.aufzeichnung.anzahl_mit("zcl_demo", "PUT"), 1);
}

#[tokio::test]
async fn ein_unbekannter_handle_wird_ohne_anfrage_abgelehnt() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let fehler = aufruf(
        &server,
        "abap_write",
        json!({
            "name": "ZCL_DEMO",
            "source": NEUER_QUELLTEXT,
            "lockHandle": "LH-FREMD"
        }),
    )
    .await
    .unwrap_err();
    assert!(
        fehler.message.contains("Lock-Handle unbekannt"),
        "{}",
        fehler.message
    );
    assert!(fehler.message.contains("abap_lock"), "{}", fehler.message);
    // Keine einzige Anfrage an SAP.
    assert!(attrappe.aufzeichnung.alle().is_empty());

    // Auch abap_unlock lehnt einen fremden Handle ohne Anfrage ab.
    let fehler = aufruf(
        &server,
        "abap_unlock",
        json!({ "name": "ZCL_DEMO", "lockHandle": "LH-FREMD" }),
    )
    .await
    .unwrap_err();
    assert!(
        fehler.message.contains("Lock-Handle unbekannt"),
        "{}",
        fehler.message
    );
    assert!(attrappe.aufzeichnung.alle().is_empty());
}

#[tokio::test]
async fn ohne_schreiben_antworten_alle_schreibenden_werkzeuge_ohne_anfrage() {
    let attrappe = Attrappe::starte().await;
    let server = server_ohne_schreiben(&attrappe.adresse);

    let faelle = [
        ("abap_lock", json!({ "name": "ZCL_DEMO" })),
        (
            "abap_unlock",
            json!({ "name": "ZCL_DEMO", "lockHandle": "LH1" }),
        ),
        (
            "abap_write",
            json!({ "name": "ZCL_DEMO", "source": NEUER_QUELLTEXT }),
        ),
        ("abap_activate", json!({ "name": "ZCL_DEMO" })),
        (
            "abap_create_object",
            json!({
                "objectType": "CLAS/OC",
                "name": "ZCL_NEU",
                "parentName": "$TMP",
                "description": "Neu"
            }),
        ),
        (
            "abap_set_text_elements",
            json!({
                "name": "ZCL_DEMO",
                "category": "symbols",
                "elements": [{ "id": "001", "text": "Anzahl" }]
            }),
        ),
        ("abap_delete", json!({ "name": "ZCL_DEMO" })),
        (
            "abap_ddic_put",
            json!({
                "name": "ZDOM",
                "objectType": "DOMA/DD",
                "xml": DOMAENE_XML
            }),
        ),
        (
            "abap_messageclass_create",
            json!({ "name": "ZMSG", "package": "$TMP", "description": "Demo" }),
        ),
        (
            "abap_messages_set",
            json!({ "name": "ZMSG", "messages": [{ "number": "001", "text": "x" }] }),
        ),
        (
            "abap_package_create",
            json!({ "name": "ZDEMO", "superPackage": "$TMP", "description": "Demo" }),
        ),
    ];
    for (name, argumente) in faelle {
        let text = antwort(&server, name, argumente).await;
        assert!(
            text.contains("Schreiben ist für dev-100 aus"),
            "{name}: {text}"
        );
        assert!(text.contains("Tools → ABAP"), "{name}: {text}");
        assert!(text.contains("‚schreiben‘ einschalten"), "{name}: {text}");
    }
    // Kein einziger Aufruf an SAP.
    assert!(attrappe.aufzeichnung.alle().is_empty());
}

#[tokio::test]
async fn fremder_namensraum_wird_ohne_anfrage_abgelehnt() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    // Ein SAP-Standardobjekt.
    let fehler = aufruf(
        &server,
        "abap_write",
        json!({ "name": "CL_ABAP_TYPEDESCR", "source": NEUER_QUELLTEXT }),
    )
    .await
    .unwrap_err();
    assert!(
        fehler.message.contains("Kundennamensraum"),
        "{}",
        fehler.message
    );

    // Auch über eine Objekt-URL erkannt.
    let fehler = aufruf(
        &server,
        "abap_lock",
        json!({ "objectUrl": "/sap/bc/adt/oo/classes/cl_abap_typedescr" }),
    )
    .await
    .unwrap_err();
    assert!(
        fehler.message.contains("Kundennamensraum"),
        "{}",
        fehler.message
    );

    // Ein Paket außerhalb des Namensraums.
    let fehler = aufruf(
        &server,
        "abap_create_object",
        json!({
            "objectType": "CLAS/OC",
            "name": "ZCL_NEU",
            "parentName": "SAPBC",
            "description": "Neu"
        }),
    )
    .await
    .unwrap_err();
    assert!(
        fehler.message.contains("nicht erlaubt"),
        "{}",
        fehler.message
    );

    // DDIC: eine SAP-Domäne bleibt unberührt.
    let fehler = aufruf(
        &server,
        "abap_ddic_put",
        json!({
            "name": "BU_PARTNER",
            "objectType": "DOMA/DD",
            "xml": DOMAENE_XML
        }),
    )
    .await
    .unwrap_err();
    assert!(
        fehler.message.contains("Kundennamensraum"),
        "{}",
        fehler.message
    );

    assert!(attrappe.aufzeichnung.alle().is_empty());
}

#[tokio::test]
async fn ein_zu_grosser_quelltext_wird_ohne_anfrage_abgelehnt() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let zu_gross = "x".repeat(2 * 1024 * 1024 + 1);
    let fehler = aufruf(
        &server,
        "abap_write",
        json!({ "name": "ZCL_DEMO", "source": zu_gross }),
    )
    .await
    .unwrap_err();
    assert!(fehler.message.contains("zu groß"), "{}", fehler.message);
    assert!(attrappe.aufzeichnung.alle().is_empty());
}

#[tokio::test]
async fn aktivieren_zeigt_die_meldungen_mit_zeile() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let text = antwort(&server, "abap_activate", json!({ "name": "ZCL_DEMO" })).await;
    assert!(
        text.contains("Aktivierung von ZCL_DEMO nicht erfolgreich"),
        "{text}"
    );
    assert!(
        text.contains("[E] Zeile 3: Die Anweisung WRITE ist hier nicht erlaubt."),
        "{text}"
    );
    assert!(text.contains("[W] Zeile 1"), "{text}");

    let aufruf = attrappe.aufzeichnung.erster("adt/activation").unwrap();
    assert_eq!(aufruf.methode, "POST");
    assert_eq!(aufruf.feld("method"), Some("activate"));
    assert_eq!(aufruf.feld("preauditRequested"), Some("true"));
    assert!(
        aufruf
            .rumpf
            .contains("adtcore:uri=\"/sap/bc/adt/oo/classes/zcl_demo?context="),
        "{}",
        aufruf.rumpf
    );
    assert!(
        aufruf.ist_stateful(),
        "die Aktivierung läuft in der Sitzung"
    );
}

#[tokio::test]
async fn anlegen_nimmt_die_richtigen_pfade_und_rumpf() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let text = antwort(
        &server,
        "abap_create_object",
        json!({
            "objectType": "CLAS/OC",
            "name": "ZCL_NEU",
            "parentName": "$TMP",
            "description": "Neue Klasse",
            "transport": "DEVK900123"
        }),
    )
    .await;
    assert!(text.contains("CLAS/OC ZCL_NEU in $TMP angelegt"), "{text}");
    assert!(text.contains("/sap/bc/adt/oo/classes/zcl_neu"), "{text}");

    let klasse = attrappe.aufzeichnung.erster("oo/classes").unwrap();
    assert_eq!(klasse.methode, "POST");
    assert_eq!(klasse.pfad, "/sap/bc/adt/oo/classes");
    assert_eq!(klasse.feld("corrNr"), Some("DEVK900123"));
    assert!(
        klasse.rumpf.contains("<class:abapClass"),
        "{}",
        klasse.rumpf
    );
    assert!(
        klasse.rumpf.contains("adtcore:name=\"ZCL_NEU\""),
        "{}",
        klasse.rumpf
    );
    assert!(
        klasse
            .rumpf
            .contains("<adtcore:packageRef adtcore:name=\"$TMP\"/>"),
        "{}",
        klasse.rumpf
    );

    // Ein Programm geht an den Programm-Pfad, mit eigener Wurzel.
    let text = antwort(
        &server,
        "abap_create_object",
        json!({
            "objectType": "PROG/P",
            "name": "ZREPORT",
            "parentName": "Z_PAKET",
            "description": "Report"
        }),
    )
    .await;
    assert!(
        text.contains("PROG/P ZREPORT in Z_PAKET angelegt"),
        "{text}"
    );
    let programm = attrappe
        .aufzeichnung
        .zu("programs/programs")
        .into_iter()
        .find(|aufruf| aufruf.methode == "POST")
        .expect("kein Programm angelegt");
    assert!(programm.rumpf.contains("<program:abapProgram"));
    assert!(programm
        .rumpf
        .contains("<adtcore:packageRef adtcore:name=\"Z_PAKET\"/>"));
}

#[tokio::test]
async fn textelemente_werden_im_format_der_vorlage_geschrieben() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let text = antwort(
        &server,
        "abap_set_text_elements",
        json!({
            "name": "ZCL_DEMO",
            "category": "symbols",
            "elements": [
                { "id": "001", "text": "Anzahl", "maxLength": 30 },
                { "id": "002", "text": "Summe" }
            ]
        }),
    )
    .await;
    assert!(
        text.contains("2 Textelement(e) der Art „symbols“ für ZCL_DEMO geschrieben"),
        "{text}"
    );
    assert!(text.contains("Lock freigegeben"), "{text}");

    let put = attrappe
        .aufzeichnung
        .zu_mit("textelements", "PUT")
        .pop()
        .expect("kein PUT auf Textelemente");
    assert_eq!(
        put.pfad,
        "/sap/bc/adt/textelements/classes/zcl_demo/source/symbols"
    );
    assert_eq!(put.rumpf, "@MaxLength:30\n001=Anzahl\n\n002=Summe\n");
    assert!(put.ist_stateful());
    assert!(put.feld("lockHandle").is_some());
    // Gesperrt und wieder freigegeben.
    assert_eq!(attrappe.unlocks(), 1);
    assert_eq!(attrappe.offene_locks(), 0);
}

#[tokio::test]
async fn eine_abgelaufene_sitzung_meldet_sich_und_wiederholt_nichts() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    // Sperren (Sitzung entsteht) …
    antwort(&server, "abap_lock", json!({ "name": "ZCL_DEMO" })).await;
    assert_eq!(attrappe.offene_locks(), 1);

    // … dann läuft die Sitzung ab.
    attrappe.sitzung_ablaufen();
    let fehler = aufruf(
        &server,
        "abap_write",
        json!({ "name": "ZCL_DEMO", "source": NEUER_QUELLTEXT, "lockHandle": "LH1" }),
    )
    .await
    .unwrap_err();
    assert!(fehler.message.contains("abgelaufen"), "{}", fehler.message);
    assert!(fehler.message.contains("abap_lock"), "{}", fehler.message);
    // Kein zweiter Versuch: genau ein PUT ging hinaus.
    assert_eq!(attrappe.aufzeichnung.anzahl_mit("zcl_demo", "PUT"), 1);
    // Die Lock-Tabelle ist verworfen: der Handle gilt nicht mehr.
    let fehler = aufruf(
        &server,
        "abap_write",
        json!({ "name": "ZCL_DEMO", "source": NEUER_QUELLTEXT, "lockHandle": "LH1" }),
    )
    .await
    .unwrap_err();
    assert!(
        fehler.message.contains("Lock-Handle unbekannt"),
        "{}",
        fehler.message
    );
}

#[tokio::test]
async fn ein_abgelehntes_csrf_token_wird_in_der_sitzung_erneuert() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    antwort(&server, "abap_lock", json!({ "name": "ZCL_DEMO" })).await;

    attrappe.csrf_erneuern_in_sitzung();
    let text = antwort(
        &server,
        "abap_write",
        json!({ "name": "ZCL_DEMO", "source": NEUER_QUELLTEXT, "lockHandle": "LH1" }),
    )
    .await;
    assert!(text.contains("Quelltext geschrieben"), "{text}");

    // Einmal abgelehnt, einmal erfolgreich – und zwar **in derselben Sitzung**:
    // gleicher Keks, neues Token.
    let puts = attrappe.aufzeichnung.zu_mit("zcl_demo", "PUT");
    assert_eq!(puts.len(), 2, "einmal abgelehnt, einmal wiederholt");
    assert_eq!(puts[0].cookie, puts[1].cookie, "dieselbe Sitzung");
    assert_ne!(puts[0].csrf, puts[1].csrf, "neues Token");
    assert!(puts.iter().all(|aufruf| aufruf.ist_stateful()));
}

#[tokio::test]
async fn eine_abgelehnte_anmeldung_wird_nicht_wiederholt() {
    let attrappe = Attrappe::starte().await;
    let server = server_mit_passwort(&attrappe.adresse, "falsch-4711");

    let fehler = aufruf(&server, "abap_lock", json!({ "name": "ZCL_DEMO" }))
        .await
        .unwrap_err();
    assert!(fehler.message.contains("abgelehnt"), "{}", fehler.message);
    assert!(
        !fehler.message.contains("falsch-4711"),
        "{}",
        fehler.message
    );
    // Genau ein Anmeldeversuch.
    assert_eq!(attrappe.aufzeichnung.anzahl("compatibility/graph"), 1);
}

#[tokio::test]
async fn eine_andere_sitzung_darf_nicht_entsperren() {
    let attrappe = Attrappe::starte().await;

    // Zwei Server auf dasselbe SAP-System: zwei getrennte Sitzungen.
    let einer = server(&attrappe.adresse);
    let anderer = server(&attrappe.adresse);

    antwort(&einer, "abap_lock", json!({ "name": "ZCL_DEMO" })).await;
    assert_eq!(attrappe.offene_locks(), 1);

    // Der andere Server weiß nichts von der Sperre: keine Anfrage, klare Meldung.
    let fehler = aufruf(
        &anderer,
        "abap_unlock",
        json!({ "name": "ZCL_DEMO", "lockHandle": "LH1" }),
    )
    .await
    .unwrap_err();
    assert!(
        fehler.message.contains("Lock-Handle unbekannt"),
        "{}",
        fehler.message
    );
    assert_eq!(attrappe.offene_locks(), 1);
}

#[tokio::test]
async fn textelemente_pruefen_ihre_schluessel_vor_der_anfrage() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let fehler = aufruf(
        &server,
        "abap_set_text_elements",
        json!({
            "name": "ZCL_DEMO",
            "category": "symbols",
            "elements": [{ "id": "01", "text": "Zu kurz" }]
        }),
    )
    .await
    .unwrap_err();
    assert!(
        fehler.message.contains("drei Zeichen"),
        "{}",
        fehler.message
    );

    let fehler = aufruf(
        &server,
        "abap_set_text_elements",
        json!({
            "name": "ZCL_DEMO",
            "category": "quatsch",
            "elements": [{ "id": "001", "text": "Anzahl" }]
        }),
    )
    .await
    .unwrap_err();
    assert!(fehler.message.contains("symbols"), "{}", fehler.message);
    assert!(attrappe.aufzeichnung.alle().is_empty());
}

#[tokio::test]
async fn name_und_fremde_url_zusammen_werden_ohne_anfrage_abgelehnt() {
    // Geschrieben wird an die URL – also muss auch sie im Kundennamensraum
    // liegen, nicht nur der Name.
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);
    for werkzeug in ["abap_write", "abap_lock", "abap_activate"] {
        let fehler = aufruf(
            &server,
            werkzeug,
            json!({
                "name": "ZCL_DEMO",
                "objectUrl": "/sap/bc/adt/oo/classes/cl_abap_typedescr",
                "source": NEUER_QUELLTEXT
            }),
        )
        .await
        .unwrap_err();
        assert!(
            fehler.message.contains("Kundennamensraum"),
            "{werkzeug}: {}",
            fehler.message
        );
    }
    assert!(attrappe.aufzeichnung.alle().is_empty());
}

#[tokio::test]
async fn beim_schreiben_zaehlt_nur_ein_exakter_treffer() {
    // Die Suche der Attrappe liefert immer ZCL_DEMO – für „ZCL_ANDERS“ ist das
    // kein exakter Treffer, also wird nichts gesperrt und nichts geschrieben.
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);
    let fehler = aufruf(
        &server,
        "abap_write",
        json!({ "name": "ZCL_ANDERS", "source": NEUER_QUELLTEXT }),
    )
    .await
    .unwrap_err();
    assert!(
        fehler.message.contains("nicht eindeutig"),
        "{}",
        fehler.message
    );
    // Gesucht und gelesen darf werden, gesperrt (POST) und geschrieben (PUT) nicht.
    assert_eq!(
        attrappe.aufzeichnung.anzahl_mit("/sap/bc/adt/oo/", "POST"),
        0
    );
    assert_eq!(attrappe.aufzeichnung.anzahl_mit("/sap/bc/adt/", "PUT"), 0);
}

#[tokio::test]
async fn nur_ein_select_geht_an_die_datenvorschau() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    for falsch in [
        "DELETE FROM sflight",
        "UPDATE sflight SET carrid = 'X'",
        "SELECT carrid FROM sflight; DELETE FROM sflight",
        "SELECT carrid INTO TABLE @data(t) FROM sflight",
        "SELECT carrid FROM sflight FOR UPDATE",
        "SELECT carrid FROM sflight WHERE carrid = 'LH",
    ] {
        let fehler = server
            .aufrufen(
                "abap_query",
                Some(serde_json::from_value(json!({ "sql": falsch })).unwrap()),
            )
            .await
            .unwrap_err();
        assert!(
            fehler.message.contains("SELECT")
                || fehler.message.contains("Semikolon")
                || fehler.message.contains("Kette")
                || fehler.message.contains("INTO")
                || fehler.message.contains("FOR UPDATE")
                || fehler.message.contains("Zeichenkette"),
            "{falsch}: {}",
            fehler.message
        );
    }
    // Keine einzige Anfrage an die Vorschau.
    assert_eq!(attrappe.aufzeichnung.anzahl("datapreview"), 0);

    // Ein harmloses SELECT geht weiterhin durch, auch mit Semikolon in einer
    // Zeichenkette.
    let text = antwort(
        &server,
        "abap_query",
        json!({ "sql": "SELECT carrid FROM sflight WHERE carrid = 'a;b'" }),
    )
    .await;
    assert!(text.contains("Zeile(n)"), "{text}");
    assert_eq!(attrappe.aufzeichnung.anzahl("datapreview/freestyle"), 1);

    // Der Filter von abap_table nimmt kein Semikolon und keinen Kommentar.
    for falsch in ["CARRID = 'LH'; DELETE FROM sflight", "1 = 1 -- immer wahr"] {
        let fehler = server
            .aufrufen(
                "abap_table",
                Some(
                    serde_json::from_value(json!({ "table": "SFLIGHT", "filter": falsch }))
                        .unwrap(),
                ),
            )
            .await
            .unwrap_err();
        assert!(
            fehler.message.contains("Semikolon") || fehler.message.contains("Kommentar"),
            "{falsch}: {}",
            fehler.message
        );
    }
    assert_eq!(attrappe.aufzeichnung.anzahl("datapreview/ddic"), 0);
}

// ------------------------------------------- Klassen-Includes (Paket A1)

/// Das Include `testclasses`, wie ein Agent es schreiben würde.
const TESTQUELLE: &str = "CLASS ltc_demo DEFINITION FINAL FOR TESTING.\n  PRIVATE SECTION.\n    METHODS test_run FOR TESTING.\nENDCLASS.\n\nCLASS ltc_demo IMPLEMENTATION.\n  METHOD test_run.\n    cl_abap_unit_assert=>assert_equals( exp = 1 act = 1 ).\n  ENDMETHOD.\nENDCLASS.";

#[tokio::test]
async fn ein_include_wird_als_klartext_gelesen() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    // `definitions` gibt es.
    let text = antwort(
        &server,
        "abap_read",
        json!({ "name": "ZCL_DEMO", "include": "definitions" }),
    )
    .await;
    assert!(text.starts_with("ZCL_DEMO (Include definitions)"), "{text}");
    assert!(text.contains("CLASS lcl_helper DEFINITION."), "{text}");
    let gelesen = attrappe
        .aufzeichnung
        .zu("/includes/definitions")
        .pop()
        .expect("kein GET auf das Include");
    assert_eq!(gelesen.methode, "GET");
    // B2: Quelltext-GETs gehen mit `text/plain` hinaus – sonst antwortet ADT
    // mit „Accepted content types: text/plain“.
    assert_eq!(gelesen.annahme().as_deref(), Some("text/plain"));

    // `macros` gibt es nicht: das ist eine Auskunft, kein Fehler (B2).
    let text = antwort(
        &server,
        "abap_read",
        json!({ "name": "ZCL_DEMO", "include": "macros" }),
    )
    .await;
    assert!(text.contains("ZCL_DEMO hat kein Include macros"), "{text}");
    assert!(!text.contains("inaktive"), "{text}");
    assert!(!text.contains("inactive"), "{text}");

    // Ein unbekanntes Include wird vor jeder Anfrage abgelehnt.
    let fehler = aufruf(
        &server,
        "abap_read",
        json!({ "name": "ZCL_DEMO", "include": "localtypes" }),
    )
    .await
    .unwrap_err();
    assert!(fehler.message.contains("main"), "{}", fehler.message);
    assert!(fehler.message.contains("testclasses"), "{}", fehler.message);

    // Ohne `include` bleibt es beim Hauptquelltext.
    let text = antwort(&server, "abap_read", json!({ "name": "ZCL_DEMO" })).await;
    assert!(text.contains("CLASS zcl_demo DEFINITION"), "{text}");
    assert!(!text.contains("Include"), "{text}");
}

#[tokio::test]
async fn includes_gibt_es_nur_bei_klassen() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let fehler = aufruf(
        &server,
        "abap_read",
        json!({ "name": "ZREPORT", "include": "implementations" }),
    )
    .await
    .unwrap_err();
    assert!(
        fehler.message.contains("keine Klassen-Includes"),
        "{}",
        fehler.message
    );
    // Die Objektstruktur wurde gelesen, das Include aber nie angefragt.
    assert_eq!(attrappe.aufzeichnung.anzahl("/includes/"), 0);
}

#[tokio::test]
async fn ein_testklassen_include_wird_erst_geprueft_dann_angelegt() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    // 1) Sperre auf die **Klasse**.
    let text = antwort(&server, "abap_lock", json!({ "name": "ZCL_DEMO" })).await;
    assert!(text.contains("Lock-Handle: LH1"), "{text}");

    // 2) Das Include gibt es noch nicht – es wird angelegt und geschrieben.
    let text = antwort(
        &server,
        "abap_write",
        json!({
            "name": "ZCL_DEMO",
            "include": "testclasses",
            "source": TESTQUELLE,
            "lockHandle": "LH1"
        }),
    )
    .await;
    assert!(
        text.contains("Quelltext geschrieben: ZCL_DEMO (Include testclasses)"),
        "{text}"
    );
    assert!(text.contains("wurde angelegt"), "{text}");
    assert!(text.contains("Lock bleibt"), "{text}");
    assert!(attrappe.include_da("/sap/bc/adt/oo/classes/zcl_demo/includes/testclasses"));

    // Gelesen wird vorher (sonst legt SAP das Include nicht an), und zwar als
    // Klartext.
    let pruefung = attrappe
        .aufzeichnung
        .zu("/includes/testclasses")
        .into_iter()
        .find(|aufruf| aufruf.methode == "GET")
        .expect("kein GET vor dem Anlegen");
    assert_eq!(pruefung.annahme().as_deref(), Some("text/plain"));

    // Angelegt wird mit Sperre und Auftrag.
    let anlegen = attrappe
        .aufzeichnung
        .zu_mit("/includes", "POST")
        .pop()
        .expect("kein POST zum Anlegen");
    assert_eq!(anlegen.pfad, "/sap/bc/adt/oo/classes/zcl_demo/includes");
    assert_eq!(anlegen.feld("lockHandle"), Some("LH1"));
    // ZCL_DEMO liegt in `$TMP`: die Sperre meldet keinen Auftrag, also geht
    // auch keiner mit.
    assert_eq!(anlegen.feld("corrNr"), None);
    assert!(
        anlegen.rumpf.contains("class:includeType=\"testclasses\""),
        "{}",
        anlegen.rumpf
    );

    // Geschrieben wird unter der Adresse des Includes selbst – **ohne**
    // `/source/main` (Abnahme F2) – in derselben Sitzung.
    let put = attrappe
        .aufzeichnung
        .zu_mit("/includes/testclasses", "PUT")
        .into_iter()
        .find(|aufruf| aufruf.pfad == "/sap/bc/adt/oo/classes/zcl_demo/includes/testclasses")
        .expect("kein PUT auf das Include");
    assert_eq!(put.feld("lockHandle"), Some("LH1"));
    assert!(put.ist_stateful());
    assert_eq!(put.cookie, anlegen.cookie, "dieselbe Sitzung");
    let angekommen = attrappe
        .geschrieben("/sap/bc/adt/oo/classes/zcl_demo/includes/testclasses")
        .expect("kein Rumpf angekommen");
    assert_eq!(angekommen, TESTQUELLE.replace('\n', "\r\n"));

    // 3) Ein zweites Schreiben legt nichts mehr an (SAP würde es ablehnen).
    let text = antwort(
        &server,
        "abap_write",
        json!({
            "name": "ZCL_DEMO",
            "include": "testclasses",
            "source": TESTQUELLE,
            "lockHandle": "LH1"
        }),
    )
    .await;
    assert!(!text.contains("wurde angelegt"), "{text}");
    assert_eq!(attrappe.aufzeichnung.anzahl_mit("/includes", "POST"), 1);

    // 4) Freigeben.
    let text = antwort(
        &server,
        "abap_unlock",
        json!({ "name": "ZCL_DEMO", "lockHandle": "LH1" }),
    )
    .await;
    assert!(text.contains("ist freigegeben"), "{text}");
    assert_eq!(attrappe.unlocks(), 1);
}

#[tokio::test]
async fn ein_include_wird_ohne_source_main_geschrieben() {
    // Am echten System nachgestellt: `PUT <klasse>/includes/<art>/source/main`
    // antwortet mit 404 „No suitable resource found“. Richtig ist
    // `PUT <klasse>/includes/<art>?lockHandle=…&corrNr=…`; die Sperre bleibt auf
    // der Klasse (Abnahme F2). Ein Include, das es noch nicht gibt, wird
    // vorher per POST angelegt.
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let sperre = antwort(&server, "abap_lock", json!({ "name": "ZCL_DEMO" })).await;
    assert!(sperre.contains("Lock-Handle: LH1"), "{sperre}");

    for (art, quelle) in [
        ("testclasses", TESTQUELLE),
        (
            "definitions",
            "CLASS lcl_helper DEFINITION.\n  PUBLIC SECTION.\n    METHODS help.\n  ENDMETHOD.\nENDCLASS.",
        ),
        ("implementations", TESTQUELLE),
        ("macros", "DEFINE demo.\n  WRITE 'Hallo'.\nEND-OF-DEFINITION."),
    ] {
        let text = antwort(
            &server,
            "abap_write",
            json!({
                "name": "ZCL_DEMO",
                "include": art,
                "source": quelle,
                "lockHandle": "LH1",
                "allow_shrink": true
            }),
        )
        .await;
        assert!(text.contains(&format!("Include {art}")), "{art}: {text}");

        let erwartet = format!("/sap/bc/adt/oo/classes/zcl_demo/includes/{art}");
        let put = attrappe
            .aufzeichnung
            .zu_mit(&format!("/includes/{art}"), "PUT")
            .into_iter()
            .find(|aufruf| aufruf.pfad == erwartet)
            .unwrap_or_else(|| panic!("kein PUT auf {erwartet}"));
        assert_eq!(put.feld("lockHandle"), Some("LH1"), "{art}");
        assert!(put.ist_stateful(), "{art}");
        // Die alte Adresse mit `/source/main` bekommt keinen einzigen PUT –
        // SAP antwortet dort mit 404.
        assert_eq!(
            attrappe
                .aufzeichnung
                .anzahl_mit(&format!("/includes/{art}/source/main"), "PUT"),
            0,
            "{art}: mit /source/main antwortet SAP mit 404"
        );

        // Ein Include, das es nicht gab, wurde vorher angelegt (`macros` in
        // dieser Klasse nicht, `testclasses` auch nicht).
        if art == "macros" {
            assert!(
                attrappe.include_da(&format!(
                    "/sap/bc/adt/oo/classes/zcl_demo/includes/{art}"
                )),
                "macros wurde nicht angelegt"
            );
        }

        // Und was geschrieben wurde, kommt beim Lesen wieder heraus.
        let gelesen = antwort(&server, "abap_read", json!({ "name": "ZCL_DEMO", "include": art })).await;
        let erste_zeile = quelle.lines().next().unwrap_or_default();
        assert!(gelesen.contains(erste_zeile), "{art}: {gelesen}");
    }

    // Die Sperre blieb die ganze Zeit auf der Klasse und ist noch da.
    assert_eq!(attrappe.offene_locks(), 1);
    assert_eq!(
        attrappe
            .aufzeichnung
            .zu_mit("/sap/bc/adt/oo/classes/zcl_demo", "POST")
            .into_iter()
            .filter(|aufruf| aufruf.feld("_action") == Some("LOCK"))
            .count(),
        1,
        "eine Sperre für alle Includes"
    );
}

#[tokio::test]
async fn mehrere_includes_gehen_unter_einer_sperre() {
    // B5: Hauptquelle und Testklassen unter **einem** Lock-Handle, danach
    // einmal aktivieren. Der Handle und die Sitzung überleben die Tool-Aufrufe.
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    antwort(&server, "abap_lock", json!({ "name": "ZCL_DEMO" })).await;

    let haupt = antwort(
        &server,
        "abap_write",
        json!({ "name": "ZCL_DEMO", "source": NEUER_QUELLTEXT, "lockHandle": "LH1" }),
    )
    .await;
    assert!(haupt.contains("Lock bleibt"), "{haupt}");

    let test = antwort(
        &server,
        "abap_write",
        json!({
            "name": "ZCL_DEMO",
            "include": "testclasses",
            "source": TESTQUELLE,
            "lockHandle": "LH1"
        }),
    )
    .await;
    assert!(test.contains("Lock bleibt"), "{test}");

    // Genau eine Sperre, kein zweites LOCK.
    let sperren: Vec<_> = attrappe
        .aufzeichnung
        .zu_mit("oo/classes/zcl_demo", "POST")
        .into_iter()
        .filter(|aufruf| aufruf.feld("_action") == Some("LOCK"))
        .collect();
    assert_eq!(sperren.len(), 1, "eine Sperre für beide Includes");
    assert_eq!(attrappe.offene_locks(), 1);

    // Beide PUTs liefen in derselben Sitzung wie die Sperre.
    let puts = attrappe.aufzeichnung.zu_mit("oo/classes/zcl_demo", "PUT");
    assert_eq!(puts.len(), 2);
    assert_eq!(puts[0].cookie, sperren[0].cookie);
    assert_eq!(puts[1].cookie, sperren[0].cookie);
    assert!(puts.iter().all(|aufruf| aufruf.ist_stateful()));

    // Einmal aktivieren genügt.
    let text = antwort(&server, "abap_activate", json!({ "name": "ZCL_DEMO" })).await;
    assert!(text.contains("Aktivierung von ZCL_DEMO"), "{text}");
    assert_eq!(attrappe.aufzeichnung.anzahl("adt/activation"), 1);
}

#[tokio::test]
async fn ein_leerer_quelltext_leert_das_include_und_sagt_es() {
    // Löschen kann ADT ein Include nicht: leerer Quelltext ist der Weg, und die
    // Antwort sagt das (Vorgabe 2).
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    antwort(&server, "abap_lock", json!({ "name": "ZCL_DEMO" })).await;
    let text = antwort(
        &server,
        "abap_write",
        json!({
            "name": "ZCL_DEMO",
            "include": "testclasses",
            "source": "",
            "lockHandle": "LH1",
            "allow_shrink": true
        }),
    )
    .await;
    assert!(text.contains("Include testclasses"), "{text}");
    assert!(text.contains("leer stehen"), "{text}");
    assert!(text.contains("nicht löschen"), "{text}");
    // Kein DELETE – ADT lehnt das ab.
    assert_eq!(attrappe.aufzeichnung.anzahl_mit("/includes", "DELETE"), 0);
    assert_eq!(
        attrappe
            .aufzeichnung
            .anzahl_mit("/includes/testclasses", "PUT"),
        1
    );
}

#[tokio::test]
async fn ein_include_das_es_gibt_wird_nicht_doppelt_angelegt() {
    // Ein POST auf ein vorhandenes Include scheitert bei SAP – die Attrappe
    // antwortet dann mit genau diesem Fehler. Das Werkzeug darf ihn nie auslösen.
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    // Der erste Aufruf legt es an …
    antwort(
        &server,
        "abap_write",
        json!({
            "name": "ZCL_DEMO",
            "include": "testclasses",
            "source": TESTQUELLE,
            "allow_shrink": true
        }),
    )
    .await;
    assert_eq!(attrappe.aufzeichnung.anzahl_mit("/includes", "POST"), 1);

    let text = antwort(
        &server,
        "abap_write",
        json!({
            "name": "ZCL_DEMO",
            "include": "testclasses",
            "source": TESTQUELLE,
            "allow_shrink": true
        }),
    )
    .await;
    assert!(text.contains("Quelltext geschrieben"), "{text}");
    assert!(!text.contains("wurde angelegt"), "{text}");
    assert_eq!(
        attrappe.aufzeichnung.anzahl_mit("/includes", "POST"),
        1,
        "kein zweiter Anlauf"
    );
    // Die Sperre wurde selbst geholt und wieder freigegeben.
    assert_eq!(attrappe.unlocks(), 2);
    assert_eq!(attrappe.offene_locks(), 0);
}

#[tokio::test]
async fn ein_gescheitertes_schreiben_eines_includes_gibt_die_sperre_frei() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    attrappe.put_scheitert();
    let fehler = aufruf(
        &server,
        "abap_write",
        json!({ "name": "ZCL_DEMO", "include": "definitions", "source": TESTQUELLE }),
    )
    .await
    .unwrap_err();
    assert!(
        fehler.message.contains("nicht speichern"),
        "{}",
        fehler.message
    );
    // Wie `finally`: entsperrt, obwohl das Schreiben scheiterte.
    assert_eq!(attrappe.unlocks(), 1);
    assert_eq!(attrappe.offene_locks(), 0);
}

#[tokio::test]
async fn eine_include_adresse_geht_auf_die_klasse_und_ihr_include() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    // Die Adresse aus abap_object_structure nennt das Include selbst: gesperrt
    // wird die Klasse, geschrieben das Include.
    let text = antwort(
        &server,
        "abap_write",
        json!({
            "objectUrl": "/sap/bc/adt/oo/classes/zcl_demo/includes/testclasses",
            "source": TESTQUELLE,
            "allow_shrink": true
        }),
    )
    .await;
    assert!(text.contains("Include testclasses"), "{text}");
    // Gesperrt wurde die Klasse, nicht das Include.
    let sperre = attrappe
        .aufzeichnung
        .zu_mit("oo/classes/zcl_demo", "POST")
        .into_iter()
        .find(|aufruf| aufruf.feld("_action") == Some("LOCK"))
        .expect("keine Sperre auf der Klasse");
    assert_eq!(sperre.pfad, "/sap/bc/adt/oo/classes/zcl_demo");
    let put = attrappe
        .aufzeichnung
        .zu_mit("/includes/testclasses", "PUT")
        .pop()
        .expect("kein PUT");
    assert_eq!(put.cookie, sperre.cookie, "dieselbe Sitzung");
    // Danach ist die Sperre wieder weg (selbst geholt, selbst freigegeben).
    assert_eq!(attrappe.offene_locks(), 0);
    assert_eq!(attrappe.unlocks(), 1);
}

#[tokio::test]
async fn eine_aufgabe_wird_ueber_e070_zum_auftrag() {
    // `corrNr` muss der Auftrag sein, nicht die Aufgabe – sonst meldet SAP
    // „already locked in request“ (Vorgabe 2).
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let text = antwort(
        &server,
        "abap_write",
        json!({
            "name": "ZCL_DEMO",
            "include": "testclasses",
            "source": TESTQUELLE,
            "transport": "DEVK900124",
            "allow_shrink": true
        }),
    )
    .await;
    assert!(text.contains("Include testclasses"), "{text}");
    assert!(text.contains("Transport: DEVK900123"), "{text}");

    // Nachgeschlagen wurde in E070, und geschrieben wurde mit dem Auftrag.
    // Nachgeschlagen wird wie bei abap_query: ein vollständiges SELECT über
    // die freie Datenvorschau (Abnahme F4).
    let nachschlag = attrappe
        .aufzeichnung
        .zu("datapreview/freestyle")
        .into_iter()
        .find(|aufruf| aufruf.rumpf.contains("DEVK900124"))
        .expect("E070 nicht befragt");
    assert!(
        nachschlag.rumpf.contains("FROM e070"),
        "{}",
        nachschlag.rumpf
    );
    assert!(
        nachschlag.rumpf.contains("trkorr = 'DEVK900124'"),
        "{}",
        nachschlag.rumpf
    );
    let put = attrappe
        .aufzeichnung
        .zu_mit("/includes/testclasses", "PUT")
        .pop()
        .expect("kein PUT");
    assert_eq!(
        put.feld("corrNr"),
        Some("DEVK900123"),
        "der Auftrag, nicht die Aufgabe"
    );
}

#[tokio::test]
async fn ein_gekuerzter_quelltext_wird_ohne_allow_shrink_abgelehnt() {
    // B3: wer eine gekürzte Antwort zurückschreibt, verliert Code.
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let fehler = aufruf(
        &server,
        "abap_write",
        json!({ "name": "ZCL_DEMO", "source": "ENDCLASS." }),
    )
    .await
    .unwrap_err();
    assert!(
        fehler.message.contains("deutlich kürzer"),
        "{}",
        fehler.message
    );
    assert!(
        fehler.message.contains("allow_shrink"),
        "{}",
        fehler.message
    );
    // Abgelehnt, bevor gesperrt oder geschrieben wird.
    assert_eq!(attrappe.aufzeichnung.anzahl_mit("zcl_demo", "PUT"), 0);
    assert_eq!(attrappe.offene_locks(), 0);

    // Mit `allow_shrink` ist die Kürzung gewollt.
    let text = antwort(
        &server,
        "abap_write",
        json!({ "name": "ZCL_DEMO", "source": "ENDCLASS.", "allow_shrink": true }),
    )
    .await;
    assert!(text.contains("Quelltext geschrieben"), "{text}");
    assert_eq!(attrappe.aufzeichnung.anzahl_mit("zcl_demo", "PUT"), 1);

    // Eine Quelle in der Größe der gespeicherten geht ohne `allow_shrink` durch.
    let text = antwort(
        &server,
        "abap_write",
        json!({ "name": "ZCL_DEMO", "source": NEUER_QUELLTEXT }),
    )
    .await;
    assert!(text.contains("Quelltext geschrieben"), "{text}");
    assert_eq!(attrappe.aufzeichnung.anzahl_mit("zcl_demo", "PUT"), 2);
}

#[tokio::test]
async fn eine_tabellenquelle_wird_am_objekt_gesperrt() {
    // Punkt 7: die Sperre liegt auf `/ddic/tables/<n>`, geschrieben wird
    // `/source/main`, aktiviert über die Objekt-URL.
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let neu = "@EndUserText.label : 'Demo-Tabelle'\ndefine table ztable {\n  key client : abap.clnt not null;\n  key id     : abap.int4 not null;\n  key jahr   : abap.int4 not null;\n}";
    let text = antwort(
        &server,
        "abap_write",
        json!({ "objectUrl": "/sap/bc/adt/ddic/tables/ztable", "source": neu }),
    )
    .await;
    assert!(text.contains("Quelltext geschrieben: ZTABLE"), "{text}");
    assert!(text.contains("Lock freigegeben"), "{text}");
    // Die Tabelle liegt in einem Kundenpaket: der Auftrag aus der Sperre geht mit.
    assert!(text.contains("Transport: DEVK900123"), "{text}");

    let sperre = attrappe
        .aufzeichnung
        .zu_mit("/sap/bc/adt/ddic/tables/ztable", "POST")
        .into_iter()
        .find(|aufruf| aufruf.feld("_action") == Some("LOCK"))
        .expect("keine Sperre auf der Tabelle");
    assert_eq!(sperre.pfad, "/sap/bc/adt/ddic/tables/ztable");
    assert!(!sperre.pfad.ends_with("/source/main"), "{}", sperre.pfad);

    let put = attrappe
        .aufzeichnung
        .zu_mit("/sap/bc/adt/ddic/tables/ztable", "PUT")
        .pop()
        .expect("kein PUT auf die Tabelle");
    assert_eq!(put.pfad, "/sap/bc/adt/ddic/tables/ztable/source/main");
    assert_eq!(put.feld("lockHandle"), Some("LH1"));
    assert_eq!(put.feld("corrNr"), Some("DEVK900123"));
    assert_eq!(attrappe.unlocks(), 1);
}

#[tokio::test]
async fn anlegen_nimmt_die_originalsprache() {
    // Punkt 13: `language` geht in `adtcore:language` und `masterLanguage`.
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    antwort(
        &server,
        "abap_create_object",
        json!({
            "objectType": "CLAS/OC",
            "name": "ZCL_NEU",
            "parentName": "$TMP",
            "description": "Neue Klasse",
            "language": "de"
        }),
    )
    .await;
    let angelegt = attrappe
        .aufzeichnung
        .zu_mit("oo/classes", "POST")
        .pop()
        .expect("kein POST");
    assert!(
        angelegt.rumpf.contains("adtcore:language=\"DE\""),
        "{}",
        angelegt.rumpf
    );
    assert!(
        angelegt.rumpf.contains("adtcore:masterLanguage=\"DE\""),
        "{}",
        angelegt.rumpf
    );

    // Ohne Angabe gilt EN – nicht die Anmeldesprache des Systems.
    antwort(
        &server,
        "abap_create_object",
        json!({
            "objectType": "PROG/P",
            "name": "ZREPORT",
            "parentName": "$TMP",
            "description": "Report"
        }),
    )
    .await;
    let programm = attrappe
        .aufzeichnung
        .zu_mit("programs/programs", "POST")
        .pop()
        .expect("kein POST");
    assert!(
        programm.rumpf.contains("adtcore:language=\"EN\""),
        "{}",
        programm.rumpf
    );

    // Eine unsinnige Sprache wird ohne Anfrage abgelehnt.
    let fehler = aufruf(
        &server,
        "abap_create_object",
        json!({
            "objectType": "CLAS/OC",
            "name": "ZCL_ZWEI",
            "parentName": "$TMP",
            "description": "x",
            "language": "deutsch"
        }),
    )
    .await
    .unwrap_err();
    assert!(fehler.message.contains("zweistellig"), "{}", fehler.message);
    assert_eq!(attrappe.aufzeichnung.anzahl_mit("oo/classes", "POST"), 1);
}

// ------------------------------------------ Klassenlauf (Paket A2, Punkt 1)

#[tokio::test]
async fn classrun_haengt_am_eigenen_schalter_und_nicht_an_schreiben() {
    let attrappe = Attrappe::starte().await;

    // Schreiben an, Ausführen aus: der Hinweis kommt ohne eine einzige Anfrage.
    let zu = server_mit_schaltern(&attrappe.adresse, true, false);
    let text = antwort(&zu, "abap_classrun", json!({ "name": "YCL_DEMO_RUN" })).await;
    assert!(text.contains("Ausführen ist für dev-100 aus"), "{text}");
    assert!(text.contains("Ausführen erlauben"), "{text}");
    assert!(text.contains("Schreiben erlauben‘ genügt"), "{text}");
    assert!(attrappe.aufzeichnung.alle().is_empty());

    // Ausführen an, Schreiben aus: der Lauf geht – der Schalter hängt nicht an
    // `write`, denn der Lauf kann Daten ändern, auch ohne Quelltext zu schreiben.
    let auf = server_mit_schaltern(&attrappe.adresse, false, true);
    let text = antwort(&auf, "abap_classrun", json!({ "name": "ycl_demo_run" })).await;
    assert!(text.contains("OK\t100\tDEVELOPER"), "{text}");
}

#[tokio::test]
async fn classrun_prueft_den_dienst_und_gibt_die_ausgabe_unveraendert() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let text = antwort(&server, "abap_classrun", json!({ "name": "ycl_demo_run" })).await;
    assert!(text.contains("Ausgabe von YCL_DEMO_RUN:"), "{text}");
    assert!(text.contains("OK\t100\tDEVELOPER"), "{text}");

    // 1) Erst der Dienst im Discovery-Dokument, dann der Lauf.
    let discovery = attrappe
        .aufzeichnung
        .zu_mit("/sap/bc/adt/discovery", "GET")
        .pop()
        .expect("kein Discovery");
    assert_eq!(discovery.pfad, "/sap/bc/adt/discovery");

    // 2) Der Lauf: Name groß in der Adresse, kein Rumpf, Klartext als Annahme.
    let lauf = attrappe
        .aufzeichnung
        .zu_mit("/oo/classrun", "POST")
        .pop()
        .expect("kein Klassenlauf");
    assert_eq!(lauf.pfad, "/sap/bc/adt/oo/classrun/YCL_DEMO_RUN");
    assert!(lauf.rumpf.is_empty(), "{:?}", lauf.rumpf);
    assert_eq!(lauf.annahme().as_deref(), Some("text/plain"));
    // Ein Lauf braucht keine Sitzung.
    assert!(!lauf.ist_stateful());
}

#[tokio::test]
async fn classrun_kuerzt_die_ausgabe_und_sagt_es() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let text = antwort(
        &server,
        "abap_classrun",
        json!({ "name": "YCL_DEMO_RUN", "max_chars": 5 }),
    )
    .await;
    assert!(text.contains("GEKÜRZT"), "{text}");
    assert!(text.contains("max_chars=5"), "{text}");
    // 17 Zeichen hat die Ausgabe; gekürzt wird an der Wortgrenze.
    assert!(text.contains("nur 2 von 17 Zeichen"), "{text}");
    assert!(!text.contains("DEVELOPER"), "{text}");

    // Eine Klasse, die nichts schreibt, sagt das – statt einer leeren Antwort.
    let text = antwort(&server, "abap_classrun", json!({ "name": "YCL_LEER_RUN" })).await;
    assert!(text.contains("Ausgabe von YCL_LEER_RUN:"), "{text}");
    assert!(text.contains("(keine)"), "{text}");
    assert!(text.contains("out->write"), "{text}");
}

#[tokio::test]
async fn classrun_sagt_wenn_das_system_den_dienst_nicht_hat() {
    let attrappe = Attrappe::starte().await;
    attrappe.ohne_klassenlauf();
    let server = server(&attrappe.adresse);

    let fehler = aufruf(&server, "abap_classrun", json!({ "name": "YCL_DEMO_RUN" }))
        .await
        .unwrap_err();
    assert!(fehler.message.contains("classrun"), "{}", fehler.message);
    assert!(fehler.message.contains("Discovery"), "{}", fehler.message);
    assert!(
        fehler.message.contains("IF_OO_ADT_CLASSRUN"),
        "{}",
        fehler.message
    );
    // Nichts wurde ausgeführt.
    assert_eq!(attrappe.aufzeichnung.anzahl_mit("/oo/classrun", "POST"), 0);
}

#[tokio::test]
async fn classrun_meldet_einen_laufzeitfehler_ohne_die_html_seite() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let fehler = aufruf(&server, "abap_classrun", json!({ "name": "YCL_DUMP_RUN" }))
        .await
        .unwrap_err();
    assert!(
        fehler.message.contains("Laufzeitfehler"),
        "{}",
        fehler.message
    );
    assert!(fehler.message.contains("abap_dumps"), "{}", fehler.message);
    // Die Portal-Seite geht nicht hinaus.
    assert!(!fehler.message.contains("<html"), "{}", fehler.message);
    assert!(
        !fehler.message.contains("Runtime Error"),
        "{}",
        fehler.message
    );
    assert!(!fehler.message.contains(PASSWORT), "{}", fehler.message);
}

#[tokio::test]
async fn classrun_bleibt_im_kundennamensraum() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    for name in ["CL_ABAP_TYPEDESCR", "IF_OO_ADT_CLASSRUN"] {
        let fehler = aufruf(&server, "abap_classrun", json!({ "name": name }))
            .await
            .unwrap_err();
        assert!(
            fehler.message.contains("Kundennamensraum"),
            "{name}: {}",
            fehler.message
        );
    }
    // Auch eine leere Angabe ist ein Parameterfehler, keine Anfrage.
    assert!(aufruf(&server, "abap_classrun", json!({ "name": "  " }))
        .await
        .is_err());
    assert!(attrappe.aufzeichnung.alle().is_empty());
}

// ---------------------------------------------- Löschen (Paket A2, Punkt 12)

#[tokio::test]
async fn loeschen_sperrt_loescht_und_prueft_tadir() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let text = antwort(&server, "abap_delete", json!({ "name": "ZCL_DEMO" })).await;
    assert!(text.contains("ZCL_DEMO (CLAS/OC) ist gelöscht"), "{text}");
    assert!(text.contains("TADIR bestätigt"), "{text}");
    // Die Sperre auf ZCL_DEMO ist ein lokales Objekt: kein Transport.
    assert!(!text.contains("Transport:"), "{text}");
    // Der Quelltext wurde vorher gesichert und steht in der Antwort.
    assert!(
        text.contains("Quelltext vor dem Löschen gesichert"),
        "{text}"
    );
    assert!(text.contains("CLASS zcl_demo DEFINITION"), "{text}");

    // Sperre, Löschen und Prüfung laufen in einer Sitzung.
    let sperre = attrappe
        .aufzeichnung
        .zu_mit("oo/classes/zcl_demo", "POST")
        .into_iter()
        .find(|aufruf| aufruf.feld("_action") == Some("LOCK"))
        .expect("keine Sperre");
    assert!(sperre.ist_stateful(), "die Sperre braucht eine Sitzung");

    let loeschen = attrappe
        .aufzeichnung
        .zu_mit("oo/classes/zcl_demo", "DELETE")
        .pop()
        .expect("kein DELETE");
    assert_eq!(loeschen.pfad, "/sap/bc/adt/oo/classes/zcl_demo");
    assert_eq!(loeschen.feld("lockHandle"), Some("LH1"));
    assert_eq!(loeschen.cookie, sperre.cookie, "andere Sitzung");
    assert!(loeschen.rumpf.is_empty(), "{:?}", loeschen.rumpf);

    // Die Quelltextsicherung liest den Hauptquelltext als Klartext.
    let quelle = attrappe
        .aufzeichnung
        .zu_mit("/includes/implementations", "GET")
        .pop()
        .expect("keine Sicherung gelesen");
    assert_eq!(quelle.annahme().as_deref(), Some("text/plain"));

    // Erst TADIR macht aus dem 200 ein belegtes Löschen – und zwar über die
    // **freie** Vorschau mit einem vollständigen SELECT (Abnahme F4): die
    // DDIC-Vorschau antwortet darauf mit „Invalid query string. Only SELECT
    // statement is allowed.“
    let tadir = attrappe
        .aufzeichnung
        .zu_mit("datapreview/freestyle", "POST")
        .into_iter()
        .find(|aufruf| aufruf.rumpf.contains("FROM tadir"))
        .expect("TADIR nicht geprüft");
    assert!(
        tadir
            .rumpf
            .starts_with("SELECT object, obj_name, delflag, devclass FROM tadir"),
        "{}",
        tadir.rumpf
    );
    assert!(tadir.rumpf.contains("object = 'CLAS'"), "{}", tadir.rumpf);
    assert!(
        tadir.rumpf.contains("obj_name = 'ZCL_DEMO'"),
        "{}",
        tadir.rumpf
    );
    // Die Prüfabfrage ging nicht über die DDIC-Vorschau.
    assert_eq!(
        attrappe
            .aufzeichnung
            .zu_mit("datapreview/ddic", "POST")
            .into_iter()
            .filter(|aufruf| aufruf.feld("ddicEntityName") == Some("TADIR"))
            .count(),
        0
    );

    // SAP gibt die Sperre mit dem Löschen frei; die Attrappe auch.
    assert_eq!(attrappe.unlocks(), 0, "nach dem Löschen nicht entsperren");
    assert_eq!(attrappe.offene_locks(), 0);
    assert!(attrappe.ist_geloescht("ZCL_DEMO"));
}

#[tokio::test]
async fn loeschen_meldet_einen_tadir_eintrag_der_das_objekt_noch_hat() {
    // HTTP 200 heißt bei SAP nicht „gelöscht“ – erst TADIR entscheidet.
    let attrappe = Attrappe::starte().await;
    attrappe.tadir_bleibt();
    let server = server(&attrappe.adresse);

    let fehler = aufruf(&server, "abap_delete", json!({ "name": "ZCL_DEMO" }))
        .await
        .unwrap_err();
    assert!(
        fehler.message.contains("TADIR führt „ZCL_DEMO“ weiter"),
        "{}",
        fehler.message
    );
    assert!(fehler.message.contains("DELFLAG"), "{}", fehler.message);
    assert!(!fehler.message.contains(PASSWORT), "{}", fehler.message);
}

#[tokio::test]
async fn loeschen_gilt_auch_wenn_der_tadir_eintrag_ganz_weg_ist() {
    // $TMP-Objekte verschwinden aus TADIR, statt ein DELFLAG zu bekommen.
    let attrappe = Attrappe::starte().await;
    attrappe.tadir_weg();
    let server = server(&attrappe.adresse);

    let text = antwort(&server, "abap_delete", json!({ "name": "ZCL_DEMO" })).await;
    assert!(text.contains("ZCL_DEMO (CLAS/OC) ist gelöscht"), "{text}");
    assert!(text.contains("kein Eintrag mehr"), "{text}");
}

#[tokio::test]
async fn eine_nicht_moegliche_tadir_pruefung_ist_kein_fehler() {
    // SAP hat das Löschen mit 2xx bestätigt. Läuft die Prüfung über TADIR
    // danach nicht (Dienst weg, Rechte, Release), ist das Löschen trotzdem ein
    // Erfolg – nur mit Hinweis. Ein Erfolg darf nie als Fehler zurückkommen
    // (Abnahme F4; manche Agenten sperren den Server nach drei Fehlern).
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);
    attrappe.vorschau_scheitert();

    let text = antwort(&server, "abap_delete", json!({ "name": "ZCL_DEMO" })).await;
    assert!(text.contains("ZCL_DEMO (CLAS/OC) ist gelöscht"), "{text}");
    assert!(text.contains("Prüfung über TADIR nicht möglich"), "{text}");
    // Der Grund steht dabei, und „TADIR bestätigt“ wird nicht behauptet.
    assert!(
        text.contains("500") || text.contains("Datenvorschau"),
        "{text}"
    );
    assert!(!text.contains("TADIR bestätigt"), "{text}");
    assert!(attrappe.ist_geloescht("ZCL_DEMO"));
}

#[tokio::test]
async fn ein_paketwechsel_ohne_laufende_pruefung_ist_ein_fehler() {
    // `execute` ist durch, aber die Prüfung über TADIR (`DEVCLASS`) kann nicht
    // laufen – ohne Beleg ist der Wechsel kein Erfolg.
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);
    attrappe.vorschau_scheitert();

    let fehler = aufruf(
        &server,
        "abap_change_package",
        json!({ "name": "ZCL_DEMO", "newPackage": "ZDEMO" }),
    )
    .await
    .unwrap_err();
    assert!(fehler.message.contains("TADIR"), "{}", fehler.message);
    assert!(
        fehler.message.contains("nicht belegt"),
        "{}",
        fehler.message
    );
}

#[tokio::test]
async fn loeschen_sichert_auf_wunsch_nicht_und_nennt_die_grenze() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let text = antwort(
        &server,
        "abap_delete",
        json!({ "name": "ZCL_DEMO", "backup": false }),
    )
    .await;
    assert!(text.contains("Kein Quelltext gesichert"), "{text}");
    // Ohne Backup geht kein lesender Aufruf auf den Quelltext.
    assert_eq!(
        attrappe
            .aufzeichnung
            .anzahl_mit("/includes/implementations", "GET"),
        0
    );
}

#[tokio::test]
async fn ein_gescheitertes_loeschen_gibt_die_sperre_trotzdem_frei() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    attrappe.delete_scheitert();
    let fehler = aufruf(&server, "abap_delete", json!({ "name": "ZCL_DEMO" }))
        .await
        .unwrap_err();
    assert!(
        fehler.message.contains("nicht löschen"),
        "{}",
        fehler.message
    );
    // Wie `finally`: die selbst geholte Sperre geht zurück.
    assert_eq!(attrappe.unlocks(), 1);
    assert_eq!(attrappe.offene_locks(), 0);
    assert!(!attrappe.ist_geloescht("ZCL_DEMO"));
}

#[tokio::test]
async fn loeschen_bleibt_im_kundennamensraum_und_lehnt_enhos_ab() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    // SAP-Standard: keine Anfrage.
    let fehler = aufruf(
        &server,
        "abap_delete",
        json!({ "name": "CL_ABAP_TYPEDESCR" }),
    )
    .await
    .unwrap_err();
    assert!(
        fehler.message.contains("Kundennamensraum"),
        "{}",
        fehler.message
    );

    // Eine BAdI-Implementierung: ADT kann ENHO nicht löschen.
    for argumente in [
        json!({ "name": "ZENHO_DEMO", "type": "ENHO/XH" }),
        json!({ "objectUrl": "/sap/bc/adt/enhancements/enhoxhb/zenho_demo" }),
    ] {
        let fehler = aufruf(&server, "abap_delete", argumente.clone())
            .await
            .unwrap_err();
        assert!(
            fehler.message.contains("BAdI-Implementierung"),
            "{argumente}: {}",
            fehler.message
        );
        assert!(
            fehler.message.contains("SE19"),
            "{argumente}: {}",
            fehler.message
        );
    }
    // Nichts davon hat SAP erreicht.
    assert!(attrappe.aufzeichnung.alle().is_empty());
}

#[tokio::test]
async fn loeschen_ohne_schreiben_antwortet_ohne_anfrage() {
    let attrappe = Attrappe::starte().await;
    let server = server_ohne_schreiben(&attrappe.adresse);

    let text = antwort(&server, "abap_delete", json!({ "name": "ZCL_DEMO" })).await;
    assert!(text.contains("Schreiben ist für dev-100 aus"), "{text}");
    assert!(attrappe.aufzeichnung.alle().is_empty());
}

#[tokio::test]
async fn loeschen_eines_programms_sichert_die_programmquelle() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let text = antwort(
        &server,
        "abap_delete",
        json!({ "name": "ZREPORT", "type": "PROG/P" }),
    )
    .await;
    assert!(text.contains("ZREPORT (PROG/P) ist gelöscht"), "{text}");
    // ZREPORT liegt in $TMP … die Attrappe meldet für alles außer ZCL_DEMO
    // einen Auftrag; der geht als `corrNr` mit.
    assert!(text.contains("Transport: DEVK900123"), "{text}");
    assert!(text.contains("REPORT zreport."), "{text}");

    let loeschen = attrappe
        .aufzeichnung
        .zu_mit("/programs/programs/zreport", "DELETE")
        .pop()
        .expect("kein DELETE auf das Programm");
    assert_eq!(loeschen.feld("corrNr"), Some("DEVK900123"));
    assert!(attrappe.ist_geloescht("ZREPORT"));
}

#[tokio::test]
async fn die_beschreibungen_nennen_die_grenzen() {
    let server = server("http://127.0.0.1:1");
    let werkzeuge = server.werkzeuge();
    let beschreibung = |name: &str| {
        werkzeuge
            .iter()
            .find(|werkzeug| werkzeug.name.as_ref() == name)
            .and_then(|werkzeug| werkzeug.description.as_deref())
            .unwrap_or_default()
            .to_string()
    };

    // B6: Textelemente nur in der Originalsprache.
    let texte = beschreibung("abap_set_text_elements");
    assert!(texte.contains("original language"), "{texte}");
    assert!(texte.contains("translation"), "{texte}");

    // Punkt 7: die Grenzen der Tabellenquelle.
    let schreiben = beschreibung("abap_write");
    assert!(schreiben.contains("SE14"), "{schreiben}");
    assert!(schreiben.contains("maintenance view"), "{schreiben}");
    assert!(schreiben.contains("allow_shrink"), "{schreiben}");
    assert!(schreiben.contains("include"), "{schreiben}");
    // `\r\n` steht als Text in der Beschreibung, nicht als echter Umbruch.
    assert!(schreiben.contains(r"\r\n"), "{schreiben}");
    assert!(schreiben.lines().all(|zeile| !zeile.is_empty()));

    // B2/B3: Lesen als Klartext, Kürzung vorn.
    let lesen = beschreibung("abap_read");
    assert!(lesen.contains("testclasses"), "{lesen}");
    assert!(lesen.contains("start"), "{lesen}");

    let anlegen = beschreibung("abap_create_object");
    assert!(anlegen.contains("masterLanguage"), "{anlegen}");
    assert!(anlegen.contains("language"), "{anlegen}");

    // Punkt 1: der Lauf kann Daten ändern und braucht den eigenen Schalter.
    let lauf = beschreibung("abap_classrun");
    assert!(lauf.contains("IF_OO_ADT_CLASSRUN"), "{lauf}");
    assert!(lauf.contains("change data"), "{lauf}");
    assert!(lauf.contains("execute"), "{lauf}");
    assert!(lauf.contains("customer namespace"), "{lauf}");
    assert!(lauf.contains("discovery"), "{lauf}");
    assert!(lauf.contains("runtime error"), "{lauf}");

    // Punkt 12: die Grenzen des Löschens stehen in der Beschreibung.
    let loeschen = beschreibung("abap_delete");
    assert!(loeschen.contains("TADIR"), "{loeschen}");
    assert!(loeschen.contains("DELFLAG"), "{loeschen}");
    assert!(loeschen.contains("testclasses"), "{loeschen}");
    assert!(loeschen.contains("T100"), "{loeschen}");
    assert!(loeschen.contains("ENHO"), "{loeschen}");
    assert!(loeschen.contains("backup"), "{loeschen}");
    assert!(loeschen.contains("final"), "{loeschen}");

    // Punkt 6: die Grenzen von Domäne und Datenelement.
    let ddic_put = beschreibung("abap_ddic_put");
    assert!(ddic_put.contains("DOMA/DD"), "{ddic_put}");
    assert!(ddic_put.contains("DTEL/DE"), "{ddic_put}");
    assert!(ddic_put.contains("10 characters"), "{ddic_put}");
    assert!(ddic_put.contains("55"), "{ddic_put}");
    assert!(ddic_put.contains("customer namespace"), "{ddic_put}");
    assert!(ddic_put.contains("lockHandle"), "{ddic_put}");
    let ddic_get = beschreibung("abap_ddic_get");
    assert!(ddic_get.contains("TTYP/DA"), "{ddic_get}");
    assert!(ddic_get.contains("row type"), "{ddic_get}");
    assert!(ddic_get.contains("max_chars"), "{ddic_get}");

    // Punkt 9: Nachrichtenklassen – und was sie nicht können.
    let lesen = beschreibung("abap_messageclass_read");
    assert!(lesen.contains("MSAG/N"), "{lesen}");
    assert!(lesen.contains("self-explanatory"), "{lesen}");
    let anlegen = beschreibung("abap_messageclass_create");
    assert!(anlegen.contains("MSAG/N"), "{anlegen}");
    assert!(anlegen.contains("customer namespace"), "{anlegen}");

    // Punkt 14: eine BAdI-Implementierung wird nur gelesen – mit Grund.
    let erweiterung = beschreibung("abap_enhancement_read");
    assert!(erweiterung.contains("ENHO/XHB"), "{erweiterung}");
    assert!(erweiterung.contains("Read only"), "{erweiterung}");
    assert!(erweiterung.contains("TADIR"), "{erweiterung}");

    // Punkt 16: die Einstellungen einer Tabelle – und warum ein eigenes Werkzeug.
    let einstellungen = beschreibung("abap_table_settings");
    assert!(einstellungen.contains("data class"), "{einstellungen}");
    assert!(einstellungen.contains("buffering"), "{einstellungen}");
    assert!(einstellungen.contains("abap_ddic_get"), "{einstellungen}");
    assert!(einstellungen.contains("verified"), "{einstellungen}");

    // Punkt 17: BSP-/UI5-Dateien – mit der Kodierregel in der Beschreibung.
    let bsp = beschreibung("abap_bsp_read");
    assert!(bsp.contains("folder listing"), "{bsp}");
    assert!(bsp.contains("%2f"), "{bsp}");
    assert!(bsp.contains("Read only"), "{bsp}");

    // Punkt 6/Funktionsbaustein: die Regeln des FB-Kopfes stehen dort, wo
    // geschrieben wird – nicht nur in der Anleitung.
    for name in ["abap_create_object", "abap_write"] {
        let text = beschreibung(name);
        assert!(text.contains("CHANGING"), "{name}: {text}");
        assert!(text.contains("TABLES"), "{name}: {text}");
        assert!(text.contains("STRUCTURE"), "{name}: {text}");
        assert!(text.contains("LIKE"), "{name}: {text}");
        assert!(text.contains("FUGR/FF"), "{name}: {text}");
    }

    // Punkt 18: der allgemeine Aufruf – GET only, kein freier Kopf.
    let adt_get = beschreibung("abap_adt_get");
    assert!(adt_get.contains("GET only"), "{adt_get}");
    assert!(adt_get.contains("/sap/bc/adt/"), "{adt_get}");
    assert!(adt_get.contains("TTYP/DA"), "{adt_get}");
    assert!(adt_get.contains("Content-Type"), "{adt_get}");
    let setzen = beschreibung("abap_messages_set");
    assert!(setzen.contains("73"), "{setzen}");
    assert!(setzen.contains("fresh"), "{setzen}");
    assert!(setzen.contains("currently editing"), "{setzen}");
    assert!(setzen.contains("SE91"), "{setzen}");
    assert!(setzen.contains("No deleting"), "{setzen}");
    assert!(setzen.lines().all(|zeile| !zeile.is_empty()));
}

// ---------------------------------------------- DDIC als XML (Paket A3, Punkt 6)

/// Eine Domäne als XML, wie `abap_ddic_get` sie liefert (v2+xml).
const DOMAENE_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<doma:domain xmlns:doma="http://www.sap.com/dictionary/domain"
  xmlns:adtcore="http://www.sap.com/adt/core"
  adtcore:name="ZDOM" adtcore:type="DOMA/DD" adtcore:description="Demo-Domäne"
  adtcore:language="DE" adtcore:masterLanguage="DE">
  <adtcore:packageRef adtcore:name="$TMP"/>
  <doma:content>
    <doma:typeInformation>
      <doma:datatype>CHAR</doma:datatype>
      <doma:length>000002</doma:length>
      <doma:decimals>000000</doma:decimals>
    </doma:typeInformation>
    <doma:valueInformation>
      <doma:fixValues>
        <doma:fixValue>
          <doma:position>0001</doma:position>
          <doma:low>AA</doma:low>
          <doma:high>AA</doma:high>
          <doma:text>Erster Wert</doma:text>
        </doma:fixValue>
        <doma:fixValue>
          <doma:position>0002</doma:position>
          <doma:low>BB</doma:low>
          <doma:high>BB</doma:high>
          <doma:text>Zweiter Wert</doma:text>
        </doma:fixValue>
      </doma:fixValues>
    </doma:valueInformation>
  </doma:content>
</doma:domain>"#;

/// Ein Datenelement als XML, wie `abap_ddic_get` es liefert.
const DATENELEMENT_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<blue:wbobj xmlns:blue="http://www.sap.com/wbobj/dictionary/dtel"
  xmlns:adtcore="http://www.sap.com/adt/core"
  xmlns:dtel="http://www.sap.com/adt/dictionary/dataelements"
  adtcore:name="ZDE" adtcore:type="DTEL/DE" adtcore:description="Demo-Datenelement"
  adtcore:language="DE" adtcore:masterLanguage="DE">
  <adtcore:packageRef adtcore:name="$TMP"/>
  <dtel:dataElement>
    <dtel:typeKind>domain</dtel:typeKind>
    <dtel:typeName>ZDOM</dtel:typeName>
    <dtel:predefinedAbapType/>
    <dtel:shortFieldLabel>Art</dtel:shortFieldLabel>
    <dtel:mediumFieldLabel>Flugart</dtel:mediumFieldLabel>
    <dtel:longFieldLabel>Art des Fluges</dtel:longFieldLabel>
    <dtel:headingFieldLabel>Art</dtel:headingFieldLabel>
  </dtel:dataElement>
</blue:wbobj>"#;

#[tokio::test]
async fn ddic_get_liest_das_xml_mit_dem_medientyp_der_art() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let ausgabe = antwort(
        &server,
        "abap_ddic_get",
        json!({ "name": "ZDOM", "objectType": "DOMA/DD" }),
    )
    .await;
    assert!(ausgabe.contains("ZDOM (DOMA/DD"), "{ausgabe}");
    assert!(
        ausgabe.contains("/sap/bc/adt/ddic/domains/zdom"),
        "{ausgabe}"
    );
    assert!(ausgabe.contains("<doma:domain"), "{ausgabe}");
    assert!(ausgabe.contains("<doma:low>AA</doma:low>"), "{ausgabe}");

    let gelesen = attrappe
        .aufzeichnung
        .erster("/sap/bc/adt/ddic/domains/zdom")
        .expect("kein GET auf die Domäne");
    assert_eq!(gelesen.methode, "GET");
    // Der Medientyp der Art, sonst antwortet ADT mit 406.
    assert_eq!(
        gelesen.accept.as_deref(),
        Some("application/vnd.sap.adt.domains.v2+xml")
    );

    // Ein Datenelement hat seinen eigenen Medientyp.
    let ausgabe = antwort(
        &server,
        "abap_ddic_get",
        json!({ "name": "zde", "objectType": "dtel/de" }),
    )
    .await;
    assert!(ausgabe.contains("ZDE (DTEL/DE"), "{ausgabe}");
    assert!(
        ausgabe.contains("<dtel:shortFieldLabel>Art</dtel:shortFieldLabel>"),
        "{ausgabe}"
    );
    let gelesen = attrappe
        .aufzeichnung
        .erster("/sap/bc/adt/ddic/dataelements/zde")
        .expect("kein GET auf das Datenelement");
    assert_eq!(
        gelesen.accept.as_deref(),
        Some("application/vnd.sap.adt.dataelements.v2+xml")
    );
}

#[tokio::test]
async fn ddic_get_kuerzt_mit_hinweis_vorn_und_meldet_unbekanntes() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let ausgabe = antwort(
        &server,
        "abap_ddic_get",
        json!({ "name": "ZDOM", "objectType": "DOMA/DD", "max_chars": 80 }),
    )
    .await;
    assert!(ausgabe.contains("GEKÜRZT"), "{ausgabe}");
    // Der Hinweis steht vor dem XML.
    assert!(
        ausgabe.find("GEKÜRZT").unwrap() < ausgabe.find("<doma:domain").unwrap(),
        "{ausgabe}"
    );
    // Eine Vorlage, die nicht vollständig ist, ist keine Vorlage.
    assert!(ausgabe.contains("keine** gültige Vorlage"), "{ausgabe}");

    // Ein Objekt, das es nicht gibt.
    let fehler = aufruf(
        &server,
        "abap_ddic_get",
        json!({ "name": "ZGIBTSNICHT", "objectType": "DOMA/DD" }),
    )
    .await
    .unwrap_err();
    assert!(fehler.message.contains("HTTP 404"), "{}", fehler.message);
}

#[tokio::test]
async fn ddic_lehnt_fremde_arten_ohne_anfrage_ab() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    // Eine Art, die es gar nicht gibt.
    let fehler = aufruf(
        &server,
        "abap_ddic_get",
        json!({ "name": "ZMARATYP", "objectType": "TABL/DT" }),
    )
    .await
    .unwrap_err();
    assert!(
        fehler.message.contains("liest und schreibt"),
        "{}",
        fehler.message
    );

    // Nichts davon ging an SAP.
    assert!(attrappe.aufzeichnung.alle().is_empty());
}

#[tokio::test]
async fn ddic_put_sperrt_schreibt_entsperrt_und_aktiviert() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);
    let url = "/sap/bc/adt/ddic/domains/zdom";

    let ausgabe = antwort(
        &server,
        "abap_ddic_put",
        json!({
            "name": "ZDOM",
            "objectType": "DOMA/DD",
            "xml": DOMAENE_XML,
            "transport": "DEVK900123",
        }),
    )
    .await;
    assert!(ausgabe.contains("ZDOM (DOMA/DD) geschrieben"), "{ausgabe}");
    assert!(ausgabe.contains(url), "{ausgabe}");
    assert!(ausgabe.contains("Lock freigegeben"), "{ausgabe}");
    assert!(ausgabe.contains("Transport: DEVK900123"), "{ausgabe}");
    assert!(ausgabe.contains("ZDOM ist aktiviert."), "{ausgabe}");

    // Sperre am Objekt, nicht an einer Quelle.
    let sperre = attrappe
        .aufzeichnung
        .zu_mit(url, "POST")
        .into_iter()
        .find(|aufruf| aufruf.feld("_action") == Some("LOCK"))
        .expect("keine Sperre auf das Objekt");
    assert_eq!(sperre.feld("accessMode"), Some("MODIFY"));

    // Geschrieben mit dem Medientyp der Art, dem Handle dieser Sitzung und dem
    // Auftrag – und zwar genau das übergebene XML.
    let geschrieben = attrappe.aufzeichnung.zu_mit(url, "PUT");
    assert_eq!(geschrieben.len(), 1);
    let put = &geschrieben[0];
    assert_eq!(
        put.content_type.as_deref(),
        Some("application/vnd.sap.adt.domains.v2+xml")
    );
    assert_eq!(put.feld("lockHandle"), Some("LH1"));
    assert_eq!(put.feld("corrNr"), Some("DEVK900123"));
    assert_eq!(put.rumpf, DOMAENE_XML);
    assert!(put.ist_stateful(), "der PUT lief nicht in der Sitzung");

    // Was angekommen ist, liest der nächste GET zurück.
    assert_eq!(attrappe.ddic_xml(url).as_deref(), Some(DOMAENE_XML));

    // Entsperrt und aktiviert.
    assert_eq!(attrappe.offene_locks(), 0);
    assert_eq!(attrappe.unlocks(), 1);
    assert_eq!(
        attrappe
            .aufzeichnung
            .anzahl_mit("/sap/bc/adt/activation", "POST"),
        1
    );
}

#[tokio::test]
async fn ddic_put_lehnt_festwerte_und_bezeichner_ueber_der_grenze_ab() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    // Festwert: höchstens 10 Zeichen.
    let zu_lang = DOMAENE_XML.replace(
        "<doma:low>AA</doma:low>",
        "<doma:low>ABCDEFGHIJK</doma:low>",
    );
    let fehler = aufruf(
        &server,
        "abap_ddic_put",
        json!({ "name": "ZDOM", "objectType": "DOMA/DD", "xml": zu_lang }),
    )
    .await
    .unwrap_err();
    assert!(fehler.message.contains("Festwert"), "{}", fehler.message);
    assert!(fehler.message.contains("11 Zeichen"), "{}", fehler.message);
    assert!(
        fehler.message.contains("nichts geschrieben"),
        "{}",
        fehler.message
    );

    // Bezeichner: kurz 10, mittel 20, lang 40, Überschrift 55.
    let zu_lang = DATENELEMENT_XML.replace(
        "<dtel:mediumFieldLabel>Flugart</dtel:mediumFieldLabel>",
        &format!(
            "<dtel:mediumFieldLabel>{}</dtel:mediumFieldLabel>",
            "m".repeat(21)
        ),
    );
    let fehler = aufruf(
        &server,
        "abap_ddic_put",
        json!({ "name": "ZDE", "objectType": "DTEL/DE", "xml": zu_lang }),
    )
    .await
    .unwrap_err();
    assert!(fehler.message.contains("mittel"), "{}", fehler.message);
    assert!(fehler.message.contains("20"), "{}", fehler.message);

    // Ein leeres XML ist auch ein Fehler, kein Schreibauftrag.
    let fehler = aufruf(
        &server,
        "abap_ddic_put",
        json!({ "name": "ZDOM", "objectType": "DOMA/DD", "xml": "  " }),
    )
    .await
    .unwrap_err();
    assert!(fehler.message.contains("kein `xml`"), "{}", fehler.message);

    // Nichts davon ging an SAP.
    assert!(attrappe.aufzeichnung.alle().is_empty());
}

#[tokio::test]
async fn ddic_put_gibt_die_sperre_auch_bei_einem_gescheiterten_schreiben_frei() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    attrappe.put_scheitert();
    let fehler = aufruf(
        &server,
        "abap_ddic_put",
        json!({ "name": "ZDOM", "objectType": "DOMA/DD", "xml": DOMAENE_XML }),
    )
    .await
    .unwrap_err();
    assert!(fehler.message.contains("500"), "{}", fehler.message);

    // Wie `finally`: entsperrt, und nicht aktiviert.
    assert_eq!(attrappe.offene_locks(), 0);
    assert_eq!(attrappe.unlocks(), 1);
    assert_eq!(
        attrappe
            .aufzeichnung
            .anzahl_mit("/sap/bc/adt/activation", "POST"),
        0
    );
    assert!(attrappe.ddic_xml("/sap/bc/adt/ddic/domains/zdom").is_none());
}

#[tokio::test]
async fn ddic_put_lehnt_einen_fremden_handle_ohne_anfrage_ab() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let fehler = aufruf(
        &server,
        "abap_ddic_put",
        json!({
            "name": "ZDOM",
            "objectType": "DOMA/DD",
            "xml": DOMAENE_XML,
            "lockHandle": "LH999",
        }),
    )
    .await
    .unwrap_err();
    assert!(
        fehler.message.contains("Lock-Handle unbekannt"),
        "{}",
        fehler.message
    );
    assert!(attrappe.aufzeichnung.alle().is_empty());
}

// ---------------------------- Nachrichtenklassen (Paket A3, Punkt 9)

/// Das leere Gerüst, mit dem die Attrappe eine neue Nachrichtenklasse anlegt.
const MSG_PFAD: &str = "/sap/bc/adt/messageclass/zdemo_qv_msg";

#[tokio::test]
async fn messageclass_read_zeigt_kopf_und_nachrichten() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let ausgabe = antwort(&server, "abap_messageclass_read", json!({ "name": "zmsg" })).await;
    assert!(ausgabe.contains("Nachrichtenklasse ZMSG"), "{ausgabe}");
    assert!(ausgabe.contains("Demo-Nachrichten"), "{ausgabe}");
    assert!(ausgabe.contains("2 Nachricht(en)"), "{ausgabe}");
    assert!(ausgabe.contains("001  Erster Text"), "{ausgabe}");
    // Das Entity kommt aufgelöst an, das Selbsterklärend-Flag als Hinweis.
    assert!(ausgabe.contains("002  Text mit &1"), "{ausgabe}");
    assert!(ausgabe.contains("[selbsterklärend]"), "{ausgabe}");

    let gelesen = attrappe
        .aufzeichnung
        .erster("/sap/bc/adt/messageclass/zmsg")
        .expect("kein GET auf die Nachrichtenklasse");
    assert_eq!(gelesen.methode, "GET");
    assert_eq!(
        gelesen.accept.as_deref(),
        Some("application/vnd.sap.adt.mc.messageclass+xml")
    );
}

/// Punkt 14: eine BAdI-Implementierung lesen – mit dem Medientyp, den ADT
/// verlangt, und ohne jedes schreibende Gegenstück.
#[tokio::test]
async fn enhancement_read_zeigt_definition_klasse_filter_und_aktiv() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let ausgabe = antwort(
        &server,
        "abap_enhancement_read",
        json!({ "name": "zdemo_enh" }),
    )
    .await;
    assert!(
        ausgabe.contains(
            "BAdI-Implementierung ZDEMO_ENH (ENHO/XHB, $TMP, aktiv, \
             /sap/bc/adt/enhancements/enhoxhb/zdemo_enh)"
        ),
        "{ausgabe}"
    );
    assert!(
        ausgabe.contains("BAdI-Definition: ZDEMO_BADI_DEF"),
        "{ausgabe}"
    );
    assert!(
        ausgabe.contains("Implementierende Klasse: ZCL_DEMO_BADI_IMPL"),
        "{ausgabe}"
    );
    assert!(
        ausgabe.contains("/sap/bc/adt/oo/classes/zcl_demo_badi_impl"),
        "{ausgabe}"
    );
    assert!(
        ausgabe.contains("Filter: COUNTRY = DE, CARRID = LH"),
        "{ausgabe}"
    );
    // Nur lesen: der Grund steht in der Antwort.
    assert!(ausgabe.contains("SE19"), "{ausgabe}");
    assert!(ausgabe.contains("TADIR"), "{ausgabe}");

    let gelesen = attrappe
        .aufzeichnung
        .erster("/sap/bc/adt/enhancements/enhoxhb/zdemo_enh")
        .expect("kein GET auf die BAdI-Implementierung");
    assert_eq!(gelesen.methode, "GET");
    assert_eq!(
        gelesen.accept.as_deref(),
        Some("application/vnd.sap.adt.enh.enhoxhb.v4+xml")
    );
    // Kein POST, kein PUT – es geht kein schreibender Aufruf hinaus.
    assert_eq!(
        attrappe
            .aufzeichnung
            .anzahl_mit("/sap/bc/adt/enhancements", "POST"),
        0
    );
}

/// Punkt 16: Datenart, Größenkategorie und Pufferung einer Tabelle – mit `*/*`,
/// weil der Medientyp nicht gesichert ist.
#[tokio::test]
async fn table_settings_zeigt_datenart_groesse_und_pufferung() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let ausgabe = antwort(&server, "abap_table_settings", json!({ "name": "ztable" })).await;
    assert!(
        ausgabe.contains("Technische Einstellungen von ZTABLE"),
        "{ausgabe}"
    );
    assert!(ausgabe.contains("Datenart: APPL0"), "{ausgabe}");
    assert!(ausgabe.contains("Größenkategorie: 0"), "{ausgabe}");
    assert!(
        ausgabe.contains("Pufferung: eingeschaltet, vollständig"),
        "{ausgabe}"
    );
    assert!(ausgabe.contains("Speicherart: Column Store"), "{ausgabe}");
    assert!(ausgabe.contains("Protokollierung: aus"), "{ausgabe}");
    assert!(!ausgabe.contains("Rohtext"), "{ausgabe}");

    let gelesen = attrappe
        .aufzeichnung
        .erster("/sap/bc/adt/ddic/db/settings/ztable")
        .expect("kein GET auf die Einstellungen");
    assert_eq!(gelesen.methode, "GET");
    assert_eq!(gelesen.accept.as_deref(), Some("*/*"));
}

/// Punkt 18: der allgemeine lesende Aufruf – Pfad, Abfrage, Accept.
#[tokio::test]
async fn adt_get_holt_einen_pfad_mit_abfrage_und_accept() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let ausgabe = antwort(
        &server,
        "abap_adt_get",
        json!({
            "path": "/sap/bc/adt/discovery",
            "query": { "type": "tabletype", "name": "z ttyp" },
        }),
    )
    .await;
    assert!(
        ausgabe.starts_with("GET /sap/bc/adt/discovery?name=z ttyp&type=tabletype ("),
        "{ausgabe}"
    );
    assert!(ausgabe.contains("<app:service"), "{ausgabe}");
    assert!(ausgabe.contains("Klassenlauf"), "{ausgabe}");

    let geholt = attrappe
        .aufzeichnung
        .erster("/sap/bc/adt/discovery")
        .expect("kein GET auf den Pfad");
    assert_eq!(geholt.methode, "GET");
    // Ohne Angabe: `*/*`, und die beiden SAP-Parameter kommen vom Client.
    assert_eq!(geholt.accept.as_deref(), Some("*/*"));
    assert_eq!(geholt.feld("type"), Some("tabletype"));
    assert_eq!(geholt.feld("name"), Some("z ttyp"));
    assert_eq!(geholt.feld("sap-client"), Some("100"));

    // Ein eigener Accept-Kopf gilt.
    let _ = antwort(
        &server,
        "abap_adt_get",
        json!({ "path": "/sap/bc/adt/discovery", "accept": "application/xml" }),
    )
    .await;
    assert_eq!(
        attrappe
            .aufzeichnung
            .zu("/sap/bc/adt/discovery")
            .last()
            .and_then(|aufruf| aufruf.accept.clone())
            .as_deref(),
        Some("application/xml")
    );
}

/// Eine HTML-Antwort wird zu Text; gekürzt wird mit dem Hinweis **vorn**.
#[tokio::test]
async fn adt_get_wandelt_html_in_text_und_kuerzt_vorn() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let ausgabe = antwort(
        &server,
        "abap_adt_get",
        json!({ "path": "/sap/bc/adt/core/htmlseite" }),
    )
    .await;
    assert!(ausgabe.contains("Runtime Error"), "{ausgabe}");
    assert!(!ausgabe.contains("<html"), "{ausgabe}");
    assert!(!ausgabe.contains("<h1>"), "{ausgabe}");

    let ausgabe = antwort(
        &server,
        "abap_adt_get",
        json!({ "path": "/sap/bc/adt/discovery", "max_chars": 40 }),
    )
    .await;
    assert!(ausgabe.contains("GEKÜRZT"), "{ausgabe}");
    assert!(
        ausgabe.find("GEKÜRZT").unwrap() < ausgabe.find("<?xml").unwrap(),
        "{ausgabe}"
    );
}

/// Kein Schema, kein Host, kein `..`, kein `?`: abgelehnt ohne Anfrage.
#[tokio::test]
async fn adt_get_lehnt_alles_ausser_einem_adt_pfad_ab() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    for pfad in [
        "https://sap.example.test/sap/bc/adt/discovery",
        "//sap.example.test/sap/bc/adt/discovery",
        "/sap/bc/gui/x",
        "/sap/bc/adt/../public/ping",
        "/sap/bc/adt/%2e%2e/%2e%2e/x",
        "/sap/bc/adt/discovery?x=1",
        "/sap/bc/adt/discovery#start=1",
        "/sap/bc/adt/",
        "/sap/bc/adt",
        "  ",
    ] {
        let fehler = aufruf(&server, "abap_adt_get", json!({ "path": pfad }))
            .await
            .unwrap_err();
        assert!(
            fehler.message.contains("`path`") || fehler.message.contains("darf nicht leer"),
            "{pfad}: {}",
            fehler.message
        );
    }
    assert!(
        attrappe.aufzeichnung.alle().is_empty(),
        "ein abgelehnter Pfad darf keine Anfrage auslösen"
    );

    // Ein leerer Name in `query` ist auch ein Parameterfehler.
    let fehler = aufruf(
        &server,
        "abap_adt_get",
        json!({ "path": "/sap/bc/adt/discovery", "query": { " ": "x" } }),
    )
    .await
    .unwrap_err();
    assert!(fehler.message.contains("`query`"), "{}", fehler.message);
    assert!(attrappe.aufzeichnung.alle().is_empty());
}

/// Punkt 17: die Ordnerliste einer UI5-App und eine Datei daraus.
#[tokio::test]
async fn bsp_read_listet_die_app_und_liest_eine_datei() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let ausgabe = antwort(&server, "abap_bsp_read", json!({ "app": "ZAPP" })).await;
    assert!(ausgabe.contains("UI5-BSP-App ZAPP"), "{ausgabe}");
    assert!(ausgabe.contains("3 Eintrag/Einträge"), "{ausgabe}");
    assert!(ausgabe.contains("webapp/Component.js"), "{ausgabe}");
    assert!(ausgabe.contains("webapp/"), "{ausgabe}");
    // Nur lesen.
    assert!(ausgabe.contains("nur lesbar"), "{ausgabe}");

    let liste = attrappe
        .aufzeichnung
        .erster("/sap/bc/adt/filestore/ui5-bsp/objects/ZAPP/content")
        .expect("kein GET auf die Ordnerliste");
    assert_eq!(liste.methode, "GET");

    // Eine Datei: der Pfad hängt mit `%2f` am App-Pfad, die Schrägstriche im
    // Dateipfad bleiben Trennzeichen.
    let ausgabe = antwort(
        &server,
        "abap_bsp_read",
        json!({ "app": "zapp", "path": "webapp/Component.js" }),
    )
    .await;
    assert!(
        ausgabe.contains("Datei webapp/Component.js aus UI5-BSP-App zapp"),
        "{ausgabe}"
    );
    assert!(ausgabe.contains("sap.ui.define"), "{ausgabe}");
    assert!(
        attrappe
            .aufzeichnung
            .erster("/sap/bc/adt/filestore/ui5-bsp/objects/zapp%2fwebapp/Component.js/content")
            .is_some(),
        "die Datei wurde nicht über den kodierten Pfad geholt"
    );

    // Eine leere Datei ist eine Auskunft, kein Fehler.
    let ausgabe = antwort(
        &server,
        "abap_bsp_read",
        json!({ "app": "zapp", "path": "webapp/xml/leer.xml" }),
    )
    .await;
    assert!(ausgabe.contains("0 Zeichen"), "{ausgabe}");
}

/// Ein Pfad nach außen geht gar nicht erst hinaus.
#[tokio::test]
async fn bsp_read_lehnt_einen_pfad_nach_aussen_ohne_anfrage_ab() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    for argumente in [
        json!({ "app": "zapp", "path": "../../etc/passwd" }),
        json!({ "app": "../zapp" }),
        json!({ "app": "  " }),
        json!({ "app": "zapp", "path": "webapp/../raus.js" }),
    ] {
        let fehler = aufruf(&server, "abap_bsp_read", argumente.clone())
            .await
            .unwrap_err();
        assert!(
            fehler.message.contains("verlässt") || fehler.message.contains("darf nicht leer"),
            "{argumente}: {}",
            fehler.message
        );
    }
    assert!(
        attrappe.aufzeichnung.zu("/sap/bc/adt/filestore").is_empty(),
        "ein abgelehnter Pfad darf keine Anfrage auslösen"
    );
}

/// Eine unbekannte Antwortform wird roh ausgegeben – gekürzt, Hinweis vorn.
#[tokio::test]
async fn table_settings_gibt_unbekannte_formen_roh_aus() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let ausgabe = antwort(&server, "abap_table_settings", json!({ "name": "ZFREMD" })).await;
    assert!(ausgabe.contains("Antwortform ist unbekannt"), "{ausgabe}");
    assert!(ausgabe.contains("<bar:daten"), "{ausgabe}");
    assert!(ausgabe.contains("Ein Text ohne Feldnamen."), "{ausgabe}");

    let ausgabe = antwort(
        &server,
        "abap_table_settings",
        json!({ "name": "ZFREMD", "max_chars": 15 }),
    )
    .await;
    assert!(ausgabe.contains("GEKÜRZT"), "{ausgabe}");
    assert!(
        ausgabe.find("GEKÜRZT").unwrap() < ausgabe.find("Rohtext").unwrap(),
        "{ausgabe}"
    );
}

/// Eine Antwortform, die das Werkzeug nicht kennt: es gibt den Rohtext aus,
/// statt zu scheitern – und sagt die Kürzung **vorn** an.
#[tokio::test]
async fn enhancement_read_gibt_unbekannte_formen_roh_aus() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let ausgabe = antwort(
        &server,
        "abap_enhancement_read",
        json!({ "name": "ZDEMO_FREMD" }),
    )
    .await;
    assert!(ausgabe.contains("Antwortform ist unbekannt"), "{ausgabe}");
    assert!(ausgabe.contains("<foo:irgendwas"), "{ausgabe}");
    assert!(
        ausgabe.contains("Ein Text, den niemand zuordnen kann."),
        "{ausgabe}"
    );
    assert!(!ausgabe.contains("GEKÜRZT"), "{ausgabe}");

    let ausgabe = antwort(
        &server,
        "abap_enhancement_read",
        json!({ "name": "ZDEMO_FREMD", "max_chars": 20 }),
    )
    .await;
    assert!(ausgabe.contains("GEKÜRZT"), "{ausgabe}");
    assert!(
        ausgabe.find("GEKÜRZT").unwrap() < ausgabe.find("Rohtext").unwrap(),
        "{ausgabe}"
    );
}

#[tokio::test]
async fn messageclass_read_sagt_wenn_es_die_klasse_nicht_gibt() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let ausgabe = antwort(
        &server,
        "abap_messageclass_read",
        json!({ "name": "ZGIBTSNICHT" }),
    )
    .await;
    assert!(
        ausgabe.contains("gibt es in diesem System nicht"),
        "{ausgabe}"
    );
    assert!(ausgabe.contains("abap_messageclass_create"), "{ausgabe}");
}

#[tokio::test]
async fn messageclass_create_schickt_den_rumpf_und_nennt_die_adresse() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let ausgabe = antwort(
        &server,
        "abap_messageclass_create",
        json!({
            "name": "ZDEMO_QV_MSG",
            "package": "$TMP",
            "description": "Demo & Klasse",
            "language": "DE",
            "transport": "DEVK900123",
        }),
    )
    .await;
    assert!(
        ausgabe.contains("Nachrichtenklasse ZDEMO_QV_MSG"),
        "{ausgabe}"
    );
    assert!(ausgabe.contains(MSG_PFAD), "{ausgabe}");
    assert!(ausgabe.contains("abap_messages_set"), "{ausgabe}");

    let angelegt = attrappe
        .aufzeichnung
        .zu_mit("/sap/bc/adt/messageclass", "POST")
        .into_iter()
        .find(|aufruf| aufruf.pfad == "/sap/bc/adt/messageclass")
        .expect("kein POST zum Anlegen");
    assert_eq!(
        angelegt.content_type.as_deref(),
        Some("application/vnd.sap.adt.mc.messageclass+xml")
    );
    assert_eq!(angelegt.feld("corrNr"), Some("DEVK900123"));
    assert!(
        angelegt.rumpf.contains("<mc:messageClass"),
        "{}",
        angelegt.rumpf
    );
    assert!(angelegt.rumpf.contains("adtcore:name=\"ZDEMO_QV_MSG\""));
    assert!(angelegt.rumpf.contains("adtcore:type=\"MSAG/N\""));
    assert!(angelegt.rumpf.contains("Demo &amp; Klasse"));
    assert!(angelegt.rumpf.contains("adtcore:language=\"DE\""));
    assert!(angelegt.rumpf.contains("adtcore:masterLanguage=\"DE\""));
    assert!(angelegt
        .rumpf
        .contains("<adtcore:packageRef adtcore:name=\"$TMP\"/>"));
    // Die Attrappe hat die Klasse angelegt.
    assert!(attrappe.meldungsklasse_xml(MSG_PFAD).is_some());
}

#[tokio::test]
async fn ein_anlegen_beendet_seine_eigene_sitzung() {
    // Die Abnahme am echten System hat es gezeigt: ein Anlegen setzt in SAP
    // eine Bearbeitungssperre, die an die **Sitzung** gebunden ist, in der
    // angelegt wurde. Sie bleibt, bis die Sitzung serverseitig beendet wird –
    // und jeder andere Aufruf bekommt „User … is currently editing …“ (F3).
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    // 1) Objekt anlegen.
    antwort(
        &server,
        "abap_create_object",
        json!({
            "objectType": "CLAS/OC",
            "name": "ZCL_DEMO_NEU",
            "parentName": "$TMP",
            "description": "Demo"
        }),
    )
    .await;
    let angelegt = attrappe
        .aufzeichnung
        .zu_mit("/sap/bc/adt/oo/classes", "POST")
        .pop()
        .expect("kein POST zum Anlegen");
    assert!(
        beendet_nach(attrappe.aufzeichnung.alle(), &angelegt),
        "die Sitzung des Anlegens wurde nicht beendet"
    );

    // 2) Paket anlegen.
    antwort(
        &server,
        "abap_package_create",
        json!({ "name": "$DEMO_LOKAL", "superPackage": "$TMP", "description": "Demo" }),
    )
    .await;
    let angelegt = attrappe
        .aufzeichnung
        .zu_mit("/sap/bc/adt/packages", "POST")
        .pop()
        .expect("kein POST für das Paket");
    assert!(
        beendet_nach(attrappe.aufzeichnung.alle(), &angelegt),
        "die Sitzung des Paket-Anlegens wurde nicht beendet"
    );

    // 3) Nachrichtenklasse anlegen: danach hält keine Sitzung sie mehr in
    //    Bearbeitung, und ein `abap_messages_set` geht durch.
    antwort(
        &server,
        "abap_messageclass_create",
        json!({ "name": "ZDEMO_QV_MSG", "package": "$TMP", "description": "Demo" }),
    )
    .await;
    let angelegt = attrappe
        .aufzeichnung
        .zu_mit("/sap/bc/adt/messageclass", "POST")
        .into_iter()
        .find(|aufruf| aufruf.pfad == "/sap/bc/adt/messageclass")
        .expect("kein POST der Nachrichtenklasse");
    assert!(
        beendet_nach(attrappe.aufzeichnung.alle(), &angelegt),
        "die Sitzung des Nachrichtenklasse-Anlegens wurde nicht beendet"
    );
    assert_eq!(
        attrappe.in_bearbeitung(MSG_PFAD),
        None,
        "die Bearbeitungssperre blieb stehen"
    );

    let text = antwort(
        &server,
        "abap_messages_set",
        json!({ "name": "ZDEMO_QV_MSG", "messages": [{ "number": "1", "text": "Erste" }] }),
    )
    .await;
    assert!(text.contains("1 Nachricht(en)"), "{text}");
}

/// Wurde die Sitzung dieses Aufrufs danach mit `stateless` beendet?
fn beendet_nach(aufrufe: Vec<attrappe::Aufruf>, ausloeser: &attrappe::Aufruf) -> bool {
    let stelle = aufrufe
        .iter()
        .position(|aufruf| {
            aufruf.pfad == ausloeser.pfad
                && aufruf.rumpf == ausloeser.rumpf
                && aufruf.cookie == ausloeser.cookie
        })
        .unwrap_or(0);
    aufrufe[stelle..].iter().any(|aufruf| {
        aufruf.cookie == ausloeser.cookie && aufruf.sessiontype.as_deref() == Some("stateless")
    })
}

#[tokio::test]
async fn messages_set_arbeitet_in_einer_frischen_sitzung() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    // Anlegen und setzen in einem Lauf – in derselben Sitzung antwortet SAP
    // „currently editing“, deshalb muss das Setzen eine neue holen.
    antwort(
        &server,
        "abap_messageclass_create",
        json!({ "name": "ZDEMO_QV_MSG", "package": "$TMP", "description": "Demo" }),
    )
    .await;
    let ausgabe = antwort(
        &server,
        "abap_messages_set",
        json!({
            "name": "ZDEMO_QV_MSG",
            "transport": "DEVK900123",
            "messages": [
                { "number": "1", "text": "Erste Nachricht" },
                { "number": "002", "text": "Text mit & und <spitz>", "selfExplanatory": true }
            ]
        }),
    )
    .await;
    assert!(
        ausgabe.contains("2 Nachricht(en) von ZDEMO_QV_MSG gesetzt"),
        "{ausgabe}"
    );
    assert!(ausgabe.contains("001, 002"), "{ausgabe}");
    assert!(ausgabe.contains("Lock freigegeben"), "{ausgabe}");
    assert!(ausgabe.contains("Transport: DEVK900123"), "{ausgabe}");
    // Die Grenze steht in jeder Antwort: PUT löscht nicht.
    assert!(ausgabe.contains("SE91"), "{ausgabe}");

    // Das geschriebene XML: Nummern dreistellig, Text escaped, Attribute wie
    // in der Vorgabe (SAP schreibt `selfexplainatory`).
    let xml = attrappe
        .meldungsklasse_xml(MSG_PFAD)
        .expect("nichts geschrieben");
    assert!(xml.contains("mc:msgno=\"001\""), "{xml}");
    assert!(xml.contains("mc:msgtext=\"Erste Nachricht\""), "{xml}");
    assert!(xml.contains("mc:msgno=\"002\""), "{xml}");
    assert!(
        xml.contains("mc:msgtext=\"Text mit &amp; und &lt;spitz&gt;\""),
        "{xml}"
    );
    assert!(xml.contains("mc:selfexplainatory=\"true\""), "{xml}");
    assert!(xml.contains("mc:selfexplainatory=\"false\""), "{xml}");
    assert!(xml.contains("mc:documented=\"false\""), "{xml}");
    assert!(xml.ends_with("</mc:messageClass>"), "{xml}");
    // Das Gerüst der Anlage bleibt stehen (Kopf, Paket).
    assert!(xml.contains("adtcore:name=\"ZDEMO_QV_MSG\""), "{xml}");

    // Anlegen (POST) und Setzen (PUT) liefen in verschiedenen Sitzungen.
    let anlegen = attrappe
        .aufzeichnung
        .zu_mit("/sap/bc/adt/messageclass", "POST")
        .into_iter()
        .find(|aufruf| aufruf.pfad == "/sap/bc/adt/messageclass")
        .expect("kein POST");
    let setzen = attrappe
        .aufzeichnung
        .zu_mit(MSG_PFAD, "PUT")
        .into_iter()
        .next()
        .expect("kein PUT");
    assert_ne!(
        anlegen.cookie, setzen.cookie,
        "gleiche Sitzung für POST und PUT"
    );
    assert_eq!(setzen.feld("corrNr"), Some("DEVK900123"));
    assert_eq!(setzen.feld("lockHandle"), Some("LH1"));
    assert!(setzen.ist_stateful(), "der PUT lief nicht in der Sitzung");
    // Entsperrt.
    assert_eq!(attrappe.offene_locks(), 0);
    assert_eq!(attrappe.unlocks(), 1);
}

#[tokio::test]
async fn messages_set_aendert_vorhandene_und_laesst_andere_stehen() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    // Die Attrappe kennt ZMSG mit 001 und 002.
    antwort(
        &server,
        "abap_messages_set",
        json!({ "name": "ZMSG", "messages": [{ "number": "001", "text": "Geändert" }] }),
    )
    .await;
    let xml = attrappe
        .meldungsklasse_xml("/sap/bc/adt/messageclass/zmsg")
        .expect("nichts geschrieben");
    assert!(xml.contains("mc:msgtext=\"Geändert\""), "{xml}");
    assert!(!xml.contains("Erster Text"), "{xml}");
    // 002 war nicht dabei und bleibt stehen (PUT löscht nicht).
    assert!(xml.contains("mc:msgno=\"002\""), "{xml}");
    assert!(xml.contains("Text mit &amp;1"), "{xml}");
}

#[tokio::test]
async fn messages_set_prueft_nummer_und_text_vor_der_anfrage() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    // Nummer länger als drei Stellen.
    let fehler = aufruf(
        &server,
        "abap_messages_set",
        json!({ "name": "ZMSG", "messages": [{ "number": "1234", "text": "x" }] }),
    )
    .await
    .unwrap_err();
    assert!(
        fehler.message.contains("drei Stellen"),
        "{}",
        fehler.message
    );

    // Text über 73 Zeichen.
    let fehler = aufruf(
        &server,
        "abap_messages_set",
        json!({ "name": "ZMSG", "messages": [{ "number": "001", "text": "x".repeat(74) }] }),
    )
    .await
    .unwrap_err();
    assert!(fehler.message.contains("74 Zeichen"), "{}", fehler.message);
    assert!(fehler.message.contains("73"), "{}", fehler.message);

    // Keine Nachricht übergeben.
    let fehler = aufruf(
        &server,
        "abap_messages_set",
        json!({ "name": "ZMSG", "messages": [] }),
    )
    .await
    .unwrap_err();
    assert!(
        fehler.message.contains("keine Nachricht"),
        "{}",
        fehler.message
    );

    // Nichts davon ging an SAP.
    assert!(attrappe.aufzeichnung.alle().is_empty());
}

#[tokio::test]
async fn messages_set_haelt_fremdes_fern_und_gibt_die_sperre_frei() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    // Eine Nachrichtenklasse im SAP-Standard bleibt unberührt.
    let fehler = aufruf(
        &server,
        "abap_messages_set",
        json!({ "name": "00", "messages": [{ "number": "001", "text": "x" }] }),
    )
    .await
    .unwrap_err();
    assert!(
        fehler.message.contains("Kundennamensraum"),
        "{}",
        fehler.message
    );

    // Ein Fehler beim Schreiben gibt die Sperre trotzdem frei.
    attrappe.put_scheitert();
    let fehler = aufruf(
        &server,
        "abap_messages_set",
        json!({ "name": "ZMSG", "messages": [{ "number": "003", "text": "Drei" }] }),
    )
    .await
    .unwrap_err();
    assert!(fehler.message.contains("500"), "{}", fehler.message);
    assert_eq!(attrappe.offene_locks(), 0);
    assert_eq!(attrappe.unlocks(), 1);
    assert!(attrappe
        .meldungsklasse_xml("/sap/bc/adt/messageclass/zmsg")
        .is_none());
}

#[tokio::test]
async fn messages_set_sagt_wenn_es_die_klasse_nicht_gibt() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let fehler = aufruf(
        &server,
        "abap_messages_set",
        json!({ "name": "ZGIBTSNICHT", "messages": [{ "number": "001", "text": "x" }] }),
    )
    .await
    .unwrap_err();
    assert!(
        fehler.message.contains("gibt es in diesem System nicht")
            && fehler.message.contains("nichts geschrieben"),
        "{}",
        fehler.message
    );
    // Die eigene Sitzung bleibt nicht offen.
    let gelesen = attrappe
        .aufzeichnung
        .erster("/sap/bc/adt/messageclass/zgibtsnicht")
        .expect("kein GET auf die Klasse");
    let sitzung = gelesen.cookie.expect("keine Sitzung");
    assert!(
        attrappe
            .aufzeichnung
            .alle()
            .iter()
            .any(|aufruf| aufruf.cookie.as_deref() == Some(sitzung.as_str())
                && aufruf.sessiontype.as_deref() == Some("stateless")),
        "die Sitzung wurde nicht beendet"
    );
    // Ohne Klasse wird nicht gesperrt.
    assert_eq!(attrappe.offene_locks(), 0);
}

#[tokio::test]
async fn messages_set_nimmt_eine_sperre_aus_abap_lock() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);
    let url = "/sap/bc/adt/messageclass/zmsg";

    // Sperren und setzen unter **einer** Sperre: der Handle kommt aus
    // abap_lock und gilt in der Schreibsitzung, nicht in der frischen.
    let gesperrt = antwort(&server, "abap_lock", json!({ "objectUrl": url })).await;
    let handle = gesperrt
        .lines()
        .find_map(|zeile| zeile.strip_prefix("Lock-Handle: "))
        .expect("kein Handle in der Antwort")
        .trim()
        .to_string();

    antwort(
        &server,
        "abap_messages_set",
        json!({
            "name": "ZMSG",
            "messages": [{ "number": "003", "text": "Drei" }],
            "lockHandle": handle,
        }),
    )
    .await;
    // Die Sperre bleibt, bis abap_unlock sie freigibt.
    assert_eq!(attrappe.offene_locks(), 1);
    assert_eq!(attrappe.unlocks(), 0);
    assert!(attrappe
        .meldungsklasse_xml(url)
        .expect("nichts geschrieben")
        .contains("mc:msgno=\"003\""));

    antwort(
        &server,
        "abap_unlock",
        json!({ "objectUrl": url, "lockHandle": handle }),
    )
    .await;
    assert_eq!(attrappe.offene_locks(), 0);
}

// ------------- Includes von Funktionsgruppen (Paket B, Vorgabe 4)

/// Ein Quelltext für das FUGR-Include – länger als der gespeicherte, damit der
/// Kürzungsschutz nicht greift.
const FUGR_INCLUDE_NEU: &str = "INCLUDE lzdemo_fgdat.\n\nSTART-OF-SELECTION.\n  PERFORM run.\n";

#[tokio::test]
async fn ein_fugr_include_wird_ueber_die_gruppe_gesperrt_und_geschrieben() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let text = antwort(
        &server,
        "abap_write",
        json!({
            "objectUrl": "/sap/bc/adt/programs/includes/lzdemo_fgf01",
            "source": FUGR_INCLUDE_NEU
        }),
    )
    .await;
    assert!(
        text.contains("Quelltext geschrieben: LZDEMO_FGF01"),
        "{text}"
    );
    // Die Antwort nennt den Weg über die Funktionsgruppe.
    assert!(text.contains("Funktionsgruppe ZDEMO_FG"), "{text}");
    assert!(
        text.contains("/sap/bc/adt/functions/groups/zdemo_fg/includes/"),
        "{text}"
    );
    assert!(text.contains("Lock freigegeben"), "{text}");

    // Gelesen wurde die Objektstruktur über das Programm-Include …
    assert!(attrappe
        .aufzeichnung
        .zu_mit("/sap/bc/adt/programs/includes/lzdemo_fgf01", "GET")
        .iter()
        .any(|aufruf| aufruf.pfad == "/sap/bc/adt/programs/includes/lzdemo_fgf01"));
    // … gesperrt und geschrieben wurde über die Gruppe.
    let sperre = attrappe
        .aufzeichnung
        .zu_mit(
            "/sap/bc/adt/functions/groups/zdemo_fg/includes/lzdemo_fgf01",
            "POST",
        )
        .into_iter()
        .find(|aufruf| aufruf.feld("_action") == Some("LOCK"))
        .expect("keine Sperre über die Funktionsgruppe");
    assert_eq!(
        sperre.pfad,
        "/sap/bc/adt/functions/groups/zdemo_fg/includes/lzdemo_fgf01"
    );
    assert!(
        sperre.ist_stateful(),
        "die Sperre lief nicht in der Sitzung"
    );

    let put = attrappe
        .aufzeichnung
        .zu_mit(
            "/sap/bc/adt/functions/groups/zdemo_fg/includes/lzdemo_fgf01",
            "PUT",
        )
        .pop()
        .expect("kein PUT über die Funktionsgruppe");
    assert_eq!(
        put.pfad,
        "/sap/bc/adt/functions/groups/zdemo_fg/includes/lzdemo_fgf01/source/main"
    );
    assert_eq!(put.cookie, sperre.cookie, "dieselbe Sitzung");
    assert_eq!(put.feld("lockHandle"), Some("LH1"));
    assert_eq!(
        put.content_type.as_deref(),
        Some("text/plain; charset=utf-8")
    );
    // Genau ein `\r\n` je Zeilenende, wie bei jedem Schreibvorgang.
    assert_eq!(
        put.rumpf,
        "INCLUDE lzdemo_fgdat.\r\n\r\nSTART-OF-SELECTION.\r\n  PERFORM run.\r\n"
    );
    // Über das Programm-Include ging **kein** schreibender Aufruf – dort
    // antwortet ADT „syntax cannot be used for an object name“.
    assert_eq!(
        attrappe
            .aufzeichnung
            .zu("/sap/bc/adt/programs/includes/")
            .iter()
            .filter(|aufruf| aufruf.methode != "GET")
            .count(),
        0
    );
    // Entsperrt.
    assert_eq!(attrappe.offene_locks(), 0);
    assert_eq!(attrappe.unlocks(), 1);
}

#[tokio::test]
async fn ein_fugr_include_wird_ueber_seinen_namen_gefunden_und_gesperrt() {
    // Ohne `objectUrl`: der Name steht in der Suche, und `abap_lock` nimmt
    // dieselbe Adresse wie `abap_write` – sonst gäbe es zwei Sperren.
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let gesperrt = antwort(&server, "abap_lock", json!({ "name": "LZDEMO_FGF01" })).await;
    assert!(gesperrt.contains("LZDEMO_FGF01 ist gesperrt"), "{gesperrt}");
    assert!(
        gesperrt.contains("/sap/bc/adt/functions/groups/zdemo_fg/includes/lzdemo_fgf01"),
        "{gesperrt}"
    );
    assert!(gesperrt.contains("Transport: DEVK900123"), "{gesperrt}");
    let handle = gesperrt
        .lines()
        .find_map(|zeile| zeile.strip_prefix("Lock-Handle: "))
        .expect("kein Handle in der Antwort")
        .trim()
        .to_string();

    let text = antwort(
        &server,
        "abap_write",
        json!({
            "name": "LZDEMO_FGF01",
            "source": FUGR_INCLUDE_NEU,
            "lockHandle": handle
        }),
    )
    .await;
    assert!(text.contains("Lock bleibt"), "{text}");
    assert_eq!(
        attrappe
            .aufzeichnung
            .anzahl_mit("/functions/groups", "POST"),
        1
    );
    assert_eq!(attrappe.offene_locks(), 1);

    // Freigegeben wird dieselbe Adresse.
    let text = antwort(
        &server,
        "abap_unlock",
        json!({ "name": "LZDEMO_FGF01", "lockHandle": handle }),
    )
    .await;
    assert!(text.contains("ist freigegeben"), "{text}");
    assert_eq!(attrappe.offene_locks(), 0);
    assert_eq!(attrappe.unlocks(), 1);
}

/// Anlegen, schreiben und aktivieren – alles nur mit dem Namen, obwohl die
/// Suche das frische Include nicht kennt (Rückmeldung vom echten System).
#[tokio::test]
async fn ein_neues_fugr_include_geht_vom_anlegen_bis_zum_aktivieren() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);
    let gruppe = "/sap/bc/adt/functions/groups/zdemo_fg/includes";
    let include = format!("{gruppe}/lzdemo_fgf02");

    // `PROG/I` meint bei diesem Namen dasselbe wie `FUGR/I`.
    for art in ["FUGR/I", "PROG/I"] {
        let text = antwort(
            &server,
            "abap_create_object",
            json!({ "objectType": art, "name": "LZDEMO_FGF02", "description": "Formen" }),
        )
        .await;
        assert!(
            text.contains("FUGR/I LZDEMO_FGF02 in der Funktionsgruppe ZDEMO_FG angelegt"),
            "{text}"
        );
        assert!(text.contains(&include), "{text}");
        // Der Hinweis auf die INCLUDE-Zeile und das inaktive Rahmenprogramm.
        assert!(text.contains("INCLUDE lzdemo_fgf02."), "{text}");
        assert!(text.contains("SAPLZDEMO_FG"), "{text}");
        assert!(text.contains("Rahmenprogramm"), "{text}");
    }

    for zusatz in [json!({}), json!({ "type": "PROG" })] {
        let mut argumente = json!({ "name": "LZDEMO_FGF02", "source": FUGR_INCLUDE_NEU });
        argumente
            .as_object_mut()
            .unwrap()
            .extend(zusatz.as_object().unwrap().clone());
        let text = antwort(&server, "abap_write", argumente).await;
        assert!(
            text.contains("Quelltext geschrieben: LZDEMO_FGF02"),
            "{text}"
        );
    }
    let put = attrappe.aufzeichnung.zu_mit(&include, "PUT").pop().unwrap();
    assert_eq!(put.pfad, format!("{include}/source/main"));
    assert_eq!(attrappe.offene_locks(), 0);

    antwort(&server, "abap_activate", json!({ "name": "LZDEMO_FGF02" })).await;
    let aktiviert = attrappe
        .aufzeichnung
        .zu_mit("/sap/bc/adt/activation", "POST")
        .pop()
        .unwrap();
    // Das Include selbst, nicht die Gruppe.
    assert!(
        aktiviert
            .rumpf
            .contains(&format!("adtcore:uri=\"{include}\"")),
        "{}",
        aktiviert.rumpf
    );
}

#[tokio::test]
async fn ein_fugr_include_bleibt_bei_seiner_gruppe_und_im_kundennamensraum() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);
    for (argumente, grund) in [
        (
            json!({ "objectType": "FUGR/I", "name": "LSCALF01", "description": "x" }),
            "Kundennamensraum",
        ),
        (
            json!({ "objectType": "FUGR/I", "name": "ZIRGENDWAS", "description": "x" }),
            "kein Name für ein Include",
        ),
        (
            json!({ "objectType": "FUGR/I", "name": "LZDEMO_FGF02", "description": "x",
                    "functionGroup": "ZANDERE" }),
            "gehört dem Namen nach",
        ),
    ] {
        let fehler = aufruf(&server, "abap_create_object", argumente)
            .await
            .unwrap_err();
        assert!(fehler.message.contains(grund), "{}", fehler.message);
    }
    assert_eq!(attrappe.aufzeichnung.anzahl_mit("/includes", "POST"), 0);
}

/// Anlegen setzt nur die Hülle; der Inhalt kommt mit `abap_ddic_put`.
#[tokio::test]
async fn ein_tabellentyp_wird_angelegt_geschrieben_und_gelesen() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);
    let url = "/sap/bc/adt/ddic/tabletypes/zttyp";

    let text = antwort(
        &server,
        "abap_create_object",
        json!({ "objectType": "TTYP/DA", "name": "ZTTYP", "parentName": "$TMP",
                "description": "Demo" }),
    )
    .await;
    assert!(
        text.contains(url) && text.contains("abap_ddic_put"),
        "{text}"
    );

    let xml = r#"<ttyp:tableType xmlns:ttyp="http://www.sap.com/dictionary/tabletype"><ttyp:accessType>sorted</ttyp:accessType></ttyp:tableType>"#;
    antwort(
        &server,
        "abap_ddic_put",
        json!({ "name": "ZTTYP", "objectType": "TTYP/DA", "xml": xml }),
    )
    .await;
    let put = attrappe.aufzeichnung.zu_mit(url, "PUT").pop().unwrap();
    assert_eq!(
        put.content_type.as_deref(),
        Some("application/vnd.sap.adt.tabletype.v1+xml")
    );
    let gelesen = antwort(
        &server,
        "abap_ddic_get",
        json!({ "name": "ZTTYP", "objectType": "TTYP/DA" }),
    )
    .await;
    assert!(gelesen.contains("sorted"), "{gelesen}");
    assert_eq!(attrappe.offene_locks(), 0);
}

#[tokio::test]
async fn ein_lokales_paket_laesst_sich_loeschen() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);
    let text = antwort(&server, "abap_delete", json!({ "name": "$zdemo_pkg" })).await;
    assert!(text.contains("$ZDEMO_PKG (DEVC/K) ist gelöscht"), "{text}");
    // Ein lokales Paket hat nie einen TADIR-Eintrag – geprüft wird TDEVC.
    assert!(text.contains("TDEVC bestätigt"), "{text}");
    assert!(attrappe.ist_geloescht("$ZDEMO_PKG"));
}

#[tokio::test]
async fn tmp_und_widerspruechliche_angaben_werden_nicht_geloescht() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);
    for argumente in [
        json!({ "name": "$TMP" }),
        json!({ "objectUrl": "/sap/bc/adt/packages/%24tmp" }),
        json!({ "name": "$ZDEMO_PKG", "objectUrl": "/sap/bc/adt/oo/classes/zcl_demo" }),
        json!({ "name": "$ZDEMO_PKG", "type": "CLAS/OC" }),
        json!({ "objectUrl": "/sap/bc/adt/oo/classes/$zdemo_pkg" }),
    ] {
        let fehler = aufruf(&server, "abap_delete", argumente.clone())
            .await
            .unwrap_err();
        assert!(
            fehler.message.contains("gelöscht"),
            "{argumente}: {}",
            fehler.message
        );
    }
    // Außerhalb von abap_delete bleibt `$…` kein Objektname.
    aufruf(&server, "abap_lock", json!({ "name": "$ZDEMO_PKG" }))
        .await
        .unwrap_err();
    assert_eq!(
        attrappe
            .aufzeichnung
            .alle()
            .iter()
            .filter(|aufruf| aufruf.methode == "DELETE")
            .count(),
        0
    );
}

#[tokio::test]
async fn ein_include_eines_reports_bleibt_ein_normales_include() {
    // Der Behälter ist ein gewöhnliches Programm: trotz `L…` im Namen wird
    // nicht über eine Funktionsgruppe geschrieben.
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let text = antwort(
        &server,
        "abap_write",
        json!({
            "objectUrl": "/sap/bc/adt/programs/programs/zreport",
            "source": "REPORT zreport.\n\nWRITE: / 'Hallo Attrappe'.\n"
        }),
    )
    .await;
    assert!(text.contains("Quelltext geschrieben: ZREPORT"), "{text}");
    assert!(!text.contains("Funktionsgruppe"), "{text}");
    assert_eq!(attrappe.aufzeichnung.anzahl("/functions/groups"), 0);
    let put = attrappe
        .aufzeichnung
        .zu_mit("/programs/programs/zreport", "PUT")
        .pop()
        .expect("kein PUT auf das Programm");
    assert_eq!(
        put.pfad,
        "/sap/bc/adt/programs/programs/zreport/source/main"
    );
}

// ---------------------------- Funktionsbaustein anlegen (Paket B, Vorgabe 5)

#[tokio::test]
async fn ein_funktionsbaustein_entsteht_unter_seiner_gruppe() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let text = antwort(
        &server,
        "abap_create_object",
        json!({
            "objectType": "FUGR/FF",
            "name": "Z_DEMO_RUN",
            "functionGroup": "zdemo_fg",
            "description": "Läuft & zählt",
            "transport": "DEVK900123"
        }),
    )
    .await;
    assert!(
        text.contains("FUGR/FF Z_DEMO_RUN in der Funktionsgruppe ZDEMO_FG angelegt"),
        "{text}"
    );
    assert!(
        text.contains("/sap/bc/adt/functions/groups/zdemo_fg/fmodules/z_demo_run"),
        "{text}"
    );
    // Die zwei Stolperfallen des FB-Kopfes stehen in der Antwort.
    assert!(text.contains("CHANGING"), "{text}");
    assert!(text.contains("LIKE"), "{text}");

    // Erst wurde die Gruppe geprüft …
    assert!(attrappe
        .aufzeichnung
        .zu_mit("/sap/bc/adt/functions/groups/zdemo_fg", "GET")
        .iter()
        .any(|aufruf| aufruf.pfad == "/sap/bc/adt/functions/groups/zdemo_fg"));
    // … dann der Baustein unter ihr angelegt.
    let angelegt = attrappe
        .aufzeichnung
        .zu_mit("/sap/bc/adt/functions/groups/zdemo_fg/fmodules", "POST")
        .into_iter()
        .next()
        .expect("kein POST auf fmodules");
    assert_eq!(angelegt.feld("corrNr"), Some("DEVK900123"));
    assert_eq!(angelegt.content_type.as_deref(), Some("application/*"));
    assert!(
        angelegt.rumpf.contains("<fmodule:abapFunctionModule"),
        "{}",
        angelegt.rumpf
    );
    assert!(
        angelegt.rumpf.contains("adtcore:name=\"Z_DEMO_RUN\""),
        "{}",
        angelegt.rumpf
    );
    assert!(
        angelegt.rumpf.contains("adtcore:type=\"FUGR/FF\""),
        "{}",
        angelegt.rumpf
    );
    assert!(
        angelegt
            .rumpf
            .contains("adtcore:description=\"Läuft &amp; zählt\""),
        "{}",
        angelegt.rumpf
    );
    // Der Behälter ist die Gruppe, kein Paket.
    assert!(
        angelegt
            .rumpf
            .contains("adtcore:containerRef adtcore:name=\"ZDEMO_FG\""),
        "{}",
        angelegt.rumpf
    );
    assert!(
        angelegt
            .rumpf
            .contains("adtcore:uri=\"/sap/bc/adt/functions/groups/zdemo_fg\""),
        "{}",
        angelegt.rumpf
    );
    assert!(!angelegt.rumpf.contains("packageRef"), "{}", angelegt.rumpf);
}

#[tokio::test]
async fn ein_funktionsbaustein_ohne_gruppe_geht_nicht_hinaus() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    // Ohne `functionGroup` – Parameterfehler, keine Anfrage.
    let fehler = aufruf(
        &server,
        "abap_create_object",
        json!({
            "objectType": "FUGR/FF",
            "name": "Z_DEMO_RUN",
            "description": "x"
        }),
    )
    .await
    .unwrap_err();
    assert!(
        fehler.message.contains("functionGroup"),
        "{}",
        fehler.message
    );

    // Eine Gruppe im SAP-Standard wird ohne Anfrage abgelehnt.
    let fehler = aufruf(
        &server,
        "abap_create_object",
        json!({
            "objectType": "FUGR/FF",
            "name": "Z_DEMO_RUN",
            "functionGroup": "SABAPDEMO",
            "description": "x"
        }),
    )
    .await
    .unwrap_err();
    assert!(
        fehler.message.contains("Kundennamensraum"),
        "{}",
        fehler.message
    );
    assert!(attrappe.aufzeichnung.alle().is_empty());

    // Eine Gruppe, die es nicht gibt: klare Meldung, nichts angelegt.
    let fehler = aufruf(
        &server,
        "abap_create_object",
        json!({
            "objectType": "FUGR/FF",
            "name": "Z_DEMO_RUN",
            "functionGroup": "ZGIBTSNICHT",
            "description": "x"
        }),
    )
    .await
    .unwrap_err();
    assert!(fehler.message.contains("ZGIBTSNICHT"), "{}", fehler.message);
    assert!(
        fehler.message.contains("gibt es in dev-100 nicht"),
        "{}",
        fehler.message
    );
    assert!(
        fehler.message.contains("nichts angelegt"),
        "{}",
        fehler.message
    );
    assert_eq!(attrappe.aufzeichnung.anzahl_mit("/fmodules", "POST"), 0);
}

// ---------------------------- Strukturen (Paket B, Vorgabe 8)

#[tokio::test]
async fn eine_struktur_wird_angelegt_und_wie_eine_tabelle_geschrieben() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    // Anlegen: `TABL/DS` geht an `/ddic/structures`, Wurzel `blue:blueSource`.
    let text = antwort(
        &server,
        "abap_create_object",
        json!({
            "objectType": "TABL/DS",
            "name": "ZDEMO_STRUKTUR",
            "parentName": "$TMP",
            "description": "Demo-Struktur"
        }),
    )
    .await;
    assert!(
        text.contains("TABL/DS ZDEMO_STRUKTUR in $TMP angelegt"),
        "{text}"
    );
    let angelegt = attrappe
        .aufzeichnung
        .zu_mit("/sap/bc/adt/ddic/structures", "POST")
        .into_iter()
        .next()
        .expect("kein POST auf die Strukturen");
    assert_eq!(angelegt.pfad, "/sap/bc/adt/ddic/structures");
    assert!(
        angelegt.rumpf.contains("<blue:blueSource"),
        "{}",
        angelegt.rumpf
    );
    assert!(
        angelegt
            .rumpf
            .contains("xmlns:blue=\"http://www.sap.com/wbobj/blue\""),
        "{}",
        angelegt.rumpf
    );
    assert!(
        angelegt.rumpf.contains("adtcore:type=\"TABL/DS\""),
        "{}",
        angelegt.rumpf
    );

    // Schreiben: Sperre am Objekt, Quelle über `/source/main`.
    let neu = "@EndUserText.label : 'Demo-Struktur'\ndefine structure zdemo_struktur {\n  key id   : abap.int4;\n      text : abap.char( 20 );\n      mehr : abap.char( 40 );\n}";
    let text = antwort(
        &server,
        "abap_write",
        json!({ "objectUrl": "/sap/bc/adt/ddic/structures/zdemo_struktur", "source": neu }),
    )
    .await;
    assert!(
        text.contains("Quelltext geschrieben: ZDEMO_STRUKTUR"),
        "{text}"
    );
    assert!(text.contains("Lock freigegeben"), "{text}");

    let sperre = attrappe
        .aufzeichnung
        .zu_mit("/sap/bc/adt/ddic/structures/zdemo_struktur", "POST")
        .into_iter()
        .find(|aufruf| aufruf.feld("_action") == Some("LOCK"))
        .expect("keine Sperre auf der Struktur");
    assert_eq!(sperre.pfad, "/sap/bc/adt/ddic/structures/zdemo_struktur");
    assert!(!sperre.pfad.ends_with("/source/main"), "{}", sperre.pfad);

    let put = attrappe
        .aufzeichnung
        .zu_mit("/sap/bc/adt/ddic/structures/zdemo_struktur", "PUT")
        .pop()
        .expect("kein PUT auf die Struktur");
    assert_eq!(
        put.pfad,
        "/sap/bc/adt/ddic/structures/zdemo_struktur/source/main"
    );
    assert_eq!(put.feld("lockHandle"), Some("LH1"));
    assert_eq!(
        put.content_type.as_deref(),
        Some("text/plain; charset=utf-8")
    );
    assert_eq!(attrappe.unlocks(), 1);
    assert_eq!(attrappe.offene_locks(), 0);
}

// ---------------------------- Pakete anlegen (Paket B, Vorgabe 10)

#[tokio::test]
async fn ein_paket_erbt_komponente_und_schicht_vom_oberpaket() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let text = antwort(
        &server,
        "abap_package_create",
        json!({
            "name": "ZDEMO",
            "superPackage": "ZDEMO_OBEN",
            "description": "Demo & Paket",
            "transport": "DEVK900123"
        }),
    )
    .await;
    assert!(
        text.contains("Paket ZDEMO in ZDEMO_OBEN angelegt"),
        "{text}"
    );
    assert!(text.contains("development"), "{text}");
    assert!(text.contains("/sap/bc/adt/packages/zdemo"), "{text}");
    // Komponente und Schicht kommen aus TDEVC.
    assert!(text.contains("Softwarekomponente HOME"), "{text}");
    assert!(text.contains("Transportschicht ZA4H"), "{text}");
    assert!(text.contains("recordChanges=true"), "{text}");
    assert!(text.contains("Transport: DEVK900123"), "{text}");

    // Erst TDEVC zum Oberpaket lesen …
    let tdevc = attrappe
        .aufzeichnung
        .zu_mit("/sap/bc/adt/datapreview/freestyle", "POST")
        .into_iter()
        .find(|aufruf| aufruf.rumpf.contains("FROM tdevc"))
        .expect("keine TDEVC-Abfrage");
    assert!(
        tdevc.rumpf.contains("devclass = 'ZDEMO_OBEN'"),
        "{}",
        tdevc.rumpf
    );

    // … dann anlegen, mit dem Medientyp der Vorgabe.
    let angelegt = attrappe
        .aufzeichnung
        .zu_mit("/sap/bc/adt/packages", "POST")
        .into_iter()
        .find(|aufruf| aufruf.pfad == "/sap/bc/adt/packages")
        .expect("kein POST auf die Pakete");
    assert_eq!(
        angelegt.content_type.as_deref(),
        Some("application/vnd.sap.adt.packages.v2+xml")
    );
    assert_eq!(
        angelegt.accept.as_deref(),
        Some("application/vnd.sap.adt.packages.v2+xml")
    );
    assert_eq!(angelegt.feld("corrNr"), Some("DEVK900123"));
    assert!(
        angelegt.rumpf.contains("<pak:package"),
        "{}",
        angelegt.rumpf
    );
    assert!(
        angelegt.rumpf.contains("adtcore:type=\"DEVC/K\""),
        "{}",
        angelegt.rumpf
    );
    assert!(
        angelegt
            .rumpf
            .contains("adtcore:description=\"Demo &amp; Paket\""),
        "{}",
        angelegt.rumpf
    );
    assert!(
        angelegt.rumpf.contains("adtcore:responsible=\"DEVELOPER\""),
        "{}",
        angelegt.rumpf
    );
    assert!(
        angelegt
            .rumpf
            .contains("<pak:superPackage adtcore:name=\"ZDEMO_OBEN\"/>"),
        "{}",
        angelegt.rumpf
    );
    assert!(
        angelegt.rumpf.contains("pak:recordChanges=\"true\""),
        "{}",
        angelegt.rumpf
    );
    assert_eq!(
        attrappe.paket_angelegt("ZDEMO").as_deref(),
        Some("DEVK900123")
    );
}

#[tokio::test]
async fn ein_lokales_paket_hat_keine_schicht_und_keinen_auftrag() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let text = antwort(
        &server,
        "abap_package_create",
        json!({
            "name": "$DEMO",
            "superPackage": "$TMP",
            "description": "Demo",
            "transport": "DEVK900123"
        }),
    )
    .await;
    assert!(text.contains("Lokales Paket"), "{text}");
    assert!(text.contains("LOCAL"), "{text}");
    assert!(!text.contains("Transport: DEVK900123"), "{text}");

    let angelegt = attrappe
        .aufzeichnung
        .zu_mit("/sap/bc/adt/packages", "POST")
        .into_iter()
        .next()
        .expect("kein POST auf die Pakete");
    // Ein lokales Paket wird nicht transportiert: kein `corrNr`, keine Schicht,
    // keine Aufzeichnung.
    assert_eq!(angelegt.feld("corrNr"), None);
    assert!(
        angelegt
            .rumpf
            .contains("<pak:softwareComponent pak:name=\"LOCAL\"/>"),
        "{}",
        angelegt.rumpf
    );
    assert!(
        angelegt.rumpf.contains("<pak:transportLayer/>"),
        "{}",
        angelegt.rumpf
    );
    assert!(
        angelegt.rumpf.contains("pak:recordChanges=\"false\""),
        "{}",
        angelegt.rumpf
    );
    // Ohne Transport braucht es auch keine TDEVC-Abfrage.
    assert_eq!(attrappe.aufzeichnung.anzahl("/datapreview"), 0);
}

#[tokio::test]
async fn ein_hauptpaket_nimmt_nur_unterpakete() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let text = antwort(
        &server,
        "abap_package_create",
        json!({
            "name": "ZDEMO_OBEN",
            "superPackage": "ZDEMO",
            "packageType": "main",
            "softwareComponent": "HOME",
            "transportLayer": "ZA4H",
            "description": "Oben"
        }),
    )
    .await;
    assert!(text.contains("(main)"), "{text}");
    assert!(text.contains("nur Unterpakete"), "{text}");
    let angelegt = attrappe
        .aufzeichnung
        .zu_mit("/sap/bc/adt/packages", "POST")
        .into_iter()
        .next()
        .expect("kein POST");
    assert!(
        angelegt.rumpf.contains("pak:packageType=\"main\""),
        "{}",
        angelegt.rumpf
    );
    // Die Aufzeichnung gilt für jedes transportierbare Paket.
    assert!(
        angelegt.rumpf.contains("pak:recordChanges=\"true\""),
        "{}",
        angelegt.rumpf
    );
}

#[tokio::test]
async fn ein_paket_bleibt_im_kundennamensraum_und_prueft_seine_angaben() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    // Ein Standardpaket.
    let fehler = aufruf(
        &server,
        "abap_package_create",
        json!({ "name": "SAPBC", "superPackage": "$TMP", "description": "x" }),
    )
    .await
    .unwrap_err();
    assert!(
        fehler.message.contains("Kundennamensraum") || fehler.message.contains("nicht an"),
        "{}",
        fehler.message
    );

    // Ein Kundenpaket unter einem Standardpaket.
    let fehler = aufruf(
        &server,
        "abap_package_create",
        json!({ "name": "ZDEMO", "superPackage": "SAPBC", "description": "x" }),
    )
    .await
    .unwrap_err();
    assert!(fehler.message.contains("Oberpaket"), "{}", fehler.message);

    // Eine unbekannte Paketart.
    let fehler = aufruf(
        &server,
        "abap_package_create",
        json!({
            "name": "ZDEMO",
            "superPackage": "$TMP",
            "packageType": "transport",
            "description": "x"
        }),
    )
    .await
    .unwrap_err();
    assert!(fehler.message.contains("development"), "{}", fehler.message);

    // Nichts davon ging an SAP.
    assert!(attrappe.aufzeichnung.alle().is_empty());

    // Ein Oberpaket ohne Vorgabe in TDEVC: die Komponente muss kommen, sonst
    // wird nichts angelegt.
    let fehler = aufruf(
        &server,
        "abap_package_create",
        json!({
            "name": "ZDEMO",
            "superPackage": "ZOHNE_VORGABE",
            "description": "x"
        }),
    )
    .await
    .unwrap_err();
    assert!(
        fehler.message.contains("softwareComponent"),
        "{}",
        fehler.message
    );
    assert!(
        fehler.message.contains("nichts angelegt"),
        "{}",
        fehler.message
    );
    assert_eq!(
        attrappe
            .aufzeichnung
            .anzahl_mit("/sap/bc/adt/packages", "POST"),
        0
    );
}

// ---------------------------- Paketwechsel (Paket B, Vorgabe 11)

#[tokio::test]
async fn ein_objekt_wechselt_in_ein_anderes_paket() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let text = antwort(
        &server,
        "abap_change_package",
        json!({
            "name": "ZCL_DEMO",
            "newPackage": "zdemo",
            "transport": "devk900123"
        }),
    )
    .await;
    assert!(
        text.contains("ZCL_DEMO ist von $TMP nach ZDEMO gewechselt"),
        "{text}"
    );
    assert!(text.contains("TADIR bestätigt"), "{text}");
    assert!(text.contains("Transport: DEVK900123"), "{text}");
    assert!(text.contains("Beide Angaben im Entwurf"), "{text}");

    // Alle drei Schritte gingen an den Refactoring-Endpunkt, in einer Sitzung.
    let schritte: Vec<_> = attrappe
        .aufzeichnung
        .zu_mit("/sap/bc/adt/refactorings", "POST");
    assert_eq!(schritte.len(), 3, "{schritte:?}");
    let step = |stelle: usize| schritte[stelle].feld("step").unwrap_or_default();
    assert_eq!(step(0), "evaluate");
    assert_eq!(step(1), "preview");
    assert_eq!(step(2), "execute");
    // Dieselbe Sitzung – der Entwurf gilt nur dort.
    assert_eq!(schritte[0].cookie, schritte[1].cookie);
    assert_eq!(schritte[1].cookie, schritte[2].cookie);
    for schritt in &schritte {
        assert!(schritt.ist_stateful(), "kein stateful Aufruf");
        assert_eq!(schritt.content_type.as_deref(), Some("application/*"));
        assert_eq!(schritt.accept.as_deref(), Some("application/*"));
    }

    // `evaluate` nennt Ausgangspunkt, Relation und Objekt mit altem Paket.
    let bewerten = &schritte[0];
    assert_eq!(
        bewerten.feld("rel"),
        Some("http://www.sap.com/adt/relations/refactoring/changepackage")
    );
    assert_eq!(
        bewerten.feld("uri"),
        Some("/sap/bc/adt/oo/classes/zcl_demo")
    );
    assert!(
        bewerten.rumpf.contains("<generic:genericRefactoring"),
        "{}",
        bewerten.rumpf
    );
    assert!(
        bewerten.rumpf.contains("adtcore:packageName=\"$TMP\""),
        "{}",
        bewerten.rumpf
    );

    // Ziel und Auftrag stehen im Entwurf für `preview` – zweimal das Paket.
    let vorschau = &schritte[1];
    assert_eq!(vorschau.feld("uri"), None);
    // Die Relation verlangt SAP in jedem Schritt.
    for schritt in &schritte {
        assert_eq!(schritt.feld("rel"), bewerten.feld("rel"));
    }
    assert_eq!(vorschau.rumpf.matches("newPackage=\"ZDEMO\"").count(), 2);
    assert!(
        vorschau.rumpf.contains("generic:transport=\"DEVK900123\""),
        "{}",
        vorschau.rumpf
    );
    // `execute` bekommt die Antwort der Vorschau, unverändert.
    assert!(schritte[2].rumpf.contains("newPackage=\"ZDEMO\""));
}

#[tokio::test]
async fn ein_paketwechsel_bleibt_im_kundennamensraum_und_bei_erprobten_arten() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    // Ein SAP-Standardobjekt.
    let fehler = aufruf(
        &server,
        "abap_change_package",
        json!({ "name": "MARA", "newPackage": "ZDEMO" }),
    )
    .await
    .unwrap_err();
    assert!(
        fehler.message.contains("Kundennamensraum"),
        "{}",
        fehler.message
    );

    // Ein Zielpaket im SAP-Standard.
    let fehler = aufruf(
        &server,
        "abap_change_package",
        json!({ "name": "ZCL_DEMO", "newPackage": "SAPBC" }),
    )
    .await
    .unwrap_err();
    assert!(fehler.message.contains("Zielpaket"), "{}", fehler.message);

    // Ein Objekt, das schon dort liegt.
    let fehler = aufruf(
        &server,
        "abap_change_package",
        json!({ "name": "ZCL_DEMO", "newPackage": "$TMP" }),
    )
    .await
    .unwrap_err();
    assert!(
        fehler.message.contains("schon im Paket"),
        "{}",
        fehler.message
    );

    // Kein einziger Refactoring-Schritt ging hinaus (das Auflösen des Objekts
    // liest nur).
    assert_eq!(
        attrappe
            .aufzeichnung
            .anzahl_mit("/sap/bc/adt/refactorings", "POST"),
        0
    );
}

#[tokio::test]
async fn eine_funktionsgruppe_wird_nicht_verschoben() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    // Punkt 11: FUGR geht nicht über ADT, sondern nur über die SE03.
    let fehler = aufruf(
        &server,
        "abap_change_package",
        json!({
            "objectUrl": "/sap/bc/adt/functions/groups/zdemo_fg",
            "newPackage": "ZDEMO"
        }),
    )
    .await
    .unwrap_err();
    assert!(fehler.message.contains("SE03"), "{}", fehler.message);
    assert!(
        fehler.message.contains("nichts geändert"),
        "{}",
        fehler.message
    );
    assert_eq!(
        attrappe
            .aufzeichnung
            .anzahl_mit("/sap/bc/adt/refactorings", "POST"),
        0
    );
}

#[tokio::test]
async fn ein_paketwechsel_ohne_bestaetigung_von_tadir_ist_kein_erfolg() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    // „ZBLOCKIERT“: SAP beantwortet alle drei Schritte mit `200`, TADIR führt
    // das Objekt aber weiter im alten Paket. Das ist kein Erfolg.
    let fehler = aufruf(
        &server,
        "abap_change_package",
        json!({ "name": "ZCL_DEMO", "newPackage": "ZBLOCKIERT" }),
    )
    .await
    .unwrap_err();
    assert!(fehler.message.contains("TADIR"), "{}", fehler.message);
    assert!(
        fehler.message.contains("weiter im Paket"),
        "{}",
        fehler.message
    );
}

// ------------------------- Lokale Unterpakete (Abnahme am echten System, F1)

#[tokio::test]
async fn ein_lokales_unterpaket_traegt_jedes_anlegende_werkzeug() {
    // `$TMP_DEMO` ist ein lokales Paket wie `$TMP`: SAP transportiert es nie.
    // Bis zur Abnahme galt nur `$TMP` selbst als erlaubt, jedes Unterpaket
    // wurde mit „ist nicht erlaubt“ abgelehnt.
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    // 1) Ein Objekt darin anlegen.
    let text = antwort(
        &server,
        "abap_create_object",
        json!({
            "objectType": "CLAS/OC",
            "name": "ZCL_DEMO_LOKAL",
            "parentName": "$TMP_DEMO",
            "description": "Demo"
        }),
    )
    .await;
    assert!(text.contains("ZCL_DEMO_LOKAL"), "{text}");
    let angelegt = attrappe
        .aufzeichnung
        .zu_mit("/sap/bc/adt/oo/classes", "POST")
        .pop()
        .expect("kein POST zum Anlegen");
    assert!(
        angelegt
            .rumpf
            .contains("<adtcore:packageRef adtcore:name=\"$TMP_DEMO\"/>"),
        "{}",
        angelegt.rumpf
    );

    // 2) Eine Nachrichtenklasse darin anlegen.
    let text = antwort(
        &server,
        "abap_messageclass_create",
        json!({ "name": "ZDEMO_QV_MSG", "package": "$TMP_DEMO", "description": "Demo" }),
    )
    .await;
    assert!(text.contains("in $TMP_DEMO angelegt"), "{text}");

    // 3) Ein Paket unter einem lokalen Oberpaket: es erbt dessen Lokalität.
    let text = antwort(
        &server,
        "abap_package_create",
        json!({ "name": "ZDEMO_LOKAL", "superPackage": "$TMP_DEMO", "description": "Demo" }),
    )
    .await;
    assert!(
        text.contains("Paket ZDEMO_LOKAL in $TMP_DEMO angelegt"),
        "{text}"
    );
    assert!(text.contains("Lokales Paket"), "{text}");
    assert_eq!(attrappe.paket_angelegt("ZDEMO_LOKAL").as_deref(), Some(""));

    // 4) Ein Objekt in ein lokales Paket verschieben.
    let text = antwort(
        &server,
        "abap_change_package",
        json!({ "name": "ZCL_DEMO", "newPackage": "$TMP_DEMO" }),
    )
    .await;
    assert!(text.contains("nach $TMP_DEMO gewechselt"), "{text}");
}

// ------------------------------------------- Quelltext aus einer Datei (B4)

/// `abap_write` nimmt statt `source` eine Datei aus dem Arbeitsordner.
#[tokio::test]
async fn write_liest_den_quelltext_aus_einer_datei_im_arbeitsordner() {
    let attrappe = Attrappe::starte().await;
    let ordner = Testordner::neu();
    // CRLF und LF gemischt: geschrieben wird mit genau einem `\r\n`.
    ordner.schreibe("src/zcl_demo.clas.abap", NEUER_QUELLTEXT.as_bytes());
    let server = server_mit_ordner(&attrappe.adresse, ordner.pfad());

    let text = antwort(
        &server,
        "abap_write",
        json!({ "name": "ZCL_DEMO", "sourceFile": "src/zcl_demo.clas.abap" }),
    )
    .await;
    assert!(text.contains("Quelltext geschrieben"), "{text}");

    let put = attrappe
        .aufzeichnung
        .zu_mit("zcl_demo", "PUT")
        .pop()
        .expect("kein PUT");
    let erwartet = NEUER_QUELLTEXT.replace("\r\n", "\n").replace('\n', "\r\n");
    assert_eq!(put.rumpf, erwartet);
    // Gesperrt und wieder freigegeben wie bei `source`.
    assert_eq!(attrappe.unlocks(), 1);
    assert_eq!(attrappe.offene_locks(), 0);
}

/// Genau eins von `source` und `sourceFile` – sonst keine Anfrage.
#[tokio::test]
async fn write_verlangt_genau_eine_quelle() {
    let attrappe = Attrappe::starte().await;
    let ordner = Testordner::neu();
    ordner.schreibe("a.abap", NEUER_QUELLTEXT.as_bytes());
    let server = server_mit_ordner(&attrappe.adresse, ordner.pfad());

    for argumente in [
        json!({ "name": "ZCL_DEMO" }),
        json!({ "name": "ZCL_DEMO", "source": NEUER_QUELLTEXT, "sourceFile": "a.abap" }),
    ] {
        let fehler = aufruf(&server, "abap_write", argumente.clone())
            .await
            .unwrap_err();
        assert!(
            fehler.message.contains("`source`") && fehler.message.contains("sourceFile"),
            "{argumente}: {}",
            fehler.message
        );
    }
    assert!(
        attrappe.aufzeichnung.alle().is_empty(),
        "ohne Quelle darf keine Anfrage hinausgehen"
    );
}

/// Ohne eingetragenen Ordner wird nichts gelesen – mit klarer Meldung.
#[tokio::test]
async fn write_ohne_arbeitsordner_liest_keine_datei() {
    let attrappe = Attrappe::starte().await;
    let ordner = Testordner::neu();
    let datei = ordner.schreibe("a.abap", NEUER_QUELLTEXT.as_bytes());
    // Der Server kennt keinen `source_folder`.
    let server = server(&attrappe.adresse);

    for pfad in ["a.abap".to_string(), datei.to_str().unwrap().to_string()] {
        let fehler = aufruf(
            &server,
            "abap_write",
            json!({ "name": "ZCL_DEMO", "sourceFile": pfad }),
        )
        .await
        .unwrap_err();
        assert!(
            fehler.message.contains("kein Arbeitsordner"),
            "{}",
            fehler.message
        );
        assert!(
            fehler.message.contains("quiver-Fenster"),
            "{}",
            fehler.message
        );
    }
    assert!(attrappe.aufzeichnung.alle().is_empty());
}

/// Ein Symlink nach draußen, `..`, eine zu große Datei und kein UTF-8 werden
/// abgelehnt, bevor eine Anfrage hinausgeht.
#[tokio::test]
async fn write_liest_nichts_ausserhalb_des_arbeitsordners() {
    let attrappe = Attrappe::starte().await;
    let innen = Testordner::neu();
    let aussen = Testordner::neu();
    aussen.schreibe("geheim.abap", NEUER_QUELLTEXT.as_bytes());
    innen.schreibe("gut.abap", NEUER_QUELLTEXT.as_bytes());
    ganz_gross(&innen);
    innen.schreibe("latin1.abap", b"REPORT z. \"Gr\xfc\xdfe\r\n");
    let server = server_mit_ordner(&attrappe.adresse, innen.pfad());

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(
            aussen.pfad().join("geheim.abap"),
            innen.pfad().join("verweis.abap"),
        )
        .unwrap();
    }

    let mut faelle = vec![
        ("../raus.abap".to_string(), "außerhalb"),
        ("gut/../../raus.abap".to_string(), "außerhalb"),
        ("riesig.abap".to_string(), "größer als"),
        ("latin1.abap".to_string(), "kein UTF-8"),
        ("gibtsnicht.abap".to_string(), "lässt sich nicht lesen"),
    ];
    #[cfg(unix)]
    faelle.push(("verweis.abap".to_string(), "außerhalb des Arbeitsordners"));
    // Ein absoluter Pfad außerhalb gilt auf jedem System (unter Windows wäre
    // `faelle` sonst nie verändert und clippy meldet `unused_mut`).
    faelle.push((
        aussen
            .pfad()
            .join("geheim.abap")
            .to_str()
            .unwrap()
            .to_string(),
        "außerhalb des Arbeitsordners",
    ));

    for (pfad, erwartet) in faelle {
        let fehler = aufruf(
            &server,
            "abap_write",
            json!({ "name": "ZCL_DEMO", "sourceFile": pfad }),
        )
        .await
        .unwrap_err();
        assert!(
            fehler.message.contains(erwartet),
            "{pfad}: {}",
            fehler.message
        );
    }
    assert!(
        attrappe.aufzeichnung.alle().is_empty(),
        "eine abgelehnte Datei darf keine Anfrage auslösen"
    );
}

/// Eine Datei über 2 MB entsteht im Testordner.
fn ganz_gross(ordner: &Testordner) {
    let mut inhalt = String::with_capacity(2 * 1024 * 1024 + 1);
    while inhalt.len() <= 2 * 1024 * 1024 {
        inhalt.push_str("REPORT z.\r\n");
    }
    ordner.schreibe("riesig.abap", inhalt.as_bytes());
}

/// `abap_syntax_check` liest die zu prüfende Quelle ebenfalls aus der Datei.
#[tokio::test]
async fn syntaxcheck_liest_den_quelltext_aus_einer_datei() {
    let attrappe = Attrappe::starte().await;
    let ordner = Testordner::neu();
    ordner.schreibe("pruefen.abap", b"REPORT zdemo.\r\ndata(x) = 1.\r\n");
    let server = server_mit_ordner(&attrappe.adresse, ordner.pfad());

    let text = antwort(
        &server,
        "abap_syntax_check",
        json!({ "name": "ZCL_DEMO", "sourceFile": "pruefen.abap" }),
    )
    .await;
    assert!(text.contains("Meldung(en)"), "{text}");

    let post = attrappe
        .aufzeichnung
        .zu_mit("/sap/bc/adt/checkruns", "POST")
        .pop()
        .expect("kein Syntaxcheck");
    let erwartet = BASE64.encode("REPORT zdemo.\r\ndata(x) = 1.\r\n");
    assert!(post.rumpf.contains(&erwartet), "{}", post.rumpf);

    // Beide Quellen zusammen sind ein Widerspruch – ohne Anfrage.
    let vorher = attrappe.aufzeichnung.alle().len();
    let fehler = aufruf(
        &server,
        "abap_syntax_check",
        json!({ "name": "ZCL_DEMO", "source": "REPORT z.", "sourceFile": "pruefen.abap" }),
    )
    .await
    .unwrap_err();
    assert!(fehler.message.contains("genau eins"), "{}", fehler.message);
    assert_eq!(attrappe.aufzeichnung.alle().len(), vorher);
}

// ------------------------------- Runde 3: Funktionsgruppe aktivieren (Punkt 1)

/// Legt eine Funktionsgruppe mit Include und Funktionsbaustein an und schreibt
/// beide Quelltexte. Gibt den Namen der Gruppe zurück.
async fn fugr_mit_teilen_anlegen(server: &AbapServer, include_quelle: &str) {
    let gruppe = "YTK_KI_QV_FG";
    let text = antwort(
        server,
        "abap_create_object",
        json!({
            "objectType": "FUGR/F",
            "name": gruppe,
            "parentName": "$TMP",
            "description": "Testgruppe"
        }),
    )
    .await;
    assert!(text.contains("FUGR/F YTK_KI_QV_FG"), "{text}");

    let text = antwort(
        server,
        "abap_create_object",
        json!({
            "objectType": "FUGR/I",
            "name": "LYTK_KI_QV_FGF01",
            "description": "Ereignis"
        }),
    )
    .await;
    assert!(text.contains("LYTK_KI_QV_FGF01"), "{text}");

    let text = antwort(
        server,
        "abap_create_object",
        json!({
            "objectType": "FUGR/FF",
            "name": "YTK_KI_QV_FM",
            "functionGroup": gruppe,
            "description": "Baustein"
        }),
    )
    .await;
    assert!(text.contains("YTK_KI_QV_FM"), "{text}");

    let text = antwort(
        server,
        "abap_write",
        json!({ "name": "LYTK_KI_QV_FGF01", "source": include_quelle }),
    )
    .await;
    assert!(
        text.contains("Quelltext geschrieben: LYTK_KI_QV_FGF01"),
        "{text}"
    );

    let text = antwort(
        server,
        "abap_write",
        json!({
            "objectUrl": "/sap/bc/adt/functions/groups/ytk_ki_qv_fg/fmodules/ytk_ki_qv_fm",
            "source": "FUNCTION ytk_ki_qv_fm.\n  PERFORM qv_test.\nENDFUNCTION.\n"
        }),
    )
    .await;
    assert!(
        text.contains("Quelltext geschrieben: YTK_KI_QV_FM"),
        "{text}"
    );
}

#[tokio::test]
async fn eine_gruppe_wird_mit_include_und_baustein_aktiviert() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);
    fugr_mit_teilen_anlegen(&server, "INCLUDE lytk_ki_qv_fgf01.\n").await;

    let text = antwort(
        &server,
        "abap_activate",
        json!({ "name": "YTK_KI_QV_FG", "type": "FUGR/F" }),
    )
    .await;
    assert!(text.contains("YTK_KI_QV_FG ist aktiviert"), "{text}");
    assert!(text.contains("mitaktiviert:"), "{text}");
    assert!(text.contains("LYTK_KI_QV_FGF01"), "{text}");
    assert!(text.contains("YTK_KI_QV_FM"), "{text}");
    assert!(!text.contains("weiter inaktiv"), "{text}");

    // Die Inaktiv-Liste wurde gelesen und in **einem** Aufruf aktiviert.
    assert!(
        attrappe
            .aufzeichnung
            .zu_mit("/sap/bc/adt/activation/inactiveobjects", "GET")
            .len()
            >= 2
    );
    let aktivierung = attrappe
        .aufzeichnung
        .zu_mit("/sap/bc/adt/activation", "POST")
        .into_iter()
        .find(|aufruf| aufruf.rumpf.contains("/functions/groups/"))
        .expect("keine Aktivierung der Gruppe");
    assert!(
        aktivierung
            .rumpf
            .contains("adtcore:uri=\"/sap/bc/adt/functions/groups/ytk_ki_qv_fg\""),
        "{}",
        aktivierung.rumpf
    );
    assert!(
        aktivierung.rumpf.contains("/includes/lytk_ki_qv_fgf01"),
        "{}",
        aktivierung.rumpf
    );
    assert!(
        aktivierung.rumpf.contains("/fmodules/ytk_ki_qv_fm"),
        "{}",
        aktivierung.rumpf
    );
    assert!(
        aktivierung
            .rumpf
            .contains("/sap/bc/adt/functions/groups/ytk_ki_qv_fg/source/main"),
        "{}",
        aktivierung.rumpf
    );

    // Nach dem Aufruf hält Quiver keine SAP-Sperre mehr.
    assert_eq!(attrappe.sap_sperren(), 0);
    assert_eq!(attrappe.offene_locks(), 0);
}

#[tokio::test]
async fn bleibt_ein_teil_inaktiv_ist_das_ein_fehler() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);
    fugr_mit_teilen_anlegen(&server, "INCLUDE lytk_ki_qv_fgf01.\nSYNTAXFEHLER.\n").await;

    let fehler = aufruf(
        &server,
        "abap_activate",
        json!({ "name": "YTK_KI_QV_FG", "type": "FUGR/F" }),
    )
    .await
    .unwrap_err();
    assert!(
        fehler.message.contains("weiter inaktiv"),
        "{}",
        fehler.message
    );
    assert!(
        fehler.message.contains("LYTK_KI_QV_FGF01"),
        "{}",
        fehler.message
    );
    assert!(
        fehler.message.contains("SYNTAXFEHLER"),
        "{}",
        fehler.message
    );
    assert!(
        !fehler.message.contains("ist aktiviert"),
        "{}",
        fehler.message
    );
}

#[tokio::test]
async fn fremde_inaktive_teile_werden_genannt_nicht_aktiviert() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);
    fugr_mit_teilen_anlegen(&server, "INCLUDE lytk_ki_qv_fgf01.\n").await;
    attrappe.fremder_inaktiver_teil("LFILE01", "FUGR/I", "YTK_KI_QV_FG", "ANDERER");

    let text = antwort(
        &server,
        "abap_activate",
        json!({ "name": "YTK_KI_QV_FG", "type": "FUGR/F" }),
    )
    .await;
    assert!(text.contains("YTK_KI_QV_FG ist aktiviert"), "{text}");
    assert!(text.contains("LFILE01"), "{text}");
    assert!(text.contains("nicht aktiviert"), "{text}");

    let aktivierung = attrappe
        .aufzeichnung
        .zu_mit("/sap/bc/adt/activation", "POST")
        .into_iter()
        .find(|aufruf| aufruf.rumpf.contains("/functions/groups/"))
        .expect("keine Aktivierung der Gruppe");
    assert!(
        !aktivierung.rumpf.contains("lfile01"),
        "{}",
        aktivierung.rumpf
    );
}

#[tokio::test]
async fn ohne_inaktiv_dienst_hilft_dwinactiv() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);
    fugr_mit_teilen_anlegen(&server, "INCLUDE lytk_ki_qv_fgf01.\n").await;
    attrappe.ohne_inaktivdienst();

    let text = antwort(
        &server,
        "abap_activate",
        json!({ "name": "YTK_KI_QV_FG", "type": "FUGR/F" }),
    )
    .await;
    assert!(text.contains("YTK_KI_QV_FG ist aktiviert"), "{text}");
    assert!(text.contains("mitaktiviert:"), "{text}");
    assert!(text.contains("LYTK_KI_QV_FGF01"), "{text}");
    assert!(text.contains("YTK_KI_QV_FM"), "{text}");
    assert!(
        attrappe
            .aufzeichnung
            .zu_mit("/datapreview/freestyle", "POST")
            .iter()
            .any(|aufruf| aufruf.rumpf.to_ascii_lowercase().contains("dwinactiv")),
        "DWINACTIV wurde nicht gefragt"
    );
}

// ----------------------------- Runde 3: Schreibsitzung schließen (Punkt 2)

#[tokio::test]
async fn nach_loeschen_und_neu_anlegen_laesst_sich_ein_include_anlegen() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    antwort(
        &server,
        "abap_create_object",
        json!({
            "objectType": "FUGR/F",
            "name": "YTK_KI_QV_FG",
            "parentName": "$TMP",
            "description": "Gruppe"
        }),
    )
    .await;
    let text = antwort(
        &server,
        "abap_delete",
        json!({ "name": "YTK_KI_QV_FG", "type": "FUGR/F" }),
    )
    .await;
    assert!(text.contains("ist gelöscht"), "{text}");

    antwort(
        &server,
        "abap_create_object",
        json!({
            "objectType": "FUGR/F",
            "name": "YTK_KI_QV_FG",
            "parentName": "$TMP",
            "description": "Gruppe"
        }),
    )
    .await;
    let text = antwort(
        &server,
        "abap_create_object",
        json!({
            "objectType": "FUGR/I",
            "name": "LYTK_KI_QV_FGF01",
            "description": "Include"
        }),
    )
    .await;
    assert!(text.contains("LYTK_KI_QV_FGF01"), "{text}");
    assert_eq!(attrappe.sap_sperren(), 0);
}

#[tokio::test]
async fn nach_jedem_schreibaufruf_haelt_quiver_keine_sap_sperre() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    antwort(
        &server,
        "abap_create_object",
        json!({
            "objectType": "FUGR/F",
            "name": "YTK_KI_QV_FG2",
            "parentName": "$TMP",
            "description": "Gruppe"
        }),
    )
    .await;
    assert_eq!(attrappe.sap_sperren(), 0, "nach dem Anlegen");

    antwort(
        &server,
        "abap_create_object",
        json!({
            "objectType": "FUGR/I",
            "name": "LYTK_KI_QV_FG2F01",
            "description": "Include"
        }),
    )
    .await;
    antwort(
        &server,
        "abap_write",
        json!({ "name": "LYTK_KI_QV_FG2F01", "source": "INCLUDE lytk_ki_qv_fg2dat.\n" }),
    )
    .await;
    assert_eq!(attrappe.sap_sperren(), 0, "nach dem Schreiben");
    assert_eq!(attrappe.offene_locks(), 0, "nach dem Schreiben");

    let text = antwort(
        &server,
        "abap_activate",
        json!({ "name": "YTK_KI_QV_FG2", "type": "FUGR/F" }),
    )
    .await;
    assert!(text.contains("ist aktiviert"), "{text}");
    assert_eq!(attrappe.sap_sperren(), 0, "nach dem Aktivieren");

    antwort(
        &server,
        "abap_delete",
        json!({ "name": "YTK_KI_QV_FG2", "type": "FUGR/F" }),
    )
    .await;
    assert_eq!(attrappe.sap_sperren(), 0, "nach dem Löschen");
    assert_eq!(attrappe.offene_locks(), 0);
}

#[tokio::test]
async fn mit_offenem_handle_bleibt_die_sitzung_bis_zum_letzten_unlock() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let erst = antwort(&server, "abap_lock", json!({ "name": "ZCL_DEMO" })).await;
    let handle1 = erst
        .lines()
        .find_map(|zeile| zeile.strip_prefix("Lock-Handle: "))
        .expect("kein Handle")
        .trim()
        .to_string();
    let sperre = attrappe
        .aufzeichnung
        .zu_mit("zcl_demo", "POST")
        .into_iter()
        .find(|aufruf| aufruf.feld("_action") == Some("LOCK"))
        .expect("keine Sperre");
    let cookie = sperre.cookie.clone().unwrap_or_default();

    let zweit = antwort(&server, "abap_lock", json!({ "name": "ZREPORT" })).await;
    let handle2 = zweit
        .lines()
        .find_map(|zeile| zeile.strip_prefix("Lock-Handle: "))
        .expect("kein Handle")
        .trim()
        .to_string();
    let beendet = |cookie: &str| {
        attrappe.aufzeichnung.alle().iter().any(|aufruf| {
            aufruf.cookie.as_deref() == Some(cookie)
                && aufruf.sessiontype.as_deref() == Some("stateless")
        })
    };
    assert!(
        !beendet(&cookie),
        "die Sitzung mit offenem Handle wurde beendet"
    );

    antwort(
        &server,
        "abap_unlock",
        json!({ "name": "ZREPORT", "lockHandle": handle2 }),
    )
    .await;
    assert!(
        !beendet(&cookie),
        "die Sitzung ging trotz offenem zweitem Handle zu"
    );

    antwort(
        &server,
        "abap_unlock",
        json!({ "name": "ZCL_DEMO", "lockHandle": handle1 }),
    )
    .await;
    assert!(
        beendet(&cookie),
        "die Sitzung wurde nach dem letzten Unlock nicht beendet"
    );
    assert_eq!(attrappe.offene_locks(), 0);
}

#[tokio::test]
async fn eine_abgelaufene_sitzung_wird_vor_dem_verwerfen_beendet() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    // Eine Sperre des Agenten hält die Sitzung offen.
    antwort(&server, "abap_lock", json!({ "name": "ZCL_DEMO" })).await;
    let sperre = attrappe
        .aufzeichnung
        .zu_mit("zcl_demo", "POST")
        .into_iter()
        .find(|aufruf| aufruf.feld("_action") == Some("LOCK"))
        .expect("keine Sperre");
    let alte_sitzung = sperre.cookie.clone().unwrap_or_default();

    // Die Sitzung läuft ab; der nächste Schreibaufruf erkennt das.
    attrappe.sitzung_ablaufen();
    let fehler = aufruf(
        &server,
        "abap_write",
        json!({ "name": "ZCL_DEMO", "source": NEUER_QUELLTEXT }),
    )
    .await
    .unwrap_err();
    assert!(fehler.message.contains("abgelaufen"), "{}", fehler.message);

    // Die abgelaufene Sitzung wird beendet, nicht nur verworfen: ein
    // `stateless`-Abschluss geht mit dem alten Keks hinaus.
    let mut beendet = false;
    for _ in 0..100 {
        beendet = attrappe.aufzeichnung.alle().iter().any(|aufruf| {
            aufruf.cookie.as_deref() == Some(alte_sitzung.as_str())
                && aufruf.sessiontype.as_deref() == Some("stateless")
        });
        if beendet {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert!(beendet, "die abgelaufene Sitzung wurde nicht beendet");
}

#[tokio::test]
async fn zwei_gleichzeitige_schreibaufrufe_laufen_nacheinander() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let (erste, zweite) = tokio::join!(
        aufruf(
            &server,
            "abap_write",
            json!({ "name": "ZCL_DEMO", "source": NEUER_QUELLTEXT }),
        ),
        aufruf(
            &server,
            "abap_write",
            json!({ "name": "ZCL_DEMO", "source": NEUER_QUELLTEXT }),
        ),
    );
    // Beide Aufrufe sperren dasselbe Objekt: liefen sie parallel, würde der
    // zweite an der Sperre des ersten scheitern. Nacheinander gehen beide durch.
    let erste = erste.expect("erster Schreibaufruf");
    let zweite = zweite.expect("zweiter Schreibaufruf");
    assert!(text(erste).contains("Quelltext geschrieben"));
    assert!(text(zweite).contains("Quelltext geschrieben"));
    assert_eq!(attrappe.aufzeichnung.anzahl_mit("zcl_demo", "PUT"), 2);
    assert_eq!(attrappe.offene_locks(), 0);
}

// ------------------------------ Runde 3: SAPL-Namen (Punkt 3)

#[tokio::test]
async fn das_rahmenprogramm_einer_gruppe_wird_ueber_seinen_namen_gelesen() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    let ueber_namen = antwort(&server, "abap_read", json!({ "name": "SAPLZDEMO_FG" })).await;
    let ueber_url = antwort(
        &server,
        "abap_read",
        json!({ "objectUrl": "/sap/bc/adt/functions/groups/zdemo_fg" }),
    )
    .await;
    assert!(
        ueber_namen.contains("INCLUDE lzdemo_fgf01."),
        "{ueber_namen}"
    );
    assert!(ueber_url.contains("INCLUDE lzdemo_fgf01."), "{ueber_url}");

    // Der Quelltext wurde als Klartext geholt, nicht mit einem XML-Accept.
    for aufruf in attrappe
        .aufzeichnung
        .zu_mit("/sap/bc/adt/functions/groups/zdemo_fg/source/main", "GET")
    {
        let annahme = aufruf.annahme().unwrap_or_default();
        assert!(
            annahme.contains("text/plain") || annahme == "*/*",
            "Accept war {annahme}"
        );
    }
}

// ----------------------------- Runde 3: Paket mit Inhalt (Punkt 5)

#[tokio::test]
async fn ein_paket_mit_inhalt_wird_nicht_geloescht() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    antwort(
        &server,
        "abap_package_create",
        json!({
            "name": "$YTK_KI_QV_PKG",
            "superPackage": "$TMP",
            "description": "Paket"
        }),
    )
    .await;
    let text = antwort(
        &server,
        "abap_change_package",
        json!({ "name": "ZCL_DEMO", "newPackage": "$YTK_KI_QV_PKG" }),
    )
    .await;
    assert!(
        text.contains("TADIR bestätigt: DEVCLASS = $YTK_KI_QV_PKG"),
        "{text}"
    );

    let fehler = aufruf(
        &server,
        "abap_delete",
        json!({ "name": "$YTK_KI_QV_PKG", "type": "DEVC/K" }),
    )
    .await
    .unwrap_err();
    assert!(
        fehler.message.contains("enthält Objekte"),
        "{}",
        fehler.message
    );
    assert!(!attrappe.ist_geloescht("$YTK_KI_QV_PKG"));
}

// ----------------------- Runde 3: frischer Funktionsbaustein (Punkt 9)

#[tokio::test]
async fn ein_frischer_funktionsbaustein_laesst_sich_ohne_allow_shrink_schreiben() {
    let attrappe = Attrappe::starte().await;
    let server = server(&attrappe.adresse);

    antwort(
        &server,
        "abap_create_object",
        json!({
            "objectType": "FUGR/FF",
            "name": "YTK_KI_QV_FM2",
            "functionGroup": "zdemo_fg",
            "description": "Baustein"
        }),
    )
    .await;
    let text = antwort(
        &server,
        "abap_write",
        json!({
            "objectUrl": "/sap/bc/adt/functions/groups/zdemo_fg/fmodules/ytk_ki_qv_fm2",
            "source": "FUNCTION ytk_ki_qv_fm2.\n  PERFORM qv_test.\nENDFUNCTION.\n"
        }),
    )
    .await;
    assert!(
        text.contains("Quelltext geschrieben: YTK_KI_QV_FM2"),
        "{text}"
    );
}
