// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Die ADT-Attrappe (SPEC §7): ein kleines axum-Programm, das die benutzten
//! Endpunkte beantwortet und jeden Aufruf mitschreibt.
//!
//! Kein Test spricht je mit einem echten SAP-System. Die Attrappe prüft die
//! Anmeldung (HTTP Basic), verlangt ein Cookie und ein CSRF-Token – genau wie
//! ein echter ADT-Server – und kann das Token auf Wunsch entwerten, damit der
//! Wiederholungsweg (`403 Required` → neues Token → einmal wiederholen)
//! geprüft werden kann. Das Passwort ist erfunden.
//!
//! Für Teil 2 kommt die Sitzung dazu: **jeder** Token-Abruf legt eine eigene
//! Sitzung an (eigener Keks, eigenes Token). Gesperrt, geschrieben und
//! entsperrt wird nur mit dem Keks der Sitzung, die gesperrt hat – eine andere
//! Sitzung bekommt `423`. Auf Wunsch scheitert ein `PUT` mit `500`, oder die
//! nächste stateful Anfrage meldet „Session timed out“.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::Router;

/// Benutzer, den die Attrappe erwartet. Kein echtes Konto.
pub const BENUTZER: &str = "DEVELOPER";
/// Passwort, das die Attrappe erwartet. Kein echtes Geheimnis.
pub const PASSWORT: &str = "attrappe-4711";

/// Ein Aufruf, den die Attrappe gesehen hat.
#[derive(Debug, Clone)]
pub struct Aufruf {
    /// Pfad, z. B. `/sap/bc/adt/repository/informationsystem/search`.
    pub pfad: String,
    pub methode: String,
    /// Abfrageparameter (Wert dekodiert).
    pub abfrage: BTreeMap<String, String>,
    pub rumpf: String,
    /// Der `Authorization`-Kopf.
    pub anmeldung: Option<String>,
    /// Der `Cookie`-Kopf.
    pub cookie: Option<String>,
    /// Der `x-csrf-token`-Kopf.
    pub csrf: Option<String>,
    /// Der `X-sap-adt-sessiontype`-Kopf (`stateful` nur bei Teil 2).
    pub sessiontype: Option<String>,
    /// Der `Accept`-Kopf.
    pub accept: Option<String>,
    /// Der `Content-Type`-Kopf (bei `PUT`/`POST`).
    pub content_type: Option<String>,
}

impl Aufruf {
    /// Der Wert eines Abfrageparameters.
    pub fn feld(&self, name: &str) -> Option<&str> {
        self.abfrage.get(name).map(String::as_str)
    }

    /// Der `Accept`-Kopf dieses Aufrufs, klein.
    pub fn annahme(&self) -> Option<String> {
        self.accept.as_deref().map(str::to_lowercase)
    }

    /// War der Aufruf Teil einer stateful Sitzung?
    pub fn ist_stateful(&self) -> bool {
        self.sessiontype.as_deref() == Some("stateful")
    }
}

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

    /// Alle Aufrufe, deren Pfad `teil` enthält.
    pub fn zu(&self, teil: &str) -> Vec<Aufruf> {
        self.alle()
            .into_iter()
            .filter(|aufruf| aufruf.pfad.contains(teil))
            .collect()
    }

    pub fn anzahl(&self, teil: &str) -> usize {
        self.zu(teil).len()
    }

    /// Alle Aufrufe auf einen Pfadteil **mit** dieser Methode.
    pub fn zu_mit(&self, teil: &str, methode: &str) -> Vec<Aufruf> {
        self.zu(teil)
            .into_iter()
            .filter(|aufruf| aufruf.methode.eq_ignore_ascii_case(methode))
            .collect()
    }

    /// Wie viele Aufrufe mit dieser Methode auf den Pfadteil gingen.
    pub fn anzahl_mit(&self, teil: &str, methode: &str) -> usize {
        self.zu_mit(teil, methode).len()
    }

    pub fn erster(&self, teil: &str) -> Option<Aufruf> {
        self.zu(teil).into_iter().next()
    }

    pub fn merken(&self, aufruf: Aufruf) {
        griff(&self.aufrufe).push(aufruf);
    }
}

/// Eine Sperre in der Attrappe.
#[derive(Debug, Clone)]
pub struct Gesperrt {
    pub handle: String,
    /// Die Sitzung, die gesperrt hat (ihr Keksinhalt).
    pub sitzung: String,
    /// Der Transportauftrag; leer bei lokalen Objekten.
    pub auftrag: String,
}

/// Ein angelegtes Objekt der Attrappe (Funktionsgruppe, Include, Baustein).
#[derive(Debug, Clone)]
pub struct Angelegt {
    pub name: String,
    pub typ: String,
    /// Der Pfad, unter dem das Objekt liegt (klein geschrieben).
    pub url: String,
    /// Die Funktionsgruppe (klein), leer bei einer Gruppe selbst.
    pub gruppe: String,
}

/// Ein inaktiver Teil – SAPs Inaktiv-Liste und `DWINACTIV` in einer Form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InaktivTeil {
    pub uri: String,
    pub typ: String,
    pub name: String,
    pub eltern_uri: String,
    pub benutzer: String,
}

/// Eine Sperre, die SAP selbst an die Sitzung hängt (SM12: `TRDIR`,
/// `E_ABAP_GENPH`). Sie verschwindet nur mit der Sitzung.
#[derive(Debug, Clone)]
pub struct SapSperre {
    pub name: String,
    pub argument: String,
    pub sitzung: String,
}

/// Der veränderliche Teil der Attrappe.
#[derive(Debug, Default)]
pub struct Lage {
    /// Das zuletzt ausgegebene CSRF-Token.
    pub token: String,
    /// Wie oft ein Token geholt wurde (und damit eine Sitzung entstand).
    pub token_holt: u32,
    /// Der zuletzt ausgegebene Keks (`SAP_SESSIONID_DEV_100=…`).
    pub sitzung: String,
    /// Sitzungskennung → gültiges Token.
    pub token_je_sitzung: BTreeMap<String, String>,
    /// Objekt-URL → Sperre.
    pub locks: BTreeMap<String, Gesperrt>,
    /// Wie viele Sperren ausgegeben wurden.
    pub lock_zaehler: u32,
    /// Wie viele Sperren freigegeben wurden.
    pub unlocks: u32,
    /// Angelegte Klassen-Includes (Pfad `…/includes/<art>` → Inhalt).
    pub includes: BTreeMap<String, String>,
    /// Pfad → Rumpf des letzten erfolgreichen `PUT` (was wirklich ankam).
    pub geschrieben: BTreeMap<String, String>,
    /// DDIC-Objektadresse → XML, wie es zuletzt geschrieben wurde.
    pub ddic: BTreeMap<String, String>,
    /// Nachrichtenklasse (Adresse) → XML, wie es zuletzt geschrieben wurde.
    pub meldungsklassen: BTreeMap<String, String>,
    /// Sitzung → Objektadresse, die sie **in Bearbeitung** hält.
    ///
    /// Ein Anlegen setzt in SAP eine Bearbeitungssperre, die an die stateful
    /// Sitzung gebunden ist, in der angelegt wurde – nicht an ein Lock-Handle.
    /// Solange diese Sitzung offen ist, antwortet SAP **jeder** Sitzung mit
    /// „User … is currently editing …“ (Abnahme F3).
    pub in_bearbeitung: BTreeMap<String, String>,
    /// Sitzungen, die mit `X-sap-adt-sessiontype: stateless` beendet wurden.
    pub beendet: Vec<String>,
    /// Objektname → wie TADIR das Objekt nach dem Löschen führt.
    pub geloescht: BTreeMap<String, Tadir>,
    /// Angelegte Pakete: Name → der `corrNr`, mit dem sie angelegt wurden.
    pub pakete: BTreeMap<String, String>,
    /// Objektname → Paket, in dem es nach einem Paketwechsel liegt.
    pub paket_je_objekt: BTreeMap<String, String>,
    /// Angelegte Objekte: Pfad (klein) → Objekt.
    pub angelegt: BTreeMap<String, Angelegt>,
    /// Inaktive Teile (die Inaktiv-Liste und `DWINACTIV`).
    pub inaktiv: Vec<InaktivTeil>,
    /// SAP-eigene Sperren je Sitzung (`TRDIR`, `E_ABAP_GENPH`).
    pub sap_sperren: Vec<SapSperre>,
}

/// Wie TADIR ein Objekt führt – nach einem `DELETE` und für ein Objekt, an dem
/// nichts geschah.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tadir {
    /// Der Eintrag steht ohne `DELFLAG`: das Objekt ist noch da.
    Steht,
    /// `DELFLAG = 'X'`: gelöscht.
    Geloescht,
    /// Der Eintrag ist ganz weg (`$TMP`-Objekte): auch gelöscht.
    EintragWeg,
    /// `200` auf `DELETE`, aber TADIR weiß nichts davon: der Fehlerfall, den
    /// `abap_delete` nicht als Erfolg melden darf.
    GeloeschtAberSteht,
}

struct Zustand {
    aufzeichnung: Arc<Aufzeichnung>,
    lage: Mutex<Lage>,
    /// Beim nächsten Aufruf das Token entwerten (prüft den Wiederholungsweg).
    csrf_erneuern: AtomicBool,
    /// Dasselbe, aber nur für stateful Aufrufe (Sitzung, Teil 2).
    csrf_erneuern_in_sitzung: AtomicBool,
    /// Der nächste `PUT` auf einen Quelltext scheitert mit `500`.
    put_scheitert: AtomicBool,
    /// Die nächste stateful Anfrage meldet „Session timed out“.
    sitzung_ablaufen: AtomicBool,
    /// Steht `/sap/bc/adt/oo/classrun` im Discovery-Dokument? Aus heißt: das
    /// System kennt den Dienst nicht (Release ohne `IF_OO_ADT_CLASSRUN`).
    klassenlauf_im_discovery: AtomicBool,
    /// Der nächste `DELETE` scheitert mit `500` – prüft, ob der Client trotzdem
    /// entsperrt.
    delete_scheitert: AtomicBool,
    /// TADIR führt ein gelöschtes Objekt weiter ohne `DELFLAG` – so sieht ein
    /// Löschen aus, das SAP mit `200` beantwortet und nicht ausführt.
    tadir_bleibt: AtomicBool,
    /// TADIR streicht den Eintrag ganz (so verschwinden `$TMP`-Objekte).
    tadir_weg: AtomicBool,
    /// Die nächste freie Abfrage scheitert mit `500` – so sieht eine Prüfung
    /// aus, die nach einem bestätigten Löschen nicht mehr laufen kann.
    vorschau_scheitert: AtomicBool,
    /// Bietet das System `/sap/bc/adt/activation/inactiveobjects` an?
    inaktivdienst: AtomicBool,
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
            lage: Mutex::new(Lage::default()),
            csrf_erneuern: AtomicBool::new(false),
            csrf_erneuern_in_sitzung: AtomicBool::new(false),
            put_scheitert: AtomicBool::new(false),
            sitzung_ablaufen: AtomicBool::new(false),
            klassenlauf_im_discovery: AtomicBool::new(true),
            delete_scheitert: AtomicBool::new(false),
            tadir_bleibt: AtomicBool::new(false),
            tadir_weg: AtomicBool::new(false),
            vorschau_scheitert: AtomicBool::new(false),
            inaktivdienst: AtomicBool::new(true),
        });

        let app = Router::new().fallback(adt).with_state(zustand.clone());

        let listener =
            tokio::net::TcpListener::bind(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0))
                .await
                .unwrap();
        let adresse = format!("http://{}", listener.local_addr().unwrap());
        let ende = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        Attrappe {
            adresse,
            aufzeichnung,
            zustand,
            ende,
        }
    }

    /// Beim nächsten Aufruf das CSRF-Token entwerten: der Client muss es neu
    /// holen und den Aufruf **einmal** wiederholen.
    pub fn csrf_erneuern(&self) {
        self.zustand.csrf_erneuern.store(true, Ordering::SeqCst);
    }

    /// Dasselbe, aber nur für die nächste stateful Anfrage (Teil 2) – so lässt
    /// sich der Wiederholungsweg **in der Sitzung** prüfen, ohne dass die
    /// zustandslosen Aufrufe dazwischen ihn verbrauchen.
    pub fn csrf_erneuern_in_sitzung(&self) {
        self.zustand
            .csrf_erneuern_in_sitzung
            .store(true, Ordering::SeqCst);
    }

    /// Der nächste `PUT` auf einen Quelltext scheitert mit `500` – prüft, ob
    /// der Client trotzdem entsperrt.
    pub fn put_scheitert(&self) {
        self.zustand.put_scheitert.store(true, Ordering::SeqCst);
    }

    /// Die nächste stateful Anfrage meldet „Session timed out“.
    pub fn sitzung_ablaufen(&self) {
        self.zustand.sitzung_ablaufen.store(true, Ordering::SeqCst);
    }

    /// Das System bietet `/sap/bc/adt/oo/classrun` **nicht** an: der Eintrag
    /// fehlt im Discovery-Dokument, wie auf einem Release ohne
    /// `IF_OO_ADT_CLASSRUN`.
    pub fn ohne_klassenlauf(&self) {
        self.zustand
            .klassenlauf_im_discovery
            .store(false, Ordering::SeqCst);
    }

    /// Der nächste `DELETE` scheitert mit `500`.
    pub fn delete_scheitert(&self) {
        self.zustand.delete_scheitert.store(true, Ordering::SeqCst);
    }

    /// TADIR führt gelöschte Objekte weiter ohne `DELFLAG` – der Fall, in dem
    /// `abap_delete` das Löschen **nicht** bestätigen darf.
    pub fn tadir_bleibt(&self) {
        self.zustand.tadir_bleibt.store(true, Ordering::SeqCst);
    }

    /// TADIR streicht den Eintrag eines gelöschten Objekts ganz (wie bei
    /// lokalen Objekten).
    pub fn tadir_weg(&self) {
        self.zustand.tadir_weg.store(true, Ordering::SeqCst);
    }

    /// Die nächste freie Abfrage scheitert mit `500` (Datenvorschau nicht
    /// erreichbar) – die Prüfung nach einem bestätigten Löschen kann dann nicht
    /// laufen.
    pub fn vorschau_scheitert(&self) {
        self.zustand
            .vorschau_scheitert
            .store(true, Ordering::SeqCst);
    }

    /// Das System kennt `/sap/bc/adt/activation/inactiveobjects` nicht (404):
    /// so sieht ein Release aus, in dem nur `DWINACTIV` bleibt.
    pub fn ohne_inaktivdienst(&self) {
        self.zustand.inaktivdienst.store(false, Ordering::SeqCst);
    }

    /// Wie viele SAP-eigene Sperren (`TRDIR`, `E_ABAP_GENPH`) gerade offen sind.
    pub fn sap_sperren(&self) -> usize {
        griff(&self.zustand.lage).sap_sperren.len()
    }

    /// Die Kerne der offenen SAP-Sperren als `NAME ARGUMENT`.
    pub fn sap_sperren_liste(&self) -> Vec<String> {
        griff(&self.zustand.lage)
            .sap_sperren
            .iter()
            .map(|sperre| format!("{} {}", sperre.name, sperre.argument))
            .collect()
    }

    /// Trägt einen fremden inaktiven Teil ein (anderer Benutzer).
    pub fn fremder_inaktiver_teil(&self, name: &str, typ: &str, gruppe: &str, benutzer: &str) {
        let gruppen_url = format!("/sap/bc/adt/functions/groups/{}", gruppe.to_lowercase());
        let (uri, eltern) = if typ == "FUGR/FF" {
            (
                format!("{}/fmodules/{}", gruppen_url, name.to_lowercase()),
                gruppen_url,
            )
        } else {
            (
                format!("{}/includes/{}", gruppen_url, name.to_lowercase()),
                gruppen_url,
            )
        };
        griff(&self.zustand.lage).inaktiv.push(InaktivTeil {
            uri,
            typ: typ.to_string(),
            name: name.to_uppercase(),
            eltern_uri: eltern,
            benutzer: benutzer.to_string(),
        });
    }

    /// Hat die Attrappe dieses Objekt gelöscht?
    pub fn ist_geloescht(&self, name: &str) -> bool {
        griff(&self.zustand.lage)
            .geloescht
            .get(&name.to_ascii_uppercase())
            .is_some_and(|stand| *stand != Tadir::Steht)
    }

    /// Wie oft ein CSRF-Token (und damit eine Sitzung) geholt wurde.
    pub fn token_holt(&self) -> u32 {
        griff(&self.zustand.lage).token_holt
    }

    /// Das zuletzt ausgegebene Token (für Erwartungen im Test).
    pub fn token(&self) -> String {
        griff(&self.zustand.lage).token.clone()
    }

    /// Wie viele Sperren freigegeben wurden.
    pub fn unlocks(&self) -> u32 {
        griff(&self.zustand.lage).unlocks
    }

    /// Wie viele Objekte gerade gesperrt sind.
    pub fn offene_locks(&self) -> usize {
        griff(&self.zustand.lage).locks.len()
    }

    /// Der Handle, mit dem dieses Objekt gerade gesperrt ist.
    pub fn lock_handle(&self, objekt_url: &str) -> Option<String> {
        griff(&self.zustand.lage)
            .locks
            .get(objekt_url)
            .map(|sperre| sperre.handle.clone())
    }

    /// Der Rumpf, den ein `PUT` auf diesen Pfad zuletzt geschickt hat.
    pub fn geschrieben(&self, pfad: &str) -> Option<String> {
        griff(&self.zustand.lage).geschrieben.get(pfad).cloned()
    }

    /// Das XML, das ein `PUT` auf dieses DDIC-Objekt zuletzt geschickt hat.
    pub fn ddic_xml(&self, pfad: &str) -> Option<String> {
        griff(&self.zustand.lage).ddic.get(pfad).cloned()
    }

    /// Das XML, das ein `PUT` auf diese Nachrichtenklasse zuletzt geschickt hat.
    pub fn meldungsklasse_xml(&self, pfad: &str) -> Option<String> {
        griff(&self.zustand.lage).meldungsklassen.get(pfad).cloned()
    }

    /// Wurde dieses Paket angelegt? `Some(corrNr)` heißt ja.
    pub fn paket_angelegt(&self, name: &str) -> Option<String> {
        griff(&self.zustand.lage)
            .pakete
            .get(&name.to_ascii_uppercase())
            .cloned()
    }

    /// Wurde diese Sitzung serverseitig beendet (Aufruf mit `stateless`)?
    pub fn ist_beendet(&self, sitzung: &str) -> bool {
        griff(&self.zustand.lage)
            .beendet
            .iter()
            .any(|beendete| beendete == sitzung)
    }

    /// Hält noch eine Sitzung dieses Objekt „in Bearbeitung“?
    pub fn in_bearbeitung(&self, pfad: &str) -> Option<String> {
        griff(&self.zustand.lage)
            .in_bearbeitung
            .iter()
            .find(|(_, objekt)| objekt.as_str() == pfad)
            .map(|(sitzung, _)| sitzung.clone())
    }

    /// Ist dieses Klassen-Include (`…/includes/<art>`) angelegt?
    pub fn include_da(&self, pfad: &str) -> bool {
        griff(&self.zustand.lage).includes.contains_key(pfad)
    }
}

/// Eine Nachrichtenklasse: anlegen, lesen, Nachrichten setzen.
///
/// Wie bei SAP gilt: `PUT` nur mit der Sperre dieser Sitzung, und in der
/// Sitzung, die die Klasse angelegt hat, antwortet das System mit „currently
/// editing“ – der Grund, warum `abap_messages_set` eine frische Sitzung braucht.
fn meldungsklasse(
    zustand: &Zustand,
    methode: &str,
    pfad: &str,
    abfrage: &BTreeMap<String, String>,
    rumpf: &str,
    sitzung: &str,
) -> Response {
    if pfad == "/sap/bc/adt/messageclass" {
        if methode != "POST" {
            return antwort(StatusCode::NOT_FOUND, "Keine Nachrichtenklasse genannt.");
        }
        let name = attribut_wert(rumpf, "adtcore:name").unwrap_or_else(|| "ZMSGNEU".to_string());
        let beschreibung = attribut_wert(rumpf, "adtcore:description").unwrap_or_default();
        let sprache = attribut_wert(rumpf, "adtcore:language").unwrap_or_else(|| "EN".to_string());
        let neu = format!("/sap/bc/adt/messageclass/{}", name.to_lowercase());
        let mut lage = griff(&zustand.lage);
        if lage.meldungsklassen.contains_key(&neu) {
            return antwort(StatusCode::CONFLICT, "Die Nachrichtenklasse gibt es schon.");
        }
        lage.meldungsklassen.insert(
            neu.clone(),
            meldungsklasse_geruest(&name, &beschreibung, &sprache),
        );
        lage.in_bearbeitung.insert(sitzung.to_string(), neu.clone());
        return mit_kopfzeilen(StatusCode::CREATED, vec![("location", neu)], "");
    }

    if methode == "PUT" {
        // Solange **irgendeine** Sitzung die Klasse in Bearbeitung hält, weist
        // SAP den `PUT` ab – auch aus einer anderen Sitzung. Erst ein beendeter
        // Anlege-Aufruf gibt sie frei.
        let in_bearbeitung = griff(&zustand.lage)
            .in_bearbeitung
            .iter()
            .find(|(_, objekt)| objekt.as_str() == pfad)
            .map(|(wer, _)| wer.clone());
        if let Some(wer) = in_bearbeitung {
            return antwort(
                StatusCode::BAD_REQUEST,
                &format!("User DEVELOPER is currently editing {pfad} (session {wer}, still open)."),
            );
        }
        if let Some(abweisung) = schreib_sperre(zustand, pfad, abfrage, sitzung) {
            return abweisung;
        }
        griff(&zustand.lage)
            .meldungsklassen
            .insert(pfad.to_string(), rumpf.to_string());
        return antwort(StatusCode::OK, "Gespeichert.");
    }

    let bekannt = griff(&zustand.lage)
        .meldungsklassen
        .get(pfad)
        .cloned()
        .or_else(|| meldungsklasse_vorlage(pfad));
    match bekannt {
        Some(xml) => mit_kopfzeilen(
            StatusCode::OK,
            vec![(
                "content-type",
                "application/vnd.sap.adt.mc.messageclass+xml".to_string(),
            )],
            &xml,
        ),
        None => mit_kopfzeilen(
            StatusCode::NOT_FOUND,
            vec![("content-type", "application/xml".to_string())],
            MELDUNGSKLASSE_FEHLT,
        ),
    }
}

/// Ein leeres Gerüst einer Nachrichtenklasse – so, wie ADT es anlegt.
fn meldungsklasse_geruest(name: &str, beschreibung: &str, sprache: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
<mc:messageClass xmlns:mc=\"http://www.sap.com/adt/MessageClass\" \
xmlns:adtcore=\"http://www.sap.com/adt/core\"\n\
  adtcore:name=\"{name}\" adtcore:type=\"MSAG/N\" adtcore:description=\"{beschreibung}\"\n\
  adtcore:language=\"{sprache}\" adtcore:masterLanguage=\"{sprache}\">\n\
  <adtcore:packageRef adtcore:name=\"$TMP\"/>\n\
</mc:messageClass>"
    )
}

/// Die Nachrichtenklasse, die die Attrappe von sich aus kennt.
fn meldungsklasse_vorlage(pfad: &str) -> Option<String> {
    (pfad == "/sap/bc/adt/messageclass/zmsg").then(|| MELDUNGSKLASSE.to_string())
}

// ------------------------------------------------------------------ Ablauf

async fn adt(State(zustand): State<Arc<Zustand>>, anfrage: Request) -> Response {
    let methode = anfrage.method().as_str().to_string();
    let pfad = anfrage.uri().path().to_string();
    let abfrage = parameter(anfrage.uri().query().unwrap_or_default());
    let kopf = anfrage.headers().clone();
    let rumpf = axum::body::to_bytes(anfrage.into_body(), 4 * 1024 * 1024)
        .await
        .map(|bytes| String::from_utf8_lossy(&bytes).to_string())
        .unwrap_or_default();

    let anmeldung = kopf_zeile(&kopf, "authorization");
    let cookie = kopf_zeile(&kopf, "cookie");
    let csrf = kopf_zeile(&kopf, "x-csrf-token");
    let sessiontype = kopf_zeile(&kopf, "x-sap-adt-sessiontype");
    let accept = kopf_zeile(&kopf, "accept");
    let content_type = kopf_zeile(&kopf, "content-type");
    let stateful = sessiontype.as_deref() == Some("stateful");

    zustand.aufzeichnung.merken(Aufruf {
        pfad: pfad.clone(),
        methode: methode.clone(),
        abfrage: abfrage.clone(),
        rumpf: rumpf.clone(),
        anmeldung: anmeldung.clone(),
        cookie: cookie.clone(),
        csrf: csrf.clone(),
        sessiontype: sessiontype.clone(),
        accept: accept.clone(),
        content_type: content_type.clone(),
    });

    // 1) Anmeldung: ohne richtige Basic-Auth gibt es nichts.
    if anmeldung.as_deref() != Some(basic()) {
        return antwort(StatusCode::UNAUTHORIZED, "Anmeldung fehlt oder ist falsch.");
    }

    // 2) Ein Token holen ist immer erlaubt – und legt eine neue Sitzung an,
    //    wenn noch keine dabei ist. Innerhalb einer Sitzung bleibt der Keks
    //    gleich, nur das Token ist neu.
    if csrf.as_deref() == Some("fetch") {
        let vorhandene = cookie
            .as_deref()
            .map(sitzungs_id)
            .filter(|kennung| !kennung.is_empty());
        let (token, sitzung) = {
            let mut lage = griff(&zustand.lage);
            lage.token_holt += 1;
            let token = format!("token-{}", lage.token_holt);
            let kennung =
                match vorhandene.filter(|kennung| lage.token_je_sitzung.contains_key(kennung)) {
                    Some(kennung) => kennung,
                    None => format!("sitzung-{}", lage.token_holt),
                };
            lage.token_je_sitzung.insert(kennung.clone(), token.clone());
            lage.token = token.clone();
            lage.sitzung = format!("SAP_SESSIONID_DEV_100={kennung}");
            (token, lage.sitzung.clone())
        };
        return mit_kopfzeilen(
            StatusCode::OK,
            vec![("x-csrf-token", token), ("set-cookie", sitzung)],
            GRAPH,
        );
    }

    // 3) Ohne Keks keine Sitzung.
    let sitzung = match cookie
        .as_deref()
        .filter(|keks| keks.contains("SAP_SESSIONID"))
    {
        Some(keks) => sitzungs_id(keks),
        None => return antwort(StatusCode::UNAUTHORIZED, "Keine Sitzung."),
    };

    // 4) Das Token entwerten, falls der Test das verlangt.
    let erneuern = zustand.csrf_erneuern_in_sitzung.load(Ordering::SeqCst) && stateful;
    if erneuern {
        zustand
            .csrf_erneuern_in_sitzung
            .store(false, Ordering::SeqCst);
    }
    if erneuern || zustand.csrf_erneuern.swap(false, Ordering::SeqCst) {
        return mit_kopfzeilen(
            StatusCode::FORBIDDEN,
            vec![("x-csrf-token", "Required".to_string())],
            "Bitte ein neues Token holen.",
        );
    }

    // 5) Eine abgelaufene Sitzung: nur im stateful Betrieb, wie bei SAP.
    if stateful && zustand.sitzung_ablaufen.swap(false, Ordering::SeqCst) {
        return antwort(StatusCode::BAD_REQUEST, "Session timed out");
    }

    // 6) Und sonst muss das Token zu **dieser** Sitzung passen.
    let erwartet = griff(&zustand.lage).token_je_sitzung.get(&sitzung).cloned();
    if erwartet.as_deref() != csrf.as_deref() {
        return mit_kopfzeilen(
            StatusCode::FORBIDDEN,
            vec![("x-csrf-token", "Required".to_string())],
            "CSRF-Token ungültig.",
        );
    }

    // 6b) Eine stateful Sitzung beenden: SAP schließt sie, wenn ein Aufruf mit
    //     `X-sap-adt-sessiontype: stateless` in ihr ankommt (so macht es
    //     `AdtHTTP.dropSession` der Vorlage). Damit fällt auch die
    //     Bearbeitungssperre, die ein Anlegen gesetzt hat.
    if sessiontype.as_deref() == Some("stateless") {
        let mut lage = griff(&zustand.lage);
        lage.in_bearbeitung.retain(|wer, _| wer != &sitzung);
        lage.token_je_sitzung.remove(&sitzung);
        // So wie SAP: mit der Sitzung fallen auch die Sperren, die an ihr
        // hängen – die eigenen (`TRDIR`, `E_ABAP_GENPH`) und die Locks.
        lage.locks.retain(|_, sperre| sperre.sitzung != sitzung);
        lage.sap_sperren.retain(|sperre| sperre.sitzung != sitzung);
        if !lage.beendet.contains(&sitzung) {
            lage.beendet.push(sitzung.clone());
        }
        return mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "application/xml".to_string())],
            GRAPH,
        );
    }

    // 7) Sperren und Entsperren: `POST <objekt-url>?_action=…`.
    match abfrage.get("_action").map(String::as_str) {
        Some("LOCK") => return lock_aufnehmen(&zustand, &pfad, &sitzung),
        Some("UNLOCK") => return lock_freigeben(&zustand, &pfad, &abfrage, &sitzung),
        Some(sonst) => {
            return antwort(
                StatusCode::BAD_REQUEST,
                &format!("Unbekannte Aktion {sonst}."),
            )
        }
        None => {}
    }

    // 8c) DDIC-Objekte als XML (`GET`/`PUT` auf `/ddic/domains/…` und
    //     `/ddic/dataelements/…`). Die Quelltext-Adressen darunter
    //     (`…/source/main`) gehen weiter den generischen Weg.
    if pfad.starts_with("/sap/bc/adt/ddic/domains/")
        || pfad.starts_with("/sap/bc/adt/ddic/dataelements/")
        || pfad.starts_with("/sap/bc/adt/ddic/tabletypes/")
    {
        if methode == "PUT" {
            return ddic_schreiben(&zustand, &pfad, &abfrage, &rumpf, &sitzung);
        }
        return ddic_lesen(&zustand, &pfad);
    }

    // 8d) Nachrichtenklassen: anlegen (`POST` auf die Liste), lesen (`GET`) und
    //     Nachrichten setzen (`PUT` auf die Klasse).
    if pfad == "/sap/bc/adt/messageclass" || pfad.starts_with("/sap/bc/adt/messageclass/") {
        return meldungsklasse(&zustand, &methode, &pfad, &abfrage, &rumpf, &sitzung);
    }

    // 8e) Ein Include einer Funktionsgruppe lässt sich nicht über das
    //     Programm-Include schreiben – so antwortet ADT (Vorgabe 4).
    if methode != "GET" && pfad.starts_with("/sap/bc/adt/programs/includes/") {
        return antwort(
            StatusCode::BAD_REQUEST,
            "The syntax cannot be used for an object name.",
        );
    }

    // 8a) Schreiben: Quelltext (Hauptquelle und Klassen-Includes) und
    //     Textelemente. Ein Klassen-Include schreibt SAP **ohne**
    //     `/source/main`; mit dem Zusatz antwortet es mit 404 (Abnahme F2).
    if methode == "PUT" {
        if pfad.contains("/includes/")
            && pfad.ends_with("/source/main")
            && !pfad.contains("/groups/")
        {
            return antwort(StatusCode::NOT_FOUND, "No suitable resource found");
        }
        return schreiben(&zustand, &pfad, &abfrage, &rumpf, &sitzung);
    }

    // 8b) Löschen (`DELETE <objekt-url>?lockHandle=…`). Wie bei SAP gilt:
    //     nur mit der Sperre dieser Sitzung, und danach ist sie weg.
    if methode == "DELETE" {
        return loeschen(&zustand, &pfad, &abfrage, &sitzung);
    }

    // 8f) Funktionsgruppen-Objekte: Struktur, Quelltext und Inhalt.
    if pfad.starts_with("/sap/bc/adt/functions/groups/") && methode == "GET" {
        if let Some(antwort) = fugr_lesen(&zustand, &pfad, &kopf) {
            return antwort;
        }
    }

    // 9) Funktionsgruppe, Include oder Funktionsbaustein anlegen.
    if methode == "POST"
        && (pfad == "/sap/bc/adt/functions/groups"
            || pfad.ends_with("/includes")
            || pfad.ends_with("/fmodules"))
        && pfad.starts_with("/sap/bc/adt/functions/groups")
    {
        return fugr_anlegen(&zustand, &pfad, &rumpf, &sitzung);
    }

    // 9) Ein neues Klassen-Include anlegen (`POST …/includes`). Ein zweiter
    //    Anlauf auf ein vorhandenes Include lehnt ADT ab.
    if methode == "POST" && pfad.ends_with("/includes") {
        return include_anlegen(&zustand, &pfad, &rumpf);
    }

    // 9a) Paketwechsel (`POST /sap/bc/adt/refactorings`): drei Schritte in
    //     einer Sitzung, wie ADT sie verlangt (Vorgabe 11).
    if pfad == "/sap/bc/adt/refactorings" {
        return refactoring_wechsel(&zustand, &abfrage, &rumpf, &sitzung);
    }

    // 9a2) Ein Paket lesen (`GET /sap/bc/adt/packages/<n>`): angelegte oder das
    //      feste `$ZDEMO_PKG`.
    if pfad.starts_with("/sap/bc/adt/packages/") && methode == "GET" {
        let name = pfad
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .to_ascii_uppercase();
        let lage = griff(&zustand.lage);
        let bekannt = name == "$ZDEMO_PKG" || lage.pakete.contains_key(&name);
        if !bekannt {
            return antwort(StatusCode::NOT_FOUND, "Kein solches Paket.");
        }
        let xml = format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
<pak:package adtcore:name=\"{name}\" adtcore:type=\"DEVC/K\" adtcore:description=\"Demo\" \
  xmlns:pak=\"http://www.sap.com/adt/packages\" \
  xmlns:adtcore=\"http://www.sap.com/adt/core\"/>"
        );
        return mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "application/xml".to_string())],
            &xml,
        );
    }

    // 9b) Ein Paket anlegen (`POST /sap/bc/adt/packages`) mit dem Medientyp
    //     der Vorgabe. Wie SAP: nur Kundenpakete, und ein transportierbares
    //     Paket ohne `recordChanges="true"` wird abgelehnt.
    if pfad == "/sap/bc/adt/packages" {
        if methode != "POST" {
            return antwort(StatusCode::NOT_FOUND, "Nur POST legt ein Paket an.");
        }
        if !content_type
            .as_deref()
            .unwrap_or_default()
            .contains("packages.v2+xml")
        {
            return antwort(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "Für Pakete gilt application/vnd.sap.adt.packages.v2+xml.",
            );
        }
        let name = attribut_wert(&rumpf, "adtcore:name").unwrap_or_default();
        if !(name.starts_with('$')
            || name.starts_with('Z')
            || name.starts_with('Y')
            || name.starts_with('/'))
        {
            return antwort(
                StatusCode::BAD_REQUEST,
                "Das Paket liegt nicht im Kundennamensraum.",
            );
        }
        // Ein Paket unter einem lokalen Oberpaket ist selbst lokal: SAP nimmt
        // dort keinen Transport, also braucht es auch keine Aufzeichnung.
        let oberpaket = rumpf
            .split("<pak:superPackage adtcore:name=\"")
            .nth(1)
            .and_then(|rest| rest.split('"').next())
            .unwrap_or_default()
            .to_string();
        let lokal = name.starts_with('$') || oberpaket.starts_with('$');
        if !lokal && !rumpf.contains("pak:recordChanges=\"true\"") {
            return antwort(
                StatusCode::BAD_REQUEST,
                "Change recording must be activated",
            );
        }
        griff(&zustand.lage).pakete.insert(
            name.to_ascii_uppercase(),
            abfrage.get("corrNr").cloned().unwrap_or_default(),
        );
        return mit_kopfzeilen(
            StatusCode::CREATED,
            vec![(
                "location",
                format!("/sap/bc/adt/packages/{}", name.to_lowercase()),
            )],
            "",
        );
    }

    // 10) Anlegen: `POST` auf einen Anlegepfad, `Location` zurück.
    if methode == "POST" && ANLEGEPFADE.contains(&pfad.as_str()) {
        return anlegen(&pfad, &rumpf);
    }

    // 10b) Ein Include einer Funktionsgruppe: die Objektstruktur (mit
    //      `containerRef` auf `SAPL<fugr>`) und seinen Quelltext gibt es über
    //      das Programm-Include **und** über die Gruppe. Geschrieben wird nur
    //      über die Gruppe (Schritt 8e).
    if pfad == "/sap/bc/adt/programs/includes/lzdemo_fgf01"
        || pfad == "/sap/bc/adt/functions/groups/zdemo_fg/includes/lzdemo_fgf01"
    {
        return mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "application/xml".to_string())],
            FUGR_INCLUDE,
        );
    }
    if pfad == "/sap/bc/adt/programs/includes/lzdemo_fgf01/source/main"
        || pfad == FUGR_INCLUDE_QUELLE_PFAD
    {
        let inhalt = griff(&zustand.lage)
            .geschrieben
            .get(FUGR_INCLUDE_QUELLE_PFAD)
            .cloned()
            .unwrap_or_else(|| FUGR_INCLUDE_QUELLE.to_string());
        return mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "text/plain; charset=utf-8".to_string())],
            &inhalt,
        );
    }

    // 10c) Ein frisch angelegtes Include: die Suche kennt es nicht, es gibt es
    //      nur über die Gruppe, als `FUGR/I` (Form wie an einem S/4HANA 816).
    if pfad == FUGR_INCLUDE_FRISCH_PFAD {
        return mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "application/xml".to_string())],
            FUGR_INCLUDE_FRISCH,
        );
    }

    // 10d) Ein lokales, leeres Paket.
    if pfad == "/sap/bc/adt/packages/$zdemo_pkg" {
        return mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "application/xml".to_string())],
            LOKALES_PAKET,
        );
    }

    // 11) Klassen-Includes: nur als Klartext (`Accept: text/plain`) – mit
    //     `*/*` antwortet ADT mit 406. Ein fehlendes Include ist ein 404.
    if pfad.contains("/includes/") {
        if pfad.ends_with("/source/main") {
            // Den Quelltext eines Includes gibt es, sobald er geschrieben wurde.
            return match griff(&zustand.lage).geschrieben.get(&pfad).cloned() {
                Some(inhalt) => mit_kopfzeilen(
                    StatusCode::OK,
                    vec![("content-type", "text/plain; charset=utf-8".to_string())],
                    &inhalt,
                ),
                None => antwort(StatusCode::NOT_FOUND, "Kein Quelltext für dieses Include."),
            };
        }
        return include_lesen(&zustand, &pfad, &kopf);
    }

    // 12) Eine Klasse mit `IF_OO_ADT_CLASSRUN` ausführen
    //     (`POST /sap/bc/adt/oo/classrun/<KLASSE>`).
    if pfad.starts_with("/sap/bc/adt/oo/classrun/") {
        return klassenlauf(&pfad);
    }

    // 13) Der eigentliche Endpunkt.
    match pfad.as_str() {
        "/sap/bc/adt/activation/inactiveobjects" => {
            if !zustand.inaktivdienst.load(Ordering::SeqCst) {
                return antwort(
                    StatusCode::NOT_FOUND,
                    "Kein Dienst /sap/bc/adt/activation/inactiveobjects.",
                );
            }
            let xml = inaktive_xml(&griff(&zustand.lage));
            mit_kopfzeilen(
                StatusCode::OK,
                vec![(
                    "content-type",
                    "application/vnd.sap.adt.inactivectsobjects.v1+xml".to_string(),
                )],
                &xml,
            )
        }
        "/sap/bc/adt/activation" => {
            let inhalt = aktivieren(&zustand, &rumpf, &sitzung);
            mit_kopfzeilen(
                StatusCode::OK,
                vec![("content-type", "application/xml".to_string())],
                &inhalt,
            )
        }
        "/sap/bc/adt/core/discovery" | "/sap/bc/adt/discovery" => mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "application/xml".to_string())],
            &discovery(zustand.klassenlauf_im_discovery.load(Ordering::SeqCst)),
        ),
        "/sap/bc/adt/repository/informationsystem/search" => {
            if abfrage.get("query").map(String::as_str) == Some("ZFEHLER") {
                return mit_kopfzeilen(
                    StatusCode::BAD_REQUEST,
                    vec![("content-type", "application/xml".to_string())],
                    AUSNAHME,
                );
            }
            let suchbegriff = abfrage.get("query").map(String::as_str).unwrap_or_default();
            let sapl = if suchbegriff.len() > 4
                && suchbegriff.is_char_boundary(4)
                && suchbegriff[..4].eq_ignore_ascii_case("SAPL")
            {
                Some(suchbegriff[4..].to_lowercase())
            } else {
                None
            };
            let rumpf = if suchbegriff == "ZNIX" {
                "<adtcore:objectReferences xmlns:adtcore=\"http://www.sap.com/adt/core\"/>"
                    .to_string()
            } else if suchbegriff == "LZDEMO_FGF01" {
                SUCHE_INCLUDE.to_string()
            } else if let Some(gruppe) = sapl {
                // So antwortet ein echtes System: die URI endet schon auf
                // `/source/main`, der Typ ist `FUGR/I`.
                let xml = format!(
                    "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
<adtcore:objectReferences xmlns:adtcore=\"http://www.sap.com/adt/core\">\
<adtcore:objectReference adtcore:uri=\"/sap/bc/adt/functions/groups/{gruppe}/source/main\" \
adtcore:type=\"FUGR/I\" adtcore:name=\"SAPL{}\" adtcore:packageName=\"$TMP\"/>\
</adtcore:objectReferences>",
                    suchbegriff.to_uppercase()
                );
                return mit_kopfzeilen(
                    StatusCode::OK,
                    vec![("content-type", "application/xml".to_string())],
                    &xml,
                );
            } else {
                // Angelegte Objekte (Gruppen, Includes, Bausteine) findet die
                // Suche – sonst nur die festen Demo-Objekte.
                let lage = griff(&zustand.lage);
                let treffer: Vec<&Angelegt> = lage
                    .angelegt
                    .values()
                    .filter(|objekt| objekt.name.eq_ignore_ascii_case(suchbegriff))
                    .collect();
                if treffer.is_empty() {
                    SUCHE.to_string()
                } else {
                    let mut xml = String::from(
                        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
<adtcore:objectReferences xmlns:adtcore=\"http://www.sap.com/adt/core\">",
                    );
                    for objekt in treffer {
                        xml.push_str(&format!(
                            "<adtcore:objectReference adtcore:uri=\"{}\" adtcore:type=\"{}\" \
adtcore:name=\"{}\" adtcore:packageName=\"$TMP\"/>",
                            objekt.url, objekt.typ, objekt.name
                        ));
                    }
                    xml.push_str("</adtcore:objectReferences>");
                    xml
                }
            };
            mit_kopfzeilen(
                StatusCode::OK,
                vec![("content-type", "application/xml".to_string())],
                &rumpf,
            )
        }
        "/sap/bc/adt/oo/classes/zcl_demo" => mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "application/xml".to_string())],
            KLASSE,
        ),
        "/sap/bc/adt/programs/programs/zreport" => mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "application/xml".to_string())],
            PROGRAMM,
        ),
        "/sap/bc/adt/programs/programs/zreport/source/main" => mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "text/plain; charset=utf-8".to_string())],
            PROGRAMM_QUELLE,
        ),
        "/sap/bc/adt/ddic/tables/ztable" => mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "application/xml".to_string())],
            TABELLE_OBJEKT,
        ),
        "/sap/bc/adt/ddic/tables/ztable/source/main" => mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "text/plain; charset=utf-8".to_string())],
            TABELLEN_QUELLE,
        ),
        // Eine Struktur ist ein Quelltext-Objekt wie eine Tabelle: gesperrt wird
        // das Objekt, geschrieben `/source/main` (Vorgabe 8).
        "/sap/bc/adt/ddic/structures/zdemo_struktur" => mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "application/xml".to_string())],
            STRUKTUR_OBJEKT,
        ),
        "/sap/bc/adt/ddic/structures/zdemo_struktur/source/main" => mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "text/plain; charset=utf-8".to_string())],
            &griff(&zustand.lage)
                .geschrieben
                .get("/sap/bc/adt/ddic/structures/zdemo_struktur/source/main")
                .cloned()
                .unwrap_or_else(|| STRUKTUR_QUELLE.to_string()),
        ),
        // Eine Funktionsgruppe, die es gibt (für den Funktionsbaustein).
        "/sap/bc/adt/functions/groups/zdemo_fg" => mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "application/xml".to_string())],
            FUNKTIONSGRUPPE,
        ),
        "/sap/bc/adt/repository/informationsystem/usageReferences" => mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "application/xml".to_string())],
            VERWENDUNGEN,
        ),
        "/sap/bc/adt/repository/informationsystem/objecttypes" => mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "application/xml".to_string())],
            OBJEKTARTEN,
        ),
        "/sap/bc/adt/repository/nodestructure" => mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "application/xml".to_string())],
            KNOTEN,
        ),
        // Die DDIC-Vorschau nimmt einen `WHERE`-Zusatz zu einer Tabelle an –
        // das ist der Weg von `abap_table`. `TADIR` gibt es dort **nicht**: so
        // hat das echte System auf die Prüfabfrage nach dem Löschen geantwortet
        // (Abnahme F4). Interne Prüfungen gehen darum wie `abap_query` über die
        // freie Vorschau mit einem vollständigen `SELECT`.
        "/sap/bc/adt/datapreview/ddic" => {
            let tabelle = abfrage.get("ddicEntityName").map(String::as_str);
            if tabelle == Some("TADIR") {
                return mit_kopfzeilen(
                    StatusCode::BAD_REQUEST,
                    vec![("content-type", "application/xml".to_string())],
                    DATENVORSCHAU_NUR_SELECT,
                );
            }
            // `E070` ist die Attrappe-Antwort mit einer Zeile mehr, als `rowNumber`
            // verlangt – so antworten echte Systeme manchmal. Fragt jemand nach
            // der Aufgabe DEVK900124, steht dort ihr Auftrag (STRKORR).
            if tabelle == Some("TDEVC") {
                let paket = where_feld(&rumpf, "DEVCLASS").unwrap_or_default();
                let inhalt = if paket.eq_ignore_ascii_case("ZDEMO_OBEN") {
                    TDEVC
                } else {
                    TDEVC_OHNE_VORGABE
                };
                return mit_kopfzeilen(
                    StatusCode::OK,
                    vec![("content-type", "application/xml".to_string())],
                    inhalt,
                );
            }
            let inhalt = if tabelle == Some("E070") && rumpf.contains("DEVK900124") {
                E070_AUFGABE
            } else if tabelle == Some("E070") {
                TABELLE_EINE_MEHR
            } else {
                TABELLE
            };
            mit_kopfzeilen(
                StatusCode::OK,
                vec![("content-type", "application/xml".to_string())],
                inhalt,
            )
        }
        // Die freie Vorschau führt nur ein `SELECT` aus. Alles andere quittiert
        // SAP mit derselben Ausnahme wie oben.
        "/sap/bc/adt/datapreview/freestyle" => {
            if zustand.vorschau_scheitert.swap(false, Ordering::SeqCst) {
                return antwort(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Die Datenvorschau ist nicht erreichbar.",
                );
            }
            if !ist_select(&rumpf) {
                return mit_kopfzeilen(
                    StatusCode::BAD_REQUEST,
                    vec![("content-type", "application/xml".to_string())],
                    DATENVORSCHAU_NUR_SELECT,
                );
            }
            let tabelle = from_tabelle(&rumpf);
            let spalten = select_spalten(&rumpf);
            if tabelle.eq_ignore_ascii_case("tadir") {
                // Gelöscht: `DELFLAG = 'X'` (oder der Eintrag ist ganz weg, wie
                // bei lokalen Objekten). Ein Objekt, an dem nichts geschah,
                // steht ohne Flag da. Wie bei SAP stehen **nur** die Spalten
                // der SELECT-Liste in der Antwort.
                let name = where_wert(&rumpf)
                    .unwrap_or_default()
                    .trim_matches('\'')
                    .to_ascii_uppercase();
                let lage = griff(&zustand.lage);
                let zustand_tadir = lage.geloescht.get(&name).copied().unwrap_or(Tadir::Steht);
                let paket = lage
                    .paket_je_objekt
                    .get(&name)
                    .cloned()
                    .unwrap_or_else(|| "$TMP".to_string());
                let objekt = where_feld(&rumpf, "OBJECT").unwrap_or_default();
                let del: &str = match zustand_tadir {
                    Tadir::Geloescht => "X",
                    Tadir::EintragWeg => "",
                    Tadir::GeloeschtAberSteht | Tadir::Steht => "",
                };
                let zeilen: Vec<Vec<(String, String)>> = if zustand_tadir == Tadir::EintragWeg {
                    Vec::new()
                } else {
                    vec![vec![
                        ("OBJECT".to_string(), objekt),
                        ("OBJ_NAME".to_string(), name),
                        ("DELFLAG".to_string(), del.to_string()),
                        ("DEVCLASS".to_string(), paket),
                    ]]
                };
                let inhalt = vorschau_xml(&spalten, &zeilen);
                return mit_kopfzeilen(
                    StatusCode::OK,
                    vec![("content-type", "application/xml".to_string())],
                    &inhalt,
                );
            }
            if tabelle.eq_ignore_ascii_case("tdevc") {
                let paket = where_feld(&rumpf, "DEVCLASS").unwrap_or_default();
                let lage = griff(&zustand.lage);
                let weg = lage
                    .geloescht
                    .get(&paket.to_ascii_uppercase())
                    .is_some_and(|stand| *stand != Tadir::Steht);
                let zeilen: Vec<Vec<(String, String)>> = if weg {
                    Vec::new()
                } else if paket.eq_ignore_ascii_case("ZDEMO_OBEN") {
                    vec![vec![
                        ("DEVCLASS".to_string(), "ZDEMO_OBEN".to_string()),
                        ("DLVUNIT".to_string(), "HOME".to_string()),
                        ("PDEVCLASS".to_string(), "ZA4H".to_string()),
                    ]]
                } else if lage.pakete.contains_key(&paket.to_ascii_uppercase()) {
                    vec![vec![
                        ("DEVCLASS".to_string(), paket.to_ascii_uppercase()),
                        ("DLVUNIT".to_string(), "LOCAL".to_string()),
                        ("PDEVCLASS".to_string(), String::new()),
                    ]]
                } else {
                    Vec::new()
                };
                let inhalt = vorschau_xml(&spalten, &zeilen);
                return mit_kopfzeilen(
                    StatusCode::OK,
                    vec![("content-type", "application/xml".to_string())],
                    &inhalt,
                );
            }
            if tabelle.eq_ignore_ascii_case("dwinactiv") {
                let art = where_feld(&rumpf, "OBJECT")
                    .unwrap_or_default()
                    .to_ascii_uppercase();
                let in_liste = rumpf.to_ascii_uppercase().contains(" IN (");
                let lage = griff(&zustand.lage);
                let mut zeilen: Vec<Vec<(String, String)>> = Vec::new();
                for teil in &lage.inaktiv {
                    let objekt_art = if teil.typ == "FUGR/FF" {
                        "FUNC"
                    } else {
                        "REPS"
                    };
                    if !art.is_empty() && objekt_art != art {
                        continue;
                    }
                    if objekt_art == "FUNC"
                        && in_liste
                        && !rumpf
                            .to_ascii_uppercase()
                            .contains(&format!("'{}'", teil.name.to_ascii_uppercase()))
                    {
                        continue;
                    }
                    zeilen.push(vec![
                        ("OBJECT".to_string(), objekt_art.to_string()),
                        ("OBJ_NAME".to_string(), teil.name.clone()),
                    ]);
                }
                let inhalt = vorschau_xml(&spalten, &zeilen);
                return mit_kopfzeilen(
                    StatusCode::OK,
                    vec![("content-type", "application/xml".to_string())],
                    &inhalt,
                );
            }
            if tabelle.eq_ignore_ascii_case("tfdir") {
                let pname = where_feld(&rumpf, "PNAME").unwrap_or_default();
                let gruppe = pname
                    .strip_prefix("SAPL")
                    .or_else(|| pname.strip_prefix("sapl"))
                    .unwrap_or_default()
                    .to_lowercase();
                let gruppen_url = format!("/sap/bc/adt/functions/groups/{gruppe}");
                let lage = griff(&zustand.lage);
                let zeilen: Vec<Vec<(String, String)>> = lage
                    .inaktiv
                    .iter()
                    .filter(|teil| {
                        teil.typ == "FUGR/FF" && teil.eltern_uri.eq_ignore_ascii_case(&gruppen_url)
                    })
                    .map(|teil| vec![("FUNCNAME".to_string(), teil.name.clone())])
                    .collect();
                let inhalt = vorschau_xml(&spalten, &zeilen);
                return mit_kopfzeilen(
                    StatusCode::OK,
                    vec![("content-type", "application/xml".to_string())],
                    &inhalt,
                );
            }
            let inhalt = if tabelle.eq_ignore_ascii_case("e070") && rumpf.contains("DEVK900124") {
                E070_AUFGABE
            } else if tabelle.eq_ignore_ascii_case("e070") {
                TABELLE_EINE_MEHR
            } else {
                TABELLE
            };
            mit_kopfzeilen(
                StatusCode::OK,
                vec![("content-type", "application/xml".to_string())],
                inhalt,
            )
        }
        "/sap/bc/adt/checkruns" => mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "application/xml".to_string())],
            SYNTAX,
        ),
        "/sap/bc/adt/abapunit/testruns" => mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "application/xml".to_string())],
            UNIT,
        ),
        "/sap/bc/adt/atc/runs" => mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "application/xml".to_string())],
            ATC_LAUF,
        ),
        "/sap/bc/adt/atc/worklists/WL4711" => mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "application/xml".to_string())],
            ATC_LISTE,
        ),
        "/sap/bc/adt/runtime/dumps" => mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "application/xml".to_string())],
            DUMPS,
        ),
        "/sap/bc/adt/runtime/dump/20260101-120000-1" => {
            // `text/plain` lehnt ADT für die Kopfdaten ab.
            if abfrage_annahme(&kopf) == Some("text/plain".to_string()) {
                return antwort(
                    StatusCode::NOT_ACCEPTABLE,
                    "Kein text/plain für diesen Pfad.",
                );
            }
            mit_kopfzeilen(
                StatusCode::OK,
                vec![("content-type", "application/xml".to_string())],
                DUMP_KOPF,
            )
        }
        "/sap/bc/adt/runtime/dump/20260101-120000-1/summary" => mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "text/html; charset=utf-8".to_string())],
            DUMP_SUMMARY,
        ),
        "/sap/bc/adt/runtime/dump/20260101-120000-1/formatted" => mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "text/plain; charset=utf-8".to_string())],
            DUMP_FORMATTED,
        ),
        "/sap/bc/adt/runtime/traces/abaptraces" => mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "application/xml".to_string())],
            TRACES,
        ),
        "/sap/bc/adt/runtime/traces/abaptraces/T0001/hitlist" => mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "application/xml".to_string())],
            HITLIST,
        ),
        "/sap/bc/adt/runtime/traces/abaptraces/T0001/statements" => mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "application/xml".to_string())],
            STATEMENTS,
        ),
        "/sap/bc/adt/cts/transportrequests" => mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "application/xml".to_string())],
            TRANSPORTE,
        ),
        "/sap/bc/adt/cts/transportrequests/DEVK900123" => mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "application/xml".to_string())],
            TRANSPORTDETAIL,
        ),
        "/sap/bc/adt/textelements/classes/zcl_demo/source/symbols" => mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "text/plain; charset=utf-8".to_string())],
            TEXTELEMENTE,
        ),
        "/sap/bc/adt/textelements/classes/zcl_demo/source/selections" => {
            antwort(StatusCode::NOT_FOUND, "Keine Selectionstexte.")
        }
        // Eine BAdI-Implementierung (`ENHO/XHB`, Paket C, Punkt 14).
        "/sap/bc/adt/enhancements/enhoxhb/zdemo_enh" => mit_kopfzeilen(
            StatusCode::OK,
            vec![(
                "content-type",
                "application/vnd.sap.adt.enh.enhoxhb.v4+xml".to_string(),
            )],
            ERWEITERUNG,
        ),
        // Eine HTML-Seite, wie das Portal sie auf einen Fehler schickt – für
        // den allgemeinen Leseaufruf (`abap_adt_get`, Paket C, Punkt 18).
        "/sap/bc/adt/core/htmlseite" => mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "text/html; charset=utf-8".to_string())],
            DUMP_SEITE,
        ),
        // BSP-/UI5-Dateien (Paket C, Punkt 17): Ordnerliste und Datei.
        _ if pfad.starts_with(BSP_WURZEL) => bsp(&pfad),
        // Technische Einstellungen einer Tabelle (Paket C, Punkt 16).
        "/sap/bc/adt/ddic/db/settings/ztable" => mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "application/xml".to_string())],
            TABELLENEINSTELLUNGEN,
        ),
        "/sap/bc/adt/ddic/db/settings/zfremd" => mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "application/xml".to_string())],
            TABELLENEINSTELLUNGEN_UNBEKANNT,
        ),
        // Eine Antwort in einer Form, die das Werkzeug nicht kennt: es gibt
        // dann den Rohtext aus, statt zu scheitern.
        "/sap/bc/adt/enhancements/enhoxhb/zdemo_fremd" => mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "application/xml".to_string())],
            ERWEITERUNG_UNBEKANNT,
        ),
        sonst => antwort(
            StatusCode::NOT_FOUND,
            &format!("Kein ADT-Endpunkt für {sonst}."),
        ),
    }
}

// ---------------------------------------------- Funktionsgruppen (Runde 3)

/// Ist diese Funktionsgruppe bekannt (angelegt oder die feste `zdemo_fg`)?
fn gruppe_bekannt(lage: &Lage, gruppe: &str) -> bool {
    gruppe.eq_ignore_ascii_case("zdemo_fg")
        || lage
            .angelegt
            .values()
            .any(|objekt| objekt.typ == "FUGR/F" && objekt.name.eq_ignore_ascii_case(gruppe))
}

/// Hält eine fremde Sitzung eine SAP-eigene Sperre auf diesem Argument?
fn fremde_sap_sperre(lage: &Lage, argument: &str, sitzung: &str) -> bool {
    lage.sap_sperren
        .iter()
        .any(|sperre| sperre.argument.eq_ignore_ascii_case(argument) && sperre.sitzung != sitzung)
}

/// Eine Funktionsgruppe, ein Include oder einen Funktionsbaustein anlegen.
fn fugr_anlegen(zustand: &Zustand, pfad: &str, rumpf: &str, sitzung: &str) -> Response {
    let name = attribut_wert(rumpf, "adtcore:name")
        .unwrap_or_default()
        .trim()
        .to_string();
    let mut lage = griff(&zustand.lage);
    if pfad == "/sap/bc/adt/functions/groups" {
        let url = format!("{pfad}/{}", name.to_lowercase());
        lage.angelegt.insert(
            url.to_lowercase(),
            Angelegt {
                name: name.to_uppercase(),
                typ: "FUGR/F".to_string(),
                url: url.clone(),
                gruppe: String::new(),
            },
        );
        return mit_kopfzeilen(StatusCode::CREATED, vec![("location", url)], "");
    }
    let (gruppe_pfad, art) = if let Some(gruppe) = pfad.strip_suffix("/includes") {
        (gruppe, "FUGR/I")
    } else if let Some(gruppe) = pfad.strip_suffix("/fmodules") {
        (gruppe, "FUGR/FF")
    } else {
        return antwort(StatusCode::NOT_FOUND, "Kein Anlegepfad.");
    };
    let gruppe = gruppe_pfad
        .strip_prefix("/sap/bc/adt/functions/groups/")
        .unwrap_or_default();
    if art == "FUGR/I" && !rumpf.contains("adtcore:type=\"FUGR/I\"") {
        return antwort(StatusCode::BAD_REQUEST, "Der Rumpf nennt kein Include.");
    }
    if art == "FUGR/FF" && !rumpf.contains("adtcore:type=\"FUGR/FF\"") {
        return antwort(
            StatusCode::BAD_REQUEST,
            "Der Rumpf nennt keinen Funktionsbaustein.",
        );
    }
    if name.is_empty() {
        return antwort(StatusCode::BAD_REQUEST, "Der Rumpf nennt keinen Namen.");
    }
    let hauptprogramm = format!("SAPL{}", gruppe.to_uppercase());
    if fremde_sap_sperre(&lage, &hauptprogramm, sitzung) {
        return antwort(
            StatusCode::BAD_REQUEST,
            &format!("Editing canceled: User {BENUTZER} is currently editing {hauptprogramm}"),
        );
    }
    if !gruppe_bekannt(&lage, gruppe) {
        return antwort(StatusCode::NOT_FOUND, "Keine solche Funktionsgruppe.");
    }
    let url = format!("{pfad}/{}", name.to_lowercase());
    lage.angelegt.insert(
        url.to_lowercase(),
        Angelegt {
            name: name.to_uppercase(),
            typ: art.to_string(),
            url: url.clone(),
            gruppe: gruppe.to_lowercase(),
        },
    );
    let gruppen_url = format!("/sap/bc/adt/functions/groups/{}", gruppe.to_lowercase());
    if art == "FUGR/I" {
        lage.inaktiv.push(InaktivTeil {
            uri: url.clone(),
            typ: "FUGR/I".to_string(),
            name: name.to_uppercase(),
            eltern_uri: gruppen_url.clone(),
            benutzer: BENUTZER.to_string(),
        });
        // SAP hängt das `INCLUDE` ans Rahmenprogramm – das ist jetzt inaktiv.
        lage.inaktiv.push(InaktivTeil {
            uri: format!("{gruppen_url}/source/main"),
            typ: "FUGR/I".to_string(),
            name: hauptprogramm,
            eltern_uri: gruppen_url,
            benutzer: BENUTZER.to_string(),
        });
    } else {
        lage.inaktiv.push(InaktivTeil {
            uri: url.clone(),
            typ: "FUGR/FF".to_string(),
            name: name.to_uppercase(),
            eltern_uri: gruppen_url,
            benutzer: BENUTZER.to_string(),
        });
    }
    mit_kopfzeilen(StatusCode::CREATED, vec![("location", url)], "")
}

/// Ein angelegtes Funktionsgruppen-Objekt als XML.
fn fugr_objekt_xml(objekt: &Angelegt) -> String {
    let gruppen_url = format!(
        "/sap/bc/adt/functions/groups/{}",
        objekt.gruppe.to_lowercase()
    );
    let gruppe = objekt.gruppe.to_uppercase();
    match objekt.typ.as_str() {
        "FUGR/F" => format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
<group:abapFunctionGroup xmlns:group=\"http://www.sap.com/adt/functions/groups\" \
  xmlns:adtcore=\"http://www.sap.com/adt/core\" \
  adtcore:name=\"{}\" adtcore:type=\"FUGR/F\" adtcore:description=\"Demo-Gruppe\" \
  adtcore:responsible=\"{}\" adtcore:language=\"DE\">\
  <adtcore:packageRef adtcore:name=\"$TMP\"/>\
</group:abapFunctionGroup>",
            objekt.name, BENUTZER
        ),
        "FUGR/I" => format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
<finclude:abapFunctionGroupInclude \
  xmlns:finclude=\"http://www.sap.com/adt/functions/fincludes\" \
  xmlns:adtcore=\"http://www.sap.com/adt/core\" \
  adtcore:name=\"{}\" adtcore:type=\"FUGR/I\" adtcore:description=\"Include\">\
  <adtcore:containerRef adtcore:name=\"{gruppe}\" adtcore:type=\"FUGR/F\" \
    adtcore:uri=\"{gruppen_url}\"/>\
</finclude:abapFunctionGroupInclude>",
            objekt.name
        ),
        _ => format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
<fmodule:abapFunctionModule \
  xmlns:fmodule=\"http://www.sap.com/adt/functions/fmodules\" \
  xmlns:adtcore=\"http://www.sap.com/adt/core\" \
  adtcore:name=\"{}\" adtcore:type=\"FUGR/FF\" adtcore:description=\"Baustein\">\
  <adtcore:containerRef adtcore:name=\"{gruppe}\" adtcore:type=\"FUGR/F\" \
    adtcore:uri=\"{gruppen_url}\"/>\
</fmodule:abapFunctionModule>",
            objekt.name
        ),
    }
}

/// Der kommentarreiche Rumpf, den SAP für einen frisch angelegten
/// Funktionsbaustein erzeugt (Kurzfassung).
fn funktionsbaustein_rumpf(name: &str) -> String {
    format!(
        "FUNCTION {}.\n\
*\"----------------------------------------------------------------------\n\
*\"*\"Lokale Schnittstelle:\n\
*\"  IMPORTING\n\
*\"     VALUE(IV_WERT) TYPE  I\n\
*\"  EXPORTING\n\
*\"     VALUE(EV_ERGEBNIS) TYPE  I\n\
*\"----------------------------------------------------------------------\n\
ENDFUNCTION.\n",
        name.to_lowercase()
    )
}

/// Liest die Adressen aus einer Aktivierungs-Anfrage.
fn aktivierungs_verweise(rumpf: &str) -> Vec<(String, String, String)> {
    rumpf
        .split("<adtcore:objectReference")
        .skip(1)
        .filter_map(|teil| {
            let block = teil.split('>').next().unwrap_or(teil);
            let uri = attribut_wert(block, "adtcore:uri")?;
            let typ = attribut_wert(block, "adtcore:type").unwrap_or_default();
            let name = attribut_wert(block, "adtcore:name").unwrap_or_default();
            Some((uri, typ, name))
        })
        .collect()
}

/// Die Inaktiv-Liste als XML (`GET /sap/bc/adt/activation/inactiveobjects`).
fn inaktive_xml(lage: &Lage) -> String {
    let mut text = String::from(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
<ioc:inactiveObjects xmlns:ioc=\"http://www.sap.com/adt/inactivectsobjects\" \
  xmlns:adtcore=\"http://www.sap.com/adt/core\">",
    );
    for teil in &lage.inaktiv {
        text.push_str(&format!(
            "<ioc:entry><ioc:object adtcore:name=\"{}\" adtcore:type=\"{}\" ioc:user=\"{}\">\
<ioc:ref adtcore:uri=\"{}\" adtcore:type=\"{}\" adtcore:name=\"{}\" \
adtcore:parentUri=\"{}\"/></ioc:object></ioc:entry>",
            teil.name, teil.typ, teil.benutzer, teil.uri, teil.typ, teil.name, teil.eltern_uri
        ));
    }
    text.push_str("</ioc:inactiveObjects>");
    text
}

/// Eine Aktivierung: bei einer Funktionsgruppe fallen die Teile aus der
/// Inaktiv-Liste (außer sie haben einen Syntaxfehler – dann bleibt der Teil).
fn aktivieren(zustand: &Zustand, rumpf: &str, sitzung: &str) -> String {
    let verweise = aktivierungs_verweise(rumpf);
    let mut lage = griff(&zustand.lage);
    lage.sap_sperren.push(SapSperre {
        name: "E_ABAP_GENPH".to_string(),
        argument: "~CL_KI_QV_ACT".to_string(),
        sitzung: sitzung.to_string(),
    });
    if verweise
        .iter()
        .any(|(uri, _, _)| uri.contains("/functions/groups/"))
    {
        let uris: Vec<String> = verweise
            .iter()
            .map(|(uri, _, _)| uri.trim().to_ascii_lowercase())
            .collect();
        let gruppen_urls: Vec<String> = verweise
            .iter()
            .filter(|(_, typ, _)| typ == "FUGR/F")
            .map(|(uri, _, _)| uri.trim().to_ascii_lowercase())
            .collect();
        let alt = std::mem::take(&mut lage.inaktiv);
        let mut uebrig: Vec<InaktivTeil> = Vec::new();
        let mut fehler: Vec<String> = Vec::new();
        for teil in alt {
            let teil_uri = teil.uri.to_ascii_lowercase();
            let direkt = uris.iter().any(|uri| uri == &teil_uri);
            // Eine aktivierte Gruppe nimmt ihr Rahmenprogramm mit.
            let mit_der_gruppe = teil.typ == "FUGR/I"
                && teil.uri.ends_with("/source/main")
                && gruppen_urls
                    .iter()
                    .any(|uri| uri == &teil.eltern_uri.to_ascii_lowercase());
            if !direkt && !mit_der_gruppe {
                uebrig.push(teil);
                continue;
            }
            let quelle = lage
                .geschrieben
                .get(&format!("{}/source/main", teil.uri))
                .cloned()
                .unwrap_or_default();
            if quelle.contains("SYNTAXFEHLER") {
                fehler.push(format!(
                    "Die Anweisung SYNTAXFEHLER ist unbekannt (in {}).",
                    teil.name
                ));
                uebrig.push(teil);
            }
        }
        lage.inaktiv = uebrig;
        if fehler.is_empty() {
            return "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
<chkl:messages xmlns:chkl=\"http://www.sap.com/abapxml/checklist\">\
<chkl:properties checkExecuted=\"true\" activationExecuted=\"true\" \
  generationExecuted=\"true\"/></chkl:messages>"
                .to_string();
        }
        let meldungen: String = fehler
            .iter()
            .map(|text| {
                format!(
                    "<chkl:msg type=\"E\" line=\"7\" id=\"E01\"><chkl:shortText>\
                     <chkl:txt>{text}</chkl:txt></chkl:shortText></chkl:msg>"
                )
            })
            .collect();
        return format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
<chkl:messages xmlns:chkl=\"http://www.sap.com/abapxml/checklist\">\
<chkl:properties checkExecuted=\"true\" activationExecuted=\"false\" \
  generationExecuted=\"false\"/>{meldungen}</chkl:messages>"
        );
    }
    if rumpf.contains("/ddic/") {
        AKTIVIERUNG_OHNE_MELDUNG.to_string()
    } else {
        AKTIVIERUNG.to_string()
    }
}

/// Struktur und Quelltext eines angelegten Funktionsgruppen-Objekts.
fn fugr_lesen(zustand: &Zustand, pfad: &str, kopf: &HeaderMap) -> Option<Response> {
    let lage = griff(&zustand.lage);
    if let Some(basis) = pfad.strip_suffix("/source/main") {
        let basis_klein = basis.to_lowercase();
        let objekt = lage.angelegt.get(&basis_klein).cloned();
        let ist_gruppe = basis.eq_ignore_ascii_case("/sap/bc/adt/functions/groups/zdemo_fg");
        if objekt.is_none() && !ist_gruppe {
            return None;
        }
        let annahme = abfrage_annahme(kopf).unwrap_or_default();
        let erlaubt =
            annahme.contains("text/plain") || annahme.trim() == "*/*" || annahme.trim().is_empty();
        if !erlaubt {
            return Some(antwort(
                StatusCode::NOT_ACCEPTABLE,
                "The message content is not acceptable. Accepted content types: text/plain",
            ));
        }
        let inhalt = if let Some(geschrieben) = lage.geschrieben.get(pfad) {
            geschrieben.clone()
        } else if let Some(objekt) = &objekt {
            if objekt.typ == "FUGR/FF" {
                funktionsbaustein_rumpf(&objekt.name)
            } else {
                format!("INCLUDE {}.\r\n", objekt.name.to_lowercase())
            }
        } else {
            "INCLUDE lzdemo_fgf01.\r\n".to_string()
        };
        return Some(mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "text/plain; charset=utf-8".to_string())],
            &inhalt,
        ));
    }
    let objekt = lage
        .angelegt
        .get(&pfad.to_lowercase())
        .cloned()
        .or_else(|| {
            if pfad.starts_with("/sap/bc/adt/programs/includes/") {
                let name = pfad.rsplit('/').next().unwrap_or_default();
                lage.angelegt
                    .values()
                    .find(|objekt| objekt.typ == "FUGR/I" && objekt.name.eq_ignore_ascii_case(name))
                    .cloned()
            } else {
                None
            }
        })?;
    Some(mit_kopfzeilen(
        StatusCode::OK,
        vec![("content-type", "application/xml".to_string())],
        &fugr_objekt_xml(&objekt),
    ))
}

/// Die Wurzel des BSP-Ablagedienstes in der Attrappe.
const BSP_WURZEL: &str = "/sap/bc/adt/filestore/ui5-bsp/objects/";

/// BSP-/UI5-Dateien: Ordnerliste und Datei (Paket C, Punkt 17).
///
/// Wie ein echtes System vergleicht die Attrappe den Objektpfad **ohne**
/// Rücksicht auf Groß- und Kleinschreibung: SAP führt die App-Namen groß
/// (`ZAPP`), die Werkzeuge geben sie unverändert weiter.
fn bsp(pfad: &str) -> Response {
    let rest = pfad
        .strip_prefix(BSP_WURZEL)
        .unwrap_or_default()
        .to_lowercase();
    match rest.as_str() {
        "zapp/content" => mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "application/xml".to_string())],
            BSP_LISTE,
        ),
        "zapp%2fwebapp/component.js/content" => mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "text/javascript".to_string())],
            BSP_DATEI,
        ),
        "zapp%2fwebapp/xml/leer.xml/content" => mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "application/xml".to_string())],
            "",
        ),
        sonst => antwort(
            StatusCode::NOT_FOUND,
            &format!("Keine Datei {sonst} im Ablagedienst."),
        ),
    }
}

/// Das Discovery-Dokument; ohne Klassenlauf fehlt der Dienst darin.
fn discovery(mit_klassenlauf: bool) -> String {
    if mit_klassenlauf {
        return DISCOVERY.to_string();
    }
    DISCOVERY.replace(KLASSENLAUF_DIENST, "")
}

/// Eine Klasse mit `IF_OO_ADT_CLASSRUN` ausführen.
///
/// Wie ein echtes System: die Ausgabe ist der Rumpf. Zwei Sonderfälle:
/// `YCL_DUMP_RUN` läuft in einen Kurzspeicherauszug (HTTP 500 mit HTML-Seite,
/// wie das Portal sie schickt), `YCL_LEER_RUN` schreibt nichts.
fn klassenlauf(pfad: &str) -> Response {
    let name = pfad
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    match name.as_str() {
        "YCL_DUMP_RUN" => mit_kopfzeilen(
            StatusCode::INTERNAL_SERVER_ERROR,
            vec![("content-type", "text/html; charset=utf-8".to_string())],
            DUMP_SEITE,
        ),
        "YCL_LEER_RUN" => mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "text/plain; charset=utf-8".to_string())],
            "",
        ),
        _ => mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "text/plain; charset=utf-8".to_string())],
            KLASSENLAUF_AUSGABE,
        ),
    }
}

/// Der `Accept`-Kopf eines Aufrufs, klein.
fn abfrage_annahme(kopf: &HeaderMap) -> Option<String> {
    kopf_zeile(kopf, "accept").map(|wert| wert.to_lowercase())
}

/// Die Sitzungskennung aus dem Keks der Attrappe.
fn sitzungs_id(cookie: &str) -> String {
    cookie
        .split(';')
        .filter_map(|teil| teil.trim().split_once('='))
        .find(|(name, _)| name.trim().eq_ignore_ascii_case("SAP_SESSIONID_DEV_100"))
        .map(|(_, wert)| wert.trim().to_string())
        .unwrap_or_default()
}

/// Die Anlegepfade, die die Attrappe kennt (`api/objectcreator.js`).
const ANLEGEPFADE: [&str; 11] = [
    "/sap/bc/adt/oo/classes",
    "/sap/bc/adt/oo/interfaces",
    "/sap/bc/adt/programs/programs",
    "/sap/bc/adt/programs/includes",
    "/sap/bc/adt/functions/groups",
    "/sap/bc/adt/ddic/tables",
    "/sap/bc/adt/ddic/structures",
    "/sap/bc/adt/ddic/tabletypes",
    "/sap/bc/adt/ddic/dataelements",
    "/sap/bc/adt/ddic/domains",
    "/sap/bc/adt/ddic/ddl/sources",
];

/// Ein Objekt sperren: nur diese Sitzung darf es danach schreiben.
fn lock_aufnehmen(zustand: &Zustand, objekt_url: &str, sitzung: &str) -> Response {
    let mut lage = griff(&zustand.lage);
    if lage.locks.contains_key(objekt_url) {
        return antwort(StatusCode::CONFLICT, "Das Objekt ist schon gesperrt.");
    }
    lage.lock_zaehler += 1;
    let handle = format!("LH{}", lage.lock_zaehler);
    // ZCL_DEMO liegt in $TMP und braucht keinen Transport; alles andere schon.
    let lokal = objekt_url.ends_with("zcl_demo");
    let auftrag = if lokal {
        String::new()
    } else {
        "DEVK900123".to_string()
    };
    lage.locks.insert(
        objekt_url.to_string(),
        Gesperrt {
            handle: handle.clone(),
            sitzung: sitzung.to_string(),
            auftrag: auftrag.clone(),
        },
    );
    let daten = if lokal {
        format!("<asx:values><DATA><LOCK_HANDLE>{handle}</LOCK_HANDLE><IS_LOCAL>X</IS_LOCAL></DATA></asx:values>")
    } else {
        format!(
            "<asx:values><DATA><LOCK_HANDLE>{handle}</LOCK_HANDLE><CORRNR>{auftrag}</CORRNR></DATA></asx:values>"
        )
    };
    mit_kopfzeilen(
        StatusCode::OK,
        vec![("content-type", "application/xml".to_string())],
        &format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<asx:abap xmlns:asx=\"http://www.sap.com/abapxml\" version=\"1.0\">{daten}</asx:abap>"
        ),
    )
}

/// Ein Objekt entsperren: nur die Sitzung, die gesperrt hat, und nur mit
/// ihrem Handle.
fn lock_freigeben(
    zustand: &Zustand,
    objekt_url: &str,
    abfrage: &BTreeMap<String, String>,
    sitzung: &str,
) -> Response {
    let handle = abfrage.get("lockHandle").cloned().unwrap_or_default();
    let mut lage = griff(&zustand.lage);
    let bekannt = lage
        .locks
        .get(objekt_url)
        .map(|sperre| (sperre.handle.clone(), sperre.sitzung.clone()));
    match bekannt {
        None => antwort(StatusCode::CONFLICT, "Das Objekt ist nicht gesperrt."),
        Some((gesperrt_mit, gesperrt_von)) if gesperrt_mit != handle || gesperrt_von != sitzung => {
            antwort(
                StatusCode::LOCKED,
                "Die Sperre gehört zu einer anderen Sitzung oder der Handle stimmt nicht.",
            )
        }
        Some(_) => {
            lage.locks.remove(objekt_url);
            lage.unlocks += 1;
            antwort(StatusCode::OK, "Entsperrt.")
        }
    }
}

/// Den Objektnamen aus einer Textelemente-Adresse lesen.
fn textelement_objekt(pfad: &str) -> Option<String> {
    for art in ["/classes/", "/programs/", "/functiongroups/"] {
        if let Some(rest) = pfad.split(art).nth(1) {
            return rest.split('/').next().map(str::to_string);
        }
    }
    None
}

/// Die Sperre, die zu einem schreibenden Aufruf passt (gleiches Objekt).
///
/// Zuerst zählt die Adresse: die Sperre liegt auf dem Objekt, unter dem der
/// Pfad liegt (`/ddic/tables/ztable` und `…/ztable/source/main`). Textelemente
/// sprechen das Objekt dagegen mitten in der Adresse an – dafür gibt es die
/// Suche über den Namen.
fn sperre_zu(lage: &Lage, pfad: &str) -> Option<Gesperrt> {
    if let Some((_, sperre)) = lage.locks.iter().find(|(url, _)| {
        pfad == url.as_str()
            || pfad
                .strip_prefix(url.as_str())
                .is_some_and(|rest| rest.starts_with('/'))
    }) {
        return Some(sperre.clone());
    }
    let name = textelement_objekt(pfad);
    let treffer = match &name {
        Some(name) => lage
            .locks
            .iter()
            .find(|(url, _)| url.rsplit('/').next() == Some(name.as_str())),
        None => None,
    };
    treffer.map(|(_, sperre)| sperre.clone())
}

/// Quelltext oder Textelemente schreiben (`PUT`).
fn schreiben(
    zustand: &Zustand,
    pfad: &str,
    abfrage: &BTreeMap<String, String>,
    rumpf: &str,
    sitzung: &str,
) -> Response {
    if let Some(abweisung) = schreib_sperre(zustand, pfad, abfrage, sitzung) {
        return abweisung;
    }
    griff(&zustand.lage)
        .geschrieben
        .insert(pfad.to_string(), rumpf.to_string());
    antwort(StatusCode::OK, "Gespeichert.")
}

/// Darf diese Sitzung mit diesem Handle auf diesen Pfad schreiben?
///
/// Wie bei SAP: die Sperre gehört der Sitzung, der Handle muss stimmen, und ein
/// `PUT` ohne Sperre bekommt `423`. `Some(Antwort)` heißt „abgelehnt“.
fn schreib_sperre(
    zustand: &Zustand,
    pfad: &str,
    abfrage: &BTreeMap<String, String>,
    sitzung: &str,
) -> Option<Response> {
    let handle = abfrage.get("lockHandle").cloned().unwrap_or_default();
    let lage = griff(&zustand.lage);
    let Some(sperre) = sperre_zu(&lage, pfad) else {
        return Some(antwort(
            StatusCode::LOCKED,
            "Das Objekt ist nicht gesperrt.",
        ));
    };
    drop(lage);
    if sperre.sitzung != sitzung || sperre.handle != handle {
        return Some(antwort(
            StatusCode::LOCKED,
            "Die Sperre gehört zu einer anderen Sitzung oder der Handle stimmt nicht.",
        ));
    }
    if zustand.put_scheitert.swap(false, Ordering::SeqCst) {
        return Some(antwort(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Der Quelltext ließ sich nicht speichern.",
        ));
    }
    None
}

/// Ein DDIC-Objekt als XML lesen.
///
/// Bekannt sind die beiden Objekte aus den Vorlagen; nach einem `PUT` kommt
/// genau das zurück, was geschrieben wurde (so prüfen die Tests den Rundlauf).
fn ddic_lesen(zustand: &Zustand, pfad: &str) -> Response {
    let bekannt = griff(&zustand.lage)
        .ddic
        .get(pfad)
        .cloned()
        .or_else(|| ddic_vorlage(pfad));
    match bekannt {
        Some(xml) => mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", ddic_medientyp(pfad).to_string())],
            &xml,
        ),
        None => antwort(
            StatusCode::NOT_FOUND,
            &format!("Das DDIC-Objekt zu {pfad} gibt es in der Attrappe nicht."),
        ),
    }
}

/// Ein DDIC-Objekt als XML schreiben (`PUT`, nur mit der Sperre dieser Sitzung).
fn ddic_schreiben(
    zustand: &Zustand,
    pfad: &str,
    abfrage: &BTreeMap<String, String>,
    rumpf: &str,
    sitzung: &str,
) -> Response {
    if let Some(abweisung) = schreib_sperre(zustand, pfad, abfrage, sitzung) {
        return abweisung;
    }
    griff(&zustand.lage)
        .ddic
        .insert(pfad.to_string(), rumpf.to_string());
    antwort(StatusCode::OK, "Gespeichert.")
}

/// Der Medientyp, den ADT für dieses DDIC-Objekt führt (v2+xml).
fn ddic_medientyp(pfad: &str) -> &'static str {
    if pfad.starts_with("/sap/bc/adt/ddic/domains/") {
        "application/vnd.sap.adt.domains.v2+xml"
    } else if pfad.starts_with("/sap/bc/adt/ddic/tabletypes/") {
        "application/vnd.sap.adt.tabletype.v1+xml"
    } else {
        "application/vnd.sap.adt.dataelements.v2+xml"
    }
}

/// Die beiden DDIC-Objekte, die die Attrappe von sich aus kennt.
fn ddic_vorlage(pfad: &str) -> Option<String> {
    match pfad {
        "/sap/bc/adt/ddic/domains/zdom" => Some(DOMAENE.to_string()),
        "/sap/bc/adt/ddic/dataelements/zde" => Some(DATENELEMENT.to_string()),
        _ => None,
    }
}

/// Ein Objekt löschen (`DELETE <objekt-url>?lockHandle=…`).
///
/// Wie bei SAP: nur mit der Sperre **dieser** Sitzung, und danach ist die
/// Sperre weg. Merkt sich, wie TADIR das Objekt danach führt.
fn loeschen(
    zustand: &Zustand,
    pfad: &str,
    abfrage: &BTreeMap<String, String>,
    sitzung: &str,
) -> Response {
    let handle = abfrage.get("lockHandle").cloned().unwrap_or_default();
    let mut lage = griff(&zustand.lage);
    let Some(sperre) = lage.locks.get(pfad).cloned() else {
        return antwort(StatusCode::LOCKED, "Das Objekt ist nicht gesperrt.");
    };
    if sperre.sitzung != sitzung || sperre.handle != handle {
        return antwort(
            StatusCode::LOCKED,
            "Die Sperre gehört zu einer anderen Sitzung oder der Handle stimmt nicht.",
        );
    }
    if zustand.delete_scheitert.swap(false, Ordering::SeqCst) {
        return antwort(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Das Objekt ließ sich nicht löschen.",
        );
    }
    let name = pfad
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    // Ein Paket mit Inhalt lehnt SAP ab – die Sperre bleibt stehen.
    if pfad.starts_with("/sap/bc/adt/packages/")
        && lage
            .paket_je_objekt
            .values()
            .any(|paket| paket.eq_ignore_ascii_case(&name))
    {
        return antwort(
            StatusCode::BAD_REQUEST,
            &format!("Das Paket {name} enthält Objekte und kann nicht gelöscht werden."),
        );
    }
    // SAP gibt die Sperre mit dem Löschen frei.
    lage.locks.remove(pfad);
    // Beim Löschen einer Funktionsgruppe hält die Sitzung danach `TRDIR`
    // (`SAPL<fg>`) – eine Sperre ohne Lock-Handle, die nur mit der Sitzung geht.
    if let Some(gruppe) = pfad
        .strip_prefix("/sap/bc/adt/functions/groups/")
        .filter(|rest| !rest.contains('/') && !rest.is_empty())
    {
        lage.sap_sperren.push(SapSperre {
            name: "TRDIR".to_string(),
            argument: format!("SAPL{}", gruppe.to_uppercase()),
            sitzung: sitzung.to_string(),
        });
    }
    let stand = if zustand.tadir_bleibt.load(Ordering::SeqCst) {
        Tadir::GeloeschtAberSteht
    } else if zustand.tadir_weg.load(Ordering::SeqCst) {
        Tadir::EintragWeg
    } else {
        Tadir::Geloescht
    };
    lage.geloescht.insert(name, stand);
    antwort(StatusCode::OK, "Gelöscht.")
}

/// Der Paketwechsel: `step=evaluate|preview|execute`.
///
/// Wie ADT: jeder Schritt bekommt den Entwurf des vorigen als Rumpf, und ohne
/// Zielpaket im Entwurf gibt es kein `preview`/`execute`. Die Antwort nennt das
/// Objekt aus dem Rumpf und – wie SAP – das Ziel **zweimal**; der letzte Schritt
/// schreibt das Paket in „TADIR“.
fn refactoring_wechsel(
    zustand: &Zustand,
    abfrage: &BTreeMap<String, String>,
    rumpf: &str,
    _sitzung: &str,
) -> Response {
    let step = abfrage.get("step").map(String::as_str).unwrap_or_default();
    // Die Relation verlangt SAP in jedem Schritt (Rückmeldung vom echten System).
    if abfrage.get("rel").map(String::as_str)
        != Some("http://www.sap.com/adt/relations/refactoring/changepackage")
    {
        return antwort(StatusCode::BAD_REQUEST, "Parameter rel could not be found.");
    }
    if step == "evaluate" {
        // Die Objektadresse gehört dazu.
        if !rumpf.contains("adtcore:objectReference") {
            return antwort(StatusCode::BAD_REQUEST, "Kein Objekt im Rumpf.");
        }
    } else if step != "preview" && step != "execute" {
        return antwort(
            StatusCode::BAD_REQUEST,
            &format!("Unbekannter Schritt {step}."),
        );
    }

    let name = attribut_wert(rumpf, "adtcore:name").unwrap_or_default();
    let uri = attribut_wert(rumpf, "adtcore:uri").unwrap_or_default();
    let typ = attribut_wert(rumpf, "adtcore:type").unwrap_or_default();
    let altes_paket = attribut_wert(rumpf, "adtcore:packageName").unwrap_or_default();
    let ziel = attribut_wert(rumpf, "newPackage").unwrap_or_default();
    if step != "evaluate" && ziel.is_empty() {
        return antwort(
            StatusCode::BAD_REQUEST,
            "Der Entwurf nennt kein Zielpaket (newPackage).",
        );
    }

    if step == "execute" {
        // „ZBLOCKIERT“ ist der Fall, den SAP mit `200` beantwortet und nicht
        // ausführt: TADIR behält dann das alte Paket.
        if !ziel.eq_ignore_ascii_case("ZBLOCKIERT") {
            griff(&zustand.lage)
                .paket_je_objekt
                .insert(name.to_ascii_uppercase(), ziel.to_uppercase());
        }
    }
    // ADT gibt den Entwurf zurück, schon mit dem Ziel an beiden Stellen.
    let inhalt = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
<generic:genericRefactoring xmlns:generic=\"http://www.sap.com/adt/generic/refactoring\"\n\
  xmlns:adtcore=\"http://www.sap.com/adt/core\" generic:newPackage=\"{ziel}\">\n\
  <generic:transport generic:transport=\"\"/>\n\
  <adtcore:objectReference adtcore:uri=\"{uri}\" adtcore:type=\"{typ}\" adtcore:name=\"{name}\"\n\
    adtcore:packageName=\"{altes_paket}\" generic:newPackage=\"{ziel}\"/>\n\
</generic:genericRefactoring>"
    );
    mit_kopfzeilen(
        StatusCode::OK,
        vec![("content-type", "application/xml".to_string())],
        &inhalt,
    )
}

/// Macht Text für XML unschädlich.
fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Die Spalten der SELECT-Liste (`SELECT a, b FROM …`). Leer bei `SELECT *`.
fn select_spalten(rumpf: &str) -> Vec<String> {
    let gross = rumpf.to_ascii_uppercase();
    let Some(anfang) = gross.find("SELECT") else {
        return Vec::new();
    };
    let rest = &rumpf[anfang + 6..];
    let gross_rest = rest.to_ascii_uppercase();
    let Some(ende) = gross_rest.find(" FROM ") else {
        return Vec::new();
    };
    let liste = rest[..ende].trim();
    if liste == "*" {
        return Vec::new();
    }
    liste
        .split(',')
        .map(|spalte| {
            let spalte = spalte.trim();
            let spalte = spalte.split_whitespace().next().unwrap_or(spalte);
            spalte.to_ascii_uppercase()
        })
        .filter(|spalte| !spalte.is_empty())
        .collect()
}

/// Eine Datenvorschau-Antwort mit genau den Spalten der SELECT-Liste.
///
/// Wie SAP: was nicht im `SELECT` steht, fehlt auch in der Antwort – ein
/// Werkzeug, das eine andere Spalte erwartet, fällt damit im Test auf.
fn vorschau_xml(spalten: &[String], zeilen: &[Vec<(String, String)>]) -> String {
    let namen: Vec<String> = if spalten.is_empty() {
        zeilen
            .first()
            .map(|zeile| zeile.iter().map(|(name, _)| name.clone()).collect())
            .unwrap_or_default()
    } else {
        spalten.to_vec()
    };
    let mut text = String::from(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
<dataPreview:tableData xmlns:dataPreview=\"http://www.sap.com/adt/dataPreview\">",
    );
    for spalte in &namen {
        text.push_str("<dataPreview:columns><dataPreview:metadata dataPreview:name=\"");
        text.push_str(&xml_escape(spalte));
        text.push_str("\" dataPreview:type=\"C\"/><dataPreview:dataSet>");
        for zeile in zeilen {
            let wert = zeile
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(spalte))
                .map(|(_, wert)| wert.as_str())
                .unwrap_or_default();
            text.push_str("<dataPreview:data>");
            text.push_str(&xml_escape(wert));
            text.push_str("</dataPreview:data>");
        }
        text.push_str("</dataPreview:dataSet></dataPreview:columns>");
    }
    text.push_str("</dataPreview:tableData>");
    text
}

/// Der Wert hinter `OBJ_NAME = '` aus einem `WHERE` der Datenvorschau.
fn where_wert(rumpf: &str) -> Option<String> {
    where_feld(rumpf, "OBJ_NAME")
}

/// Der Wert hinter `<feld> = '` aus einem `WHERE` der Datenvorschau.
///
/// Feldnamen sind ohne Rücksicht auf Groß-/Kleinschreibung gesucht – ABAP SQL
/// kennt keinen Unterschied, und ein `SELECT` schreibt sie klein.
fn where_feld(rumpf: &str, feld: &str) -> Option<String> {
    let gross = rumpf.to_ascii_uppercase();
    let suche = format!("{} = '", feld.to_ascii_uppercase());
    let anfang = gross.find(&suche)? + suche.len();
    rumpf[anfang..].split('\'').next().map(str::to_string)
}

/// Beginnt der Rumpf (nach Leerraum und Kommentaren) mit `SELECT`?
fn ist_select(rumpf: &str) -> bool {
    rumpf
        .trim_start()
        .get(..6)
        .is_some_and(|anfang| anfang.eq_ignore_ascii_case("select"))
}

/// Die Tabelle hinter `FROM` einer freien Abfrage.
fn from_tabelle(rumpf: &str) -> String {
    rumpf
        .split_ascii_whitespace()
        .skip_while(|wort| !wort.eq_ignore_ascii_case("from"))
        .nth(1)
        .unwrap_or_default()
        .trim_matches(|zeichen: char| zeichen == '\'' || zeichen == '"')
        .to_string()
}

/// Ein Klassen-Include lesen: nur als Klartext, und nur wenn es da ist.
fn include_lesen(zustand: &Zustand, pfad: &str, kopf: &HeaderMap) -> Response {
    if abfrage_annahme(kopf).as_deref() != Some("text/plain") {
        // So antwortet ein echtes System auf `*/*` bei einem Include.
        return antwort(
            StatusCode::NOT_ACCEPTABLE,
            "Accepted content types: text/plain",
        );
    }
    let art = pfad.rsplit('/').next().unwrap_or_default();
    let lage = griff(&zustand.lage);
    // Geschrieben wird unter der Adresse des Includes selbst; wer es danach
    // liest, bekommt genau diesen Quelltext (Rundlauf).
    if let Some(inhalt) = lage.geschrieben.get(pfad) {
        return mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "text/plain; charset=utf-8".to_string())],
            inhalt,
        );
    }
    let inhalt = match art {
        "main" | "implementations" => Some(QUELLTEXT.to_string()),
        "definitions" => Some(DEFINITIONS.to_string()),
        // `macros` gibt es in dieser Klasse nicht – wie ein echtes System
        // antwortet die Attrappe mit 404 und einem irreführenden Text.
        "macros" => None,
        _ => lage.includes.get(pfad).cloned(),
    };
    match inhalt {
        Some(inhalt) => mit_kopfzeilen(
            StatusCode::OK,
            vec![("content-type", "text/plain; charset=utf-8".to_string())],
            &inhalt,
        ),
        // Genau die Meldung, die den Agenten bisher in die Irre geführt hat.
        None => antwort(
            StatusCode::NOT_FOUND,
            "Die Klasse ZCL_DEMO hat keine inaktive Version (CCAU).",
        ),
    }
}

/// Ein Klassen-Include anlegen (`POST <klassen-url>/includes`).
///
/// Ein zweiter Anlauf auf ein vorhandenes Include scheitert bei SAP mit
/// „could not be successfully created“ – die Attrappe tut dasselbe.
fn include_anlegen(zustand: &Zustand, pfad: &str, rumpf: &str) -> Response {
    let art = attribut_wert(rumpf, "class:includeType").unwrap_or_default();
    if art.is_empty() {
        return antwort(StatusCode::BAD_REQUEST, "includeType fehlt.");
    }
    let include = format!("{pfad}/{art}");
    let mut lage = griff(&zustand.lage);
    if lage.includes.contains_key(&include) {
        return mit_kopfzeilen(
            StatusCode::BAD_REQUEST,
            vec![("content-type", "application/xml".to_string())],
            INCLUDE_FEHLER,
        );
    }
    lage.includes.insert(include, String::new());
    mit_kopfzeilen(
        StatusCode::CREATED,
        vec![("content-type", "application/xml".to_string())],
        "",
    )
}

/// Ein Objekt anlegen: `201` mit `Location`.
fn anlegen(pfad: &str, rumpf: &str) -> Response {
    let name = attribut_wert(rumpf, "adtcore:name").unwrap_or_else(|| "zobjekt".to_string());
    mit_kopfzeilen(
        StatusCode::CREATED,
        vec![
            ("location", format!("{pfad}/{}", name.to_lowercase())),
            ("content-type", "text/plain; charset=utf-8".to_string()),
        ],
        "",
    )
}

/// Der erste Attributwert `name="…"` aus einem XML-Rumpf.
fn attribut_wert(rumpf: &str, name: &str) -> Option<String> {
    let suche = format!("{name}=\"");
    let rest = rumpf.split(&suche).nth(1)?;
    rest.split('"').next().map(str::to_string)
}

fn kopf_zeile(kopf: &HeaderMap, name: &str) -> Option<String> {
    kopf.get(name)
        .and_then(|wert| wert.to_str().ok())
        .map(str::to_string)
}

fn antwort(status: StatusCode, text: &str) -> Response {
    mit_kopfzeilen(
        status,
        vec![("content-type", "text/plain; charset=utf-8".to_string())],
        text,
    )
}

fn mit_kopfzeilen(status: StatusCode, kopfzeilen: Vec<(&str, String)>, text: &str) -> Response {
    let mut bauen = Response::builder().status(status);
    for (name, wert) in kopfzeilen {
        bauen = bauen.header(name, wert);
    }
    bauen
        .body(Body::from(text.to_string()))
        .expect("Antwort der Attrappe")
}

/// Der erwartete `Authorization`-Kopf (HTTP Basic).
fn basic() -> &'static str {
    // DEVELOPER:attrappe-4711, base64-kodiert.
    "Basic REVWRUxPUEVSOmF0dHJhcHBlLTQ3MTE="
}

/// Abfrageparameter dekodieren (`+` ist ein Leerzeichen, `%XX` ein Zeichen).
fn parameter(roh: &str) -> BTreeMap<String, String> {
    let mut alle = BTreeMap::new();
    for paar in roh.split('&').filter(|paar| !paar.is_empty()) {
        let (name, wert) = match paar.split_once('=') {
            Some((name, wert)) => (name, wert),
            None => (paar, ""),
        };
        alle.insert(dekodiere(name), dekodiere(wert));
    }
    alle
}

fn dekodiere(wert: &str) -> String {
    let bytes = wert.as_bytes();
    let mut ergebnis = Vec::with_capacity(bytes.len());
    let mut stelle = 0;
    while stelle < bytes.len() {
        match bytes[stelle] {
            b'+' => {
                ergebnis.push(b' ');
                stelle += 1;
            }
            b'%' if stelle + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[stelle + 1..stelle + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(zeichen) => {
                        ergebnis.push(zeichen);
                        stelle += 3;
                    }
                    Err(_) => {
                        ergebnis.push(b'%');
                        stelle += 1;
                    }
                }
            }
            zeichen => {
                ergebnis.push(zeichen);
                stelle += 1;
            }
        }
    }
    String::from_utf8_lossy(&ergebnis).to_string()
}

// ------------------------------------------------------------- Antworten

const GRAPH: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<compatibility:graph xmlns:compatibility="http://www.sap.com/adt/compatibility">
  <compatibility:nodes>
    <compatibility:node compatibility:name="ObjectModel" compatibility:nameSpace="com.sap.adt"/>
  </compatibility:nodes>
  <compatibility:edges/>
</compatibility:graph>"#;

/// Der Eintrag, den ein System mit `IF_OO_ADT_CLASSRUN` im Discovery-Dokument
/// führt. Fehlt er, kennt das System den Dienst nicht.
const KLASSENLAUF_DIENST: &str = "    <app:collection href=\"/sap/bc/adt/oo/classrun\"><atom:title>Klassenlauf</atom:title></app:collection>\n";

const DISCOVERY: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<app:service xmlns:app="http://www.w3.org/2007/app" xmlns:atom="http://www.w3.org/2005/Atom">
  <app:workspace>
    <atom:title>Objekte</atom:title>
    <app:collection href="/sap/bc/adt/oo/classrun"><atom:title>Klassenlauf</atom:title></app:collection>
    <app:collection href="/sap/bc/adt/repository/informationsystem/search"><atom:title>Suche</atom:title></app:collection>
  </app:workspace>
  <app:workspace>
    <atom:title>Daten</atom:title>
    <app:collection href="/sap/bc/adt/datapreview/ddic"><atom:title>Tabelle</atom:title></app:collection>
  </app:workspace>
</app:service>"#;

const SUCHE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<adtcore:objectReferences xmlns:adtcore="http://www.sap.com/adt/core">
  <adtcore:objectReference adtcore:uri="/sap/bc/adt/oo/classes/zcl_demo" adtcore:type="CLAS/OC"
    adtcore:name="ZCL_DEMO" adtcore:packageName="$TMP" adtcore:description="Demo-Klasse"/>
  <adtcore:objectReference adtcore:uri="/sap/bc/adt/programs/programs/zreport" adtcore:type="PROG/P"
    adtcore:name="ZREPORT" adtcore:packageName="$TMP" adtcore:description="Demo-Report"/>
</adtcore:objectReferences>"#;

const AUSNAHME: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<exc:exception xmlns:exc="http://www.sap.com/abapxml/types/communicationframework">
  <exc:type id="ExceptionResourceNotFound"/>
  <exc:message lang="DE">Die Suche hat kein Ergebnis geliefert.</exc:message>
</exc:exception>"#;

const KLASSE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<class:abapClass xmlns:class="http://www.sap.com/adt/oo/classes"
  xmlns:adtcore="http://www.sap.com/adt/core" xmlns:atom="http://www.w3.org/2005/Atom"
  adtcore:name="ZCL_DEMO" adtcore:type="CLAS/OC" adtcore:description="Demo-Klasse"
  adtcore:responsible="DEVELOPER" adtcore:language="DE"
  adtcore:version="active" adtcore:versionTitle="Aktiv">
  <!-- Wie ADT: der eigene Pfad relativ, dazu die Versionsverweise. -->
  <adtcore:packageRef adtcore:name="$TMP"/>
  <atom:link href="/sap/bc/adt/oo/classes/zcl_demo" rel="self" type="text/html"/>
  <atom:link href="/sap/bc/adt/oo/classes/zcl_demo?version=active" rel="version"/>
  <atom:link href="/sap/bc/adt/versions/zcl_demo/versions" rel="http://www.sap.com/adt/relations/versions"/>
  <class:include class:includeType="definitions">
    <atom:link href="/sap/bc/adt/oo/classes/zcl_demo/includes/definitions" rel="self" type="text/plain"/>
  </class:include>
  <class:include class:includeType="main">
    <atom:link href="/sap/bc/adt/oo/classes/zcl_demo/includes/implementations" rel="self" type="text/plain"/>
  </class:include>
</class:abapClass>"#;

const QUELLTEXT: &str = "CLASS zcl_demo DEFINITION PUBLIC FINAL CREATE PUBLIC.\n  PUBLIC SECTION.\n    METHODS run.\n    METHODS pruefen IMPORTING wert TYPE i RETURNING VALUE(ergebnis) TYPE abap_bool.\nENDCLASS.\n\nCLASS zcl_demo IMPLEMENTATION.\n  METHOD run.\n    WRITE 'Hallo Attrappe'.\n  ENDMETHOD.\n\n  METHOD pruefen.\n    IF wert > 0.\n      ergebnis = abap_true.\n    ELSE.\n      ergebnis = abap_false.\n    ENDIF.\n  ENDMETHOD.\nENDCLASS.\n";

/// Das Include `definitions` derselben Klasse.
const DEFINITIONS: &str =
    "CLASS lcl_helper DEFINITION.\n  PUBLIC SECTION.\n    METHODS help.\nENDCLASS.";

/// Ein Include einer Funktionsgruppe, wie ADT es als Objektstruktur liefert:
/// der Behälter (`adtcore:containerRef`) ist das Hauptprogramm `SAPL<fugr>`.
const FUGR_INCLUDE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<include:abapInclude xmlns:include="http://www.sap.com/adt/programs/includes"
  xmlns:adtcore="http://www.sap.com/adt/core"
  adtcore:name="LZDEMO_FGF01" adtcore:type="PROG/I" adtcore:description="Ereignis F01"
  adtcore:responsible="DEVELOPER" adtcore:language="DE">
  <adtcore:containerRef adtcore:name="SAPLZDEMO_FG" adtcore:type="PROG/P"
    adtcore:uri="/sap/bc/adt/programs/programs/saplzdemo_fg"/>
  <include:sourceUri>/sap/bc/adt/programs/includes/lzdemo_fgf01/source/main</include:sourceUri>
</include:abapInclude>"#;

/// Ein Include, das es nur über die Gruppe gibt.
const FUGR_INCLUDE_FRISCH_PFAD: &str =
    "/sap/bc/adt/functions/groups/zdemo_fg/includes/lzdemo_fgf02";

/// So antwortet SAP auf ein Include unter seiner Gruppe: `FUGR/I`, Behälter
/// ist die Gruppe selbst.
const FUGR_INCLUDE_FRISCH: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<finclude:abapFunctionGroupInclude abapsource:sourceUri="source/main"
  adtcore:name="LZDEMO_FGF02" adtcore:type="FUGR/I" adtcore:version="inactive"
  xmlns:finclude="http://www.sap.com/adt/functions/fincludes"
  xmlns:abapsource="http://www.sap.com/adt/abapsource"
  xmlns:adtcore="http://www.sap.com/adt/core">
  <adtcore:containerRef adtcore:uri="/sap/bc/adt/functions/groups/zdemo_fg"
    adtcore:type="FUGR/F" adtcore:name="ZDEMO_FG" adtcore:packageName="$TMP"/>
</finclude:abapFunctionGroupInclude>"#;

/// Ein lokales Paket.
const LOKALES_PAKET: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<pak:package adtcore:name="$ZDEMO_PKG" adtcore:type="DEVC/K" adtcore:description="Demo"
  xmlns:pak="http://www.sap.com/adt/packages" xmlns:adtcore="http://www.sap.com/adt/core"/>"#;

/// Die Adresse, unter der das FUGR-Include **über die Gruppe** liegt.
const FUGR_INCLUDE_QUELLE_PFAD: &str =
    "/sap/bc/adt/functions/groups/zdemo_fg/includes/lzdemo_fgf01/source/main";

/// Der Quelltext des FUGR-Includes – kurz, damit ein Test etwas Längeres
/// schreiben kann, ohne in den Kürzungsschutz zu laufen.
const FUGR_INCLUDE_QUELLE: &str = "INCLUDE lzdemo_fgdat.\n";

/// Die Suche nach dem FUGR-Include nennt seine Programm-Adresse.
const SUCHE_INCLUDE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<adtcore:objectReferences xmlns:adtcore="http://www.sap.com/adt/core">
  <adtcore:objectReference adtcore:uri="/sap/bc/adt/programs/includes/lzdemo_fgf01"
    adtcore:type="PROG/I" adtcore:name="LZDEMO_FGF01" adtcore:packageName="ZDEMO_FG"
    adtcore:description="Ereignis F01"/>
</adtcore:objectReferences>"#;

/// So antwortet die Datenvorschau auf `TDEVC` für das Demo-Oberpaket: die
/// Vorgaben, die ein Unterpaket erbt (Softwarekomponente, Transportschicht).
const TDEVC: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<dataPreview:tableData xmlns:dataPreview="http://www.sap.com/adt/dataPreview">
  <dataPreview:columns>
    <dataPreview:metadata dataPreview:name="DEVCLASS" dataPreview:type="C"/>
    <dataPreview:dataSet><dataPreview:data>ZDEMO_OBEN</dataPreview:data></dataPreview:dataSet>
  </dataPreview:columns>
  <dataPreview:columns>
    <dataPreview:metadata dataPreview:name="DLVUNIT" dataPreview:type="C"/>
    <dataPreview:dataSet><dataPreview:data>HOME</dataPreview:data></dataPreview:dataSet>
  </dataPreview:columns>
  <dataPreview:columns>
    <dataPreview:metadata dataPreview:name="PDEVCLASS" dataPreview:type="C"/>
    <dataPreview:dataSet><dataPreview:data>ZA4H</dataPreview:data></dataPreview:dataSet>
  </dataPreview:columns>
</dataPreview:tableData>"#;

/// Ein Oberpaket ohne Vorgabe: `TDEVC` kennt keine Komponente dafür.
const TDEVC_OHNE_VORGABE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<dataPreview:tableData xmlns:dataPreview="http://www.sap.com/adt/dataPreview">
  <dataPreview:columns>
    <dataPreview:metadata dataPreview:name="DEVCLASS" dataPreview:type="C"/>
    <dataPreview:dataSet/>
  </dataPreview:columns>
</dataPreview:tableData>"#;

/// Eine Funktionsgruppe (`FUGR/F`) – sie muss es geben, bevor ein
/// Funktionsbaustein darin entstehen kann.
const FUNKTIONSGRUPPE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<group:abapFunctionGroup xmlns:group="http://www.sap.com/adt/functions/groups"
  xmlns:adtcore="http://www.sap.com/adt/core"
  adtcore:name="ZDEMO_FG" adtcore:type="FUGR/F" adtcore:description="Demo-Gruppe"
  adtcore:responsible="DEVELOPER" adtcore:language="DE">
  <adtcore:packageRef adtcore:name="ZDEMO"/>
</group:abapFunctionGroup>"#;

/// Ein Programm – es hat keine Klassen-Includes (Vorgabe 2).
const PROGRAMM: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<program:abapProgram xmlns:program="http://www.sap.com/adt/programs/programs"
  xmlns:adtcore="http://www.sap.com/adt/core"
  adtcore:name="ZREPORT" adtcore:type="PROG/P" adtcore:description="Demo-Report"
  adtcore:responsible="DEVELOPER" adtcore:language="DE">
  <adtcore:packageRef adtcore:name="$TMP"/>
  <program:sourceUri>/sap/bc/adt/programs/programs/zreport/source/main</program:sourceUri>
</program:abapProgram>"#;

/// Der Quelltext des Demo-Reports.
const PROGRAMM_QUELLE: &str = "REPORT zreport.\n\nWRITE: / 'Hallo Attrappe'.\n";

/// So antwortet SAP, wenn ein Include schon da ist und noch einmal angelegt
/// werden soll – genau dieser Fehler soll nie passieren.
const INCLUDE_FEHLER: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<exc:exception xmlns:exc="http://www.sap.com/abapxml/types/communicationframework">
  <exc:type id="ExceptionCondition"/>
  <exc:message lang="EN">CLASS_INCLUDE /SAP/…/TESTCLASSES could not be successfully created</exc:message>
</exc:exception>"#;

/// Eine DDIC-Tabelle als Objekt (`GET /ddic/tables/ztable`).
const TABELLE_OBJEKT: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<blue:blueSource xmlns:blue="http://www.sap.com/wbobj/blue"
  xmlns:adtcore="http://www.sap.com/adt/core"
  adtcore:name="ZTABLE" adtcore:type="TABL/DT" adtcore:description="Demo-Tabelle"
  adtcore:responsible="DEVELOPER" adtcore:language="DE">
  <adtcore:packageRef adtcore:name="Z_PAKET"/>
</blue:blueSource>"#;

/// Eine Struktur als Objekt (`GET /ddic/structures/zdemo_struktur`).
const STRUKTUR_OBJEKT: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<blue:blueSource xmlns:blue="http://www.sap.com/wbobj/blue"
  xmlns:adtcore="http://www.sap.com/adt/core"
  adtcore:name="ZDEMO_STRUKTUR" adtcore:type="TABL/DS" adtcore:description="Demo-Struktur"
  adtcore:responsible="DEVELOPER" adtcore:language="DE">
  <adtcore:packageRef adtcore:name="$TMP"/>
</blue:blueSource>"#;

/// Die Quelle einer Struktur – derselbe Quelltext wie bei einer Tabelle,
/// nur mit `define structure`.
const STRUKTUR_QUELLE: &str = "@EndUserText.label : 'Demo-Struktur'\ndefine structure zdemo_struktur {\n  key id   : abap.int4;\n      text : abap.char( 20 );\n}";

/// Die Quelle einer Tabelle – der Quelltext von `TABL/DT`.
const TABELLEN_QUELLE: &str = "@EndUserText.label : 'Demo-Tabelle'\n@AbapCatalog.enhancement.category : #NOT_EXTENSIBLE\ndefine table ztable {\n  key client : abap.clnt not null;\n  key id     : abap.int4 not null;\n}";

const VERWENDUNGEN: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<usageReferences:usageReferenceResult xmlns:usageReferences="http://www.sap.com/adt/ris/usageReferences"
  xmlns:adtcore="http://www.sap.com/adt/core">
  <usageReferences:referencedObjects>
    <usageReferences:referencedObject uri="/sap/bc/adt/oo/classes/zcl_demo/includes/implementations#start=3,5">
      <usageReferences:adtObject adtcore:name="ZCL_DEMO" adtcore:type="CLAS/OC"
        adtcore:description="Demo-Klasse"/>
    </usageReferences:referencedObject>
    <usageReferences:referencedObject uri="/sap/bc/adt/programs/programs/zreport/source/main#start=10,4">
      <usageReferences:adtObject adtcore:name="ZREPORT" adtcore:type="PROG/P"
        adtcore:description="Demo-Report"/>
    </usageReferences:referencedObject>
    <usageReferences:referencedObject uri="/sap/bc/adt/ddic/tables/ztable"/>
  </usageReferences:referencedObjects>
</usageReferences:usageReferenceResult>"#;

const OBJEKTARTEN: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<nameditem:namedItemList xmlns:nameditem="http://www.sap.com/adt/nameditem">
  <nameditem:namedItem>
    <nameditem:name>CLAS</nameditem:name>
    <nameditem:description>Klasse</nameditem:description>
    <nameditem:data>type:CLAS/OC;usedBy:search,whereUsed</nameditem:data>
  </nameditem:namedItem>
  <nameditem:namedItem>
    <nameditem:name>PROG</nameditem:name>
    <nameditem:description>Programm</nameditem:description>
    <nameditem:data>type:PROG/P;usedBy:search</nameditem:data>
  </nameditem:namedItem>
</nameditem:namedItemList>"#;

/// So antwortet ein echtes System (gekürzt): ein leerer Platzhalterknoten, dann
/// die Objekte, und die Liste `OBJECT_TYPES` **anders sortiert** als die Knoten.
/// Wer Beschreibungen nach Position zuordnet, schiebt sie um eine Zeile.
const KNOTEN: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<asx:abap xmlns:asx="http://www.sap.com/abapxml" version="1.0">
  <asx:values>
    <DATA>
      <TREE_CONTENT>
        <SEU_ADT_REPOSITORY_OBJ_NODE>
          <OBJECT_TYPE>DEVC/K</OBJECT_TYPE>
          <OBJECT_NAME/>
          <OBJECT_URI/>
          <DESCRIPTION/>
        </SEU_ADT_REPOSITORY_OBJ_NODE>
        <SEU_ADT_REPOSITORY_OBJ_NODE>
          <OBJECT_TYPE>CLAS/OC</OBJECT_TYPE>
          <OBJECT_NAME>ZCL_DEMO</OBJECT_NAME>
          <OBJECT_URI>/sap/bc/adt/oo/classes/zcl_demo</OBJECT_URI>
          <DESCRIPTION>Demo-Klasse</DESCRIPTION>
        </SEU_ADT_REPOSITORY_OBJ_NODE>
        <SEU_ADT_REPOSITORY_OBJ_NODE>
          <OBJECT_TYPE>PROG/P</OBJECT_TYPE>
          <OBJECT_NAME>ZREPORT</OBJECT_NAME>
          <OBJECT_URI>/sap/bc/adt/programs/programs/zreport</OBJECT_URI>
          <DESCRIPTION/>
        </SEU_ADT_REPOSITORY_OBJ_NODE>
      </TREE_CONTENT>
      <CATEGORIES>
        <SEU_ADT_OBJECT_CATEGORY_INFO>
          <CATEGORY>packages</CATEGORY>
          <CATEGORY_LABEL>Package</CATEGORY_LABEL>
        </SEU_ADT_OBJECT_CATEGORY_INFO>
      </CATEGORIES>
      <OBJECT_TYPES>
        <SEU_ADT_OBJECT_TYPE_INFO>
          <OBJECT_TYPE>PROG/P</OBJECT_TYPE>
          <CATEGORY_TAG>abap_programs</CATEGORY_TAG>
          <OBJECT_TYPE_LABEL>Programme</OBJECT_TYPE_LABEL>
          <NODE_ID>000002</NODE_ID>
        </SEU_ADT_OBJECT_TYPE_INFO>
        <SEU_ADT_OBJECT_TYPE_INFO>
          <OBJECT_TYPE>CLAS/OC</OBJECT_TYPE>
          <CATEGORY_TAG>classes</CATEGORY_TAG>
          <OBJECT_TYPE_LABEL>Klassen</OBJECT_TYPE_LABEL>
          <NODE_ID>000003</NODE_ID>
        </SEU_ADT_OBJECT_TYPE_INFO>
      </OBJECT_TYPES>
    </DATA>
  </asx:values>
</asx:abap>"#;

/// Eine Tabelle mit einer Zeile mehr, als `rowNumber` verlangt.
const TABELLE_EINE_MEHR: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<dataPreview:tableData xmlns:dataPreview="http://www.sap.com/adt/dataPreview">
  <dataPreview:columns>
    <dataPreview:metadata dataPreview:name="TRKORR" dataPreview:type="C"/>
    <dataPreview:dataSet>
      <dataPreview:data>DEVK900123</dataPreview:data>
      <dataPreview:data>DEVK900124</dataPreview:data>
      <dataPreview:data>DEVK900125</dataPreview:data>
      <dataPreview:data>DEVK900126</dataPreview:data>
    </dataPreview:dataSet>
  </dataPreview:columns>
</dataPreview:tableData>"#;

/// Eine Aufgabe statt eines Auftrags: `STRKORR` nennt den Auftrag, in dem die
/// Aufgabe hängt (Vorgabe 2: `corrNr` muss der Auftrag sein).
const E070_AUFGABE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<dataPreview:tableData xmlns:dataPreview="http://www.sap.com/adt/dataPreview">
  <dataPreview:columns>
    <dataPreview:metadata dataPreview:name="TRKORR" dataPreview:type="C"/>
    <dataPreview:dataSet>
      <dataPreview:data>DEVK900124</dataPreview:data>
    </dataPreview:dataSet>
  </dataPreview:columns>
  <dataPreview:columns>
    <dataPreview:metadata dataPreview:name="STRKORR" dataPreview:type="C"/>
    <dataPreview:dataSet>
      <dataPreview:data>DEVK900123</dataPreview:data>
    </dataPreview:dataSet>
  </dataPreview:columns>
</dataPreview:tableData>"#;

const TABELLE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<dataPreview:tableData xmlns:dataPreview="http://www.sap.com/adt/dataPreview">
  <dataPreview:columns>
    <dataPreview:metadata dataPreview:name="CARRID" dataPreview:type="C" dataPreview:description="Airline"/>
    <dataPreview:dataSet>
      <dataPreview:data>AA</dataPreview:data>
      <dataPreview:data>LH</dataPreview:data>
    </dataPreview:dataSet>
  </dataPreview:columns>
  <dataPreview:columns>
    <dataPreview:metadata dataPreview:name="CONNID" dataPreview:type="N"/>
    <dataPreview:dataSet>
      <dataPreview:data>0017</dataPreview:data>
      <dataPreview:data>0400</dataPreview:data>
    </dataPreview:dataSet>
  </dataPreview:columns>
</dataPreview:tableData>"#;

const SYNTAX: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<chkrun:checkRunReports xmlns:chkrun="http://www.sap.com/adt/checkrun">
  <chkrun:checkReport chkrun:reporter="abapCheckRun">
    <chkrun:checkMessageList>
      <chkrun:checkMessage chkrun:uri="/sap/bc/adt/oo/classes/zcl_demo/includes/implementations#start=3,5"
        chkrun:type="W" chkrun:shortText="Die Methode RUN wird nie aufgerufen."/>
    </chkrun:checkMessageList>
  </chkrun:checkReport>
</chkrun:checkRunReports>"#;

const UNIT: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<aunit:runResult xmlns:aunit="http://www.sap.com/adt/aunit" xmlns:adtcore="http://www.sap.com/adt/core">
  <program adtcore:name="ZCL_DEMO" adtcore:type="CLAS/OC">
    <testClasses>
      <testClass adtcore:name="LTCL_DEMO" adtcore:type="CLAS/OC" riskLevel="harmless">
        <testMethods>
          <testMethod adtcore:name="TEST_GUT"/>
          <testMethod adtcore:name="TEST_SCHLECHT">
            <alerts>
              <alert kind="failedAssertion" severity="critical" title="Assertion fehlgeschlagen">
                <details>
                  <detail text="Erwartet 1, war 2"/>
                </details>
              </alert>
            </alerts>
          </testMethod>
        </testMethods>
      </testClass>
    </testClasses>
  </program>
</aunit:runResult>"#;

const ATC_LAUF: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<worklistRun xmlns="http://www.sap.com/adt/atc">
  <worklistId>WL4711</worklistId>
  <worklistTimestamp>2026-01-02T03:04:05Z</worklistTimestamp>
</worklistRun>"#;

const ATC_LISTE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<worklist xmlns="http://www.sap.com/adt/atc" timestamp="2026-01-02T03:04:05Z">
  <objects>
    <object uri="/sap/bc/adt/oo/classes/zcl_demo" type="CLAS/OC" name="ZCL_DEMO"
      packageName="$TMP" author="DEVELOPER">
      <findings>
        <finding uri="/sap/bc/adt/atc/findings/1" priority="1" checkId="CL_CI_TEST_SECURITY"
          checkTitle="Sicherheitsprüfung" messageId="001"
          messageTitle="Fehlender Autoritätscheck vor einem Datenbankzugriff"
          location="/sap/bc/adt/oo/classes/zcl_demo/includes/implementations#start=42,3"/>
      </findings>
    </object>
  </objects>
</worklist>"#;

/// Der Dump-Feed, wie ein echtes System ihn liefert: Kennung als Pfad, Kopf im
/// Eintrag, der volle Text als HTML im Auszug, dazu der Zeiger zum Weiterblättern.
const DUMPS: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <id>/sap/bc/adt/runtime/dumps</id>
  <title>Dumps</title>
  <entry>
    <id>https://sap.example.test/sap/bc/adt/vit/runtime/dumps/20260101-120000-1</id>
    <title>Runtime Error: PERFORM_NOT_FOUND 01.01.2026</title>
    <updated>2026-01-01T12:00:00Z</updated>
    <author><name>DEVELOPER</name></author>
    <category term="PERFORM_NOT_FOUND" label="ABAP runtime error"/>
    <category term="ZREPORT" label="Terminated ABAP program"/>
    <link href="?from=20260101120000" rel="next"/>
    <summary type="html">&lt;table&gt;&lt;tr&gt;&lt;td&gt;Kategorie&lt;/td&gt;
      &lt;td&gt;ABAP programming error&lt;/td&gt;&lt;/tr&gt;
      &lt;tr&gt;&lt;td&gt;Laufzeitfehler&lt;/td&gt;&lt;td&gt;PERFORM_NOT_FOUND&lt;/td&gt;&lt;/tr&gt;
      &lt;tr&gt;&lt;td&gt;Ausnahme&lt;/td&gt;&lt;td&gt;CX_SY_DYN_CALL_ILLEGAL_FORM&lt;/td&gt;&lt;/tr&gt;&lt;/table&gt;</summary>
  </entry>
</feed>"#;

/// Die Kopfdaten eines einzelnen Dumps: echte Systeme legen sie als Attribute
/// an das Wurzelelement.
const DUMP_KOPF: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<dump:dump xmlns:dump="http://www.sap.com/adt/runtime/dump"
  title="Runtime Error: PERFORM_NOT_FOUND 01.01.2026"
  error="PERFORM_NOT_FOUND"
  exception="CX_SY_DYN_CALL_ILLEGAL_FORM"
  author="DEVELOPER"
  terminatedProgram="ZREPORT"
  serverInstance="s4hana_XXX_00"
  datetime="2026-01-01T12:00:41Z">
  <dump:link relation="contents" uri="/sap/bc/adt/runtime/dump/20260101-120000-1/formatted"
    contentType="text/plain"/>
</dump:dump>"#;

/// Die Zusammenfassung als HTML-Ausschnitt (wie `…/summary`).
const DUMP_SUMMARY: &str = r#"<html><body><h2>Kurzbeschreibung</h2>
<table>
  <tr><td>Laufzeitfehler</td><td>PERFORM_NOT_FOUND</td></tr>
  <tr><td>Ausnahme</td><td>CX_SY_DYN_CALL_ILLEGAL_FORM</td></tr>
  <tr><td>Programm</td><td>ZREPORT</td></tr>
</table>
<p>Der Baustein wird im Programm nicht gefunden.</p></body></html>"#;

/// Der Volltext – wie echte Systeme ihn liefern: als Kasten mit `|`.
const DUMP_FORMATTED: &str =
    "----------------------------------------------------------------------------------
|Short Text                                                                       |
|Der Baustein wird im Programm nicht gefunden.                                    |
----------------------------------------------------------------------------------
|What happened?                                                                   |
|  Error in line 12                                                               |
----------------------------------------------------------------------------------";

const TRACES: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <id>/sap/bc/adt/runtime/traces/abaptraces</id>
  <title>Traces</title>
  <entry>
    <id>/sap/bc/adt/runtime/traces/abaptraces/T0001</id>
    <title>Aufzeichnung 1</title>
    <extendedData>
      <objectName>ZREPORT</objectName>
      <state value="A" text="Aktiv"/>
      <runtime>12.5</runtime>
    </extendedData>
  </entry>
</feed>"#;

const HITLIST: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<hitlist>
  <link rel="self" href="/sap/bc/adt/runtime/traces/abaptraces/T0001/hitlist"/>
  <entry topDownIndex="1" index="1" hitCount="7" recursionDepth="0" description="LOOP über flight">
    <grossTime time="42.5" percentage="61.2"/>
    <traceEventNetTime time="40.0" percentage="60.0"/>
    <proceduralNetTime time="39.0" percentage="59.0"/>
  </entry>
</hitlist>"#;

const STATEMENTS: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<statements withDetails="false" withSysEvents="false" count="1">
  <link rel="self" href="/sap/bc/adt/runtime/traces/abaptraces/T0001/statements"/>
  <statement index="1" id="1" description="CALL METHOD" hitCount="3">
    <grossTime time="1.5" percentage="1.0"/>
  </statement>
</statements>"#;

/// wie sie ein echtes System liefert: Manche Systeme stellen die Aufträge direkt
/// unter das Ziel, andere schieben eine Ebene `tm:project` dazwischen.
const TRANSPORTE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<tm:root xmlns:tm="http://www.sap.com/adt/cts/transportmanager">
  <tm:workbench>
    <tm:target tm:name="A4H" tm:desc="Entwicklung">
      <tm:modifiable>
        <tm:request tm:number="DEVK900123" tm:status="D" tm:desc="Demo-Auftrag" tm:owner="DEVELOPER"/>
      </tm:modifiable>
      <tm:released/>
    </tm:target>
    <tm:target tm:name="A4H" tm:desc="Projekte">
      <tm:project tm:projectId="_____" tm:name="ZPROJ01">
        <tm:modifiable>
          <tm:request tm:number="DEVK900124" tm:status="D" tm:desc="Auftrag im Projekt"
            tm:owner="DEVELOPER"/>
        </tm:modifiable>
        <tm:released>
          <tm:request tm:number="DEVK900125" tm:status="R" tm:desc="Schon freigegeben"
            tm:owner="DEVELOPER"/>
        </tm:released>
      </tm:project>
    </tm:target>
  </tm:workbench>
  <tm:customizing/>
</tm:root>"#;

const TRANSPORTDETAIL: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<tm:root xmlns:tm="http://www.sap.com/adt/cts/transportmanager">
  <tm:request tm:number="DEVK900123" tm:owner="DEVELOPER" tm:desc="Demo-Auftrag" tm:status="D">
    <tm:abap_object tm:name="ZCL_DEMO" tm:type="CLAS/OC"/>
    <tm:task tm:number="DEVK900123" tm:desc="Aufgabe 1">
      <tm:abap_object tm:name="ZCL_DEMO" tm:type="CLAS/OC"/>
    </tm:task>
  </tm:request>
</tm:root>"#;

/// Eine BAdI-Implementierung als XML (`GET /enhancements/enhoxhb/<enho>`).
///
/// Die Form ist am echten System **nicht** geprüft; sie hält sich an die Namen,
/// die `abap-adt-api` führt (`badiDefinition`, `implementingClass`, `filter`,
/// `active`). Das Werkzeug sucht jedes Feld unter mehreren Namen und gibt bei
/// einer unbekannten Form den Rohtext aus – dieser Datensatz prüft beides.
const ERWEITERUNG: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<enh:enhoxhb xmlns:enh="http://www.sap.com/adt/enhancements"
  xmlns:adtcore="http://www.sap.com/adt/core"
  adtcore:name="ZDEMO_ENH" adtcore:type="ENHO/XHB" adtcore:description="Demo-BAdI"
  adtcore:language="EN" adtcore:masterLanguage="EN" adtcore:responsible="DEVELOPER">
  <adtcore:packageRef adtcore:name="$TMP" adtcore:type="DEVC/K"
    adtcore:uri="/sap/bc/adt/packages/%24tmp"/>
  <enh:badis>
    <enh:badi>
      <enh:badiDefinition name="ZDEMO_BADI_DEF" type="ENHS"
        uri="/sap/bc/adt/enhancements/enhsxs/zdemo_badi_def"/>
      <enh:implementingClass name="ZCL_DEMO_BADI_IMPL" type="CLAS/OC"
        uri="/sap/bc/adt/oo/classes/zcl_demo_badi_impl"/>
      <enh:filters>
        <enh:filter name="COUNTRY" value="DE"/>
        <enh:filter name="CARRID" value="LH"/>
      </enh:filters>
      <enh:active>true</enh:active>
    </enh:badi>
  </enh:badis>
</enh:enhoxhb>"#;

/// Die technischen Einstellungen einer Tabelle als XML (`/ddic/db/settings/<tab>`).
///
/// Die Form stammt von einem S/4HANA 816; bei einer unbekannten Form gibt das
/// Werkzeug den Rohtext aus.
const TABELLENEINSTELLUNGEN: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<ts:tableSettings xmlns:ts="http://www.sap.com/dictionary/table/settings"
  xmlns:adtcore="http://www.sap.com/adt/core" adtcore:name="ZTABLE">
  <ts:dataClassCategory>APPL0</ts:dataClassCategory>
  <ts:sizeCategory>0</ts:sizeCategory>
  <ts:buffering><ts:allowed>X</ts:allowed><ts:type>X</ts:type><ts:areaKeyFields>0</ts:areaKeyFields></ts:buffering>
  <ts:storageType>C</ts:storageType>
  <ts:loggingEnabled>false</ts:loggingEnabled>
</ts:tableSettings>"#;

/// Die Ordnerliste einer UI5-App (`/filestore/ui5-bsp/objects/<app>/content`).
///
/// Die Form ist am echten System nicht geprüft; das Werkzeug liest die Namen aus
/// `file`/`folder`-Elementen (Attribut oder `<title>`) und gibt bei einer
/// unbekannten Form den Rohtext aus.
const BSP_LISTE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<filestore:fileList xmlns:filestore="http://www.sap.com/adt/filestore">
  <filestore:file name="webapp/" type="folder"/>
  <filestore:file name="webapp/Component.js" type="file"/>
  <filestore:file name="webapp/manifest.json" type="file"/>
</filestore:fileList>"#;

/// Eine Datei aus der UI5-App.
const BSP_DATEI: &str = "sap.ui.define([\n  \"sap/ui/core/UIComponent\"\n], function (UIComponent) {\n  return UIComponent.extend(\"zapp.Component\");\n});\n";

/// Eine Antwort auf die Einstellungen in einer Form, die das Werkzeug nicht
/// kennt.
const TABELLENEINSTELLUNGEN_UNBEKANNT: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<bar:daten xmlns:bar="http://example.test/bar">
  <bar:irgendwas>Ein Text ohne Feldnamen.</bar:irgendwas>
</bar:daten>"#;

/// Eine Antwort in einer Form, die das Werkzeug nicht kennt.
const ERWEITERUNG_UNBEKANNT: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<foo:irgendwas xmlns:foo="http://example.test/foo">
  <foo:teil>Ein Text, den niemand zuordnen kann.</foo:teil>
</foo:irgendwas>"#;

/// Die Nachrichtenklasse, die die Attrappe kennt: zwei Nachrichten, eine mit
/// Entity und Platzhalter – so, wie ADT sie liefert.
const MELDUNGSKLASSE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<mc:messageClass xmlns:mc="http://www.sap.com/adt/MessageClass" xmlns:adtcore="http://www.sap.com/adt/core"
  adtcore:name="ZMSG" adtcore:type="MSAG/N" adtcore:description="Demo-Nachrichten"
  adtcore:language="DE" adtcore:masterLanguage="DE">
  <adtcore:packageRef adtcore:name="$TMP"/>
  <mc:messages mc:msgno="001" mc:msgtext="Erster Text" mc:selfexplainatory="true" mc:documented="false" adtcore:name=""/>
  <mc:messages mc:msgno="002" mc:msgtext="Text mit &amp;1" mc:selfexplainatory="false" mc:documented="false" adtcore:name=""/>
</mc:messageClass>"#;

/// So antwortet die Datenvorschau auf einen Text, der kein `SELECT` ist – Wort
/// für Wort die Meldung aus der Abnahme (F4).
const DATENVORSCHAU_NUR_SELECT: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<exc:exception xmlns:exc="http://www.sap.com/abapxml/types/communicationframework">
  <exc:type id="ExceptionDataPreviewGeneral"/>
  <exc:message lang="EN">Invalid query string. Only SELECT statement is allowed.</exc:message>
</exc:exception>"#;

/// So antwortet ADT, wenn es die Nachrichtenklasse nicht gibt.
const MELDUNGSKLASSE_FEHLT: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<exc:exception xmlns:exc="http://www.sap.com/abapxml/types/communicationframework">
  <exc:type id="ExceptionResourceNotFound"/>
  <exc:message lang="DE">Die Nachrichtenklasse existiert nicht.</exc:message>
</exc:exception>"#;

const TEXTELEMENTE: &str = "@MaxLength:30\n001=Anzahl\n002=Summe\n";

/// Eine Domäne als XML (v2), wie ADT sie liefert: Festwerte als Kindelemente,
/// Werte sechs- bzw. vierstellig mit Nullen.
const DOMAENE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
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
    <doma:outputInformation>
      <doma:length>000002</doma:length>
      <doma:outputStyle>Normal</doma:outputStyle>
    </doma:outputInformation>
    <doma:valueInformation>
      <doma:fixValues>
        <doma:fixValue>
          <doma:position>0001</doma:position>
          <doma:low>AA</doma:low>
          <doma:high>AA</doma:high>
          <doma:text>Erster Wert</doma:text>
        </doma:fixValue>
      </doma:fixValues>
    </doma:valueInformation>
  </doma:content>
</doma:domain>"#;

/// Ein Datenelement als XML (v2) mit Typbezug auf die Domäne und allen vier
/// Feldbezeichnern.
const DATENELEMENT: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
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

/// Was `out->write( )` eines Klassenlaufs liefert (Mandant, Benutzer).
const KLASSENLAUF_AUSGABE: &str = "OK\t100\tDEVELOPER\n";

/// So antwortet das Portal, wenn der Lauf in einen Kurzspeicherauszug läuft:
/// HTTP 500 und eine HTML-Seite, die einem Agenten nichts sagt.
const DUMP_SEITE: &str = "<!DOCTYPE html><html><head><title>Runtime Error</title></head>\
<body><h1>Runtime Error</h1><p>Runtime Errors:  MESSAGE_TYPE_X</p></body></html>";

/// Die Antwort der Aktivierung: eine Warnung und ein Fehler in Zeile 3.
const AKTIVIERUNG: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<chkl:checkMessages xmlns:chkl="http://www.sap.com/adt/checkrun">
  <chkl:messages>
    <chkl:msg type="W" line="1" id="W01">
      <chkl:shortText><chkl:txt>Der Parameter wird nie gelesen.</chkl:txt></chkl:shortText>
    </chkl:msg>
    <chkl:msg type="E" line="3" id="E01">
      <chkl:shortText><chkl:txt>Die Anweisung WRITE ist hier nicht erlaubt.</chkl:txt></chkl:shortText>
    </chkl:msg>
  </chkl:messages>
</chkl:checkMessages>"#;

/// Die Aktivierung eines DDIC-Objekts: gültig, also ohne Meldung.
const AKTIVIERUNG_OHNE_MELDUNG: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<chkl:checkMessages xmlns:chkl="http://www.sap.com/adt/checkrun">
  <chkl:messages/>
</chkl:checkMessages>"#;

#[cfg(test)]
mod form_tests {
    use super::*;

    /// Die Attrappe antwortet in der Form, die ADT wirklich schickt: relative
    /// Adressen, Namensräume, Versionsverweise. Der Test hält das fest –
    /// ein Werkzeug, das absolute Adressen erwartet, fällt hier auf.
    #[test]
    fn die_objektantwort_hat_relative_adressen_und_versionsverweise() {
        assert!(KLASSE.contains(r#"adtcore:version="active""#), "{KLASSE}");
        assert!(KLASSE.contains(r#"href="/sap/bc/adt/oo/classes/zcl_demo" rel="self""#));
        assert!(KLASSE.contains(r#"rel="version""#));
        assert!(KLASSE.contains(r#"class:includeType="definitions""#));
        // Kein `https://…`: ADT nennt Pfade relativ zur Wurzel.
        assert!(!KLASSE.contains("https://"), "{KLASSE}");
    }

    /// Das Discovery-Dokument führt den Klassenlauf-Eintrag genau so, wie ihn
    /// `discovery(false)` wieder herausnimmt – sonst bliebe der Dienst stehen.
    #[test]
    fn das_discovery_dokument_traegt_den_klassenlauf() {
        assert!(DISCOVERY.contains(KLASSENLAUF_DIENST), "{DISCOVERY}");
        assert!(discovery(true).contains("/sap/bc/adt/oo/classrun"));
        assert!(
            !discovery(false).contains("classrun"),
            "{}",
            discovery(false)
        );
        // Beide Dokumente bleiben lesbares XML mit ihren Bereichen.
        assert!(discovery(false).contains("/sap/bc/adt/repository/informationsystem/search"));
    }

    #[test]
    fn suche_und_verwendung_nennen_relative_uris() {
        assert!(SUCHE.contains(r#"adtcore:uri="/sap/bc/adt/oo/classes/zcl_demo""#));
        assert!(VERWENDUNGEN.contains(r#"uri="/sap/bc/adt/"#));
        assert!(!SUCHE.contains("https://"), "{SUCHE}");
    }
}
