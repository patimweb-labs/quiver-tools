// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Die Daten der lesenden ADT-Aufrufe (Aufgabe 07).
//!
//! Jede Funktion hier ist rein: XML-Text (oder Quelltext) hinein, Daten
//! heraus. Die Pfade und Feldnamen stammen aus `abap-adt-api`
//! (`build/api/*.js`), die Bedeutung aus dessen TypeScript-Typen. Was ADT
//! nicht liefert, bleibt leer – kein Feld wird geraten.

use crate::adt::fehler::AdtFehler;
use crate::adt::xml::Knoten;

// ------------------------------------------------------------------ Typen

/// Ein Treffer der Objektsuche.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Treffer {
    pub name: String,
    pub typ: String,
    pub paket: String,
    pub beschreibung: String,
    pub uri: String,
}

/// Ein Include eines Objekts (Klasse: `main`, `testclasses`, `definitions` …).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Include {
    /// `class:includeType`, z. B. `main`.
    pub art: String,
    /// Adresse des Quelltexts, falls das Include eine nennt.
    pub url: String,
}

/// Der Behälter eines Objekts (`adtcore:containerRef`).
///
/// Ein Include liegt immer in etwas: das Hauptprogramm einer Funktionsgruppe
/// heißt `SAPL<fugr>`, ein Report-Include liegt in seinem Report. Ohne diese
/// Angabe lässt sich ein Include nicht sicher zuordnen (Vorgabe 4).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Behaelter {
    pub name: String,
    /// `adtcore:type`, z. B. `PROG/P` oder `FUGR/F`.
    pub typ: String,
}

/// Ein ABAP-Objekt: Kennwerte, Includes und die Adresse des Quelltexts.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Objekt {
    pub name: String,
    pub typ: String,
    pub beschreibung: String,
    pub verantwortlich: String,
    pub sprache: String,
    pub objekt_url: String,
    /// Wo der Hauptquelltext liegt (`/source/main` bzw. das Haupt-Include).
    pub quelltext_url: String,
    pub includes: Vec<Include>,
    /// Programm oder Funktionsgruppe, zu der das Objekt gehört (bei Includes).
    pub behaelter: Option<Behaelter>,
    /// Das Paket des Objekts (`adtcore:packageRef`), z. B. `$TMP`.
    pub paket: String,
}

/// Ein Knoten des Objektbaums (Paketinhalt).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Baumknoten {
    pub name: String,
    pub typ: String,
    pub beschreibung: String,
    pub uri: String,
}

/// Eine durchsuchbare Objektart.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Objektart {
    pub name: String,
    pub typ: String,
    pub beschreibung: String,
    pub verwendet_fuer: Vec<String>,
}

/// Eine Stelle, die ein Objekt verwendet.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Verwendung {
    pub name: String,
    pub typ: String,
    pub beschreibung: String,
    /// Der Pfad des Verweises, ohne Marke (`#start=…`).
    pub uri: String,
}

/// Das Ergebnis einer Tabellen- oder SQL-Abfrage.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Abfrage {
    pub spalten: Vec<String>,
    pub zeilen: Vec<Vec<String>>,
}

/// Eine Meldung des Syntax-Checks.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Syntaxmeldung {
    /// `E`, `W`, `I` wie im ADT-Bericht.
    pub schwere: String,
    pub zeile: Option<u32>,
    pub text: String,
}

/// Eine Testklasse mit ihren Methoden.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Testklasse {
    pub name: String,
    pub risiko: String,
    pub methoden: Vec<Testmethode>,
}

/// Eine Testmethode und was sie gemeldet hat.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Testmethode {
    pub name: String,
    /// `bestanden`, `fehlgeschlagen` oder `warnung`.
    pub ergebnis: String,
    pub meldungen: Vec<String>,
}

/// Ein Befund des ABAP Test Cockpits.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AtcBefund {
    pub objekt: String,
    pub typ: String,
    pub prio: u32,
    pub pruefung: String,
    pub nachricht: String,
    pub zeile: Option<u32>,
}

/// Ein Kurzspeicherauszug (Dump) aus der Liste (`/runtime/dumps`).
///
/// Der Feed trägt den Kopf eines Dumps in den Feldern des Eintrags und den
/// vollen Text als HTML in `<summary>`. Hier steht nur der Kopf plus der Text
/// ohne HTML – ein Auszug von 750 KB hilft keinem Agenten.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Dump {
    /// Das letzte Pfadstück aus `<atom:id>` (`.../runtime/dumps/<id>`).
    pub id: String,
    pub titel: String,
    /// Datum und Zeit in ISO-Schreibweise (`2026-11-06 14:03`).
    pub zeitpunkt: String,
    pub benutzer: String,
    /// Die Beschriftung der Kategorie, z. B. `ABAP runtime error`.
    pub kategorie: String,
    /// Der Laufzeitfehler (`CALL_FUNCTION_CONFLICT_TYPE`).
    pub laufzeitfehler: String,
    /// Das abgebrochene Programm.
    pub programm: String,
    /// Die Ausnahme – steht nur im Kopfteil des einzelnen Dumps.
    pub exception: String,
    /// Der Text des Auszugs, ohne HTML.
    pub text: String,
}

/// Eine Seite des Dump-Feeds.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DumpSeite {
    pub dumps: Vec<Dump>,
    /// Der Zeiger auf die nächste Seite (`from=…`), falls ADT einen nennt.
    pub weiter: Option<String>,
}

/// Der Kopfteil eines einzelnen Dumps (`/runtime/dump/<id>`).
///
/// Echte Systeme legen die Werte als **Attribute** an das Wurzelelement
/// (`<dump:dump title=… error=… author=… terminatedProgram=… datetime=…>`),
/// manche als Kindelemente. Beides wird gelesen.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DumpKopf {
    pub id: String,
    pub titel: String,
    /// Datum und Zeit in ISO-Schreibweise (`2026-11-06 14:03`).
    pub zeitpunkt: String,
    pub benutzer: String,
    pub laufzeitfehler: String,
    pub exception: String,
    pub programm: String,
    /// Die Instanz des Servers, z. B. `s4hana_XXX_00`.
    pub instanz: String,
}

/// Eine aufgezeichnete Performance-Aufzeichnung.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Aufzeichnung {
    pub id: String,
    pub titel: String,
    pub objekt: String,
    pub zustand: String,
    pub laufzeit: f64,
}

/// Ein Eintrag der Trefferliste (Hot Spots) einer Aufzeichnung.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Hotspot {
    pub beschreibung: String,
    pub aufrufe: u64,
    pub brutto: f64,
    pub anteil: f64,
}

/// Eine Aussage (Statement) einer Aufzeichnung.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Aussage {
    pub beschreibung: String,
    pub aufrufe: u64,
    pub brutto: f64,
}

/// Ein Transportauftrag aus der Übersicht.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Transport {
    /// `Workbench` oder `Customizing`.
    pub art: String,
    /// `modifiable` oder `released` – die Gruppe, in der der Auftrag steht.
    pub gruppe: String,
    pub ziel: String,
    pub nummer: String,
    pub status: String,
    pub beschreibung: String,
    pub inhaber: String,
}

/// Ein Objekt in einem Auftrag.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Auftragsobjekt {
    pub name: String,
    pub typ: String,
}

/// Eine Aufgabe eines Auftrags.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Aufgabe {
    pub nummer: String,
    pub beschreibung: String,
    pub objekte: Vec<Auftragsobjekt>,
}

/// Ein Auftrag mit Aufgaben und Objekten.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Transportdetail {
    pub nummer: String,
    pub beschreibung: String,
    pub status: String,
    pub inhaber: String,
    pub objekte: Vec<Auftragsobjekt>,
    pub aufgaben: Vec<Aufgabe>,
}

/// Ein Textelement (Symbol, Selectionstext, Überschrift).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Textelement {
    pub id: String,
    pub text: String,
    pub max_laenge: Option<usize>,
}

/// Ein Sperrvermerk auf einem Objekt (Aufgabe 08).
///
/// `POST <objekt-url>?_action=LOCK` antwortet mit einem `asx`-Dokument, dessen
/// `DATA` den Handle, den Transportauftrag und die Ortsmarke trägt
/// (`abap-adt-api/build/api/objectcontents.js`, `lock`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Sperre {
    /// Der Handle, den jedes Schreiben in dieser Sitzung mitgeben muss.
    pub handle: String,
    /// Der Transportauftrag (`CORRNR`), leer bei lokalen Objekten.
    pub auftrag: String,
    /// `X` heißt: lokales Objekt (`$TMP`), kein Transport nötig.
    pub lokal: bool,
}

/// Eine Meldung der Aktivierung.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Aktivierungsmeldung {
    /// `E` (Fehler), `W` (Warnung), `I` (Information), `S` (Erfolg), `A`/`X` (Abbruch).
    pub art: String,
    pub zeile: Option<u32>,
    pub text: String,
}

/// Das Ergebnis einer Aktivierung (`/sap/bc/adt/activation`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Aktivierung {
    /// `false`, sobald eine Meldung ein Fehler ist oder Objekte inaktiv blieben.
    pub erfolg: bool,
    pub meldungen: Vec<Aktivierungsmeldung>,
    /// Wie viele Objekte nach der Aktivierung inaktiv blieben.
    pub inaktiv: usize,
}

/// Ein inaktiver Teil aus `GET /sap/bc/adt/activation/inactiveobjects`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InaktivesObjekt {
    /// Die Adresse, genau wie SAP sie nennt (beim Rahmenprogramm einer Gruppe
    /// mit `/source/main`). Leer: der Teil hat keine eigene Adresse und wird
    /// mit einem anderen aktiv.
    pub uri: String,
    pub typ: String,
    pub name: String,
    /// Das Objekt, zu dem der Teil gehört, z. B. die Funktionsgruppe.
    pub eltern_uri: String,
    /// Wer ihn geändert hat.
    pub benutzer: String,
    /// Ist der Teil gelöscht (`ioc:deleted`)?
    pub geloescht: bool,
}

/// Eine Nachricht einer Nachrichtenklasse (Paket A3, Vorgabe 9).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Nachricht {
    /// Dreistellig, z. B. `001`.
    pub nummer: String,
    pub text: String,
    /// `mc:selfexplainatory` – SAP schreibt das Attribut so.
    pub selbsterklaerend: bool,
}

/// Eine Nachrichtenklasse (`MSAG/N`) mit ihren Nachrichten.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Meldungsklasse {
    pub name: String,
    pub beschreibung: String,
    pub sprache: String,
    pub paket: String,
    pub nachrichten: Vec<Nachricht>,
}

// -------------------------------------------------------------- Zugriff

/// `text` in einen Baum lesen.
fn baum(xml: &str) -> Result<Knoten, AdtFehler> {
    Knoten::parse(xml)
}

/// Ein Kindelement mit Text, falls vorhanden.
fn text(knoten: &Knoten, name: &str) -> String {
    knoten
        .kind_text(name)
        .map(str::trim)
        .filter(|wert| !wert.is_empty())
        .unwrap_or_default()
        .to_string()
}

/// Ein Attribut als Text, falls vorhanden.
fn attr(knoten: &Knoten, name: &str) -> String {
    knoten.attr_gefuellt(name).unwrap_or_default().to_string()
}

/// Eine Zahl aus einem Attribut oder Text.
fn zahl(wert: Option<&str>) -> f64 {
    wert.map(str::trim)
        .and_then(|wert| wert.replace(',', ".").parse::<f64>().ok())
        .unwrap_or(0.0)
}

// ---------------------------------------------------------------- Suche

/// Treffer der Objektsuche (`/repository/informationsystem/search`).
pub fn treffer(xml: &str) -> Result<Vec<Treffer>, AdtFehler> {
    let baum = baum(xml)?;
    Ok(baum
        .alle_unter(&["objectReferences"], "objectReference")
        .into_iter()
        .map(|knoten| {
            let mut name = attr(knoten, "name");
            let mut beschreibung = attr(knoten, "description");
            // Ältere Systeme liefern `ZREPORT (PROGRAM)` als Namen.
            if let Some((vorne, hinten)) = zerlege_name(&name) {
                name = vorne;
                if beschreibung.is_empty() {
                    beschreibung = hinten;
                }
            }
            Treffer {
                name,
                typ: attr(knoten, "type"),
                paket: attr(knoten, "packageName"),
                beschreibung,
                uri: attr(knoten, "uri"),
            }
        })
        .collect())
}

/// `ZREPORT (PROGRAM)` → (`ZREPORT`, `PROGRAM`).
fn zerlege_name(name: &str) -> Option<(String, String)> {
    let (vorne, hinten) = name.split_once(" (")?;
    let hinten = hinten.strip_suffix(')')?;
    if vorne.is_empty() || hinten.is_empty() {
        return None;
    }
    Some((vorne.trim().to_string(), hinten.trim().to_string()))
}

// ------------------------------------------------------- Objektstruktur

/// Struktur eines Objekts (`GET <objekt-url>`).
pub fn objekt(xml: &str, objekt_url: &str) -> Result<Objekt, AdtFehler> {
    let baum = baum(xml)?;
    let wurzel = baum.kinder.first().ok_or_else(|| AdtFehler::Antwort {
        text: format!("Zu {objekt_url} kam eine leere Antwort."),
    })?;

    if attr(wurzel, "type").is_empty() && attr(wurzel, "name").is_empty() {
        return Err(AdtFehler::Antwort {
            text: format!("Die Antwort zu {objekt_url} ist keine Objektstruktur."),
        });
    }

    let includes: Vec<Include> = wurzel
        .kinder_mit("include")
        .map(|include| {
            let url = include_quelle(include)
                .map(|quelle| folge_url(objekt_url, quelle))
                .unwrap_or_default();
            Include {
                art: attr(include, "includeType"),
                url,
            }
        })
        .collect();

    let quelltext_url = quelltext_url(wurzel, objekt_url);
    let behaelter = wurzel
        .kind("containerRef")
        .map(|knoten| Behaelter {
            name: attr(knoten, "name"),
            typ: attr(knoten, "type"),
        })
        .filter(|behaelter| !behaelter.name.is_empty());

    Ok(Objekt {
        name: attr(wurzel, "name"),
        typ: attr(wurzel, "type"),
        beschreibung: attr(wurzel, "description"),
        verantwortlich: attr(wurzel, "responsible"),
        sprache: attr(wurzel, "language"),
        objekt_url: objekt_url.to_string(),
        quelltext_url,
        includes,
        behaelter,
        paket: wurzel
            .kind("packageRef")
            .map(|knoten| attr(knoten, "name"))
            .unwrap_or_default(),
    })
}

/// Wo der Hauptquelltext liegt – dieselben Regeln wie `ADTClient.mainInclude`.
fn quelltext_url(wurzel: &Knoten, objekt_url: &str) -> String {
    // Pakete haben keinen Quelltext.
    if attr(wurzel, "type").starts_with("DEVC") {
        return objekt_url.to_string();
    }
    // Klassen: das Include `main` mit einem Klartext-Link.
    if let Some(main) = wurzel
        .kinder_mit("include")
        .find(|include| attr(include, "includeType") == "main")
    {
        if let Some(quelle) = include_quelle(main) {
            return folge_url(objekt_url, quelle);
        }
    }
    // Programme und andere: `abapsource:sourceUri` oder ein Klartext-Link.
    if let Some(quelle) = wurzel.attr_gefuellt("sourceUri") {
        return folge_url(objekt_url, quelle);
    }
    if let Some(href) = wurzel
        .kinder_mit("link")
        .find(|link| link.attr("type") == Some("text/plain"))
        .and_then(|link| link.attr_gefuellt("href"))
    {
        return folge_url(objekt_url, href);
    }
    format!("{}/source/main", objekt_url.trim_end_matches('/'))
}

/// Wo der Quelltext eines Includes liegt: `sourceUri`, sonst der Klartext-Link.
///
/// Ein Include trägt auch Links **ohne** Typ, z. B. auf seine Versionen; die
/// sind kein Quelltext.
fn include_quelle(include: &Knoten) -> Option<&str> {
    include.attr_gefuellt("sourceUri").or_else(|| {
        include
            .kinder_mit("link")
            .find(|link| link.attr("type") == Some("text/plain"))
            .and_then(|link| link.attr_gefuellt("href"))
    })
}

/// Eine relative Adresse an der Objektadresse ausrichten, wie ADT sie meint:
/// `source/main` liegt **unter** dem Objekt, `./t000/source/main` neben ihm.
pub fn folge_url(objekt_url: &str, href: &str) -> String {
    let href = href.trim();
    if href.starts_with("http://") || href.starts_with("https://") || href.starts_with('/') {
        return href.to_string();
    }
    let basis = objekt_url.trim_end_matches('/');
    match href.strip_prefix("./") {
        Some(rest) => match basis.rfind('/') {
            Some(stelle) => format!("{}/{}", &basis[..stelle], rest),
            None => rest.to_string(),
        },
        None => format!("{basis}/{href}"),
    }
}

// ------------------------------------------------------------ Verwendung

/// Wo-eingesetzt-Liste (`/repository/informationsystem/usageReferences`).
///
/// ADT nennt den Typ der Fundstelle nicht immer: ältere Systeme verstecken
/// ihn im Pfad (`/oo/classes/…`) oder in der Marke (`#start=1,2;type=CLAS/OC`).
/// Beides wird gelesen, damit nicht `?` als Typ erscheint.
pub fn verwendungen(xml: &str) -> Result<Vec<Verwendung>, AdtFehler> {
    let baum = baum(xml)?;
    Ok(baum
        .alle("referencedObject")
        .into_iter()
        .map(|knoten| {
            let objekt = knoten.kind("adtObject").unwrap_or(knoten);
            // Der Pfad steht am Verweis, manchmal nur am Objekt.
            let uri = pfad_ohne_marke(
                knoten
                    .attr_gefuellt("uri")
                    .or_else(|| objekt.attr_gefuellt("uri"))
                    .unwrap_or_default(),
            );
            let mut typ = attr(objekt, "type");
            if typ.is_empty() {
                typ = typ_aus_uri(
                    knoten
                        .attr_gefuellt("uri")
                        .or_else(|| objekt.attr_gefuellt("uri"))
                        .unwrap_or_default(),
                );
            }
            Verwendung {
                name: {
                    let name = attr(objekt, "name");
                    if name.is_empty() {
                        let verweis = attr(knoten, "uri");
                        let aus_marke = marke_wert(&verweis, "name");
                        if aus_marke.is_empty() {
                            if uri.is_empty() {
                                verweis
                            } else {
                                uri.clone()
                            }
                        } else {
                            aus_marke
                        }
                    } else {
                        name
                    }
                },
                typ,
                beschreibung: attr(objekt, "description"),
                uri,
            }
        })
        .collect())
}

/// Ist die Fundstelle ein eigener Bestandteil des gesuchten Objekts?
///
/// Eigene Methoden, Sections und Includes liegen **unter** der Objektadresse
/// (`/sap/bc/adt/oo/classes/zcl_demo/includes/…`). Sie sind keine Antwort auf
/// „wer verwendet das Objekt“.
pub fn ist_eigen(verwendung: &Verwendung, objekt_url: &str) -> bool {
    let eigen = pfad_ohne_marke(objekt_url)
        .trim_end_matches('/')
        .to_lowercase();
    let verweis = verwendung.uri.trim_end_matches('/').to_lowercase();
    if eigen.is_empty() || verweis.is_empty() {
        return false;
    }
    verweis == eigen || verweis.starts_with(&format!("{eigen}/"))
}

/// Ein Pfad ohne Marke und ohne Abfrage.
pub fn pfad_ohne_marke(uri: &str) -> String {
    uri.split(['#', '?']).next().unwrap_or_default().to_string()
}

/// Der Wert eines Schlüssels in der Marke (`#start=1,2;type=CLAS/OC`).
fn marke_wert(uri: &str, schluessel: &str) -> String {
    let Some((_, marke)) = uri.split_once('#') else {
        return String::new();
    };
    for teil in marke.split(';') {
        if let Some((name, wert)) = teil.split_once('=') {
            if name.trim().eq_ignore_ascii_case(schluessel) {
                return wert.trim().to_string();
            }
        }
    }
    String::new()
}

/// Der ADT-Typ zu einem Pfad – für Systeme, die ihn nicht mitschicken.
pub fn typ_aus_uri(uri: &str) -> String {
    let aus_marke = marke_wert(uri, "type");
    if !aus_marke.is_empty() {
        return aus_marke;
    }
    let pfad = pfad_ohne_marke(uri).to_lowercase();
    let teile: Vec<&str> = pfad.split('/').collect();
    let mut rest = teile
        .iter()
        .skip_while(|teil| **teil != "adt")
        .skip(1)
        .copied();
    let bereich = rest.next().unwrap_or("");
    let art = rest.next().unwrap_or("");
    let typ = match (bereich, art) {
        ("oo", "classes") => "CLAS/OC",
        ("oo", "interfaces") => "INTF/OI",
        ("programs", "programs") => "PROG/P",
        ("programs", "includes") => "PROG/I",
        ("functions", "groups") => "FUGR/F",
        ("functions", "includes") => "FUGR/I",
        ("ddic", "tables") => "TABL/DT",
        ("ddic", "structures") => "TABL/DS",
        ("ddic", "dataelements") => "DTEL/DE",
        ("ddic", "domains") => "DOMA/DD",
        ("packages", _) => "DEVC/K",
        _ => "",
    };
    typ.to_string()
}

// ----------------------------------------------------------- Objektarten

/// Die durchsuchbaren Objektarten (`/repository/informationsystem/objecttypes`).
pub fn objektarten(xml: &str) -> Result<Vec<Objektart>, AdtFehler> {
    let baum = baum(xml)?;
    Ok(baum
        .alle("namedItem")
        .into_iter()
        .filter_map(|knoten| {
            let name = text(knoten, "name");
            if name.is_empty() {
                return None;
            }
            let daten = text(knoten, "data");
            let mut typ = String::new();
            let mut verwendet_fuer = Vec::new();
            for teil in daten.split(';') {
                let (schluessel, wert) = teil.split_once(':').unwrap_or((teil, ""));
                match schluessel.trim() {
                    "type" => typ = wert.trim().to_string(),
                    "usedBy" => {
                        verwendet_fuer = wert
                            .split(',')
                            .map(str::trim)
                            .filter(|wert| !wert.is_empty())
                            .map(str::to_string)
                            .collect()
                    }
                    _ => {}
                }
            }
            Some(Objektart {
                name,
                typ,
                beschreibung: text(knoten, "description"),
                verwendet_fuer,
            })
        })
        .collect())
}

// -------------------------------------------------------------- Knoten

/// Der Inhalt eines Pakets oder einer Funktionsgruppe (`/repository/nodestructure`).
///
/// Die Antwort besteht aus **drei** Listen: den Knoten (`TREE_CONTENT`), den
/// Kategorien (`CATEGORIES`) und den Objektarten (`OBJECT_TYPES`). Ein Knoten
/// trägt seinen Kurztext (`DESCRIPTION`) meist selbst; fehlt er, gilt die
/// Beschriftung seiner **Objektart**. Die wird hier über einen Schlüssel
/// zugeordnet (`OBJECT_TYPE`), nie über die Position in der Liste: die Listen
/// stehen in einer anderen Reihenfolge als die Knoten, und ein Versatz um eine
/// Zeile hat schon einmal alle Beschreibungen verschoben.
///
/// Knoten ohne Namen sind Platzhalter (Gruppenköpfe, leere Zweige) und kommen
/// nicht in die Liste.
pub fn baumknoten(xml: &str) -> Result<Vec<Baumknoten>, AdtFehler> {
    let baum = baum(xml)?;
    let beschriftungen = objektart_beschriftungen(&baum);
    let mut knoten = Vec::new();
    for knoten_xml in baum.alle("SEU_ADT_REPOSITORY_OBJ_NODE") {
        let name = text(knoten_xml, "OBJECT_NAME");
        if name.is_empty() {
            continue;
        }
        let typ = text(knoten_xml, "OBJECT_TYPE");
        let mut beschreibung = text(knoten_xml, "DESCRIPTION");
        if beschreibung.is_empty() {
            beschreibung = beschriftungen.get(&typ).cloned().unwrap_or_default();
        }
        knoten.push(Baumknoten {
            name,
            typ,
            beschreibung,
            uri: text(knoten_xml, "OBJECT_URI"),
        });
    }
    Ok(knoten)
}

/// Objektart → Beschriftung aus der Liste `OBJECT_TYPES`.
fn objektart_beschriftungen(baum: &Knoten) -> std::collections::BTreeMap<String, String> {
    let mut karte = std::collections::BTreeMap::new();
    for art in baum.alle("SEU_ADT_OBJECT_TYPE_INFO") {
        let typ = text(art, "OBJECT_TYPE");
        let beschriftung = text(art, "OBJECT_TYPE_LABEL");
        if !typ.is_empty() && !beschriftung.is_empty() {
            karte.insert(typ, beschriftung);
        }
    }
    karte
}

// -------------------------------------------------------------- Abfrage

/// Das Ergebnis einer Datenvorschau oder freien SQL-Abfrage.
pub fn abfrage(xml: &str) -> Result<Abfrage, AdtFehler> {
    let baum = baum(xml)?;
    let spalten_knoten: Vec<&Knoten> = baum.alle("columns");

    let mut spalten = Vec::with_capacity(spalten_knoten.len());
    let mut werte: Vec<Vec<String>> = Vec::with_capacity(spalten_knoten.len());
    for spalte in &spalten_knoten {
        spalten.push(
            spalte
                .kind("metadata")
                .map(|meta| attr(meta, "name"))
                .unwrap_or_default(),
        );
        werte.push(
            spalte
                .alle("data")
                .into_iter()
                .map(|data| data.text.trim().to_string())
                .collect(),
        );
    }

    let zeilen_anzahl = werte.iter().map(Vec::len).max().unwrap_or(0);
    let zeilen = (0..zeilen_anzahl)
        .map(|index| {
            werte
                .iter()
                .map(|spalte| spalte.get(index).cloned().unwrap_or_default())
                .collect()
        })
        .collect();

    Ok(Abfrage { spalten, zeilen })
}

/// Eine Abfrage auf höchstens `max` Zeilen kappen.
///
/// SAP liefert bei `rowNumber=N` manchmal eine Zeile mehr (Kopfzeile oder
/// Rundung). Was der Agent als Grenze bekommt, gilt auch für die Ausgabe.
pub fn kappen(abfrage: &mut Abfrage, max: usize) {
    if abfrage.zeilen.len() > max {
        abfrage.zeilen.truncate(max);
    }
}

// --------------------------------------------------------- Syntax-Check

/// Die Meldungen eines Syntax-Checks (`/checkruns`).
pub fn syntaxmeldungen(xml: &str) -> Result<Vec<Syntaxmeldung>, AdtFehler> {
    let baum = baum(xml)?;
    Ok(baum
        .alle("checkMessage")
        .into_iter()
        .map(|meldung| Syntaxmeldung {
            schwere: attr(meldung, "type"),
            zeile: zeile_aus_uri(meldung.attr("uri").unwrap_or_default()),
            text: attr(meldung, "shortText"),
        })
        .collect())
}

/// `…#start=12,3` → `12`.
fn zeile_aus_uri(uri: &str) -> Option<u32> {
    let (_, rest) = uri.split_once("start=")?;
    rest.split([',', ';']).next()?.trim().parse().ok()
}

// ----------------------------------------------------------- Unit-Tests

/// Die Testklassen eines ABAP-Unit-Laufs (`/abapunit/testruns`).
pub fn testklassen(xml: &str) -> Result<Vec<Testklasse>, AdtFehler> {
    let baum = baum(xml)?;
    Ok(baum
        .alle("testClass")
        .into_iter()
        .map(|klasse| Testklasse {
            name: attr(klasse, "name"),
            risiko: attr(klasse, "riskLevel"),
            methoden: klasse
                .alle("testMethod")
                .into_iter()
                .map(testmethode)
                .collect(),
        })
        .collect())
}

/// Eine Testmethode samt ihren Warnungen.
fn testmethode(methode: &Knoten) -> Testmethode {
    let mut meldungen = Vec::new();
    let mut ergebnis = "bestanden".to_string();
    for alert in methode.alle("alert") {
        let schwere = attr(alert, "severity").to_ascii_lowercase();
        if schwere == "critical" || schwere == "fatal" {
            ergebnis = "fehlgeschlagen".to_string();
        } else if ergebnis == "bestanden" {
            ergebnis = "warnung".to_string();
        }
        let titel = {
            let als_attribut = attr(alert, "title");
            if als_attribut.is_empty() {
                text(alert, "title")
            } else {
                als_attribut
            }
        };
        if !titel.is_empty() {
            meldungen.push(titel);
        }
        for detail in alert.alle("detail") {
            let inhalt = attr(detail, "text");
            if !inhalt.is_empty() {
                meldungen.push(inhalt);
            }
        }
    }
    Testmethode {
        name: attr(methode, "name"),
        ergebnis,
        meldungen,
    }
}

// ------------------------------------------------------------------ ATC

/// Die Kennung eines gestarteten ATC-Laufs (`/atc/runs`).
pub fn atc_lauf(xml: &str) -> Result<String, AdtFehler> {
    let baum = baum(xml)?;
    let id = baum
        .alle("worklistId")
        .first()
        .map(|knoten| knoten.text.trim().to_string())
        .filter(|id| !id.is_empty())
        .ok_or_else(|| AdtFehler::Antwort {
            text: "Der ATC-Lauf hat keine Kennung zurückgegeben.".to_string(),
        })?;
    Ok(id)
}

/// Die Befunde einer ATC-Prüfliste (`/atc/worklists/<id>`).
pub fn atc_befunde(xml: &str) -> Result<Vec<AtcBefund>, AdtFehler> {
    let baum = baum(xml)?;
    let mut befunde = Vec::new();
    for objekt in baum.alle("object") {
        let name = attr(objekt, "name");
        let typ = attr(objekt, "type");
        for finding in objekt.alle("finding") {
            befunde.push(AtcBefund {
                objekt: name.clone(),
                typ: typ.clone(),
                prio: attr(finding, "priority").parse().unwrap_or(0),
                pruefung: attr(finding, "checkTitle"),
                nachricht: attr(finding, "messageTitle"),
                zeile: zeile_aus_uri(finding.attr("location").unwrap_or_default()),
            });
        }
    }
    Ok(befunde)
}

// ---------------------------------------------------------------- Dumps

/// Die Felder, die der Dump-Feed in `$query` kennt (aus `/sap/bc/adt/feeds`).
pub const DUMP_FELDER: [&str; 11] = [
    "user",
    "runtimeError",
    "exception",
    "objectName",
    "package",
    "packageHierarchy",
    "responsible",
    "objectResponsible",
    "packageResponsible",
    "component",
    "datetime",
];

/// Ein Wert, den SAP in der Abfrage annimmt: Buchstaben, Ziffern und `_ - / . $ *`.
///
/// Klammern und Kommas sind die Syntax der Abfrage, ein Leerzeichen trennt die
/// Operanden – ein Wert damit würde den Filter umbauen. Er wird darum abgelehnt,
/// nicht escaped.
pub fn dump_wert(wert: &str) -> Result<String, String> {
    let wert = wert.trim();
    if wert.is_empty() {
        return Err("Der Filterwert ist leer – bitte den Wert angeben.".to_string());
    }
    if wert
        .chars()
        .any(|zeichen| !(zeichen.is_ascii_alphanumeric() || "_-/.$*".contains(zeichen)))
    {
        return Err(format!(
            "„{wert}“ enthält ein Zeichen, das die Abfrage umbauen würde. Erlaubt sind Buchstaben, \
             Ziffern und _ - / . $ * – Klammern, Kommas und Leerzeichen gehören zur SAP-Syntax."
        ));
    }
    Ok(wert.to_uppercase())
}

/// `$query` in SAP-Syntax bauen, z. B.
/// `and ( equals ( user , DEVELOPER ) , equals ( runtimeError , PERFORM_NOT_FOUND ) )`.
pub fn dump_query(filter: &[(&str, &str)]) -> Result<String, String> {
    let mut teile = Vec::new();
    for (feld, wert) in filter {
        if !DUMP_FELDER.contains(feld) {
            return Err(format!(
                "Das Feld „{feld}“ kennt der Dump-Feed nicht. Möglich sind: {}.",
                DUMP_FELDER.join(", ")
            ));
        }
        teile.push(format!("equals ( {} , {} )", feld, dump_wert(wert)?.trim()));
    }
    if teile.is_empty() {
        return Ok(String::new());
    }
    Ok(format!("and ( {} )", teile.join(" , ")))
}

/// Eine Kennung, mit der sich ein Dump sicher adressieren lässt.
pub fn dump_id_pruefen(id: &str) -> Result<String, String> {
    let id = id.trim();
    if id.is_empty() {
        return Err("Die Dump-Kennung ist leer – bitte `id` aus abap_dumps angeben.".to_string());
    }
    // Echte Kennungen tragen kodierte Leerzeichen (`…_A4H_00%20%20…DEVELOPER%20…1`).
    // `%XX` bleibt erlaubt, solange das Zeichen dahinter harmlos ist – kein `/`,
    // `?`, `#`, `\` und kein `.`, damit nichts aus dem Pfad herausführt.
    let bytes = id.as_bytes();
    let mut i = 0;
    let mut gut = !id.contains("..");
    while gut && i < bytes.len() {
        let zeichen = bytes[i];
        if zeichen == b'%' {
            let dekodiert = id
                .get(i + 1..i + 3)
                .and_then(|hex| u8::from_str_radix(hex, 16).ok());
            gut = dekodiert.is_some_and(|b| {
                (b.is_ascii_alphanumeric() || b" _-".contains(&b)) && b.is_ascii()
            });
            i += 3;
        } else {
            gut = zeichen.is_ascii_alphanumeric() || b"_-.".contains(&zeichen);
            i += 1;
        }
    }
    if !gut {
        return Err(format!(
            "„{id}“ ist keine Dump-Kennung. Erlaubt sind Buchstaben, Ziffern, _ - . und \
             kodierte Leerzeichen (%20) – die Kennung steht in abap_dumps."
        ));
    }
    Ok(id.to_string())
}

/// Die Kurzspeicherauszüge (`/runtime/dumps`).
pub fn dumps(xml: &str) -> Result<DumpSeite, AdtFehler> {
    let baum = baum(xml)?;
    let mut weiter = None;
    let mut seite = DumpSeite::default();

    for eintrag in baum.alle("entry") {
        // Der Zeiger auf die nächste Seite steht in einem Link (`?from=…`).
        for link in eintrag.kinder_mit("link") {
            if let Some(zeiger) = from_zeiger(link.attr("href").unwrap_or_default()) {
                weiter = Some(zeiger);
            }
        }

        let mut kategorie = String::new();
        let mut laufzeitfehler = String::new();
        let mut programm = String::new();
        for kategorie_knoten in eintrag.kinder_mit("category") {
            let term = attr(kategorie_knoten, "term");
            let label = attr(kategorie_knoten, "label");
            let klein = label.to_lowercase();
            if kategorie.is_empty() && !label.is_empty() {
                kategorie = label.clone();
            }
            // Die Kategorie trägt den Fehler; „abgebrochenes Programm“ den
            // Namen des Programms. Beides beschriftet, nicht nach Position.
            if is_laufzeitfehler(&klein) {
                laufzeitfehler = term;
            } else if is_abgebrochen(&klein) {
                programm = term;
            }
        }

        let zeitpunkt = {
            let updated = text(eintrag, "updated");
            if updated.is_empty() {
                zeitpunkt_iso(&text(eintrag, "published"))
            } else {
                zeitpunkt_iso(&updated)
            }
        };

        seite.dumps.push(Dump {
            id: dump_id_aus_pfad(&text(eintrag, "id")),
            titel: text(eintrag, "title"),
            zeitpunkt,
            benutzer: eintrag
                .kind("author")
                .map(|autor| text(autor, "name"))
                .unwrap_or_default(),
            kategorie,
            laufzeitfehler,
            programm,
            exception: String::new(),
            text: crate::adt::html::text(&text(eintrag, "summary")),
        });
    }

    // Auch der Feed selbst kann den Zeiger tragen.
    if weiter.is_none() {
        for link in baum.kinder_mit("link") {
            if let Some(zeiger) = from_zeiger(link.attr("href").unwrap_or_default()) {
                weiter = Some(zeiger);
            }
        }
    }
    seite.weiter = weiter;
    Ok(seite)
}

fn is_laufzeitfehler(label: &str) -> bool {
    label.contains("runtime error")
        || label.contains("laufzeitfehler")
        || label.contains("short dump")
        || label.contains("dump")
}

fn is_abgebrochen(label: &str) -> bool {
    label.contains("terminat") || label.contains("abgebrochen") || label.contains("cancel")
}

/// `?from=20261106000000` → `20261106000000`.
fn from_zeiger(href: &str) -> Option<String> {
    for teil in href.split(['?', '&']) {
        if let Some(wert) = teil.strip_prefix("from=") {
            let wert = wert.split('&').next().unwrap_or(wert).trim();
            if !wert.is_empty() {
                return Some(wert.to_string());
            }
        }
    }
    None
}

/// `https://host/sap/bc/adt/vit/runtime/dumps/20260101-120000-1` → `20260101-120000-1`.
fn dump_id_aus_pfad(pfad: &str) -> String {
    let ohne_marke = pfad_ohne_marke(pfad);
    let letztes = ohne_marke
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .trim();
    if letztes.eq_ignore_ascii_case("dump") || letztes.eq_ignore_ascii_case("dumps") {
        String::new()
    } else {
        letztes.to_string()
    }
}

/// Die Kopfdaten eines einzelnen Dumps (`/runtime/dump/<id>`).
pub fn dump_kopf(xml: &str, id: &str) -> Result<DumpKopf, AdtFehler> {
    let baum = baum(xml)?;
    let wurzel = baum.kinder.first().ok_or_else(|| AdtFehler::Antwort {
        text: format!("Die Antwort zum Dump {id} war leer."),
    })?;

    // Erst die Attribute des Wurzelelements, dann Kindelemente.
    let feld = |namen: &[&str]| -> String {
        for name in namen {
            if let Some(wert) = wurzel.attr_gefuellt(name) {
                return wert.to_string();
            }
        }
        for name in namen {
            if let Some(kind) = wurzel.kind(name) {
                let wert = kind.text.trim();
                if !wert.is_empty() {
                    return wert.to_string();
                }
            }
        }
        String::new()
    };

    let kopf = DumpKopf {
        id: id.to_string(),
        titel: feld(&["title", "dumpTitle"]),
        zeitpunkt: zeitpunkt_iso(&feld(&["datetime", "createdAt", "date"])),
        benutzer: feld(&["author", "user"]),
        laufzeitfehler: feld(&["error", "runtimeError"]),
        exception: feld(&["exception"]),
        programm: feld(&["terminatedProgram", "program"]),
        instanz: feld(&["serverInstance", "host"]),
    };

    let leer = kopf.titel.is_empty()
        && kopf.zeitpunkt.is_empty()
        && kopf.benutzer.is_empty()
        && kopf.laufzeitfehler.is_empty()
        && kopf.exception.is_empty()
        && kopf.programm.is_empty()
        && kopf.instanz.is_empty();
    if leer {
        return Err(AdtFehler::Antwort {
            text: format!("Zu Dump {id} kamen keine Kopfdaten – bitte `part` prüfen."),
        });
    }
    Ok(kopf)
}

/// Einen Zeitpunkt aus ADT in ISO-Schreibweise bringen.
///
/// `2026-05-13T10:09:41Z` → `2026-05-13 10:09`, `20261106` → `2026-11-06`,
/// `20261106140300` → `2026-11-06 14:03`. Was nicht passt, bleibt stehen.
pub fn zeitpunkt_iso(roh: &str) -> String {
    let roh = roh.trim();
    if roh.is_empty() {
        return String::new();
    }

    // ISO: Datum, Trenner, Uhrzeit.
    if let Some((datum, rest)) = roh.split_once(['T', ' ']) {
        if ist_datum_iso(datum) {
            let zeit = rest.trim();
            if zeit.len() >= 5 {
                return format!("{datum} {}", &zeit[..5]);
            }
            return datum.to_string();
        }
    }
    // Nur Ziffern: 8 = Datum, 12/14 = Datum und Uhrzeit.
    if roh.chars().all(|zeichen| zeichen.is_ascii_digit()) {
        if roh.len() == 8 {
            return datum_ziffern(roh);
        }
        if roh.len() >= 12 {
            return format!(
                "{} {}:{}",
                datum_ziffern(&roh[..8]),
                &roh[8..10],
                &roh[10..12]
            );
        }
    }
    roh.to_string()
}

fn ist_datum_iso(text: &str) -> bool {
    text.len() == 10 && text.as_bytes()[4] == b'-' && text.as_bytes()[7] == b'-'
}

fn datum_ziffern(ziffern: &str) -> String {
    format!("{}-{}-{}", &ziffern[..4], &ziffern[4..6], &ziffern[6..8])
}

// --------------------------------------------------------------- Traces

/// Die Aufzeichnungen eines Benutzers (`/runtime/traces/abaptraces`).
pub fn aufzeichnungen(xml: &str) -> Result<Vec<Aufzeichnung>, AdtFehler> {
    let baum = baum(xml)?;
    Ok(baum
        .alle("entry")
        .into_iter()
        .map(|eintrag| {
            let erweitert = eintrag.kind("extendedData");
            let wert = |name: &str| erweitert.map(|daten| text(daten, name)).unwrap_or_default();
            Aufzeichnung {
                id: text(eintrag, "id"),
                titel: text(eintrag, "title"),
                objekt: wert("objectName"),
                zustand: erweitert
                    .and_then(|daten| daten.kind("state"))
                    .map(|zustand| attr(zustand, "text"))
                    .unwrap_or_default(),
                laufzeit: zahl(Some(&wert("runtime"))),
            }
        })
        .collect())
}

/// Die Trefferliste einer Aufzeichnung (`…/hitlist`).
pub fn hotspots(xml: &str) -> Result<Vec<Hotspot>, AdtFehler> {
    let baum = baum(xml)?;
    Ok(baum
        .alle("entry")
        .into_iter()
        .map(|eintrag| {
            let brutto = eintrag.kind("grossTime");
            Hotspot {
                beschreibung: attr(eintrag, "description"),
                aufrufe: attr(eintrag, "hitCount").parse().unwrap_or(0),
                brutto: brutto.map(|zeit| zahl(zeit.attr("time"))).unwrap_or(0.0),
                anteil: brutto
                    .map(|zeit| zahl(zeit.attr("percentage")))
                    .unwrap_or(0.0),
            }
        })
        .collect())
}

/// Die Aussagen einer Aufzeichnung (`…/statements`).
pub fn aussagen(xml: &str) -> Result<Vec<Aussage>, AdtFehler> {
    let baum = baum(xml)?;
    Ok(baum
        .alle("statement")
        .into_iter()
        .map(|aussage| Aussage {
            beschreibung: attr(aussage, "description"),
            aufrufe: attr(aussage, "hitCount").parse().unwrap_or(0),
            brutto: aussage
                .kind("grossTime")
                .map(|zeit| zahl(zeit.attr("time")))
                .unwrap_or(0.0),
        })
        .collect())
}

// ----------------------------------------------------------- Transporte

/// Die Aufträge eines Benutzers (`/cts/transportrequests`).
///
/// Der Baum hat **mehrere** Ebenen: `tm:root` → `tm:workbench` /
/// `tm:customizing` → `tm:target` → (`tm:project` →) `tm:modifiable` /
/// `tm:released` → `tm:request` → `tm:task`. Manche Systeme stellen die
/// Aufträge direkt unter das Ziel, andere schieben eine Ebene `tm:project`
/// dazwischen – wer nur eine Ebene liest, meldet „kein Auftrag“, obwohl es
/// welche gibt.
pub fn transporte(xml: &str) -> Result<Vec<Transport>, AdtFehler> {
    let baum = baum(xml)?;
    let mut alle = Vec::new();
    for (zweig, art) in [("workbench", "Workbench"), ("customizing", "Customizing")] {
        for ziel in baum.alle_unter(&["root", zweig], "target") {
            let zielname = attr(ziel, "name");
            let zieldesc = attr(ziel, "desc");
            let ziel_text = if zieldesc.is_empty() {
                zielname
            } else {
                format!("{zielname} ({zieldesc})")
            };
            for gruppe in ["modifiable", "released"] {
                // `alle` findet die Gruppe auch unter einer Ebene `tm:project`.
                for sammlung in ziel.alle(gruppe) {
                    for auftrag in sammlung.kinder_mit("request") {
                        alle.push(Transport {
                            art: art.to_string(),
                            gruppe: gruppe.to_string(),
                            ziel: ziel_text.clone(),
                            nummer: attr(auftrag, "number"),
                            status: attr(auftrag, "status"),
                            beschreibung: attr(auftrag, "desc"),
                            inhaber: attr(auftrag, "owner"),
                        });
                    }
                }
            }
        }
    }
    Ok(alle)
}

/// Die Aufträge nach Status filtern: `modifiable` (Standard), `released` oder `all`.
pub fn transporte_nach_status(alle: Vec<Transport>, status: &str) -> Vec<Transport> {
    match status.trim().to_ascii_lowercase().as_str() {
        "all" | "alle" => alle,
        "released" | "freigegeben" => alle
            .into_iter()
            .filter(|auftrag| auftrag.gruppe == "released")
            .collect(),
        _ => alle
            .into_iter()
            .filter(|auftrag| auftrag.gruppe == "modifiable")
            .collect(),
    }
}

/// Ein Auftrag mit Aufgaben und Objekten (`/cts/transportrequests/<nr>`).
pub fn transportdetails(xml: &str) -> Result<Transportdetail, AdtFehler> {
    let baum = baum(xml)?;
    let auftrag = baum
        .alle_unter(&["root"], "request")
        .into_iter()
        .next()
        .ok_or_else(|| AdtFehler::Antwort {
            text: "Die Antwort enthielt keinen Transportauftrag.".to_string(),
        })?;

    let objekte = |knoten: &Knoten| -> Vec<Auftragsobjekt> {
        knoten
            .kinder_mit("abap_object")
            .map(|objekt| Auftragsobjekt {
                name: attr(objekt, "name"),
                typ: attr(objekt, "type"),
            })
            .collect()
    };

    Ok(Transportdetail {
        nummer: attr(auftrag, "number"),
        beschreibung: attr(auftrag, "desc"),
        status: attr(auftrag, "status"),
        inhaber: attr(auftrag, "owner"),
        objekte: objekte(auftrag),
        aufgaben: auftrag
            .kinder_mit("task")
            .map(|aufgabe| Aufgabe {
                nummer: attr(aufgabe, "number"),
                beschreibung: attr(aufgabe, "desc"),
                objekte: objekte(aufgabe),
            })
            .collect(),
    })
}

// -------------------------------------------------------- Textelemente

/// Textelemente aus dem Klartext des Endpunkts (`<url>/source/<kategorie>`).
///
/// Das Format ist zeilenweise: `@MaxLength:30` gilt für die nächste Zeile,
/// `ID=Text` ist ein Element.
pub fn textelemente(text: &str) -> Vec<Textelement> {
    let mut elemente = Vec::new();
    let mut max_laenge = None;
    for zeile in text.lines() {
        let zeile = zeile.trim();
        if let Some(rest) = zeile.strip_prefix("@MaxLength:") {
            max_laenge = rest.trim().parse::<usize>().ok();
        } else if let Some((id, inhalt)) = zeile.split_once('=') {
            let id = id.trim();
            if id.is_empty() {
                continue;
            }
            elemente.push(Textelement {
                id: id.to_string(),
                text: inhalt.to_string(),
                max_laenge: max_laenge.take(),
            });
        }
    }
    elemente
}

/// Die Adresse der Textelemente eines Objekts (`ADTClient.textElementsUrl`).
pub fn textelemente_url(typ: &str, name: &str) -> String {
    let klein = name.to_lowercase();
    let kodiert = if klein.contains('/') {
        klein.replace('/', "%2F")
    } else {
        klein
    };
    let art = if typ.to_uppercase().starts_with("CLAS") {
        "classes"
    } else if typ.to_uppercase().starts_with("FUGR") {
        "functiongroups"
    } else {
        "programs"
    };
    format!("/sap/bc/adt/textelements/{art}/{kodiert}")
}

// ------------------------------------- BAdI-Implementierung (Paket C, Punkt 14)

/// Ein Filterwert einer BAdI-Implementierung.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Filterwert {
    pub name: String,
    pub wert: String,
}

/// Eine BAdI-Implementierung (`ENHO/XHB`, Paket C, Punkt 14).
///
/// ADT liefert das Objekt als XML; die Feldnamen sind bei `abap-adt-api`
/// abgelesen (`build/api/enhancements.*`), die genaue Form ist aber **nicht**
/// am echten System geprüft. Darum sucht [`erweiterung`] jedes Feld unter
/// mehreren möglichen Namen und meldet `None`, was es nicht findet – geraten
/// wird nichts.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Erweiterung {
    /// Der Name der Implementierung (`ENHO`-Objekt), z. B. `ZDEMO_ENH`.
    pub name: String,
    /// `ENHO/XHB` oder was das System nennt.
    pub typ: String,
    pub beschreibung: String,
    pub paket: String,
    /// Die BAdI-Definition, zu der die Implementierung gehört.
    pub badi_definition: String,
    /// Die implementierende Klasse.
    pub klasse: String,
    /// Die Adresse der Klasse, falls das XML eine nennt.
    pub klasse_url: String,
    pub filter: Vec<Filterwert>,
    /// `Some(false)` heißt: die Implementierung ist inaktiv.
    pub aktiv: Option<bool>,
}

impl Erweiterung {
    /// Hat der Leser **nichts** erkannt? Dann ist die Antwortform unbekannt und
    /// der Rohtext die bessere Auskunft.
    pub fn unbekannt(&self) -> bool {
        self.badi_definition.is_empty() && self.klasse.is_empty() && self.filter.is_empty()
    }
}

/// Eine BAdI-Implementierung aus dem XML von
/// `GET /sap/bc/adt/enhancements/enhoxhb/<enho>`.
pub fn erweiterung(xml: &str) -> Result<Erweiterung, AdtFehler> {
    let baum = baum(xml)?;
    let wurzel = baum.kinder.first().ok_or_else(|| AdtFehler::Antwort {
        text: "Zu dieser BAdI-Implementierung kam eine leere Antwort.".to_string(),
    })?;

    // Der eigentliche Inhalt steht unter einem `badi`-Element, wenn es eines
    // gibt; sonst gilt die Wurzel.
    let inhalt = finde(
        wurzel,
        &["badi", "badiImplementation", "enhoxhbEnhancement"],
    )
    .unwrap_or(wurzel);

    let definition = finde(
        inhalt,
        &["badiDefinition", "badiDef", "badiName", "enhancementSpot"],
    );
    let klasse = finde(
        inhalt,
        &["implementingClass", "class", "implementingObject"],
    );

    let mut filter = Vec::new();
    for knoten in nachfahren(inhalt, &["filter", "filterValue", "badiFilter"]) {
        let name = wert_aus(knoten, &["name", "filterName", "fieldName"]);
        let wert = wert_aus(knoten, &["value", "filterValue", "low"]);
        if !name.is_empty() || !wert.is_empty() {
            filter.push(Filterwert { name, wert });
        }
    }

    Ok(Erweiterung {
        name: attr(wurzel, "name").to_uppercase(),
        typ: attr(wurzel, "type"),
        beschreibung: attr(wurzel, "description"),
        paket: wurzel
            .kind("packageRef")
            .map(|knoten| attr(knoten, "name"))
            .unwrap_or_default(),
        badi_definition: definition
            .map(|knoten| wert_aus(knoten, &["name", "badiDefinition"]))
            .unwrap_or_default(),
        klasse: klasse
            .map(|knoten| wert_aus(knoten, &["name", "class", "globalClass"]))
            .unwrap_or_default(),
        klasse_url: klasse
            .map(|knoten| wert_aus(knoten, &["uri", "classUri"]))
            .unwrap_or_default(),
        filter,
        aktiv: aktiv_aus(inhalt),
    })
}

/// Den ersten Nachfahren mit einem dieser Namen finden (Tiefensuche).
fn finde<'a>(knoten: &'a Knoten, namen: &[&str]) -> Option<&'a Knoten> {
    for name in namen {
        if let Some(treffer) = knoten.alle(name).into_iter().next() {
            return Some(treffer);
        }
    }
    None
}

/// Alle Nachfahren mit einem dieser Namen, in Dokumentreihenfolge.
fn nachfahren<'a>(knoten: &'a Knoten, namen: &[&str]) -> Vec<&'a Knoten> {
    let mut treffer: Vec<&Knoten> = Vec::new();
    for name in namen {
        treffer.extend(knoten.alle(name));
    }
    treffer
}

/// Ein Wert aus einem Attribut, einem Kindelement oder dem eigenen Text.
///
/// Die Reihenfolge ist die der Bestimmtheit: ein Attribut des Elements meint
/// genau dieses Feld, ein Kindelement ist schon allgemeiner, und der eigene
/// Text ist der letzte Ausweg (`<dataClass>APPL0</dataClass>`).
fn wert_aus(knoten: &Knoten, namen: &[&str]) -> String {
    for name in namen {
        if let Some(wert) = knoten.attr_gefuellt(name) {
            return wert.trim().to_string();
        }
    }
    for name in namen {
        if let Some(wert) = knoten.kind_text(name) {
            if !wert.is_empty() {
                return wert.to_string();
            }
        }
    }
    knoten.text.trim().to_string()
}

/// Aktiv? ADT schreibt `true`/`false`, SAP gern auch `X` und leer.
fn aktiv_aus(knoten: &Knoten) -> Option<bool> {
    let roh = knoten
        .attr_gefuellt("active")
        .map(str::to_string)
        .or_else(|| {
            let text = knoten.kind_text("active")?;
            Some(text.to_string())
        })?;
    let wert = roh.trim().to_ascii_lowercase();
    Some(matches!(wert.as_str(), "true" | "x" | "1" | "ja"))
}

// ----------------------------- Technische Einstellungen (Paket C, Punkt 16)

/// Die technischen Einstellungen einer Tabelle (Paket C, Punkt 16).
///
/// ADT liefert sie unter `GET /sap/bc/adt/ddic/db/settings/<tab>`; den
/// Medientyp nennt die Vorgabe **nicht** gesichert. Darum wird `*/*` angenommen,
/// jedes Feld unter mehreren Namen gesucht und eine unbekannte Form roh
/// ausgegeben – geraten wird nichts.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Tabelleneinstellungen {
    pub name: String,
    /// Die Datenart (`APPL0`, `APPL1`, `APPL2`, `CUSTOM` …).
    pub datenart: String,
    /// Die Größenkategorie (`0` bis `9`).
    pub groessenkategorie: String,
    /// Die Pufferung, wie das System sie nennt (`full`, `generic`, `single`,
    /// `none`).
    pub pufferung: String,
    /// `C` (Column Store), `R` (Row Store); leer, wenn nicht festgelegt.
    pub speicherart: String,
    /// `true` oder `false`, wie im XML; leer, wenn es fehlt.
    pub protokollierung: String,
}

impl Tabelleneinstellungen {
    /// Hat der Leser **nichts** erkannt? Dann ist die Antwortform unbekannt.
    pub fn unbekannt(&self) -> bool {
        self.datenart.is_empty()
            && self.groessenkategorie.is_empty()
            && self.pufferung.is_empty()
            && self.speicherart.is_empty()
            && self.protokollierung.is_empty()
    }
}

/// Die technischen Einstellungen aus dem XML von
/// `GET /sap/bc/adt/ddic/db/settings/<tab>`.
pub fn tabelleneinstellungen(xml: &str, tabelle: &str) -> Result<Tabelleneinstellungen, AdtFehler> {
    let baum = baum(xml)?;
    let wurzel = baum.kinder.first().ok_or_else(|| AdtFehler::Antwort {
        text: "Zu den technischen Einstellungen kam eine leere Antwort.".to_string(),
    })?;

    let feld = |namen: &[&str]| -> String {
        finde(wurzel, namen)
            .map(|knoten| wert_aus(knoten, namen))
            .unwrap_or_default()
    };

    Ok(Tabelleneinstellungen {
        name: {
            let name = attr(wurzel, "name");
            if name.is_empty() {
                tabelle.to_uppercase()
            } else {
                name.to_uppercase()
            }
        },
        datenart: feld(&[
            "dataClassCategory",
            "dataClass",
            "tabClass",
            "datenart",
            "tableClass",
        ]),
        groessenkategorie: feld(&["sizeCategory", "sizeCat", "groessenkategorie", "sizeClass"]),
        pufferung: pufferung(wurzel).unwrap_or_else(|| {
            feld(&[
                "buffering",
                "bufferKind",
                "pufferung",
                "bufferType",
                "buffered",
            ])
        }),
        speicherart: feld(&["storageType"]),
        protokollierung: feld(&["loggingEnabled"]),
    })
}

/// Die Pufferung aus `<ts:buffering><ts:allowed/><ts:type/>…</ts:buffering>`.
///
/// Dieselben Werte wie `DD09L-BUFALLOW` und `DD09L-PUFFERUNG`. Ein Wert, den
/// dieser Leser nicht kennt, steht unverändert da. `None`: andere Form.
fn pufferung(wurzel: &Knoten) -> Option<String> {
    let knoten = wurzel.alle("buffering").into_iter().next()?;
    let erlaubt = knoten.kind_text("allowed")?.trim();
    let art = knoten.kind_text("type").unwrap_or_default().trim();
    let mut text = match erlaubt {
        "X" => "eingeschaltet".to_string(),
        "A" => "erlaubt, aber ausgeschaltet".to_string(),
        "N" => "nicht erlaubt".to_string(),
        "" => "keine Angabe zur Erlaubnis".to_string(),
        sonst => format!("allowed={sonst}"),
    };
    match art {
        "" => {}
        "X" => text.push_str(", vollständig"),
        "P" => text.push_str(", Einzelsätze"),
        "G" => {
            text.push_str(", generischer Bereich");
            if let Some(felder) = knoten.kind_text("areaKeyFields") {
                text.push_str(&format!(" ({} Schlüsselfelder)", felder.trim()));
            }
        }
        sonst => text.push_str(&format!(", type={sonst}")),
    }
    Some(text)
}

/// Die Einträge einer Ordnerliste im UI5-BSP-Ablage (Paket C, Punkt 17).
///
/// Die Antwort ist XML und am echten System nicht geprüft. Darum werden alle
/// Elemente gesammelt, die wie ein Eintrag aussehen (`file`, `folder`,
/// `resource`, `entry`, `object`, `item`); jeder Eintrag nennt seinen Namen in
/// einem Attribut (`path`, `name`, `uri`, `href`) oder als Kindelement
/// (`title`). Ergibt das keine Zeile, ist die Liste leer und der Aufrufer gibt
/// den Rohtext aus.
pub fn dateiliste(xml: &str) -> Result<Vec<String>, AdtFehler> {
    let baum = baum(xml)?;
    let mut eintraege: Vec<String> = Vec::new();
    for name in ["file", "folder", "resource", "entry", "object", "item"] {
        for knoten in baum.alle(name) {
            let wert = wert_aus(knoten, &["path", "name", "uri", "href", "title"]);
            let wert = wert.trim();
            if !wert.is_empty() && !eintraege.iter().any(|vorhanden| vorhanden == wert) {
                eintraege.push(wert.to_string());
            }
        }
    }
    Ok(eintraege)
}

// --------------------------------------------------------- Sperren (Teil 2)

/// Ein Sperrvermerk aus der Antwort von `?_action=LOCK`.
pub fn sperre(xml: &str) -> Result<Sperre, AdtFehler> {
    let baum = baum(xml)?;
    let daten = baum
        .alle("DATA")
        .into_iter()
        .next()
        .ok_or_else(|| AdtFehler::Antwort {
            text: "Die Sperre kam ohne Handle zurück.".to_string(),
        })?;
    let handle = text(daten, "LOCK_HANDLE");
    if handle.is_empty() {
        return Err(AdtFehler::Antwort {
            text: "Die Sperre kam ohne LOCK_HANDLE zurück.".to_string(),
        });
    }
    Ok(Sperre {
        handle,
        auftrag: text(daten, "CORRNR"),
        lokal: matches!(text(daten, "IS_LOCAL").as_str(), "X" | "x" | "true"),
    })
}

// ----------------------------------------------------- Aktivieren (Teil 2)

/// Das Ergebnis einer Aktivierung.
///
/// Meldungen stehen als `chkl:msg` mit `type`, `line` und einem `shortText`
/// (darunter `txt`) in der Antwort; inaktive Objekte als `ioc:entry` unter
/// `ioc:inactiveObjects` (`abap-adt-api/build/api/activate.js`).
pub fn aktivierung(xml: &str) -> Result<Aktivierung, AdtFehler> {
    let baum = baum(xml)?;
    let meldungen: Vec<Aktivierungsmeldung> = baum
        .alle("msg")
        .into_iter()
        .map(|meldung| {
            let text = {
                let als_attribut = attr(meldung, "shortText");
                if als_attribut.is_empty() {
                    meldung
                        .alle("txt")
                        .first()
                        .map(|txt| txt.text.trim().to_string())
                        .unwrap_or_default()
                } else {
                    als_attribut
                }
            };
            Aktivierungsmeldung {
                art: attr(meldung, "type"),
                zeile: attr(meldung, "line").parse().ok(),
                text,
            }
        })
        .collect();
    let inaktiv = baum
        .alle("inactiveObjects")
        .into_iter()
        .map(|liste| liste.kinder_mit("entry").count())
        .sum();
    let fehler = meldungen.iter().any(|meldung| {
        let art = meldung.art.to_ascii_uppercase();
        art.starts_with('E') || art.starts_with('A') || art.starts_with('X')
    });
    // Die Massenaktivierung meldet `activationExecuted="true"` in den
    // Eigenschaften; fehlt sie, gilt die Aktivierung als ausgeführt, solange
    // keine Meldung sie ablehnt.
    let ausgefuehrt = baum
        .alle("properties")
        .into_iter()
        .find_map(|eigenschaften| eigenschaften.attr("activationExecuted"))
        .map(|wert| wert.eq_ignore_ascii_case("true"));
    Ok(Aktivierung {
        erfolg: !fehler && inaktiv == 0 && ausgefuehrt != Some(false),
        meldungen,
        inaktiv,
    })
}

/// Die inaktiven Objekte des angemeldeten Benutzers.
///
/// Je `ioc:entry` folgt ein Verweis auf den Teil – in der Regel
/// `ioc:entry → ioc:object → ioc:ref`, je nach Release auch direkt
/// `ioc:entry → ioc:ref`. Der Benutzer steht an einem der drei Elemente
/// (`ioc:user`). Ein Eintrag kann auch nur einen Auftrag nennen
/// (`ioc:transport`); der zählt nicht.
///
/// Stehen im Dokument Verweise, lässt sich aber keiner lesen, ist die
/// Antwortform unbekannt – dann ist ein Fehler besser als eine leere Liste,
/// die wie „nichts inaktiv“ aussieht.
pub fn inaktive_objekte(xml: &str) -> Result<Vec<InaktivesObjekt>, AdtFehler> {
    let baum = baum(xml)?;
    let mut ergebnis = Vec::new();
    for eintrag in baum.alle("entry") {
        let objekt = eintrag.kind("object");
        let verweis = objekt
            .and_then(|objekt| objekt.kind("ref"))
            .or_else(|| eintrag.kind("ref"));
        let Some(verweis) = verweis else {
            continue;
        };
        let benutzer = [
            objekt.map(|objekt| attr(objekt, "user")),
            Some(attr(verweis, "user")),
            Some(attr(eintrag, "user")),
        ]
        .into_iter()
        .flatten()
        .find(|wert| !wert.is_empty())
        .unwrap_or_default();
        let geloescht = [
            attr(verweis, "deleted"),
            objekt
                .map(|objekt| attr(objekt, "deleted"))
                .unwrap_or_default(),
            attr(eintrag, "deleted"),
        ]
        .iter()
        .any(|wert| wert.eq_ignore_ascii_case("true"));
        ergebnis.push(InaktivesObjekt {
            uri: attr(verweis, "uri"),
            typ: attr(verweis, "type"),
            name: attr(verweis, "name"),
            eltern_uri: attr(verweis, "parentUri"),
            benutzer,
            geloescht,
        });
    }
    let roh_verweise = baum.alle("ref").len();
    if roh_verweise > 0 && ergebnis.is_empty() {
        return Err(AdtFehler::Antwort {
            text: format!(
                "Die Inaktiv-Liste enthält {roh_verweise} Verweis(e), aber keiner ließ sich lesen – die Antwortform ist unbekannt."
            ),
        });
    }
    Ok(ergebnis)
}

/// Eine Nachrichtenklasse lesen (`GET /sap/bc/adt/messageclass/<n>`).
///
/// Jede Nachricht ist ein Element `mc:messages` mit den Attributen `msgno`,
/// `msgtext` und `selfexplainatory` (Vorgabe 9).
pub fn meldungsklasse(xml: &str) -> Result<Meldungsklasse, AdtFehler> {
    let baum = baum(xml)?;
    let wurzel = baum.kinder.first().ok_or_else(|| AdtFehler::Antwort {
        text: "Die Antwort auf die Nachrichtenklasse enthielt kein Element.".to_string(),
    })?;
    Ok(Meldungsklasse {
        name: attr(wurzel, "name"),
        beschreibung: attr(wurzel, "description"),
        sprache: attr(wurzel, "language"),
        paket: wurzel
            .kind("packageRef")
            .map(|paket| attr(paket, "name"))
            .unwrap_or_default(),
        nachrichten: baum
            .alle("messages")
            .into_iter()
            .map(|knoten| Nachricht {
                nummer: attr(knoten, "msgno"),
                text: attr(knoten, "msgtext"),
                selbsterklaerend: matches!(
                    attr(knoten, "selfexplainatory")
                        .to_ascii_lowercase()
                        .as_str(),
                    "x" | "true"
                ),
            })
            .collect(),
    })
}

/// Die Titel der Bereiche aus der Core-Discovery (`/core/discovery`).
pub fn discovery_titel(xml: &str) -> Result<Vec<String>, AdtFehler> {
    let baum = baum(xml)?;
    Ok(baum
        .alle("workspace")
        .into_iter()
        .map(|bereich| text(bereich, "title"))
        .filter(|titel| !titel.is_empty())
        .collect())
}

/// Steht dieser Dienst im Discovery-Dokument (`/sap/bc/adt/discovery`)?
///
/// ADT nennt jeden Dienst als `app:collection href="/sap/bc/adt/…"`. Fehlt der
/// Eintrag, kann das System den Dienst nicht – ein Release ohne
/// `IF_OO_ADT_CLASSRUN` etwa kennt `…/oo/classrun` nicht. Verglichen wird ohne
/// Schrägstrich am Ende und ohne Rücksicht auf Groß- und Kleinschreibung, weil
/// Systeme beides schicken.
pub fn discovery_hat(xml: &str, pfad: &str) -> Result<bool, AdtFehler> {
    let baum = baum(xml)?;
    let gesucht = pfad.trim().trim_end_matches('/');
    Ok(baum
        .alle("collection")
        .into_iter()
        .filter_map(|dienst| dienst.attr_gefuellt("href"))
        .any(|href| {
            href.split(['?', '#'])
                .next()
                .unwrap_or_default()
                .trim_end_matches('/')
                .eq_ignore_ascii_case(gesucht)
        }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Die Inaktiv-Liste: Verweis unter `ioc:object` und direkt unter `ioc:entry`,
    /// der Benutzer an verschiedenen Stellen – und eine unbekannte Form ist ein
    /// Fehler, keine leere Liste.
    #[test]
    fn die_inaktiv_liste_wird_in_beiden_formen_gelesen() {
        let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<ioc:inactiveObjects xmlns:ioc="http://www.sap.com/adt/inactivectsobjects"
  xmlns:adtcore="http://www.sap.com/adt/core">
  <ioc:entry>
    <ioc:object adtcore:name="LYTK_KI_QV_FGF01" adtcore:type="FUGR/I" ioc:user="DEVELOPER">
      <ioc:ref adtcore:uri="/sap/bc/adt/functions/groups/ytk/includes/lytk_ki_qv_fgf01"
        adtcore:type="FUGR/I" adtcore:name="LYTK_KI_QV_FGF01"
        adtcore:parentUri="/sap/bc/adt/functions/groups/ytk"/>
    </ioc:object>
  </ioc:entry>
  <ioc:entry>
    <ioc:ref adtcore:uri="/sap/bc/adt/functions/groups/ytk/fmodules/ytk_fm"
      adtcore:type="FUGR/FF" adtcore:name="YTK_FM"
      adtcore:parentUri="/sap/bc/adt/functions/groups/ytk" ioc:user="ANDERER"/>
  </ioc:entry>
  <ioc:entry><ioc:transport ioc:number="DEVK900123"/></ioc:entry>
</ioc:inactiveObjects>"#;
        let teile = inaktive_objekte(xml).unwrap();
        assert_eq!(teile.len(), 2);
        assert_eq!(teile[0].name, "LYTK_KI_QV_FGF01");
        assert_eq!(teile[0].benutzer, "DEVELOPER");
        assert_eq!(teile[0].eltern_uri, "/sap/bc/adt/functions/groups/ytk");
        assert_eq!(teile[1].name, "YTK_FM");
        assert_eq!(teile[1].benutzer, "ANDERER");
        assert!(!teile[0].geloescht);

        // Verweise in unbekannter Form: Fehler statt „nichts inaktiv“.
        let fremd = r#"<ioc:inactiveObjects xmlns:ioc="http://www.sap.com/adt/inactivectsobjects">
  <ioc:entry><ioc:irgendwas><ioc:ref ioc:uri="/x"/></ioc:irgendwas></ioc:entry>
</ioc:inactiveObjects>"#;
        assert!(inaktive_objekte(fremd).is_err());
    }

    const SUCHE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
    <adtcore:objectReferences xmlns:adtcore="http://www.sap.com/adt/core">
      <adtcore:objectReference adtcore:uri="/sap/bc/adt/oo/classes/zcl_demo" adtcore:type="CLAS/OC"
        adtcore:name="ZCL_DEMO" adtcore:packageName="$TMP" adtcore:description="Demo-Klasse"/>
      <adtcore:objectReference adtcore:uri="/sap/bc/adt/programs/programs/zreport" adtcore:type="PROG/P"
        adtcore:name="zreport (PROGRAM)" adtcore:packageName="$TMP"/>
    </adtcore:objectReferences>"#;

    const KLASSE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
    <class:abapClass xmlns:class="http://www.sap.com/adt/oo/classes"
      xmlns:adtcore="http://www.sap.com/adt/core" xmlns:atom="http://www.w3.org/2005/Atom"
      adtcore:name="ZCL_DEMO" adtcore:type="CLAS/OC" adtcore:description="Demo-Klasse"
      adtcore:responsible="DEVELOPER" adtcore:language="DE">
      <atom:link href="/sap/bc/adt/oo/classes/zcl_demo" rel="self" type="text/html"/>
      <class:include class:includeType="definitions">
        <atom:link href="/sap/bc/adt/oo/classes/zcl_demo/includes/definitions" rel="self" type="text/plain"/>
      </class:include>
      <class:include class:includeType="main">
        <atom:link href="/sap/bc/adt/oo/classes/zcl_demo/includes/implementations" rel="self" type="text/plain"/>
      </class:include>
    </class:abapClass>"#;

    const PROGRAMM: &str = r#"<?xml version="1.0" encoding="utf-8"?>
    <program:abapProgram xmlns:program="http://www.sap.com/adt/programs/programs"
      xmlns:adtcore="http://www.sap.com/adt/core" xmlns:atom="http://www.w3.org/2005/Atom"
      adtcore:name="ZREPORT" adtcore:type="PROG/P" adtcore:description="Report"
      adtcore:responsible="DEVELOPER" adtcore:language="DE">
      <atom:link href="/sap/bc/adt/programs/programs/zreport" rel="self" type="text/html"/>
    </program:abapProgram>"#;

    #[test]
    fn die_suche_liefert_treffer_und_trennt_alte_namen() {
        let treffer = treffer(SUCHE).unwrap();
        assert_eq!(treffer.len(), 2);
        assert_eq!(treffer[0].name, "ZCL_DEMO");
        assert_eq!(treffer[0].typ, "CLAS/OC");
        assert_eq!(treffer[0].paket, "$TMP");
        assert_eq!(treffer[0].beschreibung, "Demo-Klasse");
        // `zreport (PROGRAM)` wird getrennt.
        assert_eq!(treffer[1].name, "zreport");
        assert_eq!(treffer[1].beschreibung, "PROGRAM");
    }

    #[test]
    fn eine_klasse_kennt_ihre_includes_und_den_hauptquelltext() {
        let gelesen = objekt(KLASSE, "/sap/bc/adt/oo/classes/zcl_demo").unwrap();
        assert_eq!(gelesen.name, "ZCL_DEMO");
        assert_eq!(gelesen.typ, "CLAS/OC");
        assert_eq!(gelesen.beschreibung, "Demo-Klasse");
        assert_eq!(gelesen.verantwortlich, "DEVELOPER");
        assert_eq!(gelesen.sprache, "DE");
        assert_eq!(gelesen.includes.len(), 2);
        assert_eq!(gelesen.includes[1].art, "main");
        assert_eq!(
            gelesen.quelltext_url,
            "/sap/bc/adt/oo/classes/zcl_demo/includes/implementations"
        );
    }

    /// So antwortet ein echtes System (gekürzt): relative Adressen, dazu ein
    /// Link ohne Typ auf die Versionen.
    #[test]
    fn echte_relative_adressen_fuehren_zum_quelltext() {
        let klasse = r#"<class:abapClass xmlns:class="c" xmlns:adtcore="a"
            xmlns:atom="http://www.w3.org/2005/Atom" xmlns:abapsource="s"
            adtcore:name="CL_X" adtcore:type="CLAS/OC" abapsource:sourceUri="source/main">
          <class:include class:includeType="main" abapsource:sourceUri="source/main">
            <atom:link href="includes/main/versions" rel="http://www.sap.com/adt/relations/versions"/>
            <atom:link href="source/main" rel="http://www.sap.com/adt/relations/source" type="text/plain"/>
            <atom:link href="source/main" rel="http://www.sap.com/adt/relations/source" type="text/html"/>
          </class:include>
        </class:abapClass>"#;
        let gelesen = objekt(klasse, "/sap/bc/adt/oo/classes/cl_x").unwrap();
        assert_eq!(
            gelesen.quelltext_url,
            "/sap/bc/adt/oo/classes/cl_x/source/main"
        );
        assert_eq!(
            gelesen.includes[0].url,
            "/sap/bc/adt/oo/classes/cl_x/source/main"
        );
        // Nur ein Link ohne Typ: der ist kein Quelltext.
        let ohne = klasse
            .replace(r#" abapsource:sourceUri="source/main""#, "")
            .replace(r#" type="text/plain""#, "");
        assert_eq!(
            objekt(&ohne, "/sap/bc/adt/oo/classes/cl_x")
                .unwrap()
                .quelltext_url,
            "/sap/bc/adt/oo/classes/cl_x/source/main"
        );
        let tabelle = r#"<blue:blueSource xmlns:blue="b" xmlns:adtcore="a" xmlns:abapsource="s"
            adtcore:name="T000" adtcore:type="TABL/DT" abapsource:sourceUri="./t000/source/main"/>"#;
        assert_eq!(
            objekt(tabelle, "/sap/bc/adt/ddic/tables/t000")
                .unwrap()
                .quelltext_url,
            "/sap/bc/adt/ddic/tables/t000/source/main"
        );
    }

    #[test]
    fn ein_programm_bekommt_den_standardpfad_und_ein_paket_keinen() {
        let gelesen = objekt(PROGRAMM, "/sap/bc/adt/programs/programs/zreport").unwrap();
        assert_eq!(
            gelesen.quelltext_url,
            "/sap/bc/adt/programs/programs/zreport/source/main"
        );
        assert!(gelesen.includes.is_empty());

        let paket = r#"<paket:abapPackage xmlns:paket="x" xmlns:adtcore="y"
            adtcore:name="$TMP" adtcore:type="DEVC/K"/>"#;
        let gelesen = objekt(paket, "/sap/bc/adt/packages/%24tmp").unwrap();
        assert_eq!(gelesen.quelltext_url, "/sap/bc/adt/packages/%24tmp");
    }

    #[test]
    fn relative_adressen_werden_ausgerichtet() {
        assert_eq!(folge_url("/a/b/c", "d/e"), "/a/b/c/d/e");
        assert_eq!(folge_url("/a/b/c/", "d/e"), "/a/b/c/d/e");
        assert_eq!(folge_url("/a/b/c", "./c/d"), "/a/b/c/d");
        assert_eq!(folge_url("/a/b/c", "/x/y"), "/x/y");
        assert_eq!(
            folge_url("/a/b/c", "https://h/x"),
            "https://h/x".to_string()
        );
    }

    #[test]
    fn verwendungen_lesen_name_und_typ() {
        let xml = r#"<usageReferences:usageReferenceResult xmlns:usageReferences="u"
            xmlns:adtcore="a">
          <usageReferences:referencedObjects>
            <usageReferences:referencedObject uri="/sap/bc/adt/programs/programs/zreport/source/main#start=10,4">
              <usageReferences:adtObject adtcore:name="ZREPORT" adtcore:type="PROG/P"
                adtcore:description="Report"/>
            </usageReferences:referencedObject>
          </usageReferences:referencedObjects>
        </usageReferences:usageReferenceResult>"#;
        let verwendungen = verwendungen(xml).unwrap();
        assert_eq!(verwendungen.len(), 1);
        assert_eq!(verwendungen[0].name, "ZREPORT");
        assert_eq!(verwendungen[0].typ, "PROG/P");
        assert_eq!(verwendungen[0].beschreibung, "Report");
        // Der Pfad bleibt ohne Marke erhalten.
        assert_eq!(
            verwendungen[0].uri,
            "/sap/bc/adt/programs/programs/zreport/source/main"
        );
    }

    /// Ältere Systeme nennen den Typ nicht am Objekt – er steckt im Pfad oder
    /// in der Marke. `?` ist keine Antwort auf „was verwendet das“.
    #[test]
    fn ein_fehlender_typ_kommt_aus_dem_pfad() {
        let xml = r#"<usageReferenceResult xmlns="u" xmlns:adtcore="a">
          <referencedObjects>
            <referencedObject uri="/sap/bc/adt/oo/classes/zcl_demo/includes/implementations#start=12,3"/>
            <referencedObject uri="/sap/bc/adt/programs/programs/zreport/source/main#start=1,1;type=PROG/P;name=ZREPORT"/>
            <referencedObject uri="/sap/bc/adt/ddic/tables/t000"/>
            <referencedObject uri="/sap/bc/adt/gibtsnicht/x"/>
          </referencedObjects>
        </usageReferenceResult>"#;
        let verwendungen = verwendungen(xml).unwrap();
        assert_eq!(verwendungen[0].typ, "CLAS/OC");
        assert_eq!(verwendungen[1].typ, "PROG/P");
        // Der Name aus der Marke geht vor dem Pfad.
        assert_eq!(verwendungen[1].name, "ZREPORT");
        assert_eq!(verwendungen[2].typ, "TABL/DT");
        assert_eq!(verwendungen[3].typ, "");
    }

    #[test]
    fn typen_und_marken_werden_auseinandergehalten() {
        assert_eq!(typ_aus_uri("/sap/bc/adt/oo/interfaces/zif_x"), "INTF/OI");
        assert_eq!(typ_aus_uri("/sap/bc/adt/functions/groups/zfg"), "FUGR/F");
        assert_eq!(typ_aus_uri("/sap/bc/adt/packages/%24tmp"), "DEVC/K");
        assert_eq!(typ_aus_uri("/sap/bc/adt/ddic/domains/zdom"), "DOMA/DD");
        assert_eq!(typ_aus_uri("#start=1,1;type=CLAS/OC"), "CLAS/OC");
        assert_eq!(typ_aus_uri(""), "");
        assert_eq!(
            pfad_ohne_marke("/sap/bc/adt/x/y?context=z#start=1,2"),
            "/sap/bc/adt/x/y"
        );
    }

    #[test]
    fn eigene_bestandteile_sind_keine_verwendung() {
        let eigen = Verwendung {
            uri: "/sap/bc/adt/oo/classes/zcl_demo/includes/implementations".into(),
            ..Verwendung::default()
        };
        assert!(ist_eigen(&eigen, "/sap/bc/adt/oo/classes/zcl_demo"));
        assert!(ist_eigen(
            &Verwendung {
                uri: "/sap/bc/adt/oo/classes/ZCL_DEMO".into(),
                ..Verwendung::default()
            },
            "/sap/bc/adt/oo/classes/zcl_demo"
        ));
        // Ein anderer Name ist kein eigener Bestandteil, auch nicht als Präfix.
        assert!(!ist_eigen(
            &Verwendung {
                uri: "/sap/bc/adt/oo/classes/zcl_demo2".into(),
                ..Verwendung::default()
            },
            "/sap/bc/adt/oo/classes/zcl_demo"
        ));
        assert!(!ist_eigen(&eigen, ""));
    }

    #[test]
    fn objektarten_lesen_typ_und_verwendung() {
        let xml = r#"<nameditem:namedItemList xmlns:nameditem="n">
          <nameditem:namedItem>
            <nameditem:name>CLAS</nameditem:name>
            <nameditem:description>Klasse</nameditem:description>
            <nameditem:data>type:CLAS/OC;usedBy:search,whereUsed</nameditem:data>
          </nameditem:namedItem>
        </nameditem:namedItemList>"#;
        let arten = objektarten(xml).unwrap();
        assert_eq!(arten.len(), 1);
        assert_eq!(arten[0].name, "CLAS");
        assert_eq!(arten[0].typ, "CLAS/OC");
        assert_eq!(arten[0].beschreibung, "Klasse");
        assert_eq!(arten[0].verwendet_fuer, vec!["search", "whereUsed"]);
    }

    #[test]
    fn der_baum_liest_die_knoten() {
        let xml = r#"<asx:abap xmlns:asx="a"><asx:values><DATA>
          <TREE_CONTENT>
            <SEU_ADT_REPOSITORY_OBJ_NODE>
              <OBJECT_TYPE>CLAS/OC</OBJECT_TYPE>
              <OBJECT_NAME>ZCL_DEMO</OBJECT_NAME>
              <OBJECT_URI>/sap/bc/adt/oo/classes/zcl_demo</OBJECT_URI>
              <DESCRIPTION>Demo</DESCRIPTION>
            </SEU_ADT_REPOSITORY_OBJ_NODE>
          </TREE_CONTENT>
        </DATA></asx:values></asx:abap>"#;
        let knoten = baumknoten(xml).unwrap();
        assert_eq!(knoten.len(), 1);
        assert_eq!(knoten[0].name, "ZCL_DEMO");
        assert_eq!(knoten[0].typ, "CLAS/OC");
        assert_eq!(knoten[0].uri, "/sap/bc/adt/oo/classes/zcl_demo");
        assert_eq!(knoten[0].beschreibung, "Demo");
    }

    /// Ein echtes System antwortet mit leeren Platzhalterknoten (Gruppenköpfe,
    /// leere Zweige) und mit einer Liste `OBJECT_TYPES`, die **anders** sortiert
    /// ist als die Knoten. Wer Beschreibungen nach Position zuordnet, schiebt
    /// sie um eine Zeile – genau das ist passiert.
    #[test]
    fn beschreibungen_kommen_ueber_den_schluessel_nicht_ueber_die_position() {
        let xml = r#"<asx:abap xmlns:asx="a"><asx:values><DATA>
          <TREE_CONTENT>
            <SEU_ADT_REPOSITORY_OBJ_NODE>
              <OBJECT_TYPE>DEVC/K</OBJECT_TYPE><OBJECT_NAME/><DESCRIPTION>Pakete</DESCRIPTION>
            </SEU_ADT_REPOSITORY_OBJ_NODE>
            <SEU_ADT_REPOSITORY_OBJ_NODE>
              <OBJECT_TYPE>CLAS/OC</OBJECT_TYPE><OBJECT_NAME>ZCL_A</OBJECT_NAME>
              <OBJECT_URI>/sap/bc/adt/oo/classes/zcl_a</OBJECT_URI>
              <DESCRIPTION>Klasse A</DESCRIPTION>
            </SEU_ADT_REPOSITORY_OBJ_NODE>
            <SEU_ADT_REPOSITORY_OBJ_NODE>
              <OBJECT_TYPE>PROG/P</OBJECT_TYPE><OBJECT_NAME>ZREPORT_B</OBJECT_NAME>
              <OBJECT_URI>/sap/bc/adt/programs/programs/zreport_b</OBJECT_URI>
              <DESCRIPTION/>
            </SEU_ADT_REPOSITORY_OBJ_NODE>
          </TREE_CONTENT>
          <OBJECT_TYPES>
            <SEU_ADT_OBJECT_TYPE_INFO><OBJECT_TYPE>PROG/P</OBJECT_TYPE>
              <OBJECT_TYPE_LABEL>Programme</OBJECT_TYPE_LABEL><NODE_ID>000002</NODE_ID>
            </SEU_ADT_OBJECT_TYPE_INFO>
            <SEU_ADT_OBJECT_TYPE_INFO><OBJECT_TYPE>CLAS/OC</OBJECT_TYPE>
              <OBJECT_TYPE_LABEL>Klassen</OBJECT_TYPE_LABEL><NODE_ID>000003</NODE_ID>
            </SEU_ADT_OBJECT_TYPE_INFO>
          </OBJECT_TYPES>
        </DATA></asx:values></asx:abap>"#;
        let knoten = baumknoten(xml).unwrap();
        // Der leere Knoten (Gruppenkopf) fällt weg.
        assert_eq!(knoten.len(), 2);
        assert_eq!(knoten[0].name, "ZCL_A");
        assert_eq!(knoten[0].beschreibung, "Klasse A");
        // Ohne eigenen Kurztext gilt die Beschriftung **seiner** Objektart.
        assert_eq!(knoten[1].name, "ZREPORT_B");
        assert_eq!(knoten[1].beschreibung, "Programme");
    }

    #[test]
    fn eine_abfrage_wird_zu_spalten_und_zeilen() {
        let xml = r#"<dataPreview:tableData xmlns:dataPreview="d">
          <dataPreview:columns>
            <dataPreview:metadata dataPreview:name="CARRID" dataPreview:type="C"/>
            <dataPreview:dataSet>
              <dataPreview:data>AA</dataPreview:data>
              <dataPreview:data>LH</dataPreview:data>
            </dataPreview:dataSet>
          </dataPreview:columns>
          <dataPreview:columns>
            <dataPreview:metadata dataPreview:name="CONNID" dataPreview:type="N"/>
            <dataPreview:dataSet>
              <dataPreview:data>17</dataPreview:data>
              <dataPreview:data>0400</dataPreview:data>
            </dataPreview:dataSet>
          </dataPreview:columns>
        </dataPreview:tableData>"#;
        let abfrage = abfrage(xml).unwrap();
        assert_eq!(abfrage.spalten, vec!["CARRID", "CONNID"]);
        assert_eq!(abfrage.zeilen.len(), 2);
        assert_eq!(abfrage.zeilen[0], vec!["AA", "17"]);
        assert_eq!(abfrage.zeilen[1], vec!["LH", "0400"]);
    }

    /// SAP liefert bei `rowNumber=3` manchmal vier Zeilen. Was der Agent als
    /// Grenze setzt, gilt auch für die Ausgabe.
    #[test]
    fn eine_abfrage_wird_auf_die_grenze_gekappt() {
        let xml = r#"<dataPreview:tableData xmlns:dataPreview="d">
          <dataPreview:columns>
            <dataPreview:metadata dataPreview:name="CARRID"/>
            <dataPreview:dataSet>
              <dataPreview:data>AA</dataPreview:data>
              <dataPreview:data>LH</dataPreview:data>
              <dataPreview:data>UA</dataPreview:data>
              <dataPreview:data>XX</dataPreview:data>
            </dataPreview:dataSet>
          </dataPreview:columns>
        </dataPreview:tableData>"#;
        let mut abfrage = abfrage(xml).unwrap();
        assert_eq!(abfrage.zeilen.len(), 4);
        kappen(&mut abfrage, 3);
        assert_eq!(abfrage.zeilen.len(), 3);
        assert_eq!(abfrage.zeilen[2], vec!["UA"]);
        // Eine größere Grenze ändert nichts.
        kappen(&mut abfrage, 100);
        assert_eq!(abfrage.zeilen.len(), 3);
    }

    #[test]
    fn der_syntaxcheck_liest_schwere_zeile_und_text() {
        let xml = r#"<chkrun:checkRunReports xmlns:chkrun="c">
          <chkrun:checkReport>
            <chkrun:checkMessageList>
              <chkrun:checkMessage chkrun:uri="/sap/bc/adt/programs/programs/zreport/source/main#start=12,3"
                chkrun:type="W" chkrun:shortText="Variable &quot;lv_x&quot; wird nicht verwendet."/>
            </chkrun:checkMessageList>
          </chkrun:checkReport>
        </chkrun:checkRunReports>"#;
        let meldungen = syntaxmeldungen(xml).unwrap();
        assert_eq!(meldungen.len(), 1);
        assert_eq!(meldungen[0].schwere, "W");
        assert_eq!(meldungen[0].zeile, Some(12));
        assert_eq!(meldungen[0].text, "Variable \"lv_x\" wird nicht verwendet.");
    }

    #[test]
    fn unit_tests_lesen_klassen_methoden_und_alerten() {
        let xml = r#"<aunit:runResult xmlns:aunit="a" xmlns:adtcore="c">
          <program adtcore:name="ZCL_DEMO">
            <testClasses>
              <testClass adtcore:name="LTCL_DEMO" riskLevel="harmless">
                <testMethods>
                  <testMethod adtcore:name="TEST_GUT"/>
                  <testMethod adtcore:name="TEST_SCHLECHT">
                    <alerts>
                      <alert kind="failedAssertion" severity="critical" title="Assertion fehlgeschlagen">
                        <details><detail text="Erwartet 1, war 2"/></details>
                      </alert>
                    </alerts>
                  </testMethod>
                </testMethods>
              </testClass>
            </testClasses>
          </program>
        </aunit:runResult>"#;
        let klassen = testklassen(xml).unwrap();
        assert_eq!(klassen.len(), 1);
        assert_eq!(klassen[0].name, "LTCL_DEMO");
        assert_eq!(klassen[0].risiko, "harmless");
        assert_eq!(klassen[0].methoden.len(), 2);
        assert_eq!(klassen[0].methoden[0].ergebnis, "bestanden");
        assert_eq!(klassen[0].methoden[1].ergebnis, "fehlgeschlagen");
        assert_eq!(klassen[0].methoden[1].meldungen.len(), 2);
    }

    #[test]
    fn atc_liest_lauf_und_befunde() {
        let lauf = r#"<worklistRun><worklistId>ABC123</worklistId>
          <worklistTimestamp>2026-01-02T03:04:05Z</worklistTimestamp></worklistRun>"#;
        assert_eq!(atc_lauf(lauf).unwrap(), "ABC123");

        let liste = r#"<worklist timestamp="2026-01-02T03:04:05Z">
          <objects>
            <object name="ZCL_DEMO" type="CLAS/OC" uri="/sap/bc/adt/oo/classes/zcl_demo">
              <findings>
                <finding priority="1" checkId="CL_CI_TEST" checkTitle="Sicherheit"
                  messageId="001" messageTitle="Fehlender Autoritätscheck"
                  location="/sap/bc/adt/oo/classes/zcl_demo/includes/implementations#start=42,3"/>
              </findings>
            </object>
          </objects>
        </worklist>"#;
        let befunde = atc_befunde(liste).unwrap();
        assert_eq!(befunde.len(), 1);
        assert_eq!(befunde[0].objekt, "ZCL_DEMO");
        assert_eq!(befunde[0].prio, 1);
        assert_eq!(befunde[0].pruefung, "Sicherheit");
        assert_eq!(befunde[0].nachricht, "Fehlender Autoritätscheck");
        assert_eq!(befunde[0].zeile, Some(42));
    }

    /// So sieht der echte Feed aus: Kennung im Pfad, Kategorie mit Fehler und
    /// Programm, HTML im Auszug, ein Link `?from=…` zum Weiterblättern.
    #[test]
    fn dumps_lesen_kopf_und_kategorie_ohne_html() {
        let xml = r#"<feed xmlns="http://www.w3.org/2005/Atom">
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
              &lt;tr&gt;&lt;td&gt;Laufzeitfehler&lt;/td&gt;&lt;td&gt;PERFORM_NOT_FOUND&lt;/td&gt;&lt;/tr&gt;&lt;/table&gt;</summary>
          </entry>
        </feed>"#;
        let seite = dumps(xml).unwrap();
        assert_eq!(seite.dumps.len(), 1);
        let dump = &seite.dumps[0];
        assert_eq!(dump.id, "20260101-120000-1");
        assert_eq!(dump.zeitpunkt, "2026-01-01 12:00");
        assert_eq!(dump.benutzer, "DEVELOPER");
        assert_eq!(dump.laufzeitfehler, "PERFORM_NOT_FOUND");
        assert_eq!(dump.programm, "ZREPORT");
        assert_eq!(dump.kategorie, "ABAP runtime error");
        // HTML ist weg, die Felder stehen als Text da.
        assert!(!dump.text.contains('<'), "{}", dump.text);
        assert!(dump.text.contains("PERFORM_NOT_FOUND"), "{}", dump.text);
        assert_eq!(seite.weiter.as_deref(), Some("20260101120000"));
    }

    #[test]
    fn ein_feed_ohne_weiter_link_hat_keinen_zeiger() {
        let xml = r#"<feed xmlns="http://www.w3.org/2005/Atom">
          <entry><id>https://h/sap/bc/adt/vit/runtime/dumps/X1</id></entry>
        </feed>"#;
        let seite = dumps(xml).unwrap();
        assert_eq!(seite.dumps[0].id, "X1");
        assert_eq!(seite.weiter, None);
        assert_eq!(seite.dumps[0].zeitpunkt, "");
        assert_eq!(seite.dumps[0].text, "");
    }

    /// Der Filter geht als SAP-Syntax hinaus und nimmt keine Syntax an.
    #[test]
    fn der_dump_filter_wird_zu_sap_syntax() {
        assert_eq!(dump_query(&[]).unwrap(), "");
        assert_eq!(
            dump_query(&[("user", "developer")]).unwrap(),
            "and ( equals ( user , DEVELOPER ) )"
        );
        assert_eq!(
            dump_query(&[("user", "DEVELOPER"), ("runtimeError", "perform_not_found")]).unwrap(),
            "and ( equals ( user , DEVELOPER ) , equals ( runtimeError , PERFORM_NOT_FOUND ) )"
        );
        assert_eq!(
            dump_query(&[("package", "z*$")]).unwrap(),
            "and ( equals ( package , Z*$ ) )"
        );
        // Klammern, Kommas und Leerzeichen bauen die Abfrage um – abgelehnt.
        for boese in ["A ) , equals ( user , B", "A,B", "A'B", "A B", ""] {
            assert!(dump_query(&[("user", boese)]).is_err(), "{boese}");
        }
        // Ein unbekanntes Feld auch.
        assert!(dump_query(&[("gibtsnicht", "A")]).is_err());
    }

    #[test]
    fn eine_dump_kennung_ist_ein_pfadstueck() {
        assert_eq!(
            dump_id_pruefen("20260101-120000-1").unwrap(),
            "20260101-120000-1"
        );
        let echt = "20261106140302vhcala4hci_A4H_00%20%20%20DEVELOPER%20%20%201";
        assert_eq!(dump_id_pruefen(echt).unwrap(), echt);
        for boese in [
            "", "  ", "../x", "a/b", "a?b", "a#b", "a%2Fb", "a%2fb", "%2e%2e", "a%3Fb", "a%5Cb",
            "a%2", "a%zz", "a b",
        ] {
            assert!(dump_id_pruefen(boese).is_err(), "{boese}");
        }
    }

    /// Echte Systeme legen die Kopfdaten als Attribute an das Wurzelelement.
    #[test]
    fn der_dump_kopf_liest_attribute_und_kindelemente() {
        let attribute = r#"<dump:dump xmlns:dump="http://www.sap.com/adt/runtime/dump"
            title="Runtime Error: DATREF_ASSIGN 13.05.2026"
            error="DATREF_ASSIGN" exception="CX_SY_REF_IS_INITIAL"
            author="DEVELOPER" terminatedProgram="ZCL_DEMO=======CP"
            serverInstance="s4hana_XXX_00" datetime="2026-05-13T10:09:41Z">
          <dump:link relation="contents" uri="/sap/bc/adt/runtime/dump/X/formatted"
            contentType="text/plain"/>
        </dump:dump>"#;
        let kopf = dump_kopf(attribute, "X").unwrap();
        assert_eq!(kopf.laufzeitfehler, "DATREF_ASSIGN");
        assert_eq!(kopf.exception, "CX_SY_REF_IS_INITIAL");
        assert_eq!(kopf.programm, "ZCL_DEMO=======CP");
        assert_eq!(kopf.benutzer, "DEVELOPER");
        assert_eq!(kopf.zeitpunkt, "2026-05-13 10:09");
        assert_eq!(kopf.instanz, "s4hana_XXX_00");
        assert!(kopf.titel.starts_with("Runtime Error"));

        let kindelemente = r#"<dump:dump xmlns:dump="x">
          <dump:runtimeError>FOO_BAR</dump:runtimeError>
          <dump:terminatedProgram>SAPLZ</dump:terminatedProgram>
          <dump:author>USR</dump:author>
        </dump:dump>"#;
        let kopf = dump_kopf(kindelemente, "Y").unwrap();
        assert_eq!(kopf.laufzeitfehler, "FOO_BAR");
        assert_eq!(kopf.programm, "SAPLZ");
        assert_eq!(kopf.benutzer, "USR");

        assert!(matches!(
            dump_kopf("<x/>", "Z"),
            Err(AdtFehler::Antwort { .. })
        ));
        assert!(matches!(dump_kopf("", "Z"), Err(AdtFehler::Antwort { .. })));
    }

    #[test]
    fn zeitpunkte_werden_iso_geschrieben() {
        assert_eq!(zeitpunkt_iso("2026-05-13T10:09:41Z"), "2026-05-13 10:09");
        assert_eq!(zeitpunkt_iso("2026-05-13"), "2026-05-13");
        assert_eq!(zeitpunkt_iso("20261106"), "2026-11-06");
        assert_eq!(zeitpunkt_iso("20261106140300"), "2026-11-06 14:03");
        assert_eq!(zeitpunkt_iso("202611061403"), "2026-11-06 14:03");
        assert_eq!(zeitpunkt_iso(" 2026-01-01T00:00:00Z "), "2026-01-01 00:00");
        assert_eq!(zeitpunkt_iso("quatsch"), "quatsch");
        assert_eq!(zeitpunkt_iso(""), "");
    }

    #[test]
    fn traces_lesen_objekt_zustand_und_laufzeit() {
        let xml = r#"<feed xmlns="http://www.w3.org/2005/Atom">
          <entry>
            <id>/sap/bc/adt/runtime/traces/abaptraces/20260101/0001</id>
            <title>Trace 1</title>
            <extendedData>
              <objectName>ZREPORT</objectName>
              <state value="A" text="Aktiv"/>
              <runtime>12.5</runtime>
            </extendedData>
          </entry>
        </feed>"#;
        let traces = aufzeichnungen(xml).unwrap();
        assert_eq!(traces.len(), 1);
        assert_eq!(traces[0].objekt, "ZREPORT");
        assert_eq!(traces[0].zustand, "Aktiv");
        assert_eq!(traces[0].laufzeit, 12.5);
        assert_eq!(traces[0].titel, "Trace 1");
    }

    #[test]
    fn trefferliste_und_aussagen_lesen_zeiten() {
        let hitlist = r#"<hitlist>
          <entry description="LOOP" hitCount="7">
            <grossTime time="42.5" percentage="61.2"/>
          </entry>
        </hitlist>"#;
        let hotspots = hotspots(hitlist).unwrap();
        assert_eq!(hotspots.len(), 1);
        assert_eq!(hotspots[0].beschreibung, "LOOP");
        assert_eq!(hotspots[0].aufrufe, 7);
        assert_eq!(hotspots[0].brutto, 42.5);
        assert_eq!(hotspots[0].anteil, 61.2);

        let statements = r#"<statements count="2">
          <statement description="CALL METHOD" hitCount="3">
            <grossTime time="1.5"/>
          </statement>
        </statements>"#;
        let aussagen = aussagen(statements).unwrap();
        assert_eq!(aussagen.len(), 1);
        assert_eq!(aussagen[0].beschreibung, "CALL METHOD");
        assert_eq!(aussagen[0].aufrufe, 3);
        assert_eq!(aussagen[0].brutto, 1.5);
    }

    #[test]
    fn transporte_lesen_ziel_und_auftrag() {
        let xml = r#"<tm:root xmlns:tm="t">
          <tm:workbench>
            <tm:target tm:name="A4H" tm:desc="Entwicklung">
              <tm:modifiable>
                <tm:request tm:number="DEVK900123" tm:status="D" tm:desc="Demo" tm:owner="DEVELOPER"/>
              </tm:modifiable>
              <tm:released>
                <tm:request tm:number="DEVK900124" tm:status="R" tm:desc="Fertig" tm:owner="DEVELOPER"/>
              </tm:released>
            </tm:target>
          </tm:workbench>
        </tm:root>"#;
        let transporte = transporte(xml).unwrap();
        assert_eq!(transporte.len(), 2);
        assert_eq!(transporte[0].art, "Workbench");
        assert_eq!(transporte[0].gruppe, "modifiable");
        assert_eq!(transporte[0].ziel, "A4H (Entwicklung)");
        assert_eq!(transporte[0].nummer, "DEVK900123");
        assert_eq!(transporte[0].status, "D");
        assert_eq!(transporte[1].gruppe, "released");
        assert_eq!(transporte[1].nummer, "DEVK900124");
    }

    /// Manche Systeme schieben eine Ebene `tm:project` zwischen Ziel und
    /// Aufträge. Wer nur eine Ebene liest, meldet „kein Auftrag“.
    #[test]
    fn auftraege_unter_einer_ebene_projekt_werden_gefunden() {
        let xml = r#"<tm:root xmlns:tm="t">
          <tm:workbench>
            <tm:target tm:name="DEV">
              <tm:modifiable>
                <tm:request tm:number="DEVK900001" tm:owner="DEVELOPER"/>
              </tm:modifiable>
              <tm:project tm:projectId="_____" tm:name="ZPROJ01">
                <tm:modifiable>
                  <tm:request tm:number="DEVK900011" tm:owner="DEVELOPER"/>
                  <tm:request tm:number="DEVK900017" tm:owner="DEVELOPER"/>
                </tm:modifiable>
                <tm:released>
                  <tm:request tm:number="DEVK900013" tm:owner="DEVELOPER"/>
                </tm:released>
              </tm:project>
            </tm:target>
          </tm:workbench>
          <tm:customizing>
            <tm:target tm:name="/ZLOC/">
              <tm:project tm:name="ZPROJ03">
                <tm:released>
                  <tm:request tm:number="DEVK900019" tm:owner="DEVELOPER"/>
                </tm:released>
              </tm:project>
            </tm:target>
          </tm:customizing>
        </tm:root>"#;
        let transporte = transporte(xml).unwrap();
        let nummern: Vec<&str> = transporte.iter().map(|t| t.nummer.as_str()).collect();
        assert_eq!(
            nummern,
            vec![
                "DEVK900001",
                "DEVK900011",
                "DEVK900017",
                "DEVK900013",
                "DEVK900019"
            ]
        );
        assert_eq!(transporte[4].art, "Customizing");

        // Nach Status filtern.
        let offen = transporte_nach_status(transporte.clone(), "modifiable");
        assert_eq!(offen.len(), 3);
        let frei = transporte_nach_status(transporte.clone(), "released");
        assert_eq!(frei.len(), 2);
        assert_eq!(transporte_nach_status(transporte, "all").len(), 5);
    }

    #[test]
    fn ein_transport_kennt_aufgaben_und_objekte() {
        let xml = r#"<tm:root xmlns:tm="t">
          <tm:request tm:number="DEVK900123" tm:owner="DEVELOPER" tm:desc="Demo" tm:status="D">
            <tm:abap_object tm:name="ZCL_DEMO" tm:type="CLAS/OC"/>
            <tm:task tm:number="DEVK900123" tm:desc="Aufgabe 1">
              <tm:abap_object tm:name="ZCL_DEMO" tm:type="CLAS/OC"/>
            </tm:task>
          </tm:request>
        </tm:root>"#;
        let detail = transportdetails(xml).unwrap();
        assert_eq!(detail.nummer, "DEVK900123");
        assert_eq!(detail.inhaber, "DEVELOPER");
        assert_eq!(detail.objekte.len(), 1);
        assert_eq!(detail.aufgaben.len(), 1);
        assert_eq!(detail.aufgaben[0].nummer, "DEVK900123");
        assert_eq!(detail.aufgaben[0].objekte[0].name, "ZCL_DEMO");
    }

    #[test]
    fn textelemente_lesen_max_laenge_und_texte() {
        let text = "@MaxLength:30\n001=Anzahl\n002=Summe\n\n";
        let elemente = textelemente(text);
        assert_eq!(elemente.len(), 2);
        assert_eq!(elemente[0].id, "001");
        assert_eq!(elemente[0].text, "Anzahl");
        assert_eq!(elemente[0].max_laenge, Some(30));
        assert_eq!(elemente[1].max_laenge, None);
    }

    #[test]
    fn die_textelement_adresse_folgt_dem_objekttyp() {
        assert_eq!(
            textelemente_url("CLAS/OC", "ZCL_DEMO"),
            "/sap/bc/adt/textelements/classes/zcl_demo"
        );
        assert_eq!(
            textelemente_url("FUGR/F", "ZFG"),
            "/sap/bc/adt/textelements/functiongroups/zfg"
        );
        assert_eq!(
            textelemente_url("PROG/P", "ZREPORT"),
            "/sap/bc/adt/textelements/programs/zreport"
        );
        assert_eq!(
            textelemente_url("PROG/P", "/NAMESPACE/REPORT"),
            "/sap/bc/adt/textelements/programs/%2Fnamespace%2Freport"
        );
    }

    #[test]
    fn discovery_liest_die_titel() {
        let xml = r#"<app:service xmlns:app="a" xmlns:atom="b">
          <app:workspace><atom:title>Objekte</atom:title></app:workspace>
          <app:workspace><atom:title>Daten</atom:title></app:workspace>
        </app:service>"#;
        assert_eq!(discovery_titel(xml).unwrap(), vec!["Objekte", "Daten"]);
    }

    /// Der Dienst steht als `app:collection href=…` im Dokument; fehlt er,
    /// kann das System ihn nicht.
    #[test]
    fn discovery_sagt_ob_ein_dienst_da_ist() {
        let xml = r#"<app:service xmlns:app="a">
          <app:workspace>
            <app:collection href="/sap/bc/adt/repository/informationsystem/search"/>
            <app:collection href="/sap/bc/adt/oo/classrun/"/>
            <app:collection href="/sap/bc/adt/x?version=1"/>
          </app:workspace>
        </app:service>"#;
        assert!(discovery_hat(xml, "/sap/bc/adt/oo/classrun").unwrap());
        // Schrägstrich am Ende und Schreibweise ändern nichts.
        assert!(discovery_hat(xml, "/SAP/BC/ADT/OO/ClassRun/").unwrap());
        assert!(discovery_hat(xml, "/sap/bc/adt/x").unwrap());
        assert!(!discovery_hat(xml, "/sap/bc/adt/oo/classrun/ycl").unwrap());
        assert!(
            !discovery_hat("<app:service xmlns:app=\"a\"/>", "/sap/bc/adt/oo/classrun").unwrap()
        );
    }

    #[test]
    fn eine_leere_struktur_ist_ein_fehler() {
        assert!(matches!(
            objekt("<x/>", "/sap/bc/adt/x"),
            Err(AdtFehler::Antwort { .. })
        ));
        assert!(matches!(
            transportdetails("<tm:root xmlns:tm=\"t\"/>"),
            Err(AdtFehler::Antwort { .. })
        ));
    }

    #[test]
    fn eine_sperre_traegt_handle_auftrag_und_ort() {
        let lokal = r#"<?xml version="1.0" encoding="utf-8"?>
        <asx:abap xmlns:asx="http://www.sap.com/abapxml" version="1.0">
          <asx:values>
            <DATA>
              <LOCK_HANDLE>LH4711</LOCK_HANDLE>
              <IS_LOCAL>X</IS_LOCAL>
            </DATA>
          </asx:values>
        </asx:abap>"#;
        let eigene = sperre(lokal).unwrap();
        assert_eq!(eigene.handle, "LH4711");
        assert!(eigene.lokal);
        assert_eq!(eigene.auftrag, "");

        // Ein Objekt mit Transport nennt den Auftrag statt der Ortsmarke.
        let mit_auftrag = r#"<asx:abap xmlns:asx="a"><asx:values><DATA>
          <LOCK_HANDLE>LH0815</LOCK_HANDLE><CORRNR>DEVK900123</CORRNR>
        </DATA></asx:values></asx:abap>"#;
        let mit_transport = sperre(mit_auftrag).unwrap();
        assert_eq!(mit_transport.handle, "LH0815");
        assert_eq!(mit_transport.auftrag, "DEVK900123");
        assert!(!mit_transport.lokal);

        // Ohne Handle ist die Antwort wertlos.
        let ohne = r#"<asx:abap xmlns:asx="a"><asx:values><DATA/></asx:values></asx:abap>"#;
        assert!(matches!(sperre(ohne), Err(AdtFehler::Antwort { .. })));
        assert!(matches!(
            sperre("<asx:abap/>"),
            Err(AdtFehler::Antwort { .. })
        ));
    }

    #[test]
    fn eine_aktivierung_liest_meldungen_und_inaktive_objekte() {
        let mit_fehler = r#"<?xml version="1.0" encoding="utf-8"?>
        <chkl:checkMessages xmlns:chkl="http://www.sap.com/adt/checkrun">
          <chkl:messages>
            <chkl:msg type="W" line="1" id="W01">
              <chkl:shortText><chkl:txt>Der Parameter wird nie gelesen.</chkl:txt></chkl:shortText>
            </chkl:msg>
            <chkl:msg type="E" line="3" id="E01">
              <chkl:shortText><chkl:txt>WRITE ist hier nicht erlaubt.</chkl:txt></chkl:shortText>
            </chkl:msg>
          </chkl:messages>
        </chkl:checkMessages>"#;
        let ergebnis = aktivierung(mit_fehler).unwrap();
        assert!(!ergebnis.erfolg);
        assert_eq!(ergebnis.meldungen.len(), 2);
        assert_eq!(ergebnis.meldungen[1].art, "E");
        assert_eq!(ergebnis.meldungen[1].zeile, Some(3));
        assert_eq!(ergebnis.meldungen[1].text, "WRITE ist hier nicht erlaubt.");
        assert_eq!(ergebnis.inaktiv, 0);

        // Eine Warnung allein ist Erfolg; ein leeres Dokument auch.
        let nur_warnung = mit_fehler.replace("type=\"E\"", "type=\"W\"");
        assert!(aktivierung(&nur_warnung).unwrap().erfolg);
        assert!(aktivierung("").unwrap().erfolg);

        // Bleibt ein Objekt inaktiv, gilt die Aktivierung als nicht erfolgreich.
        let inaktiv = r#"<ioc:inactiveObjects xmlns:ioc="i">
          <ioc:entry><ioc:object ioc:name="ZCL_DEMO"/></ioc:entry>
        </ioc:inactiveObjects>"#;
        let ergebnis = aktivierung(inaktiv).unwrap();
        assert!(!ergebnis.erfolg);
        assert_eq!(ergebnis.inaktiv, 1);
    }

    /// Jedes Feld wird unter mehreren Namen gesucht; was fehlt, bleibt leer
    /// statt geraten.
    #[test]
    fn eine_badi_implementierung_liest_definition_klasse_und_filter() {
        let xml = r#"<?xml version="1.0" encoding="utf-8"?>
        <enh:enhoxhb xmlns:enh="http://www.sap.com/adt/enhancements"
          xmlns:adtcore="http://www.sap.com/adt/core"
          adtcore:name="zdemo_enh" adtcore:type="ENHO/XHB" adtcore:description="Demo">
          <adtcore:packageRef adtcore:name="$TMP"/>
          <enh:badis><enh:badi>
            <enh:badiDefinition name="ZDEMO_BADI_DEF"/>
            <enh:implementingClass name="ZCL_DEMO_BADI_IMPL"
              uri="/sap/bc/adt/oo/classes/zcl_demo_badi_impl"/>
            <enh:filter name="COUNTRY" value="DE"/>
            <enh:active>false</enh:active>
          </enh:badi></enh:badis>
        </enh:enhoxhb>"#;
        let daten = erweiterung(xml).unwrap();
        assert_eq!(daten.name, "ZDEMO_ENH");
        assert_eq!(daten.typ, "ENHO/XHB");
        assert_eq!(daten.paket, "$TMP");
        assert_eq!(daten.badi_definition, "ZDEMO_BADI_DEF");
        assert_eq!(daten.klasse, "ZCL_DEMO_BADI_IMPL");
        assert_eq!(
            daten.klasse_url,
            "/sap/bc/adt/oo/classes/zcl_demo_badi_impl"
        );
        assert_eq!(daten.filter.len(), 1);
        assert_eq!(daten.filter[0].name, "COUNTRY");
        assert_eq!(daten.filter[0].wert, "DE");
        assert_eq!(daten.aktiv, Some(false));
        assert!(!daten.unbekannt());

        // Eine Form, die nichts hergibt: leere Felder, kein Fehler.
        let fremd = erweiterung(r#"<foo:bar xmlns:foo="f"><foo:x>1</foo:x></foo:bar>"#).unwrap();
        assert!(fremd.unbekannt());
        assert_eq!(fremd.aktiv, None);
        // Eine leere Antwort ist ein Fehler – da ist nichts zu lesen.
        assert!(erweiterung("").is_err());
    }

    /// Die Einstellungen werden als Attribut, als Kindelement oder als eigener
    /// Text gelesen; was fehlt, bleibt leer.
    #[test]
    fn technische_einstellungen_lesen_drei_werte_und_melden_unbekanntes() {
        let xml = r#"<dbtab:tableSettings xmlns:dbtab="d" xmlns:adtcore="a"
          adtcore:name="ztable">
          <dbtab:content>
            <dbtab:dataClass>APPL0</dbtab:dataClass>
            <dbtab:sizeCategory>0</dbtab:sizeCategory>
            <dbtab:buffering>full</dbtab:buffering>
          </dbtab:content>
        </dbtab:tableSettings>"#;
        let daten = tabelleneinstellungen(xml, "ZTABLE").unwrap();
        assert_eq!(daten.name, "ZTABLE");
        assert_eq!(daten.datenart, "APPL0");
        assert_eq!(daten.groessenkategorie, "0");
        assert_eq!(daten.pufferung, "full");
        assert!(!daten.unbekannt());

        // So antwortet ein echtes S/4HANA 816 (T000, MARA; gegen DD09L geprüft).
        let echt = |klasse: &str, erlaubt: &str, art: &str, felder: &str| {
            let xml = format!(
                r#"<ts:tableSettings adtcore:name="T000" xmlns:ts="t" xmlns:adtcore="a"><ts:dataClassCategory>{klasse}</ts:dataClassCategory><ts:sizeCategory>4</ts:sizeCategory><ts:buffering><ts:allowed>{erlaubt}</ts:allowed><ts:type>{art}</ts:type><ts:areaKeyFields>{felder}</ts:areaKeyFields></ts:buffering></ts:tableSettings>"#
            );
            tabelleneinstellungen(&xml, "T000").unwrap()
        };
        let t000 = echt("APPL2", "X", "X", "0");
        assert_eq!(t000.datenart, "APPL2");
        assert_eq!(t000.groessenkategorie, "4");
        assert_eq!(t000.pufferung, "eingeschaltet, vollständig");
        assert_eq!(echt("APPL0", "N", "", "0").pufferung, "nicht erlaubt");
        assert_eq!(
            echt("APPL0", "A", "G", "2").pufferung,
            "erlaubt, aber ausgeschaltet, generischer Bereich (2 Schlüsselfelder)"
        );

        // Eine fremde Form: leere Felder, kein Fehler – der Aufrufer gibt den
        // Rohtext aus.
        let fremd = tabelleneinstellungen(
            r#"<foo:bar xmlns:foo="f"><foo:x>1</foo:x></foo:bar>"#,
            "ZFOO",
        )
        .unwrap();
        assert!(fremd.unbekannt());
        assert_eq!(fremd.name, "ZFOO");
        assert!(tabelleneinstellungen("", "ZFOO").is_err());
    }

    /// Die Ordnerliste wird aus Attributen oder `<title>` gelesen; Doppeltes
    /// (ein Eintrag ist zugleich `entry` und `item`) steht nur einmal da.
    #[test]
    fn eine_dateiliste_liest_namen_und_titel() {
        let xml = r#"<f:files xmlns:f="f">
          <f:file name="webapp/" type="folder"/>
          <f:file path="webapp/Component.js" type="file"/>
          <f:file path="webapp/Component.js" type="file"/>
        </f:files>"#;
        assert_eq!(
            dateiliste(xml).unwrap(),
            vec!["webapp/".to_string(), "webapp/Component.js".to_string()]
        );

        // Ein Atom-Feed nennt den Namen im Titel.
        let feed = r#"<a:feed xmlns:a="a"><a:entry><a:title>ZAPP</a:title></a:entry></a:feed>"#;
        assert_eq!(dateiliste(feed).unwrap(), vec!["ZAPP".to_string()]);

        // Kein Eintrag, aber gültiges XML: leere Liste.
        assert!(dateiliste(r#"<x:leer xmlns:x="x"/>"#).unwrap().is_empty());
    }

    #[test]
    fn eine_nachrichtenklasse_liest_kopf_und_nachrichten() {
        let xml = r#"<?xml version="1.0" encoding="utf-8"?>
        <mc:messageClass xmlns:mc="http://www.sap.com/adt/MessageClass"
          xmlns:adtcore="http://www.sap.com/adt/core"
          adtcore:name="ZMSG" adtcore:type="MSAG/N" adtcore:description="Demo-Nachrichten"
          adtcore:language="DE" adtcore:masterLanguage="DE">
          <adtcore:packageRef adtcore:name="$TMP"/>
          <mc:messages mc:msgno="001" mc:msgtext="Erster Text" mc:selfexplainatory="true"
            mc:documented="false" adtcore:name=""/>
          <mc:messages mc:msgno="002" mc:msgtext="Mit &amp;1" mc:selfexplainatory="false"
            mc:documented="false" adtcore:name=""/>
        </mc:messageClass>"#;
        let klasse = meldungsklasse(xml).unwrap();
        assert_eq!(klasse.name, "ZMSG");
        assert_eq!(klasse.beschreibung, "Demo-Nachrichten");
        assert_eq!(klasse.sprache, "DE");
        assert_eq!(klasse.paket, "$TMP");
        assert_eq!(klasse.nachrichten.len(), 2);
        assert_eq!(klasse.nachrichten[0].nummer, "001");
        assert_eq!(klasse.nachrichten[0].text, "Erster Text");
        assert!(klasse.nachrichten[0].selbsterklaerend);
        // Das Entity kommt aufgelöst an, das Flag in SAP-Schreibweise gelesen.
        assert_eq!(klasse.nachrichten[1].text, "Mit &1");
        assert!(!klasse.nachrichten[1].selbsterklaerend);

        // Eine Klasse ohne Nachricht ist gültig und leer.
        let leer = meldungsklasse(
            r#"<mc:messageClass xmlns:mc="m" xmlns:adtcore="a" adtcore:name="ZLEER"><adtcore:packageRef adtcore:name="$TMP"/></mc:messageClass>"#,
        )
        .unwrap();
        assert_eq!(leer.name, "ZLEER");
        assert!(leer.nachrichten.is_empty());
        // Ohne Element gibt es nichts zu lesen.
        assert!(meldungsklasse("").is_err());
    }
}
