// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Die Dataverse-Attrappe: ein kleines axum-Programm, das die benutzten
//! Endpunkte einer Organisation beantwortet und jeden Aufruf mitschreibt.
//!
//! Kein Test spricht je mit einem echten Dynamics 365. Die Attrappe ist
//! **streng**:
//!
//! - unbekannte Pfade → `404` mit einer Dataverse-Fehlermeldung
//!   (`{"error":{"code","message"}}`),
//! - ein falscher `Authorization`-Kopf → `401`,
//! - `$top` über 100 → `400`,
//! - ein Lookup mit Hochkommas (`_…_value eq '<guid>'`) → `400`, wie bei Dataverse,
//! - Antworten haben die Form der echten API (`{"value":[…]}` und je Wert ein
//!   `…@OData.Community.Display.V1.FormattedValue`).
//!
//! Sie kann außerdem `429` mit `Retry-After` melden und einen `401` erzwingen,
//! damit die Erneuerung des Tokens prüfbar ist. Alle Namen, Ids und Token sind
//! erfunden.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use axum::body::Bytes;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Router;
use serde_json::{json, Value};

/// Der Pfad der Web API vor jedem Endpunkt.
pub const API: &str = "/api/data/v9.2";

/// Das Token, das die Attrappe annimmt. Kein echtes Geheimnis.
pub const TOKEN: &str = "token-attrappe-4711";
/// Ein zweites Token: es gilt erst, nachdem der Client es geholt hat.
pub const TOKEN_NEU: &str = "token-attrappe-4712";

/// Der angemeldete Benutzer.
pub const BENUTZER_ID: &str = "11111111-2222-3333-4444-555555555555";
pub const BENUTZER: &str = "Patrick Weppelmann";
pub const MAIL: &str = "patrick@example.test";
/// Die Organisation der Attrappe.
pub const ORGANISATION: &str = "33333333-4444-5555-6666-777777777777";

/// Der eine Kunde der Attrappe.
pub const KUNDE: &str = "9d5f0b0a-1111-2222-3333-444455556666";
pub const KUNDE_NAME: &str = "Contoso GmbH";
/// Eine Verkaufschance.
pub const CHANCE: &str = "22222222-3333-4444-5555-666666666666";
pub const CHANCE_NAME: &str = "Neue Anlage Contoso";
/// Ein Lead.
pub const LEAD: &str = "44444444-5555-6666-7777-888888888888";
pub const LEAD_NAME: &str = "Anna Muster";

/// Ein Aufruf, den die Attrappe gesehen hat.
#[derive(Debug, Clone)]
pub struct Aufruf {
    /// Pfad ohne die Web-API, z. B. `accounts`.
    pub pfad: String,
    pub methode: String,
    /// Abfrageparameter (Wert dekodiert).
    pub abfrage: BTreeMap<String, String>,
    pub rumpf: String,
    /// Der `Authorization`-Kopf.
    pub anmeldung: Option<String>,
    /// Der `Prefer`-Kopf.
    pub prefer: Option<String>,
    /// Der `OData-Version`-Kopf.
    pub odata: Option<String>,
}

impl Aufruf {
    /// Der Wert eines Abfrageparameters.
    pub fn feld(&self, name: &str) -> Option<&str> {
        self.abfrage.get(name).map(String::as_str)
    }

    /// Der Rumpf als JSON.
    pub fn json(&self) -> Value {
        serde_json::from_str(&self.rumpf).unwrap_or(Value::Null)
    }
}

/// Was die Attrappe aufgezeichnet hat.
#[derive(Default)]
pub struct Aufzeichnung {
    aufrufe: Mutex<Vec<Aufruf>>,
}

fn griff<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|gift| gift.into_inner())
}

impl Aufzeichnung {
    pub fn alle(&self) -> Vec<Aufruf> {
        griff(&self.aufrufe).clone()
    }

    /// Alle Aufrufe, deren Pfad `teil` enthält (Groß-/Kleinschreibung egal).
    pub fn zu(&self, teil: &str) -> Vec<Aufruf> {
        let teil = teil.to_lowercase();
        self.alle()
            .into_iter()
            .filter(|aufruf| aufruf.pfad.to_lowercase().contains(&teil))
            .collect()
    }

    pub fn anzahl(&self, teil: &str) -> usize {
        self.zu(teil).len()
    }

    pub fn erster(&self, teil: &str) -> Option<Aufruf> {
        self.zu(teil).into_iter().next()
    }

    pub fn letzter(&self) -> Option<Aufruf> {
        self.alle().pop()
    }

    fn merken(&self, aufruf: Aufruf) {
        griff(&self.aufrufe).push(aufruf);
    }
}

/// Der veränderliche Teil der Attrappe.
#[derive(Default)]
struct Zustand {
    aufzeichnung: Arc<Aufzeichnung>,
    /// Welches Token gilt (Standard: [`TOKEN`]).
    token: Mutex<String>,
    /// So viele der nächsten Aufrufe werden mit `429` abgelehnt.
    zu_viele: AtomicUsize,
}

/// Eine laufende Attrappe.
pub struct Attrappe {
    /// `http://127.0.0.1:<port>` – ohne Schrägstrich am Ende.
    pub adresse: String,
    pub aufzeichnung: Arc<Aufzeichnung>,
    zustand: Arc<Zustand>,
    ende: tokio::task::JoinHandle<()>,
}

impl Drop for Attrappe {
    fn drop(&mut self) {
        self.ende.abort();
    }
}

impl Attrappe {
    /// Die Attrappe auf einem freien Port starten.
    pub async fn starte() -> Attrappe {
        let aufzeichnung = Arc::new(Aufzeichnung::default());
        let zustand = Arc::new(Zustand {
            aufzeichnung: aufzeichnung.clone(),
            token: Mutex::new(TOKEN.to_string()),
            zu_viele: AtomicUsize::new(0),
        });

        let app = Router::new()
            .fallback(bearbeiten)
            .with_state(zustand.clone());
        let hoerer =
            tokio::net::TcpListener::bind(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0))
                .await
                .expect("kein freier Port");
        let adresse = hoerer.local_addr().unwrap();
        let ende = tokio::spawn(async move {
            let _ = axum::serve(hoerer, app).await;
        });

        Attrappe {
            adresse: format!("http://127.0.0.1:{}", adresse.port()),
            aufzeichnung,
            zustand,
            ende,
        }
    }

    /// Die Web-API-Adresse der Attrappe.
    pub fn api(&self) -> String {
        format!("{}{API}", self.adresse)
    }

    /// Nur [`TOKEN_NEU`] gilt: der Client muss sein Token erneuern.
    pub fn nur_neues_token(&self) {
        *griff(&self.zustand.token) = TOKEN_NEU.to_string();
    }

    /// So viele der nächsten Aufrufe mit `429` und `Retry-After: 0` ablehnen.
    pub fn zu_viele_anfragen(&self, anzahl: usize) {
        self.zustand.zu_viele.store(anzahl, Ordering::SeqCst);
    }
}

/// Ein Dataverse-Fehler im Format der echten API.
fn fehler(status: StatusCode, code: &str, meldung: &str) -> Response {
    (
        status,
        axum::Json(json!({ "error": { "code": code, "message": meldung } })),
    )
        .into_response()
}

/// Ein JSON-Erfolg.
fn ok(wert: Value) -> Response {
    (StatusCode::OK, axum::Json(wert)).into_response()
}

/// Die Abfrageparameter aus der Adresse (mit `+` und Prozentzeichen).
fn abfrage_lesen(roh: Option<&str>) -> BTreeMap<String, String> {
    let Some(roh) = roh else {
        return BTreeMap::new();
    };
    url::form_urlencoded::parse(roh.as_bytes())
        .map(|(schluessel, wert)| (schluessel.to_string(), wert.to_string()))
        .collect()
}

fn kopf(kopfzeilen: &HeaderMap, name: &str) -> Option<String> {
    kopfzeilen
        .get(name)
        .and_then(|wert| wert.to_str().ok())
        .map(str::to_string)
}

/// Der eine Handler: Pfad ansehen, prüfen, antworten, mitschreiben.
async fn bearbeiten(State(zustand): State<Arc<Zustand>>, anfrage: Request) -> Response {
    let (teile, rumpf) = anfrage.into_parts();
    let pfad_voll = teile.uri.path().to_string();
    let pfad = pfad_voll
        .strip_prefix(API)
        .unwrap_or(&pfad_voll)
        .trim_start_matches('/')
        .to_string();
    let abfrage = abfrage_lesen(teile.uri.query());
    let rumpf: Bytes = axum::body::to_bytes(rumpf, 64 * 1024)
        .await
        .unwrap_or_default();
    let rumpf = String::from_utf8_lossy(&rumpf).to_string();

    zustand.aufzeichnung.merken(Aufruf {
        pfad: pfad.clone(),
        methode: teile.method.as_str().to_string(),
        abfrage: abfrage.clone(),
        rumpf: rumpf.clone(),
        anmeldung: kopf(&teile.headers, "authorization"),
        prefer: kopf(&teile.headers, "prefer"),
        odata: kopf(&teile.headers, "odata-version"),
    });

    // 1. Anmeldung.
    let erwartet = format!("Bearer {}", griff(&zustand.token).clone());
    if kopf(&teile.headers, "authorization").as_deref() != Some(erwartet.as_str()) {
        return fehler(
            StatusCode::UNAUTHORIZED,
            "0x80072560",
            "The user is not a member of the organization.",
        );
    }

    // 2. Schutzgrenze (nur wenn der Test sie will).
    let offen = zustand.zu_viele.load(Ordering::SeqCst);
    if offen > 0 {
        zustand.zu_viele.store(offen - 1, Ordering::SeqCst);
        return (
            StatusCode::TOO_MANY_REQUESTS,
            [("retry-after", "0")],
            axum::Json(
                json!({ "error": { "code": "0x80072322", "message": "Zu viele Anfragen." } }),
            ),
        )
            .into_response();
    }

    // 3. Der Endpunkt.
    let methode = teile.method.clone();
    if methode == Method::POST {
        return anlegen(&pfad, &rumpf);
    }
    if methode != Method::GET {
        return fehler(
            StatusCode::METHOD_NOT_ALLOWED,
            "0x80040203",
            "Diese Methode kennt die Attrappe nicht.",
        );
    }

    if let Some(grenze) = abfrage.get("$top") {
        if grenze.parse::<u32>().unwrap_or(0) > 100 {
            return fehler(
                StatusCode::BAD_REQUEST,
                "0x80060888",
                "$top darf höchstens 100 sein.",
            );
        }
    }

    // Wie das echte Dataverse: ein Lookup ist eine Guid, kein Text.
    if let Some(filter) = abfrage.get("$filter") {
        if filter.contains("_value eq '") {
            return fehler(
                StatusCode::BAD_REQUEST,
                "0x80060888",
                "A binary operator with incompatible types was detected. Found operand types \
                 'Edm.Guid' and 'Edm.String' for operator kind 'Equal'.",
            );
        }
    }

    match pfad.as_str() {
        "WhoAmI" => ok(json!({
            "BusinessUnitId": "55555555-6666-7777-8888-999999999999",
            "UserId": BENUTZER_ID,
            "OrganizationId": ORGANISATION
        })),
        "accounts" => ok(json!({ "value": kunden(&abfrage) })),
        "contacts" => ok(json!({ "value": kontakte(&abfrage) })),
        "opportunities" => ok(json!({ "value": chancen() })),
        "leads" => ok(json!({ "value": leads(&abfrage) })),
        "activitypointers" => ok(json!({ "value": verlauf() })),
        sonst => einzeln(sonst),
    }
}

/// Ein einzelner Datensatz über seine Id.
fn einzeln(pfad: &str) -> Response {
    let (tabelle, roh) = match pfad.split_once('(') {
        Some((tabelle, rest)) => (tabelle, rest.trim_end_matches(')')),
        None => {
            return fehler(
                StatusCode::NOT_FOUND,
                "0x80060888",
                &format!("Die Attrappe kennt „{pfad}“ nicht."),
            )
        }
    };

    match (tabelle, roh) {
        ("systemusers", BENUTZER_ID) => ok(json!({
            "systemuserid": BENUTZER_ID,
            "fullname": BENUTZER,
            "domainname": MAIL,
            "internalemailaddress": MAIL
        })),
        ("accounts", KUNDE) => ok(kunde_datensatz()),
        ("opportunities", CHANCE) => ok(chance_datensatz()),
        _ => fehler(
            StatusCode::NOT_FOUND,
            "0x80040217",
            "Der Datensatz wurde nicht gefunden.",
        ),
    }
}

/// Ein neuer Datensatz (`POST`).
fn anlegen(pfad: &str, rumpf: &str) -> Response {
    let wert: Value = serde_json::from_str(rumpf).unwrap_or(Value::Null);
    match pfad {
        "annotations" => (
            StatusCode::CREATED,
            axum::Json(json!({
                "annotationid": "66666666-7777-8888-9999-aaaaaaaaaaaa",
                "subject": wert.get("subject").cloned().unwrap_or(Value::Null),
                "notetext": wert.get("notetext").cloned().unwrap_or(Value::Null),
            })),
        )
            .into_response(),
        "tasks" => (
            StatusCode::CREATED,
            axum::Json(json!({
                "activityid": "77777777-8888-9999-aaaa-bbbbbbbbbbbb",
                "subject": wert.get("subject").cloned().unwrap_or(Value::Null),
            })),
        )
            .into_response(),
        _ => fehler(
            StatusCode::NOT_FOUND,
            "0x80060888",
            &format!("Anlegen in „{pfad}“ kennt die Attrappe nicht."),
        ),
    }
}

/// Der Kunde als Datensatz der Liste.
fn kunde_datensatz() -> Value {
    json!({
        "accountid": KUNDE,
        "name": KUNDE_NAME,
        "accountnumber": "K-1001",
        "telephone1": "+49 89 1234",
        "websiteurl": "https://contoso.test",
        "address1_city": "München",
        "modifiedon": "2026-11-01T09:00:00Z"
    })
}

/// Die Verkaufschance als Datensatz der Liste.
fn chance_datensatz() -> Value {
    json!({
        "opportunityid": CHANCE,
        "name": CHANCE_NAME,
        "_customerid_value": KUNDE,
        "_customerid_value@OData.Community.Display.V1.FormattedValue": KUNDE_NAME,
        "estimatedvalue": 12500.0,
        "estimatedvalue@OData.Community.Display.V1.FormattedValue": "12.500,00 €",
        "estimatedclosedate": "2026-12-31T23:59:00Z",
        "estimatedclosedate@OData.Community.Display.V1.FormattedValue": "31.12.2026",
        "stepname": "Vorschlag",
        "statecode": 0,
        "statecode@OData.Community.Display.V1.FormattedValue": "Offen"
    })
}

/// Ein Konto aus der Liste – gefiltert wie das echte Dataverse.
fn kunden(abfrage: &BTreeMap<String, String>) -> Vec<Value> {
    let filter = abfrage.get("$filter").cloned().unwrap_or_default();
    let passt = match suche_im_filter(&filter, "name") {
        Some(suche) => KUNDE_NAME.to_lowercase().contains(&suche.to_lowercase()),
        None => true,
    };
    if passt {
        vec![kunde_datensatz()]
    } else {
        Vec::new()
    }
}

/// `contains(name,'X')` → `X` (Hochkommas im Text bleiben erhalten).
fn suche_im_filter(filter: &str, feld: &str) -> Option<String> {
    let muster = format!("contains({feld},'");
    let start = filter.find(&muster)? + muster.len();
    let mut ergebnis = String::new();
    let mut zeichen = filter[start..].chars().peekable();
    while let Some(buchstabe) = zeichen.next() {
        if buchstabe == '\'' {
            if zeichen.peek() == Some(&'\'') {
                zeichen.next();
                ergebnis.push('\'');
                continue;
            }
            return Some(ergebnis);
        }
        ergebnis.push(buchstabe);
    }
    None
}

fn kontakte(abfrage: &BTreeMap<String, String>) -> Vec<Value> {
    let filter = abfrage.get("$filter").cloned().unwrap_or_default();
    // Nur der Kunde der Attrappe hat Kontakte.
    if filter.contains(&format!("_parentcustomerid_value eq {KUNDE}")) || filter.is_empty() {
        vec![json!({
            "contactid": "88888888-9999-aaaa-bbbb-cccccccccccc",
            "fullname": "Anna Muster",
            "jobtitle": "Einkauf",
            "emailaddress1": "anna@contoso.test",
            "telephone1": "+49 89 555",
            "_parentcustomerid_value": KUNDE,
            "_parentcustomerid_value@OData.Community.Display.V1.FormattedValue": KUNDE_NAME
        })]
    } else {
        Vec::new()
    }
}

/// Die eine Verkaufschance – offen (die Attrappe filtert nicht nach Status).
fn chancen() -> Vec<Value> {
    vec![chance_datensatz()]
}

fn leads(abfrage: &BTreeMap<String, String>) -> Vec<Value> {
    let filter = abfrage.get("$filter").cloned().unwrap_or_default();
    let passt = match suche_im_filter(&filter, "fullname") {
        Some(suche) => LEAD_NAME.to_lowercase().contains(&suche.to_lowercase()),
        None => true,
    };
    if passt {
        vec![json!({
            "leadid": LEAD,
            "fullname": LEAD_NAME,
            "companyname": "Nordwind AG",
            "jobtitle": "IT-Leitung",
            "emailaddress1": "anna@nordwind.test",
            "telephone1": "+49 40 777",
            "statuscode": 1,
            "statuscode@OData.Community.Display.V1.FormattedValue": "Neu"
        })]
    } else {
        Vec::new()
    }
}

fn verlauf() -> Vec<Value> {
    vec![
        json!({
            "activityid": "99999999-aaaa-bbbb-cccc-dddddddddddd",
            "subject": "Anruf zur Anlage",
            "activitytypecode": 4210,
            "activitytypecode@OData.Community.Display.V1.FormattedValue": "Telefonanruf",
            "createdon": "2026-11-02T08:30:00Z",
            "createdon@OData.Community.Display.V1.FormattedValue": "02.11.2026 09:30",
            "statecode": 1,
            "statecode@OData.Community.Display.V1.FormattedValue": "Abgeschlossen",
            "_regardingobjectid_value": KUNDE,
            "_regardingobjectid_value@OData.Community.Display.V1.FormattedValue": KUNDE_NAME
        }),
        json!({
            "activityid": "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee",
            "subject": "Angebot senden",
            "activitytypecode": 4212,
            "activitytypecode@OData.Community.Display.V1.FormattedValue": "Aufgabe",
            "scheduledend": "2026-12-01T23:59:00Z",
            "scheduledend@OData.Community.Display.V1.FormattedValue": "01.12.2026",
            "statecode": 0,
            "statecode@OData.Community.Display.V1.FormattedValue": "Offen",
            "_regardingobjectid_value": KUNDE,
            "_regardingobjectid_value@OData.Community.Display.V1.FormattedValue": KUNDE_NAME
        }),
    ]
}
