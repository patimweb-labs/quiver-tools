// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Der MCP-Server von `quiver-browser` (Aufgabe 40).
//!
//! | Werkzeug | ändert | Hinweis |
//! |---|---|---|
//! | `browser_status` | nein | verbunden?, Version, Schalter |
//! | `browser_tabs` | nein | Tabs der Gruppe „quiver“ |
//! | `browser_tab_neu`, `browser_tab_schliessen` | nein | nur in der Gruppe |
//! | `browser_oeffnen` | nein | Adresse, zurück, vor, neu laden |
//! | `browser_lesen`, `browser_text` | nein | Seitenbaum mit Marken `r7`, Fließtext |
//! | `browser_screenshot` | nein | JPEG, längste Kante ≤ 1568 px |
//! | `browser_scrollen`, `browser_warten`, `browser_groesse` | nein | |
//! | `browser_pruefen` | nein | Prüfung, wird zu `expect`/`assert` |
//! | `browser_konsole`, `browser_netzwerk` | nein | Puffer je Tab |
//! | `browser_klicken`, `browser_tippen`, `browser_auswaehlen`, `browser_haken`, `browser_taste` | ja | echte Eingaben über CDP |
//! | `browser_dialog` | ja | alert/confirm/prompt beantworten |
//! | `browser_js` | ja | zusätzlich Schalter „JavaScript ausführen“ |
//! | `browser_stapel` | ja | mehrere Schritte nacheinander |
//! | `browser_abschnitt`, `browser_aufzeichnung`, `browser_als_skript` | nein | Aufzeichnung, Code |
//! | `browser_skript_speichern`, `browser_skript_abspielen` | ja | Datei schreiben, Ablauf wiederholen |
//!
//! Probleme kommen als Text mit festem Code (`[ref_veraltet] …`), nie als
//! MCP-Fehler: der Agent soll darauf reagieren können.

use std::any::Any;
use std::sync::Arc;
use std::time::Duration;

use quiver_tools_kern::mcp::{profile_antwort, profile_tool, profile_tool_name};
use quiver_tools_kern::schutz::{schreibschutz, TITEL_SCHREIBEN};
use quiver_tools_kern::{antwort, hinweis_zugang, Zugang};
use rmcp::handler::server::tool::schema_for_type;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, JsonObject,
    ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
    ToolAnnotations,
};
use rmcp::schemars::JsonSchema;
use rmcp::service::RequestContext;
use rmcp::{ErrorData as McpError, RoleServer, ServerHandler};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::Mutex;

use crate::aufzeichnung::{self, Aufzeichnung, Pruefung, Schritt, Wert};
use crate::bruecke::{Fehler, Verbindung};
use crate::orte::Treffpunkt;
use crate::skript::{self, Art, Format};
use crate::werkzeug::{Einstellungen, TITEL};

/// Was ein Werkzeug zurückgibt.
type Ergebnis = CallToolResult;

/// Eine Antwort des Browsers, später.
pub type Zukunft<'a> =
    std::pin::Pin<Box<dyn std::future::Future<Output = Result<Value, Fehler>> + Send + 'a>>;

/// Wie der Server den Browser erreicht (in Tests eine Attrappe).
pub trait Kanal: Send + Sync {
    fn rufen<'a>(&'a self, befehl: &'a str, args: Value) -> Zukunft<'a>;
}

/// So lange wartet ein Aufruf nach einem Abriss darauf, dass die Erweiterung
/// wiederkommt (sie versucht es nach 0,5 s, 1 s, 2 s …).
const WIEDER_FRIST: Duration = Duration::from_secs(8);

/// Die echte Brücke: verbindet sich bei Bedarf (wieder).
pub struct EchterKanal {
    platz: Mutex<Platz>,
    /// Fester Treffpunkt (Tests); sonst der aus der Umgebung.
    treffpunkt: Option<Treffpunkt>,
}

/// Wo die Verbindung gerade steht.
enum Platz {
    /// Nie verbunden oder vergeblich gewartet: ein Versuch, dann der Fehler.
    Getrennt,
    Verbunden(Arc<Verbindung>),
    /// War verbunden und riss ab: die Erweiterung kommt meist gleich wieder.
    Abgerissen,
}

impl EchterKanal {
    pub fn neu() -> EchterKanal {
        EchterKanal {
            platz: Mutex::new(Platz::Getrennt),
            treffpunkt: None,
        }
    }

    /// An einem festen Treffpunkt.
    pub fn am(treffpunkt: Treffpunkt) -> EchterKanal {
        EchterKanal {
            treffpunkt: Some(treffpunkt),
            ..EchterKanal::neu()
        }
    }

    async fn holen(&self) -> Result<Arc<Verbindung>, Fehler> {
        let mut platz = self.platz.lock().await;
        if let Platz::Verbunden(v) = &*platz {
            // Vor dem Senden prüfen: so geht kein Befehl verloren, und keiner
            // wird doppelt ausgeführt.
            if v.lebt().await {
                return Ok(v.clone());
            }
            *platz = Platz::Abgerissen;
        }
        let treffpunkt = match &self.treffpunkt {
            Some(t) => t.clone(),
            None => Treffpunkt::aus_umgebung().map_err(|e| Fehler::neu("intern", e.to_string()))?,
        };
        let ende = tokio::time::Instant::now() + WIEDER_FRIST;
        loop {
            match Verbindung::verbinden(&treffpunkt).await {
                Ok(v) => {
                    let v = Arc::new(v);
                    *platz = Platz::Verbunden(v.clone());
                    return Ok(v);
                }
                Err(_)
                    if matches!(*platz, Platz::Abgerissen)
                        && tokio::time::Instant::now() < ende =>
                {
                    tokio::time::sleep(Duration::from_millis(250)).await;
                }
                Err(f) => {
                    *platz = Platz::Getrennt;
                    return Err(f);
                }
            }
        }
    }
}

impl Default for EchterKanal {
    fn default() -> Self {
        EchterKanal::neu()
    }
}

impl Kanal for EchterKanal {
    fn rufen<'a>(&'a self, befehl: &'a str, args: Value) -> Zukunft<'a> {
        Box::pin(async move {
            let v = self.holen().await?;
            let ergebnis = v.rufen(befehl, args).await;
            if matches!(&ergebnis, Err(f) if f.code == "verbindung" || f.code == "zeitueberschreitung")
            {
                // Beim nächsten Aufruf neu verbinden. Nicht selbst wiederholen:
                // der Befehl kann im Browser schon gewirkt haben.
                let mut platz = self.platz.lock().await;
                // Nur die eigene Verbindung verwerfen, nicht eine neuere.
                if matches!(&*platz, Platz::Verbunden(jetzt) if Arc::ptr_eq(jetzt, &v)) {
                    *platz = Platz::Abgerissen;
                }
            }
            ergebnis
        })
    }
}

/// Der Browser-Server.
pub struct BrowserServer {
    zugang: Zugang,
    kanal: Arc<dyn Kanal>,
    aufzeichnung: std::sync::Mutex<Aufzeichnung>,
}

// ---------------------------------------------------------------- Parameter

#[derive(Debug, Default, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Leer {}

#[derive(Debug, Default, Deserialize, Serialize, JsonSchema)]
pub struct TabParam {
    /// Tab-ID aus browser_tabs. Ohne: der zuletzt benutzte Tab der Gruppe „quiver“.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab: Option<u64>,
}

#[derive(Debug, Default, Deserialize, Serialize, JsonSchema)]
pub struct TabNeuParam {
    /// Adresse, die im neuen Tab geöffnet wird (ohne: leerer Tab).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

#[derive(Debug, Default, Deserialize, Serialize, JsonSchema)]
pub struct TabSchliessenParam {
    /// Tab-ID aus browser_tabs.
    pub tab: u64,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Wohin {
    Zurueck,
    Vor,
    Neu,
}

#[derive(Debug, Default, Deserialize, Serialize, JsonSchema)]
pub struct OeffnenParam {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab: Option<u64>,
    /// Adresse (https://…; ohne Schema gilt https).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Statt einer Adresse: zurueck, vor oder neu (laden).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wohin: Option<Wohin>,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, JsonSchema, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Filter {
    #[default]
    Alle,
    Bedienbar,
}

#[derive(Debug, Default, Deserialize, Serialize, JsonSchema)]
pub struct LesenParam {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab: Option<u64>,
    /// alle (Standard) oder bedienbar (nur Links, Knöpfe, Felder).
    #[serde(default)]
    pub filter: Filter,
    /// Nur den Teil unter dieser Marke lesen (z. B. r12).
    #[serde(rename = "ref", default, skip_serializing_if = "Option::is_none")]
    pub marke: Option<String>,
    /// Tiefe (Standard 15).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tiefe: Option<u32>,
    /// Höchstens so viele Zeichen (Standard 50 000).
    #[serde(
        default,
        rename = "max_zeichen",
        skip_serializing_if = "Option::is_none"
    )]
    pub max_zeichen: Option<u32>,
    /// Nur sichtbare Elemente.
    #[serde(default, rename = "nur_sichtbar")]
    pub nur_sichtbar: bool,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, JsonSchema, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Knopf {
    #[default]
    Links,
    Rechts,
    Mitte,
}

#[derive(Debug, Default, Deserialize, Serialize, JsonSchema)]
pub struct KlickenParam {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab: Option<u64>,
    /// Marke aus browser_lesen (bevorzugt). Sonst x und y.
    #[serde(rename = "ref", default, skip_serializing_if = "Option::is_none")]
    pub marke: Option<String>,
    /// x im letzten Screenshot (Pixel des Bildes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    /// y im letzten Screenshot (Pixel des Bildes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
    #[serde(default)]
    pub knopf: Knopf,
    /// 1 (Standard), 2 = Doppelklick, 3 = Dreifachklick.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anzahl: Option<u8>,
    /// Gehaltene Tasten, z. B. "Shift" oder "Mod" (Strg bzw. Cmd).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tasten: Option<String>,
}

#[derive(Debug, Default, Deserialize, Serialize, JsonSchema)]
pub struct TippenParam {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab: Option<u64>,
    /// Feld (Marke aus browser_lesen). Ohne: dorthin, wo der Fokus steht.
    #[serde(rename = "ref", default, skip_serializing_if = "Option::is_none")]
    pub marke: Option<String>,
    pub text: String,
    /// Vorhandenen Inhalt ersetzen statt anhängen.
    #[serde(default)]
    pub ersetzen: bool,
    /// Danach Enter drücken.
    #[serde(default)]
    pub absenden: bool,
}

#[derive(Debug, Default, Deserialize, Serialize, JsonSchema)]
pub struct AuswaehlenParam {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab: Option<u64>,
    /// Die Auswahlliste (Marke).
    #[serde(rename = "ref")]
    pub marke: String,
    /// Optionen nach Text oder Wert (mehrere nur bei Mehrfachauswahl).
    pub werte: Vec<String>,
}

#[derive(Debug, Default, Deserialize, Serialize, JsonSchema)]
pub struct HakenParam {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab: Option<u64>,
    /// Kästchen oder Schalter (Marke).
    #[serde(rename = "ref")]
    pub marke: String,
    /// true = angehakt (Standard), false = nicht angehakt.
    #[serde(default = "ja")]
    pub an: bool,
}

fn ja() -> bool {
    true
}

#[derive(Debug, Default, Deserialize, Serialize, JsonSchema)]
pub struct TasteParam {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab: Option<u64>,
    /// z. B. "Enter", "Escape", "Mod+a" (Mod = Strg bzw. Cmd), "Shift+Tab".
    pub tasten: String,
    /// Vorher den Fokus auf dieses Element (Marke).
    #[serde(rename = "ref", default, skip_serializing_if = "Option::is_none")]
    pub marke: Option<String>,
    /// So oft drücken (1–50).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wiederholen: Option<u32>,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, JsonSchema, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Richtung {
    #[default]
    Runter,
    Hoch,
    Links,
    Rechts,
}

#[derive(Debug, Default, Deserialize, Serialize, JsonSchema)]
pub struct ScrollenParam {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab: Option<u64>,
    /// Dieses Element in die Sicht holen (statt zu scrollen).
    #[serde(rename = "ref", default, skip_serializing_if = "Option::is_none")]
    pub marke: Option<String>,
    #[serde(default)]
    pub richtung: Richtung,
    /// Bildschirmhöhen (Standard 0,8).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub betrag: Option<f64>,
    /// Punkt im letzten Screenshot, über dem gescrollt wird (z. B. eine Liste).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
}

#[derive(Debug, Default, Deserialize, Serialize, JsonSchema)]
pub struct WartenParam {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab: Option<u64>,
    /// Warten, bis dieser Text sichtbar ist.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Stattdessen warten, bis der Text verschwunden ist.
    #[serde(default)]
    pub weg: bool,
    /// Höchstens so lange (Standard 10, höchstens 30).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sekunden: Option<f64>,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PruefArt {
    TextSichtbar,
    Url,
    Titel,
    Wert,
    Sichtbar,
    Angehakt,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct PruefenParam {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab: Option<u64>,
    /// text_sichtbar, url (enthält), titel (enthält), wert (Feld hat Wert), sichtbar, angehakt.
    pub art: PruefArt,
    /// Erwarteter Text/Wert; bei angehakt "true" oder "false".
    #[serde(default)]
    pub erwartet: String,
    /// Element für wert, sichtbar und angehakt.
    #[serde(rename = "ref", default, skip_serializing_if = "Option::is_none")]
    pub marke: Option<String>,
}

#[derive(Debug, Default, Deserialize, Serialize, JsonSchema)]
pub struct JsParam {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab: Option<u64>,
    /// Ein Ausdruck; das Ergebnis kommt als JSON zurück (Promises werden abgewartet).
    pub code: String,
}

#[derive(Debug, Default, Deserialize, Serialize, JsonSchema)]
pub struct KonsoleParam {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab: Option<u64>,
    /// Nur Fehler und Ausnahmen.
    #[serde(default)]
    pub nur_fehler: bool,
    /// Nur Einträge, die zu diesem regulären Ausdruck passen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub muster: Option<String>,
    /// Höchstens so viele (Standard 100).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anzahl: Option<u32>,
    /// Danach leeren.
    #[serde(default)]
    pub leeren: bool,
}

#[derive(Debug, Default, Deserialize, Serialize, JsonSchema)]
pub struct NetzwerkParam {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab: Option<u64>,
    /// Nur Adressen, die zu diesem regulären Ausdruck passen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub muster: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anzahl: Option<u32>,
    #[serde(default)]
    pub leeren: bool,
}

#[derive(Debug, Default, Deserialize, Serialize, JsonSchema)]
pub struct DialogParam {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab: Option<u64>,
    /// true = OK, false = Abbrechen.
    #[serde(default = "ja")]
    pub annehmen: bool,
    /// Antwort für einen prompt-Dialog.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

#[derive(Debug, Default, Deserialize, Serialize, JsonSchema)]
pub struct GroesseParam {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab: Option<u64>,
    pub breite: u32,
    pub hoehe: u32,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct StapelParam {
    /// Schritte, nacheinander; hält beim ersten Fehler an.
    pub schritte: Vec<StapelSchritt>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct StapelSchritt {
    /// Name eines browser_-Werkzeugs, z. B. browser_klicken.
    pub werkzeug: String,
    /// Seine Argumente.
    #[serde(default)]
    pub argumente: JsonObject,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct AbschnittParam {
    /// Name, z. B. "anmelden". Code ab hier: browser_als_skript mit ab_abschnitt.
    pub name: String,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum AufzeichnungAktion {
    #[default]
    Zeigen,
    Leeren,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct AufzeichnungParam {
    /// zeigen (Standard) oder leeren.
    #[serde(default)]
    pub aktion: AufzeichnungAktion,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FormatParam {
    Playwright,
    Selenium,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ArtParam {
    /// Mit Prüfungen (expect/assert).
    #[default]
    Test,
    /// Mit Parametern statt fester Werte, zum Wiederholen.
    Skript,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SkriptParam {
    /// playwright (TypeScript/Node) oder selenium (Python).
    pub format: FormatParam,
    /// test (Standard) oder skript.
    #[serde(default)]
    pub art: ArtParam,
    /// Name des Tests bzw. Skripts.
    pub name: String,
    /// Erst ab diesem Abschnitt (ohne: ab dem letzten Abschnitt, sonst alles).
    #[serde(default)]
    pub ab_abschnitt: Option<String>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct AbspielenParam {
    /// Erst ab diesem Abschnitt (ohne: ab dem letzten Abschnitt, sonst alles).
    #[serde(default)]
    pub ab_abschnitt: Option<String>,
}

// ---------------------------------------------------------------- Werkzeuge

fn werkzeug<P: JsonSchema + Any>(
    name: &'static str,
    titel: &'static str,
    beschreibung: &'static str,
    lesend: bool,
) -> Tool {
    Tool::new(name, beschreibung, schema_for_type::<P>())
        .with_title(titel)
        .with_annotations(ToolAnnotations::from_raw(
            Some(titel.to_string()),
            Some(lesend),
            Some(!lesend),
            Some(false),
            Some(true),
        ))
}

impl BrowserServer {
    /// Der Normalfall: Zugang aus der Umgebung, echte Brücke.
    pub fn neu(zugang: Zugang) -> BrowserServer {
        BrowserServer::mit(zugang, Arc::new(EchterKanal::neu()))
    }

    /// Mit eigenem Kanal (Tests).
    pub fn mit(zugang: Zugang, kanal: Arc<dyn Kanal>) -> BrowserServer {
        BrowserServer {
            zugang,
            kanal,
            aufzeichnung: std::sync::Mutex::new(Aufzeichnung::neu()),
        }
    }

    pub fn werkzeuge(&self) -> Vec<Tool> {
        vec![
            werkzeug::<Leer>("browser_status", "Status", "Ist der Browser verbunden? Version der Erweiterung, gewählter Browser und welche Schalter an sind.", true),
            werkzeug::<Leer>("browser_tabs", "Tabs", "Die Tabs der Gruppe „quiver“ (nur dort arbeitet der Agent): ID, Titel, Adresse.", true),
            werkzeug::<TabNeuParam>("browser_tab_neu", "Neuer Tab", "Einen neuen Tab in der Gruppe „quiver“ öffnen.", true),
            werkzeug::<TabSchliessenParam>("browser_tab_schliessen", "Tab schließen", "Einen Tab der Gruppe „quiver“ schließen.", true),
            werkzeug::<OeffnenParam>("browser_oeffnen", "Seite öffnen", "Eine Adresse öffnen oder zurück/vor/neu laden; wartet, bis die Seite geladen ist.", true),
            werkzeug::<LesenParam>("browser_lesen", "Seite lesen", "Die Seite als Baum mit Rollen, Namen und Marken (r7). Mit den Marken klicken und tippen. filter=bedienbar zeigt nur Bedienbares; Passwörter erscheinen als [Wert verborgen].", true),
            werkzeug::<TabParam>("browser_text", "Text der Seite", "Den Fließtext der Seite (Hauptinhalt), gekürzt auf 50 000 Zeichen.", true),
            werkzeug::<TabParam>("browser_screenshot", "Screenshot", "Ein Bild des sichtbaren Bereichs (JPEG, längste Kante höchstens 1568 px). x/y in browser_klicken beziehen sich auf dieses Bild.", true),
            werkzeug::<ScrollenParam>("browser_scrollen", "Scrollen", "Die Seite oder einen Bereich scrollen oder ein Element (ref) in die Sicht holen.", true),
            werkzeug::<WartenParam>("browser_warten", "Warten", "Warten, bis ein Text erscheint oder verschwindet, oder einfach einige Sekunden.", true),
            werkzeug::<GroesseParam>("browser_groesse", "Fenstergröße", "Das Browserfenster auf eine Größe setzen (z. B. für mobile Ansichten).", true),
            werkzeug::<PruefenParam>("browser_pruefen", "Prüfen", "Eine Erwartung prüfen (Text sichtbar, Adresse, Feldwert …). Landet als expect/assert im Test von browser_als_skript.", true),
            werkzeug::<KonsoleParam>("browser_konsole", "Konsole", "Meldungen der JavaScript-Konsole dieses Tabs (seit dem ersten Zugriff).", true),
            werkzeug::<NetzwerkParam>("browser_netzwerk", "Netzwerk", "Anfragen dieses Tabs mit Status (seit dem ersten Zugriff).", true),
            werkzeug::<KlickenParam>("browser_klicken", "Klicken", "Ein Element (ref) oder einen Punkt im Screenshot (x, y) anklicken – mit sichtbarem Zeiger. Prüft vorher, ob das Ziel verdeckt ist.", false),
            werkzeug::<TippenParam>("browser_tippen", "Tippen", "Text in ein Feld tippen (ref) oder dorthin, wo der Fokus steht. ersetzen=true leert das Feld vorher, absenden=true drückt danach Enter.", false),
            werkzeug::<AuswaehlenParam>("browser_auswaehlen", "Auswählen", "In einer Auswahlliste (<select>) Optionen nach Text oder Wert wählen.", false),
            werkzeug::<HakenParam>("browser_haken", "Ankreuzen", "Ein Kästchen oder einen Schalter an- oder abhaken (nur wenn nötig).", false),
            werkzeug::<TasteParam>("browser_taste", "Taste", "Tasten oder Kürzel drücken (Enter, Escape, Mod+a …).", false),
            werkzeug::<DialogParam>("browser_dialog", "Dialog beantworten", "Einen alert/confirm/prompt-Dialog der Seite annehmen oder ablehnen.", false),
            werkzeug::<JsParam>("browser_js", "JavaScript", "JavaScript im Tab auswerten. Braucht zusätzlich den Schalter „JavaScript ausführen“.", false),
            werkzeug::<StapelParam>("browser_stapel", "Mehrere Schritte", "Mehrere browser_-Werkzeuge nacheinander ausführen; hält beim ersten Fehler an. Spart Runden bei bekannten Abläufen.", false),
            werkzeug::<AbschnittParam>("browser_abschnitt", "Abschnitt", "In der Aufzeichnung markieren: ab hier zählt es für das Skript (vorher war Ausprobieren).", true),
            werkzeug::<AufzeichnungParam>("browser_aufzeichnung", "Aufzeichnung", "Die aufgezeichneten Schritte dieser Sitzung zeigen oder leeren.", true),
            werkzeug::<SkriptParam>("browser_als_skript", "Als Skript", "Die aufgezeichneten Schritte als Playwright- oder Selenium-Code: art=test mit Prüfungen, art=skript mit Parametern. Geheimes kommt aus Umgebungsvariablen.", true),
            werkzeug::<SkriptParam>("browser_skript_speichern", "Skript speichern", "Wie browser_als_skript, schreibt den Code aber in den Ordner für Skripte aus dem quiver-Fenster.", false),
            werkzeug::<AbspielenParam>("browser_skript_abspielen", "Abspielen", "Die aufgezeichneten Schritte noch einmal sichtbar im Browser ausführen – prüft, ob die Selektoren tragen.", false),
            profile_tool(&self.zugang),
        ]
    }

    fn einstellungen(&self) -> Einstellungen {
        self.zugang
            .profil()
            .map(|p| Einstellungen::aus_profil(&p))
            .unwrap_or_default()
    }

    /// Einen Aufruf ausführen. Auch der Weg der Tests.
    pub async fn aufrufen(&self, name: &str, argumente: Option<JsonObject>) -> Ergebnis {
        let einstellungen = self.einstellungen();
        // Der Browser braucht keinen Zugang im engeren Sinn – die Sperre
        // gilt darum immer (zugang_da = true): ohne Schalter kein Klick.
        if let Err(antwort) = schreibschutz(
            &self.werkzeuge(),
            name,
            true,
            einstellungen.schreiben,
            TITEL,
            TITEL_SCHREIBEN,
        ) {
            return antwort;
        }
        if name == profile_tool_name(&self.zugang) {
            return profile_antwort(&self.zugang)
                .unwrap_or_else(|f| antwort(f.message.to_string()));
        }
        if self.zugang.profil().is_err() {
            return antwort(hinweis_zugang(TITEL));
        }
        let argumente = argumente.unwrap_or_default();
        match name {
            "browser_status" => self.status(&einstellungen).await,
            "browser_stapel" => self.stapel(argumente, &einstellungen).await,
            "browser_abschnitt" => self.abschnitt(argumente),
            "browser_aufzeichnung" => self.aufzeichnung_zeigen(argumente),
            "browser_als_skript" => self.als_skript(argumente, None),
            "browser_skript_speichern" => self.als_skript(
                argumente,
                einstellungen
                    .skript_ordner
                    .as_deref()
                    .or(Some(std::path::Path::new(""))),
            ),
            "browser_skript_abspielen" => self.abspielen(argumente).await,
            _ => self.einzeln(name, argumente, &einstellungen).await,
        }
    }

    /// Ein Werkzeug, das an den Browser geht.
    async fn einzeln(&self, name: &str, argumente: JsonObject, e: &Einstellungen) -> Ergebnis {
        match self.browser_rufen(name, argumente, e).await {
            Ok(ergebnis) => ergebnis,
            Err(f) => fehlertext(&f),
        }
    }

    async fn browser_rufen(
        &self,
        name: &str,
        argumente: JsonObject,
        e: &Einstellungen,
    ) -> Result<Ergebnis, Fehler> {
        let regeln = json!({ "sperrliste": e.sperrliste });
        let (befehl, mut args, getippt): (&str, Value, Option<String>) = match name {
            "browser_tabs" => {
                param::<Leer>(&argumente)?;
                ("tabs", json!({}), None)
            }
            "browser_tab_neu" => {
                let mut p = param::<TabNeuParam>(&argumente)?;
                if let Some(url) = &p.url {
                    p.url = Some(adresse(url, &e.sperrliste)?);
                }
                ("tab_neu", json!(p), None)
            }
            "browser_tab_schliessen" => (
                "tab_schliessen",
                json!(param::<TabSchliessenParam>(&argumente)?),
                None,
            ),
            "browser_oeffnen" => {
                let mut p = param::<OeffnenParam>(&argumente)?;
                match (&p.url, p.wohin) {
                    (Some(url), None) => p.url = Some(adresse(url, &e.sperrliste)?),
                    (None, Some(_)) => {}
                    _ => return Err(Fehler::neu("parameter", "Entweder url oder wohin angeben.")),
                }
                ("oeffnen", json!(p), None)
            }
            "browser_lesen" => ("lesen", lesen_args(param::<LesenParam>(&argumente)?), None),
            "browser_text" => ("text", json!(param::<TabParam>(&argumente)?), None),
            "browser_screenshot" => ("screenshot", json!(param::<TabParam>(&argumente)?), None),
            "browser_scrollen" => ("scrollen", json!(param::<ScrollenParam>(&argumente)?), None),
            "browser_warten" => ("warten", json!(param::<WartenParam>(&argumente)?), None),
            "browser_groesse" => {
                let p = param::<GroesseParam>(&argumente)?;
                if !(200..=8000).contains(&p.breite) || !(200..=8000).contains(&p.hoehe) {
                    return Err(Fehler::neu(
                        "parameter",
                        "Breite und Höhe zwischen 200 und 8000.",
                    ));
                }
                ("groesse", json!(p), None)
            }
            "browser_pruefen" => {
                let p = param::<PruefenParam>(&argumente)?;
                let braucht_ref = matches!(
                    p.art,
                    PruefArt::Wert | PruefArt::Sichtbar | PruefArt::Angehakt
                );
                if braucht_ref && p.marke.is_none() {
                    return Err(Fehler::neu("parameter", "Für diese Prüfung ref angeben."));
                }
                ("pruefen", json!(p), None)
            }
            "browser_konsole" => ("konsole", json!(param::<KonsoleParam>(&argumente)?), None),
            "browser_netzwerk" => ("netzwerk", json!(param::<NetzwerkParam>(&argumente)?), None),
            "browser_klicken" => {
                let p = param::<KlickenParam>(&argumente)?;
                if p.marke.is_none() && (p.x.is_none() || p.y.is_none()) {
                    return Err(Fehler::neu("parameter", "ref oder x und y angeben."));
                }
                ("klicken", json!(p), None)
            }
            "browser_tippen" => {
                let p = param::<TippenParam>(&argumente)?;
                let text = p.text.clone();
                ("tippen", json!(p), Some(text))
            }
            "browser_auswaehlen" => (
                "auswaehlen",
                json!(param::<AuswaehlenParam>(&argumente)?),
                None,
            ),
            "browser_haken" => ("haken", json!(param::<HakenParam>(&argumente)?), None),
            "browser_taste" => ("taste", json!(param::<TasteParam>(&argumente)?), None),
            "browser_dialog" => ("dialog", json!(param::<DialogParam>(&argumente)?), None),
            "browser_js" => {
                let p = param::<JsParam>(&argumente)?;
                if !e.javascript {
                    return Err(Fehler::neu(
                        "javascript_aus",
                        "browser_js ist nicht freigegeben – im quiver-Fenster unter Tools → Browser „JavaScript ausführen“ einschalten.",
                    ));
                }
                ("js", json!(p), None)
            }
            sonst => {
                return Err(Fehler::neu(
                    "unbekannt",
                    format!("Unbekanntes Werkzeug „{sonst}“."),
                ))
            }
        };
        if let Value::Object(objekt) = &mut args {
            objekt.insert("regeln".into(), regeln);
        }
        let antwort = self.kanal.rufen(befehl, args).await?;
        if e.aufzeichnen {
            // Die Erweiterung darf den getippten Text berichtigen (ein
            // Datumsfeld bekommt "2026-03-14" statt "14.03.2026"); ins Skript
            // gehört der Wert, den das Feld wirklich hat.
            let getippt = antwort
                .get("text")
                .and_then(Value::as_str)
                .map(str::to_string)
                .or(getippt);
            if let Some(schritt) = aufzeichnung::schritt_aus(&antwort, getippt.as_deref()) {
                self.aufzeichnung
                    .lock()
                    .expect("Aufzeichnung")
                    .anhaengen(schritt);
            }
        }
        Ok(darstellen(befehl, &antwort))
    }

    async fn status(&self, e: &Einstellungen) -> Ergebnis {
        let schalter = |an: bool| if an { "an" } else { "aus" };
        let mut text = match self.kanal.rufen("hallo", json!({})).await {
            Ok(hallo) => format!(
                "Verbunden: Erweiterung {}{}",
                hallo.get("version").and_then(Value::as_str).unwrap_or("?"),
                if hallo.get("angehalten").and_then(Value::as_bool) == Some(true) {
                    " – ANGEHALTEN (der Mensch hat Stopp gedrückt)"
                } else {
                    ""
                }
            ),
            Err(f) => format!("Nicht verbunden: [{}] {}", f.code, f.text),
        };
        text.push_str(&format!(
            "\nBrowser: {}\nSchreiben: {} · JavaScript: {} · Mitschreiben: {}\nGesperrt: {}",
            crate::orte::anzeige_von(e.browser),
            schalter(e.schreiben),
            schalter(e.javascript),
            schalter(e.aufzeichnen),
            if e.sperrliste.is_empty() {
                "–".to_string()
            } else {
                e.sperrliste.join(", ")
            }
        ));
        antwort(text)
    }

    async fn stapel(&self, argumente: JsonObject, e: &Einstellungen) -> Ergebnis {
        let p = match param::<StapelParam>(&argumente) {
            Ok(p) => p,
            Err(f) => return fehlertext(&f),
        };
        if p.schritte.len() > 50 {
            return fehlertext(&Fehler::neu(
                "parameter",
                "Höchstens 50 Schritte je Stapel.",
            ));
        }
        let mut inhalt: Vec<ContentBlock> = Vec::new();
        for (i, schritt) in p.schritte.into_iter().enumerate() {
            if !schritt.werkzeug.starts_with("browser_")
                || matches!(
                    schritt.werkzeug.as_str(),
                    "browser_stapel" | "browser_skript_abspielen"
                )
            {
                inhalt.push(ContentBlock::text(format!(
                    "{}. {} – nicht im Stapel erlaubt; angehalten.",
                    i + 1,
                    schritt.werkzeug
                )));
                return mit_fehler(inhalt);
            }
            let ergebnis =
                Box::pin(self.aufrufen(&schritt.werkzeug, Some(schritt.argumente))).await;
            let fehler = ergebnis.is_error == Some(true);
            inhalt.push(ContentBlock::text(format!(
                "{}. {}:",
                i + 1,
                schritt.werkzeug
            )));
            inhalt.extend(ergebnis.content);
            if fehler {
                inhalt.push(ContentBlock::text("Angehalten nach diesem Fehler."));
                return mit_fehler(inhalt);
            }
        }
        let _ = e;
        CallToolResult::success(inhalt)
    }

    fn abschnitt(&self, argumente: JsonObject) -> Ergebnis {
        match param::<AbschnittParam>(&argumente) {
            Ok(p) if !p.name.trim().is_empty() => {
                let name = p.name.trim().to_string();
                self.aufzeichnung
                    .lock()
                    .expect("Aufzeichnung")
                    .anhaengen(Schritt::Abschnitt { name: name.clone() });
                antwort(format!("Abschnitt „{name}“ markiert – ab hier zählen die Schritte für browser_als_skript."))
            }
            Ok(_) => fehlertext(&Fehler::neu(
                "parameter",
                "Der Abschnitt braucht einen Namen.",
            )),
            Err(f) => fehlertext(&f),
        }
    }

    fn aufzeichnung_zeigen(&self, argumente: JsonObject) -> Ergebnis {
        let p = match param::<AufzeichnungParam>(&argumente) {
            Ok(p) => p,
            Err(f) => return fehlertext(&f),
        };
        let mut a = self.aufzeichnung.lock().expect("Aufzeichnung");
        if p.aktion == AufzeichnungAktion::Leeren {
            a.leeren();
            return antwort("Aufzeichnung geleert.");
        }
        let schritte = a.alle();
        if schritte.is_empty() {
            return antwort("Noch nichts aufgezeichnet.");
        }
        let mut text = format!("{} Schritte", schritte.len());
        if a.verloren() > 0 {
            text.push_str(&format!(" ({} ältere herausgefallen)", a.verloren()));
        }
        text.push_str(":\n");
        for (i, s) in schritte.iter().enumerate() {
            text.push_str(&format!("{:>3}. {}\n", i + 1, kurz(s)));
        }
        antwort(text)
    }

    fn als_skript(&self, argumente: JsonObject, speichern: Option<&std::path::Path>) -> Ergebnis {
        let p = match param::<SkriptParam>(&argumente) {
            Ok(p) => p,
            Err(f) => return fehlertext(&f),
        };
        let schritte = match self
            .aufzeichnung
            .lock()
            .expect("Aufzeichnung")
            .ab(p.ab_abschnitt.as_deref())
        {
            Ok(s) => s,
            Err(text) => return fehlertext(&Fehler::neu("abschnitt_fehlt", text)),
        };
        if schritte
            .iter()
            .all(|s| matches!(s, Schritt::Abschnitt { .. }))
        {
            return fehlertext(&Fehler::neu(
                "leer",
                "Es ist noch nichts aufgezeichnet (oder „Schritte mitschreiben“ ist aus).",
            ));
        }
        let format = match p.format {
            FormatParam::Playwright => Format::Playwright,
            FormatParam::Selenium => Format::Selenium,
        };
        let art = match p.art {
            ArtParam::Test => Art::Test,
            ArtParam::Skript => Art::Skript,
        };
        let ausgabe = skript::erzeugen(format, art, p.name.trim(), &schritte);
        let mut kopf = format!("{} ({} Schritte)", ausgabe.dateiname, schritte.len());
        if let Some(ordner) = speichern {
            if ordner.as_os_str().is_empty() {
                return fehlertext(&Fehler::neu(
                    "ordner_fehlt",
                    "Kein Ordner für Skripte – im quiver-Fenster unter Tools → Browser „Ordner für Skripte“ wählen. browser_als_skript liefert den Code auch ohne Ordner.",
                ));
            }
            let ziel = ordner.join(&ausgabe.dateiname);
            if let Err(f) =
                std::fs::create_dir_all(ordner).and_then(|_| std::fs::write(&ziel, &ausgabe.code))
            {
                return fehlertext(&Fehler::neu("datei", format!("{}: {f}", ziel.display())));
            }
            kopf = format!("Gespeichert: {}", ziel.display());
        }
        let mut text = kopf;
        for h in &ausgabe.hinweise {
            text.push_str(&format!("\nHinweis: {h}"));
        }
        if !ausgabe.parameter.is_empty() {
            let liste: Vec<String> = ausgabe.parameter.keys().map(|k| format!("--{k}")).collect();
            text.push_str(&format!("\nParameter: {}", liste.join(", ")));
        }
        text.push_str(&format!(
            "\n\n```{}\n{}```",
            if format == Format::Selenium {
                "python"
            } else if art == Art::Test {
                "ts"
            } else {
                "js"
            },
            ausgabe.code
        ));
        antwort(text)
    }

    async fn abspielen(&self, argumente: JsonObject) -> Ergebnis {
        let p = match param::<AbspielenParam>(&argumente) {
            Ok(p) => p,
            Err(f) => return fehlertext(&f),
        };
        let schritte = match self
            .aufzeichnung
            .lock()
            .expect("Aufzeichnung")
            .ab(p.ab_abschnitt.as_deref())
        {
            Ok(s) => s,
            Err(text) => return fehlertext(&Fehler::neu("abschnitt_fehlt", text)),
        };
        let e = self.einstellungen();
        let regeln = json!({ "sperrliste": e.sperrliste });
        let mut bericht = String::new();
        let mut ok = 0;
        let mut uebersprungen = 0;
        for (i, schritt) in schritte.iter().enumerate() {
            if matches!(schritt, Schritt::Abschnitt { .. }) {
                continue;
            }
            match self.schritt_abspielen(schritt, &regeln).await {
                Ok(()) => {
                    ok += 1;
                    bericht.push_str(&format!("✓ {:>3}. {}\n", i + 1, kurz(schritt)));
                }
                // Ein Geheimnis kennt der Server nicht: der Schritt fällt aus,
                // der Rest prüft trotzdem die Selektoren.
                Err(f) if f.code == "geheim" => {
                    uebersprungen += 1;
                    bericht.push_str(&format!(
                        "⚠ {:>3}. {} – übersprungen: {}\n",
                        i + 1,
                        kurz(schritt),
                        f.text
                    ));
                }
                Err(f) => {
                    bericht.push_str(&format!(
                        "✗ {:>3}. {} – [{}] {}\n",
                        i + 1,
                        kurz(schritt),
                        f.code,
                        f.text
                    ));
                    return mit_fehler(vec![ContentBlock::text(format!(
                        "Abgebrochen nach {ok} Schritten:\n{bericht}"
                    ))]);
                }
            }
        }
        if uebersprungen > 0 {
            return antwort(format!(
                "{ok} Schritte abgespielt, {uebersprungen} übersprungen:\n{bericht}"
            ));
        }
        antwort(format!("Alle {ok} Schritte abgespielt:\n{bericht}"))
    }

    async fn schritt_abspielen(&self, schritt: &Schritt, regeln: &Value) -> Result<(), Fehler> {
        let finden = |ziel: &aufzeichnung::Ziel| {
            let selektoren = serde_json::to_value(&ziel.selektoren).unwrap_or(Value::Null);
            let beschreibung = ziel.beschreibung();
            let regeln = regeln.clone();
            async move {
                let a = self
                    .kanal
                    .rufen(
                        "finden",
                        json!({ "selektoren": selektoren, "regeln": regeln }),
                    )
                    .await?;
                a.get("ref")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .ok_or_else(|| {
                        Fehler::neu("nicht_gefunden", format!("{beschreibung} nicht gefunden."))
                    })
            }
        };
        let mit = |mut args: Value| {
            if let Value::Object(o) = &mut args {
                o.insert("regeln".into(), regeln.clone());
            }
            args
        };
        let erfuellt = |a: Value, was: String| {
            if a.get("erfuellt").and_then(Value::as_bool) == Some(false) {
                Err(Fehler::neu("pruefung", format!("Nicht erfüllt: {was}")))
            } else {
                Ok(())
            }
        };
        match schritt {
            Schritt::Oeffnen { url } => self
                .kanal
                .rufen("oeffnen", mit(json!({ "url": url })))
                .await
                .map(|_| ()),
            Schritt::Klicken {
                ziel,
                anzahl,
                knopf,
            } => {
                let r = finden(ziel).await?;
                self.kanal
                    .rufen(
                        "klicken",
                        mit(json!({ "ref": r, "anzahl": anzahl, "knopf": knopf })),
                    )
                    .await
                    .map(|_| ())
            }
            Schritt::Fuellen {
                ziel,
                wert,
                ersetzen,
                absenden,
            } => {
                let text = match wert {
                    Wert::Text { text } => text.clone(),
                    Wert::Geheim { variable } => std::env::var(variable).map_err(|_| {
                        Fehler::neu(
                            "geheim",
                            format!("geheimer Wert {variable} ist hier nicht bekannt"),
                        )
                    })?,
                };
                let r = match ziel {
                    Some(z) => Some(finden(z).await?),
                    None => None,
                };
                self.kanal
                    .rufen("tippen", mit(json!({ "ref": r, "text": text, "ersetzen": ersetzen, "absenden": absenden })))
                    .await
                    .map(|_| ())
            }
            Schritt::Auswaehlen { ziel, werte } => {
                let r = finden(ziel).await?;
                self.kanal
                    .rufen("auswaehlen", mit(json!({ "ref": r, "werte": werte })))
                    .await
                    .map(|_| ())
            }
            Schritt::Haken { ziel, an } => {
                let r = finden(ziel).await?;
                self.kanal
                    .rufen("haken", mit(json!({ "ref": r, "an": an })))
                    .await
                    .map(|_| ())
            }
            Schritt::Taste { taste, wiederholen } => self
                .kanal
                .rufen(
                    "taste",
                    mit(json!({ "tasten": taste, "wiederholen": wiederholen })),
                )
                .await
                .map(|_| ()),
            Schritt::Pruefen { pruefung } => {
                let (art, erwartet, ziel) = match pruefung {
                    Pruefung::TextSichtbar { text } => ("text_sichtbar", text.clone(), None),
                    Pruefung::Url { enthaelt } => ("url", enthaelt.clone(), None),
                    Pruefung::Titel { enthaelt } => ("titel", enthaelt.clone(), None),
                    Pruefung::Wert { ziel, wert } => ("wert", wert.clone(), Some(ziel)),
                    Pruefung::Sichtbar { ziel } => ("sichtbar", String::new(), Some(ziel)),
                    Pruefung::Angehakt { ziel, an } => ("angehakt", an.to_string(), Some(ziel)),
                };
                let r = match ziel {
                    Some(z) => Some(finden(z).await?),
                    None => None,
                };
                let a = self
                    .kanal
                    .rufen(
                        "pruefen",
                        mit(json!({ "art": art, "erwartet": erwartet, "ref": r })),
                    )
                    .await?;
                erfuellt(a, kurz(schritt))
            }
            Schritt::Abschnitt { .. } => Ok(()),
        }
    }
}

/// Parameter lesen; ein Fehler nennt das Feld.
fn param<P: DeserializeOwned>(argumente: &JsonObject) -> Result<P, Fehler> {
    serde_json::from_value(Value::Object(argumente.clone()))
        .map_err(|f| Fehler::neu("parameter", format!("Parameter: {f}")))
}

fn lesen_args(p: LesenParam) -> Value {
    json!({
        "tab": p.tab,
        "filter": p.filter,
        "ref": p.marke,
        "tiefe": p.tiefe,
        "maxZeichen": p.max_zeichen,
        "nurSichtbar": p.nur_sichtbar,
    })
}

fn adresse(url: &str, sperrliste: &[String]) -> Result<String, Fehler> {
    let geprueft = crate::regeln::adresse_pruefen(url).map_err(|t| Fehler::neu("adresse", t))?;
    if crate::regeln::gesperrt(&geprueft, sperrliste) {
        return Err(Fehler::neu(
            "seite_gesperrt",
            "Diese Adresse steht auf der Sperrliste – dort tut quiver nichts.",
        ));
    }
    Ok(geprueft)
}

/// Ein Fehler als Antwort für den Agenten.
fn fehlertext(f: &Fehler) -> Ergebnis {
    mit_fehler(vec![ContentBlock::text(format!("[{}] {}", f.code, f.text))])
}

fn mit_fehler(inhalt: Vec<ContentBlock>) -> Ergebnis {
    CallToolResult::error(inhalt)
}

/// Die Antwort der Erweiterung lesbar machen.
fn darstellen(befehl: &str, a: &Value) -> Ergebnis {
    let s = |k: &str| a.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let seite = || {
        let titel = s("titel");
        let url = s("url");
        let mut zeile = if titel.is_empty() && url.is_empty() {
            String::new()
        } else {
            format!("\nSeite: {titel} – {url}")
        };
        if a.get("ohne_debugger").and_then(Value::as_bool) == Some(true) {
            zeile.push_str(
                "\nHinweis: ohne Debugger ausgeführt – eine andere Erweiterung (z. B. ein \
                 Passwortmanager) blendet sich in die Seite ein. Eingaben kamen per Skript; \
                 prüfen, ob die Seite sie angenommen hat.",
            );
        }
        zeile
    };
    let ziel = |a: &Value| {
        a.get("ziel")
            .filter(|z| !z.is_null())
            .and_then(|z| serde_json::from_value::<aufzeichnung::Ziel>(z.clone()).ok())
            .map(|z| z.beschreibung())
            .unwrap_or_else(|| "die Stelle".into())
    };
    let tab = a
        .get("tab")
        .and_then(Value::as_u64)
        .map(|t| format!(" (Tab {t})"))
        .unwrap_or_default();
    match befehl {
        "screenshot" => {
            let daten = s("daten");
            CallToolResult::success(vec![
                ContentBlock::image(daten, s("mime")),
                ContentBlock::text(format!(
                    "Screenshot {}×{}{tab}{}\nx/y für browser_klicken beziehen sich auf dieses Bild.",
                    a.get("breite").and_then(Value::as_u64).unwrap_or(0),
                    a.get("hoehe").and_then(Value::as_u64).unwrap_or(0),
                    seite()
                )),
            ])
        }
        "lesen" | "text" => antwort(format!(
            "{}{tab}\n{}\n\n{}",
            s("titel"),
            s("url"),
            s("text")
        )),
        "tabs" => {
            let mut text = String::from("Tabs der Gruppe „quiver“:");
            let tabs = a
                .get("tabs")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            if tabs.is_empty() {
                text.push_str("\n(keine – browser_tab_neu oder browser_oeffnen legt einen an)");
            }
            for t in tabs {
                text.push_str(&format!(
                    "\n- {}{}: {} – {}",
                    t.get("id").and_then(Value::as_u64).unwrap_or(0),
                    if t.get("letzter").and_then(Value::as_bool) == Some(true) {
                        " (zuletzt)"
                    } else {
                        ""
                    },
                    t.get("titel").and_then(Value::as_str).unwrap_or(""),
                    t.get("url").and_then(Value::as_str).unwrap_or("")
                ));
            }
            antwort(text)
        }
        "klicken" => antwort(format!("Geklickt: {}{tab}{}", ziel(a), seite())),
        "tippen" => antwort(format!("Getippt in {}{tab}{}", ziel(a), seite())),
        "auswaehlen" => antwort(format!(
            "Gewählt: {}{tab}",
            a.get("gewaehlt").cloned().unwrap_or(Value::Null)
        )),
        "haken" => antwort(format!(
            "{}{tab}",
            if a.get("an").and_then(Value::as_bool) == Some(true) {
                "Angehakt"
            } else {
                "Nicht angehakt"
            }
        )),
        "pruefen" => {
            let erfuellt = a.get("erfuellt").and_then(Value::as_bool) == Some(true);
            let ist = a
                .get("ist")
                .filter(|w| !w.is_null())
                .map(|w| format!(" (ist: {w})"))
                .unwrap_or_default();
            let text = format!(
                "Prüfung {}{ist}",
                if erfuellt {
                    "erfüllt"
                } else {
                    "NICHT erfüllt"
                }
            );
            if erfuellt {
                antwort(text)
            } else {
                mit_fehler(vec![ContentBlock::text(text)])
            }
        }
        "warten" => antwort(
            if a.get("erfuellt").and_then(Value::as_bool) == Some(false) {
                "Nicht eingetreten (Frist abgelaufen).".to_string()
            } else {
                format!("Fertig gewartet.{}", seite())
            },
        ),
        "js" => antwort(format!(
            "Ergebnis: {}",
            a.get("wert").cloned().unwrap_or(Value::Null)
        )),
        "konsole" | "netzwerk" => {
            let schluessel = if befehl == "konsole" {
                "eintraege"
            } else {
                "anfragen"
            };
            let liste = a
                .get(schluessel)
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let mut text = format!("{} Einträge", liste.len());
            for e in liste {
                text.push('\n');
                text.push_str(&quiver_tools_kern::kuerzen(&e.to_string(), 500).0);
            }
            antwort(text)
        }
        _ => antwort(format!("Erledigt{tab}.{}", seite())),
    }
}

/// Ein Schritt in einer Zeile.
fn kurz(s: &Schritt) -> String {
    match s {
        Schritt::Oeffnen { url } => format!("öffnen {url}"),
        Schritt::Klicken { ziel, .. } => format!("klicken {}", ziel.beschreibung()),
        Schritt::Fuellen { ziel, wert, .. } => format!(
            "tippen in {}: {}",
            ziel.as_ref()
                .map(|z| z.beschreibung())
                .unwrap_or_else(|| "Fokus".into()),
            match wert {
                Wert::Text { text } => format!("„{text}“"),
                Wert::Geheim { variable } => format!("${variable}"),
            }
        ),
        Schritt::Auswaehlen { ziel, werte } => {
            format!("auswählen in {}: {}", ziel.beschreibung(), werte.join(", "))
        }
        Schritt::Haken { ziel, an } => format!(
            "{} {}",
            if *an { "anhaken" } else { "abhaken" },
            ziel.beschreibung()
        ),
        Schritt::Taste { taste, .. } => format!("Taste {taste}"),
        Schritt::Pruefen { pruefung } => format!(
            "prüfen {}",
            serde_json::to_string(pruefung).unwrap_or_default()
        ),
        Schritt::Abschnitt { name } => format!("— {name} —"),
    }
}

impl ServerHandler for BrowserServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(quiver_tools_kern::mcp::server_info(&self.zugang))
            .with_instructions(
                "Steuert den Browser des Nutzers sichtbar, nur in der Tab-Gruppe „quiver“. \
                 Ablauf: browser_oeffnen → browser_lesen (filter=bedienbar) → mit den Marken (ref) \
                 klicken/tippen; bei Unklarheit browser_screenshot. Marken gelten nur bis zur \
                 nächsten Änderung der Seite: bei [ref_veraltet] neu lesen, bei [domain_gewechselt] \
                 erst lesen, bei [angehalten] aufhören und den Nutzer fragen. Jede Aktion wird im \
                 Speicher mitgeschrieben: bittet der Nutzer um einen Test oder ein Skript, mit \
                 browser_abschnitt den Anfang markieren, mit browser_pruefen Erwartungen setzen und \
                 am Ende browser_als_skript (playwright oder selenium) aufrufen. Passwörter nie \
                 selbst ausdenken – sie kommen im Skript aus Umgebungsvariablen."
                    .to_string(),
            )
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
        Ok(CallToolResponse::from(
            self.aufrufen(request.name.as_ref(), request.arguments)
                .await,
        ))
    }
}
