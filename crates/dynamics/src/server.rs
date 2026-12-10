// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Der MCP-Server: elf Werkzeuge über stdio.
//!
//! Neun lesende (`read_only_hint`) und zwei verändernde (`destructive_hint`),
//! dazu aus dem Kern `dynamics_profile`. Die Adresse kommt aus dem Zugang
//! (`DYNAMICS_URL`); fehlt sie, antwortet jedes Werkzeug mit dem Hinweis auf das
//! quiver-Fenster – **kein** MCP-Fehler.
//!
//! Drei Regeln stehen **vor** jeder Anfrage:
//!
//! | Regel | Wirkung |
//! |---|---|
//! | Schalter `schreiben` (Standard aus) | verändernde Werkzeuge antworten ohne Anfrage |
//! | Ids müssen GUIDs sein | eine Id aus einem Aufruf kommt nie ungeprüft in einen Pfad |
//! | Suche ist ein Text, kein Filter | Hochkommas werden escaped (`odata::text_wert`) |
//!
//! Angemeldet wird sich im quiver-Fenster. Ein Werkzeugaufruf öffnet **nie**
//! einen Browser: fehlt das Token, kommt der Hinweis statt eines Browserfensters.

use std::any::Any;

use quiver_tools_kern::mcp::{profile_tool, server_info};
use quiver_tools_kern::{antwort, hinweis_zugang, schalter_aus, Profil, Zugang};
use rmcp::handler::server::tool::schema_for_type;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, JsonObject, ListToolsResult,
    PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool, ToolAnnotations,
};
use rmcp::schemars::JsonSchema;
use rmcp::service::RequestContext;
use rmcp::{ErrorData as McpError, RoleServer, ServerHandler};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::anmeldung::{self, Anmeldung, BrowserWahl, TresorWahl, Ziel};
use crate::client::Dataverse;
use crate::daten;
use crate::fehler::DynamicsFehler;
use crate::format;
use crate::odata::{self, Abfrage};
use crate::umgebung;
use crate::werkzeug::{hinweis_gesperrt, FELD_SCHREIBEN, FELD_TENANT, FELD_URL, TITEL};

/// Was ein Werkzeug zurückgibt.
type Ergebnis = Result<CallToolResult, McpError>;

/// Die Felder, die ein Kunde in einer Liste zeigt.
const KUNDE_FELDER: &[&str] = &[
    "name",
    "accountnumber",
    "telephone1",
    "websiteurl",
    "address1_city",
    "accountid",
];

/// Die Felder, die ein Kontakt in einer Liste zeigt.
const KONTAKT_FELDER: &[&str] = &[
    "fullname",
    "jobtitle",
    "emailaddress1",
    "telephone1",
    "_parentcustomerid_value",
    "contactid",
];

/// Die Felder, die eine Verkaufschance in einer Liste zeigt.
const CHANCE_FELDER: &[&str] = &[
    "name",
    "_customerid_value",
    "estimatedvalue",
    "estimatedclosedate",
    "stepname",
    "statecode",
    "opportunityid",
];

/// Die Felder, die ein Lead in einer Liste zeigt.
const LEAD_FELDER: &[&str] = &[
    "fullname",
    "companyname",
    "jobtitle",
    "emailaddress1",
    "telephone1",
    "statuscode",
    "leadid",
];

/// Die Felder, die ein Verlaufseintrag zeigt.
const VERLAUF_FELDER: &[&str] = &[
    "subject",
    "activitytypecode",
    "scheduledend",
    "actualend",
    "createdon",
    "statecode",
    "_regardingobjectid_value",
];

/// Wie das Werkzeug gerade dasteht.
pub enum Lage<A: m365_anmeldung::Anmeldung = Anmeldung> {
    /// Angemeldet und verbunden.
    Bereit(Dataverse<A>),
    /// Ein Pflichtfeld fehlt.
    KeinZugang,
    /// Die Adresse oder die Anmeldung ließ sich nicht bauen.
    Fehler(String),
}

/// Den Client holen oder das Werkzeug mit dem Hinweis beenden.
///
/// Ein fehlender Zugang ist **kein** MCP-Fehler, sondern ein Text an den
/// Agenten (SPEC §2) – deshalb beendet das Makro den Aufruf mit `Ok(hinweis)`.
macro_rules! client {
    ($server:expr) => {
        match $server.client() {
            Ok(client) => client,
            Err(hinweis) => return Ok(hinweis),
        }
    };
}

/// Der Dynamics-Server: der Zugang und die Werkzeugliste.
pub struct DynamicsServer<A: m365_anmeldung::Anmeldung = Anmeldung> {
    zugang: Zugang,
    lage: Lage<A>,
}

impl DynamicsServer<Anmeldung> {
    /// Der Normalfall: alles aus der Umgebung.
    pub fn neu(zugang: Zugang) -> Self {
        let lage = match zugang.profil() {
            Ok(profil) => match binden(&profil) {
                Ok(client) => Lage::Bereit(client),
                Err(fehler) => Lage::Fehler(fehler.to_string()),
            },
            Err(_) => Lage::KeinZugang,
        };
        DynamicsServer { zugang, lage }
    }
}

impl<A: m365_anmeldung::Anmeldung + 'static> DynamicsServer<A> {
    /// Feste Teile (Tests), ohne Prozessumgebung.
    pub fn mit(zugang: Zugang, lage: Lage<A>) -> Self {
        DynamicsServer { zugang, lage }
    }

    /// Ein fertiger Client (Tests).
    pub fn bereit(zugang: Zugang, client: Dataverse<A>) -> Self {
        DynamicsServer {
            zugang,
            lage: Lage::Bereit(client),
        }
    }

    /// Alle Werkzeuge, wie `tools/list` sie meldet.
    pub fn werkzeuge(&self) -> Vec<Tool> {
        let mut alle = self.lesende_werkzeuge();
        alle.extend(self.schreibende_werkzeuge());
        alle.push(profile_tool(&self.zugang));
        alle
    }

    /// Die neun lesenden Werkzeuge.
    fn lesende_werkzeuge(&self) -> Vec<Tool> {
        vec![
            lesend::<LeerParam>(
                "dynamics_status",
                "Zugang",
                "Zeigt die eingetragene Organisation, den Mandanten und ob „schreiben“ an ist. \
                 Öffnet keine Verbindung.",
            ),
            lesend::<LeerParam>(
                "dynamics_benutzer",
                "Angemeldeter Benutzer",
                "Fragt Dataverse, wer angemeldet ist: Anzeigename, Mailadresse und Organisation. \
                 Das ist der ehrliche Test der Anmeldung.",
            ),
            lesend::<SucheParam>(
                "dynamics_kunden",
                "Kunden suchen",
                "Sucht Kunden (Tabelle `account`) über Name oder Kundennummer. Gibt Name, Nummer, \
                 Telefon, Web, Ort und die Id zurück, die andere Werkzeuge brauchen. `anzahl` ist \
                 standardmäßig 20 und höchstens 100.",
            ),
            lesend::<KundeParam>(
                "dynamics_kunde",
                "Kunde",
                "Ein Kunde mit allen gezeigten Feldern: Nummer, Telefon, Web, Ort, Branche, \
                 Umsatz und Besitzer.",
            ),
            lesend::<KontakteParam>(
                "dynamics_kontakte",
                "Kontakte suchen",
                "Sucht Kontakte (Tabelle `contact`) über Name, Mail oder Telefon und optional nur \
                 die eines Kunden (`kunde`).",
            ),
            lesend::<ChancenParam>(
                "dynamics_verkaufschancen",
                "Verkaufschancen",
                "Listet Verkaufschancen (Tabelle `opportunity`) mit Kunde, Betrag, erwartetem \
                 Abschluss, Phase und Status. `nur_offene` ist standardmäßig an.",
            ),
            lesend::<ChanceParam>(
                "dynamics_verkaufschance",
                "Verkaufschance",
                "Eine Verkaufschance mit Kunde, Betrag, Abschlussdatum, Phase, Wahrscheinlichkeit \
                 und Besitzer.",
            ),
            lesend::<LeadsParam>(
                "dynamics_leads",
                "Leads",
                "Sucht Leads (Tabelle `lead`) über Name, Firma oder Mail. `nur_offene` ist \
                 standardmäßig an.",
            ),
            lesend::<VerlaufParam>(
                "dynamics_verlauf",
                "Verlauf",
                "Zeigt den Verlauf zu einem Kunden oder einer Verkaufschance: Anrufe, Mails, \
                 Termine, Aufgaben und Notizen (Tabelle `activitypointer`).",
            ),
        ]
    }

    /// Die zwei verändernden Werkzeuge.
    fn schreibende_werkzeuge(&self) -> Vec<Tool> {
        vec![
            schreibend::<NotizParam>(
                "dynamics_notiz_anlegen",
                "Notiz anlegen",
                "Legt eine Notiz (Tabelle `annotation`) an einem Kunden oder einer Verkaufschance \
                 an. Braucht den Schalter „schreiben“.",
            ),
            schreibend::<AufgabeParam>(
                "dynamics_aufgabe_anlegen",
                "Aufgabe anlegen",
                "Legt eine Aufgabe (Tabelle `task`) an, optional an einem Kunden und mit \
                 Fälligkeitsdatum (`JJJJ-MM-TT`). Braucht den Schalter „schreiben“.",
            ),
        ]
    }

    /// Ein Werkzeug aufrufen. Auch der Weg, den die Tests nehmen.
    pub async fn aufrufen(&self, name: &str, argumente: Option<JsonObject>) -> Ergebnis {
        match name {
            "dynamics_status" => self.status(),
            "dynamics_benutzer" => self.benutzer(argumente).await,
            "dynamics_kunden" => self.kunden(argumente).await,
            "dynamics_kunde" => self.kunde(argumente).await,
            "dynamics_kontakte" => self.kontakte(argumente).await,
            "dynamics_verkaufschancen" => self.verkaufschancen(argumente).await,
            "dynamics_verkaufschance" => self.verkaufschance(argumente).await,
            "dynamics_leads" => self.leads(argumente).await,
            "dynamics_verlauf" => self.verlauf(argumente).await,
            "dynamics_notiz_anlegen" => self.notiz_anlegen(argumente).await,
            "dynamics_aufgabe_anlegen" => self.aufgabe_anlegen(argumente).await,
            "dynamics_profile" => self.profile(),
            sonst => Err(McpError::invalid_params(
                format!("Unbekanntes Werkzeug „{sonst}“."),
                None,
            )),
        }
    }

    /// Der Client oder die fertige Hinweis-Antwort, warum es keinen gibt.
    fn client(&self) -> Result<&Dataverse<A>, CallToolResult> {
        match &self.lage {
            Lage::Bereit(client) => Ok(client),
            Lage::KeinZugang => Err(antwort(hinweis_zugang(TITEL))),
            Lage::Fehler(text) => Err(antwort(format!(
                "{text}\n\nBitte im quiver-Fenster unter Tools → {TITEL} prüfen."
            ))),
        }
    }

    /// Darf geschrieben werden? Nur wenn der Schalter ausdrücklich an ist.
    ///
    /// `schalter_aus` liefert `true`, wenn der Wert ein ausdrückliches
    /// Einschalten ist (`an`, `ja`, `1`, `true`) – ein fehlendes Feld und jede
    /// andere Schreibweise bleiben aus (SPEC §2a).
    fn schreiben_erlaubt(&self) -> bool {
        schalter_aus(self.zugang.wert(FELD_SCHREIBEN))
    }

    /// `dynamics_status`: was eingetragen ist, ohne Verbindung.
    fn status(&self) -> Ergebnis {
        let adresse = match self.zugang.wert(FELD_URL) {
            Some(roh) => match umgebung::organisation(roh) {
                Ok(ursprung) => {
                    format!("{}\nWeb API: {}", ursprung, umgebung::api_basis(&ursprung))
                }
                Err(fehler) => fehler.to_string(),
            },
            None => "Adresse fehlt.".to_string(),
        };

        let mut text = format!("{TITEL}\nOrganisation: {adresse}");
        text.push_str(&format!(
            "\nMandant: {}",
            umgebung::mandant(self.zugang.wert(FELD_TENANT))
        ));
        text.push_str(&format!(
            "\nSchreiben: {}",
            if self.schreiben_erlaubt() {
                "an"
            } else {
                "aus"
            }
        ));
        let lage = match &self.lage {
            Lage::Bereit(client) => format!("bereit ({})", client.basis()),
            Lage::KeinZugang => "Zugang fehlt".to_string(),
            Lage::Fehler(text) => text.clone(),
        };
        text.push_str(&format!("\nClient: {lage}"));
        Ok(antwort(text))
    }

    /// `dynamics_profile`: derselbe Blick wie `dynamics_status`.
    fn profile(&self) -> Ergebnis {
        self.status()
    }

    /// `dynamics_benutzer`: WhoAmI.
    async fn benutzer(&self, _roh: Option<JsonObject>) -> Ergebnis {
        let client = client!(self);
        // Wie jedes andere Werkzeug: „nicht angemeldet“ ist ein Hinweis an den
        // Menschen, kein kaputter Aufruf.
        client.wer().await.map(antwort).map_err(fehler_mcp)
    }

    /// `dynamics_kunden`.
    async fn kunden(&self, roh: Option<JsonObject>) -> Ergebnis {
        let param: SucheParam = argumente(roh)?;
        let suche = pflicht(&param.suche, "suche")?;
        let client = client!(self);

        let filter = format!(
            "({} or {})",
            odata::enthaelt("name", suche),
            odata::enthaelt("accountnumber", suche)
        );

        let abfrage = Abfrage::neu()
            .select(KUNDE_FELDER)
            .filter(filter)
            .top(odata::top(param.anzahl))
            .orderby("modifiedon desc");

        let antwort_wert = client
            .holen("accounts", &abfrage)
            .await
            .map_err(fehler_mcp)?;
        let eintraege = daten::liste(&antwort_wert);
        Ok(antwort(format::liste(
            "Kunden",
            eintraege,
            format::kunde,
            &format!("Keine Kunden zu „{suche}“ gefunden."),
        )))
    }

    /// `dynamics_kunde`.
    async fn kunde(&self, roh: Option<JsonObject>) -> Ergebnis {
        let param: KundeParam = argumente(roh)?;
        let id = guid(&param.id, "id")?;
        let client = client!(self);

        let abfrage = Abfrage::neu().select(&[
            "name",
            "accountnumber",
            "telephone1",
            "emailaddress1",
            "websiteurl",
            "address1_city",
            "address1_line1",
            "industrycode",
            "revenue",
            "numberofemployees",
            "_ownerid_value",
            "modifiedon",
        ]);
        let wert = client
            .holen(&format!("accounts({id})"), &abfrage)
            .await
            .map_err(fehler_mcp)?;

        Ok(antwort(format::datensatz(
            &format!(
                "Kunde {}",
                daten::anzeige(&wert, "name").unwrap_or_else(|| id.clone())
            ),
            &wert,
            &[
                ("accountnumber", "Nummer"),
                ("telephone1", "Telefon"),
                ("emailaddress1", "E-Mail"),
                ("websiteurl", "Web"),
                ("address1_line1", "Straße"),
                ("address1_city", "Ort"),
                ("industrycode", "Branche"),
                ("revenue", "Umsatz"),
                ("numberofemployees", "Mitarbeiter"),
                ("_ownerid_value", "Besitzer"),
                ("modifiedon", "Geändert"),
            ],
        )))
    }

    /// `dynamics_kontakte`.
    async fn kontakte(&self, roh: Option<JsonObject>) -> Ergebnis {
        let param: KontakteParam = argumente(roh)?;
        let suche = pflicht(&param.suche, "suche")?;
        let kunde = param
            .kunde
            .as_deref()
            .map(|roh| guid(roh, "kunde"))
            .transpose()?;
        let client = client!(self);

        let suchfilter = format!(
            "({} or {} or {})",
            odata::enthaelt("fullname", suche),
            odata::enthaelt("emailaddress1", suche),
            odata::enthaelt("telephone1", suche)
        );
        let filter = odata::und([
            suchfilter,
            kunde
                .as_deref()
                .map(|id| odata::id_gleich("_parentcustomerid_value", id))
                .unwrap_or_default(),
        ]);

        let abfrage = Abfrage::neu()
            .select(KONTAKT_FELDER)
            .filter(filter.unwrap_or_default())
            .top(odata::top(param.anzahl))
            .orderby("modifiedon desc");

        let wert = client
            .holen("contacts", &abfrage)
            .await
            .map_err(fehler_mcp)?;
        Ok(antwort(format::liste(
            "Kontakte",
            daten::liste(&wert),
            format::kontakt,
            &format!("Keine Kontakte zu „{suche}“ gefunden."),
        )))
    }

    /// `dynamics_verkaufschancen`.
    async fn verkaufschancen(&self, roh: Option<JsonObject>) -> Ergebnis {
        let param: ChancenParam = argumente(roh)?;
        let kunde = param
            .kunde
            .as_deref()
            .map(|roh| guid(roh, "kunde"))
            .transpose()?;
        let client = client!(self);

        let filter = odata::und([
            if param.nur_offene.unwrap_or(true) {
                odata::zahl_gleich("statecode", 0)
            } else {
                String::new()
            },
            kunde
                .as_deref()
                .map(|id| odata::id_gleich("_customerid_value", id))
                .unwrap_or_default(),
            param
                .suche
                .as_deref()
                .map(|suche| odata::enthaelt("name", suche))
                .unwrap_or_default(),
        ]);

        let abfrage = Abfrage::neu()
            .select(CHANCE_FELDER)
            .filter(filter.unwrap_or_default())
            .top(odata::top(param.anzahl))
            .orderby("estimatedclosedate asc");

        let wert = client
            .holen("opportunities", &abfrage)
            .await
            .map_err(fehler_mcp)?;
        Ok(antwort(format::liste(
            "Verkaufschancen",
            daten::liste(&wert),
            format::verkaufschance,
            "Keine Verkaufschancen gefunden.",
        )))
    }

    /// `dynamics_verkaufschance`.
    async fn verkaufschance(&self, roh: Option<JsonObject>) -> Ergebnis {
        let param: ChanceParam = argumente(roh)?;
        let id = guid(&param.id, "id")?;
        let client = client!(self);

        let abfrage = Abfrage::neu().select(&[
            "name",
            "_customerid_value",
            "estimatedvalue",
            "estimatedclosedate",
            "stepname",
            "statecode",
            "statuscode",
            "closeprobability",
            "description",
            "_ownerid_value",
            "modifiedon",
        ]);
        let wert = client
            .holen(&format!("opportunities({id})"), &abfrage)
            .await
            .map_err(fehler_mcp)?;

        Ok(antwort(format::datensatz(
            &format!(
                "Verkaufschance {}",
                daten::anzeige(&wert, "name").unwrap_or_else(|| id.clone())
            ),
            &wert,
            &[
                ("_customerid_value", "Kunde"),
                ("estimatedvalue", "Betrag"),
                ("estimatedclosedate", "Erwarteter Abschluss"),
                ("stepname", "Phase"),
                ("closeprobability", "Wahrscheinlichkeit"),
                ("statecode", "Status"),
                ("statuscode", "Grund"),
                ("_ownerid_value", "Besitzer"),
                ("modifiedon", "Geändert"),
                ("description", "Beschreibung"),
            ],
        )))
    }

    /// `dynamics_leads`.
    async fn leads(&self, roh: Option<JsonObject>) -> Ergebnis {
        let param: LeadsParam = argumente(roh)?;
        let client = client!(self);

        let filter = odata::und([
            if param.nur_offene.unwrap_or(true) {
                odata::zahl_gleich("statecode", 0)
            } else {
                String::new()
            },
            param
                .suche
                .as_deref()
                .map(|suche| {
                    format!(
                        "({} or {} or {})",
                        odata::enthaelt("fullname", suche),
                        odata::enthaelt("companyname", suche),
                        odata::enthaelt("emailaddress1", suche)
                    )
                })
                .unwrap_or_default(),
        ]);

        let abfrage = Abfrage::neu()
            .select(LEAD_FELDER)
            .filter(filter.unwrap_or_default())
            .top(odata::top(param.anzahl))
            .orderby("createdon desc");

        let wert = client.holen("leads", &abfrage).await.map_err(fehler_mcp)?;
        Ok(antwort(format::liste(
            "Leads",
            daten::liste(&wert),
            format::lead,
            "Keine Leads gefunden.",
        )))
    }

    /// `dynamics_verlauf`.
    async fn verlauf(&self, roh: Option<JsonObject>) -> Ergebnis {
        let param: VerlaufParam = argumente(roh)?;
        let kunde = param
            .kunde
            .as_deref()
            .map(|roh| guid(roh, "kunde"))
            .transpose()?;
        let chance = param
            .verkaufschance
            .as_deref()
            .map(|roh| guid(roh, "verkaufschance"))
            .transpose()?;

        if kunde.is_none() && chance.is_none() {
            return Err(McpError::invalid_params(
                "Bitte `kunde` oder `verkaufschance` angeben – ohne Bezug gibt es keinen Verlauf.",
                None,
            ));
        }
        let client = client!(self);

        // Ein Verlauf hängt an **einem** Bezug: Kunde oder Verkaufschance.
        // Beide angegeben heißt „beides zeigen“ – also `or`, nie `and`.
        let filter = odata::oder([
            kunde
                .as_deref()
                .map(|id| odata::id_gleich("_regardingobjectid_value", id))
                .unwrap_or_default(),
            chance
                .as_deref()
                .map(|id| odata::id_gleich("_regardingobjectid_value", id))
                .unwrap_or_default(),
        ]);

        let abfrage = Abfrage::neu()
            .select(VERLAUF_FELDER)
            .filter(filter.unwrap_or_default())
            .top(odata::top(param.anzahl))
            .orderby("createdon desc");

        let wert = client
            .holen("activitypointers", &abfrage)
            .await
            .map_err(fehler_mcp)?;
        Ok(antwort(format::liste(
            "Verlauf",
            daten::liste(&wert),
            format::aktivitaet,
            "Kein Verlauf gefunden.",
        )))
    }

    /// `dynamics_notiz_anlegen`: nur mit Schalter `schreiben`.
    async fn notiz_anlegen(&self, roh: Option<JsonObject>) -> Ergebnis {
        if !self.schreiben_erlaubt() {
            return Ok(antwort(hinweis_gesperrt("dynamics_notiz_anlegen")));
        }
        let param: NotizParam = argumente(roh)?;
        let titel = pflicht(&param.titel, "titel")?;
        let text = pflicht(&param.text, "text")?;
        let ziel = bezug(
            param.zu_kunde.as_deref(),
            param.zu_verkaufschance.as_deref(),
        )?;
        let client = client!(self);

        let rumpf = {
            let mut rumpf = json!({ "subject": titel, "notetext": text });
            rumpf[ziel.bindung] = json!(ziel.wert);
            rumpf
        };
        let wert = client
            .anlegen("annotations", &rumpf)
            .await
            .map_err(fehler_mcp)?;

        Ok(antwort(format!(
            "Notiz angelegt: {} (Id {})",
            daten::anzeige(&wert, "subject").unwrap_or_else(|| titel.to_string()),
            daten::anzeige(&wert, "annotationid").unwrap_or_else(|| "ohne Id".to_string())
        )))
    }

    /// `dynamics_aufgabe_anlegen`: nur mit Schalter `schreiben`.
    async fn aufgabe_anlegen(&self, roh: Option<JsonObject>) -> Ergebnis {
        if !self.schreiben_erlaubt() {
            return Ok(antwort(hinweis_gesperrt("dynamics_aufgabe_anlegen")));
        }
        let param: AufgabeParam = argumente(roh)?;
        let titel = pflicht(&param.titel, "titel")?;
        let client = client!(self);

        let mut rumpf = json!({ "subject": titel });
        if let Some(beschreibung) = param.beschreibung.as_deref() {
            rumpf["description"] = json!(beschreibung);
        }
        if let Some(faellig) = param.faellig.as_deref() {
            rumpf["scheduledend"] = json!(tagesende(faellig)?);
        }
        if let Some(kunde) = param.zu_kunde.as_deref() {
            let id = guid(kunde, "zu_kunde")?;
            rumpf["regardingobjectid_account@odata.bind"] = json!(format!("/accounts({id})"));
        }

        let wert = client.anlegen("tasks", &rumpf).await.map_err(fehler_mcp)?;

        Ok(antwort(format!(
            "Aufgabe angelegt: {} (Id {})",
            daten::anzeige(&wert, "subject").unwrap_or_else(|| titel.to_string()),
            daten::anzeige(&wert, "activityid").unwrap_or_else(|| "ohne Id".to_string())
        )))
    }
}

// ---------------------------------------------------------------- Helfer

/// Die Bindung einer Notiz an einen Datensatz (Dataverse: `objectid_<tabelle>`).
struct Bezug {
    /// Der Name der Bindungseigenschaft, z. B. `objectid_account@odata.bind`.
    bindung: &'static str,
    /// Der Zielpfad, z. B. `/accounts(<id>)`.
    wert: String,
}

/// Genau einen Bezug: Kunde oder Verkaufschance.
fn bezug(kunde: Option<&str>, chance: Option<&str>) -> Result<Bezug, McpError> {
    match (kunde, chance) {
        (Some(kunde), None) => {
            let id = guid(kunde, "zu_kunde")?;
            Ok(Bezug {
                bindung: "objectid_account@odata.bind",
                wert: format!("/accounts({id})"),
            })
        }
        (None, Some(chance)) => {
            let id = guid(chance, "zu_verkaufschance")?;
            Ok(Bezug {
                bindung: "objectid_opportunity@odata.bind",
                wert: format!("/opportunities({id})"),
            })
        }
        (Some(_), Some(_)) => Err(McpError::invalid_params(
            "Bitte nur eines angeben: `zu_kunde` oder `zu_verkaufschance`.",
            None,
        )),
        (None, None) => Err(McpError::invalid_params(
            "Bitte `zu_kunde` oder `zu_verkaufschance` angeben – eine Notiz ohne Bezug gibt es \
             in Dynamics nicht.",
            None,
        )),
    }
}

/// Ein Datum `JJJJ-MM-TT` als Tagesende in UTC (`…T23:59:00Z`).
fn tagesende(tag: &str) -> Result<String, McpError> {
    let tag = tag.trim();
    let passt = tag.len() == 10
        && tag.as_bytes()[4] == b'-'
        && tag.as_bytes()[7] == b'-'
        && tag
            .chars()
            .all(|zeichen| zeichen.is_ascii_digit() || zeichen == '-');
    if !passt {
        return Err(McpError::invalid_params(
            "`faellig` muss die Form JJJJ-MM-TT haben, z. B. 2026-12-01.",
            None,
        ));
    }
    Ok(format!("{tag}T23:59:00Z"))
}

/// Eine Id prüfen, bevor sie in einen Pfad oder Filter geht.
fn guid(roh: &str, name: &str) -> Result<String, McpError> {
    let roh = roh.trim();
    if !odata::ist_guid(roh) {
        return Err(McpError::invalid_params(
            format!("`{name}` muss eine Dataverse-Id sein (8-4-4-4-12 Hexziffern), nicht „{roh}“."),
            None,
        ));
    }
    Ok(roh.to_string())
}

/// Einen Fehler als MCP-Fehler ohne Geheimnisse.
fn fehler_mcp(fehler: DynamicsFehler) -> McpError {
    match fehler {
        // Kein Token, keine Zustimmung: das ist ein Hinweis an den Menschen,
        // kein kaputter Aufruf.
        DynamicsFehler::NichtAngemeldet
        | DynamicsFehler::ZustimmungFehlt
        | DynamicsFehler::WartetAufBrowser => McpError::invalid_params(fehler.to_string(), None),
        sonst => McpError::internal_error(sonst.to_string(), None),
    }
}

/// Der Client aus einem Profil: Ziel, Anmeldung, Web API.
fn binden(profil: &Profil) -> anyhow::Result<Dataverse<Anmeldung>> {
    let ziel = Ziel::aus_profil(profil)?;
    let anmeldung = anmeldung::bauen(
        &ziel,
        TresorWahl::aus_umgebung(),
        BrowserWahl::aus_umgebung(),
        anmeldung::AUFRUF_WARTEN,
    )?;
    Dataverse::neu(ziel.api_basis(), anmeldung)
}

/// Ein Werkzeug, das nichts ändert (`read_only_hint`, AGENTS.md §8).
fn lesend<P: JsonSchema + Any>(
    name: &'static str,
    titel: &'static str,
    beschreibung: &'static str,
) -> Tool {
    Tool::new(name, beschreibung, schema_for_type::<P>())
        .with_title(titel)
        .with_annotations(ToolAnnotations::from_raw(
            Some(titel.to_string()),
            Some(true),
            Some(false),
            Some(true),
            Some(false),
        ))
}

/// Ein veränderndes Werkzeug (`destructive_hint`).
fn schreibend<P: JsonSchema + Any>(
    name: &'static str,
    titel: &'static str,
    beschreibung: &'static str,
) -> Tool {
    Tool::new(name, beschreibung, schema_for_type::<P>())
        .with_title(titel)
        .with_annotations(ToolAnnotations::from_raw(
            Some(titel.to_string()),
            Some(false),
            Some(true),
            Some(false),
            Some(false),
        ))
}

/// Die Argumente eines Aufrufs als typisierte Parameter.
fn argumente<T: DeserializeOwned>(roh: Option<JsonObject>) -> Result<T, McpError> {
    let wert = Value::Object(roh.unwrap_or_default());
    serde_json::from_value(wert).map_err(|fehler| {
        McpError::invalid_params(format!("Die Parameter passen nicht: {fehler}"), None)
    })
}

/// Ein Pflichttext, der nicht nur aus Leerraum besteht.
fn pflicht<'a>(wert: &'a str, name: &str) -> Result<&'a str, McpError> {
    let wert = wert.trim();
    if wert.is_empty() {
        return Err(McpError::invalid_params(
            format!("`{name}` darf nicht leer sein."),
            None,
        ));
    }
    Ok(wert)
}

// -------------------------------------------------------------- Parameter

/// Ein Aufruf ohne Argumente.
#[derive(Debug, Default, Deserialize, JsonSchema)]
struct LeerParam {}

/// `suche` und `anzahl`.
#[derive(Debug, Deserialize, JsonSchema)]
struct SucheParam {
    /// Teilstring im Namen oder in der Kundennummer.
    suche: String,
    /// Höchstzahl der Datensätze (Standard 20, höchstens 100).
    #[serde(default)]
    anzahl: Option<u32>,
}

/// Ein Datensatz über seine Id.
#[derive(Debug, Deserialize, JsonSchema)]
struct KundeParam {
    /// Die Id des Kunden (`accountid`) aus einer Suche.
    id: String,
}

/// Kontakte suchen, optional bei einem Kunden.
#[derive(Debug, Deserialize, JsonSchema)]
struct KontakteParam {
    /// Teilstring in Name, Mail oder Telefon.
    suche: String,
    /// Nur Kontakte dieses Kunden (Id des `account`).
    #[serde(default)]
    kunde: Option<String>,
    /// Höchstzahl der Datensätze (Standard 20, höchstens 100).
    #[serde(default)]
    anzahl: Option<u32>,
}

/// Verkaufschancen filtern.
#[derive(Debug, Deserialize, JsonSchema)]
struct ChancenParam {
    /// Nur Chancen dieses Kunden (Id des `account`).
    #[serde(default)]
    kunde: Option<String>,
    /// Nur offene Chancen (Standard: ja).
    #[serde(default)]
    nur_offene: Option<bool>,
    /// Teilstring im Namen der Verkaufschance.
    #[serde(default)]
    suche: Option<String>,
    /// Höchstzahl der Datensätze (Standard 20, höchstens 100).
    #[serde(default)]
    anzahl: Option<u32>,
}

/// Eine Verkaufschance über ihre Id.
#[derive(Debug, Deserialize, JsonSchema)]
struct ChanceParam {
    /// Die Id der Verkaufschance (`opportunityid`).
    id: String,
}

/// Leads filtern.
#[derive(Debug, Deserialize, JsonSchema)]
struct LeadsParam {
    /// Teilstring in Name, Firma oder Mail.
    #[serde(default)]
    suche: Option<String>,
    /// Nur offene Leads (Standard: ja).
    #[serde(default)]
    nur_offene: Option<bool>,
    /// Höchstzahl der Datensätze (Standard 20, höchstens 100).
    #[serde(default)]
    anzahl: Option<u32>,
}

/// Verlauf zu einem Bezug.
#[derive(Debug, Deserialize, JsonSchema)]
struct VerlaufParam {
    /// Der Kunde (Id des `account`).
    #[serde(default)]
    kunde: Option<String>,
    /// Die Verkaufschance (Id der `opportunity`).
    #[serde(default)]
    verkaufschance: Option<String>,
    /// Höchstzahl der Einträge (Standard 20, höchstens 100).
    #[serde(default)]
    anzahl: Option<u32>,
}

/// Eine Notiz anlegen.
#[derive(Debug, Deserialize, JsonSchema)]
struct NotizParam {
    /// Überschrift der Notiz.
    titel: String,
    /// Der Text der Notiz.
    text: String,
    /// Der Kunde, an dem die Notiz hängt (Id des `account`).
    #[serde(default)]
    zu_kunde: Option<String>,
    /// Die Verkaufschance, an der die Notiz hängt (Id der `opportunity`).
    #[serde(default)]
    zu_verkaufschance: Option<String>,
}

/// Eine Aufgabe anlegen.
#[derive(Debug, Deserialize, JsonSchema)]
struct AufgabeParam {
    /// Überschrift der Aufgabe.
    titel: String,
    /// Längerer Text zur Aufgabe.
    #[serde(default)]
    beschreibung: Option<String>,
    /// Fällig am (`JJJJ-MM-TT`).
    #[serde(default)]
    faellig: Option<String>,
    /// Der Kunde, zu dem die Aufgabe gehört (Id des `account`).
    #[serde(default)]
    zu_kunde: Option<String>,
}

// -------------------------------------------------------------- MCP-Anker

impl<A: m365_anmeldung::Anmeldung + 'static> ServerHandler for DynamicsServer<A> {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(server_info(&self.zugang))
            .with_instructions(format!(
                "Dynamics 365 Sales über die Dataverse-Web API: Kunden, Kontakte, \
                 Verkaufschancen, Leads und Verlauf lesen; Notizen und Aufgaben anlegen, aber \
                 nur wenn der Schalter „schreiben“ an ist (Standard: aus). Die Anmeldung läuft \
                 über Microsoft Entra ID und wird im quiver-Fenster unter Tools → {TITEL} \
                 ausgelöst – ein Werkzeugaufruf öffnet keinen Browser. Fehlt die Anmeldung, \
                 sagen die Werkzeuge das als Text. Ids sind Dataverse-GUIDs; eine Suche liefert \
                 sie mit. Nach einem abgelehnten Token wird einmal erneuert, danach ist es ein \
                 Anmeldefehler."
            ))
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, McpError> {
        Ok(ListToolsResult::with_all_items(self.werkzeuge()))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, McpError> {
        self.aufrufen(request.name.as_ref(), request.arguments)
            .await
            .map(CallToolResponse::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn die_parameter_stehen_im_schema() {
        let server = DynamicsServer {
            zugang: Zugang::mit_umgebung(&crate::werkzeug::Dynamics, |_| None),
            lage: Lage::<Anmeldung>::KeinZugang,
        };
        let alle = server.werkzeuge();
        let namen: Vec<&str> = alle.iter().map(|werkzeug| werkzeug.name.as_ref()).collect();
        for erwartet in [
            "dynamics_status",
            "dynamics_benutzer",
            "dynamics_kunden",
            "dynamics_kunde",
            "dynamics_kontakte",
            "dynamics_verkaufschancen",
            "dynamics_verkaufschance",
            "dynamics_leads",
            "dynamics_verlauf",
            "dynamics_notiz_anlegen",
            "dynamics_aufgabe_anlegen",
            "dynamics_profile",
        ] {
            assert!(namen.contains(&erwartet), "{erwartet} fehlt in {namen:?}");
        }
    }

    #[test]
    fn nur_echte_ids_kommen_in_einen_pfad() {
        assert!(guid("9d5f0b0a-1111-2222-3333-444455556666", "id").is_ok());
        assert!(guid("../../accounts", "id").is_err());
        assert!(guid("", "id").is_err());
    }

    #[test]
    fn ein_datum_wird_zu_tagesende() {
        assert_eq!(tagesende("2026-12-01").unwrap(), "2026-12-01T23:59:00Z");
        assert!(tagesende("01.12.2026").is_err());
        assert!(tagesende("2026-12").is_err());
    }

    #[test]
    fn ein_bezug_braucht_genau_eine_seite() {
        let kunde = bezug(Some("9d5f0b0a-1111-2222-3333-444455556666"), None).unwrap();
        assert_eq!(kunde.bindung, "objectid_account@odata.bind");
        assert_eq!(
            kunde.wert,
            "/accounts(9d5f0b0a-1111-2222-3333-444455556666)"
        );

        let chance = bezug(None, Some("9d5f0b0a-1111-2222-3333-444455556666")).unwrap();
        assert_eq!(chance.bindung, "objectid_opportunity@odata.bind");
        assert_eq!(
            chance.wert,
            "/opportunities(9d5f0b0a-1111-2222-3333-444455556666)"
        );

        assert!(bezug(None, None).is_err());
        assert!(bezug(
            Some("9d5f0b0a-1111-2222-3333-444455556666"),
            Some("9d5f0b0a-1111-2222-3333-444455556666")
        )
        .is_err());
    }

    #[tokio::test]
    async fn ohne_zugang_kommt_der_hinweis_und_kein_fehler() {
        let server = DynamicsServer {
            zugang: Zugang::mit_umgebung(&crate::werkzeug::Dynamics, |_| None),
            lage: Lage::<Anmeldung>::KeinZugang,
        };
        let ergebnis = server
            .aufrufen(
                "dynamics_kunden",
                Some(json!({ "suche": "Contoso" }).as_object().cloned().unwrap()),
            )
            .await
            .expect("ein Hinweis ist kein Fehler");
        let text = ergebnis.content[0].as_text().unwrap().text.clone();
        assert!(text.contains("Zugang fehlt"), "{text}");
    }

    #[tokio::test]
    async fn ohne_schreiben_wird_nichts_angelegt() {
        use std::collections::BTreeMap;

        // Nur die Adresse: kein Schalter, also ist Schreiben aus.
        let werte: BTreeMap<String, String> = [(
            "DYNAMICS_URL".to_string(),
            "https://contoso.crm.dynamics.com".to_string(),
        )]
        .into_iter()
        .collect();
        let zugang =
            Zugang::mit_umgebung(&crate::werkzeug::Dynamics, |name| werte.get(name).cloned());
        let server = DynamicsServer {
            zugang,
            lage: Lage::<Anmeldung>::KeinZugang,
        };
        let ergebnis = server
            .aufrufen(
                "dynamics_notiz_anlegen",
                Some(
                    json!({
                        "titel": "Test",
                        "text": "Text",
                        "zu_kunde": "9d5f0b0a-1111-2222-3333-444455556666"
                    })
                    .as_object()
                    .cloned()
                    .unwrap(),
                ),
            )
            .await
            .unwrap();
        let text = ergebnis.content[0].as_text().unwrap().text.clone();
        assert!(text.contains("Schreiben erlauben"), "{text}");
    }
}
