// SPDX-License-Identifier: GPL-3.0-or-later
//
// Portierung von Blender Lab `blender_mcp` (Blender Authors), GPL-3.0-or-later.

//! Der MCP-Server: die Blender-Werkzeuge über stdio.
//!
//! Der Verteiler liest seine Parameter über die Tabelle aus
//! [`crate::werkzeuge`] – dieselbe Tabelle, aus der `tools/list` das Schema
//! baut. Damit kann kein Name im Schema stehen, den der Code nicht kennt.
//!
//! Drei Regeln stehen **vor** jedem Zugriff:
//!
//! | Regel | Wirkung |
//! |---|---|
//! | `execute_code` (Standard **an**) | ist er aus, fehlen `execute_blender_code` und `execute_blender_code_for_cli` in der Liste und antworten mit einem Hinweis – **ohne** Anfrage |
//! | nur der eingestellte Host | verbunden wird ausschließlich dorthin; ist er nicht der eigene Rechner, warnt `blender_status` |
//! | Größen- und Zeitgrenzen | 64 MiB je Antwort, 300 s zum Add-on, 120 s für `blender --background`, 2 s für die Frage nach dem Programm |
//!
//! Die Netz- und Prozessarbeit läuft über `spawn_blocking`: ein Aufruf darf den
//! Antwortweg von MCP nicht anhalten, und ein Screenshot kann Sekunden dauern.

use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;

use quiver_tools_kern::mcp::{profile_antwort, profile_tool};
use quiver_tools_kern::{antwort, Profil, Zugang};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, JsonObject,
    ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData as McpError, RoleServer, ServerHandler};
use serde_json::{Map, Value};

use crate::addon::{self, Antwort, Ziel, KURZE_FRIST};
use crate::cli;
use crate::doku;
use crate::fehler::{AddonFehler, Fehler};
use crate::finden::{self, Fund};
use crate::toolcode;
use crate::werkzeug::{self, AUSFUEHREN, TITEL};
use crate::werkzeuge::{self, Aufruf, Definition};

/// Was ein Werkzeug zurückgibt.
type Ergebnis = Result<CallToolResult, McpError>;

/// Der Blender-Server.
pub struct BlenderServer {
    /// Der Zugang des Kerns (Felder `mcp_host`, `mcp_port`, `path`,
    /// `execute_code`).
    zugang: Zugang,
    /// Wohin gesprochen wird; im Test ein Mock-Add-on.
    ziel: Ziel,
    /// Das Feld `path` (`BLENDER_PATH`), wenn gesetzt.
    einstellung: Option<String>,
    /// Ein fest vorgegebenes Programm (Tests und Sonderfälle).
    fest: Option<Fund>,
    /// Das einmal gefundene Programm: das laufende Blender wird je Prozess nur
    /// einmal gefragt.
    gefunden: OnceLock<Option<Fund>>,
    /// Ist Python-Code freigegeben (`BLENDER_EXECUTE_CODE`)?
    ausfuehren: bool,
}

impl BlenderServer {
    /// Der Normalfall: alles aus der Umgebung.
    pub fn neu(zugang: Zugang) -> Self {
        let profil = zugang.profil().unwrap_or_else(|_| Profil::leer());
        BlenderServer {
            ziel: Ziel::aus_profil(&profil),
            einstellung: werkzeug::blender_pfad(&profil).map(str::to_string),
            fest: None,
            gefunden: OnceLock::new(),
            ausfuehren: werkzeug::ausfuehren_erlaubt(&profil),
            zugang,
        }
    }

    /// Feste Teile (Tests und Sonderfälle), ohne Prozessumgebung.
    pub fn mit(zugang: Zugang, ziel: Ziel, programm: Fund, ausfuehren: bool) -> Self {
        BlenderServer {
            zugang,
            ziel,
            einstellung: None,
            fest: Some(programm),
            gefunden: OnceLock::new(),
            ausfuehren,
        }
    }

    /// Alle Werkzeuge, wie `tools/list` sie meldet.
    pub fn werkzeuge(&self) -> Vec<Tool> {
        let mut alle: Vec<Tool> = werkzeuge::DEFINITIONEN
            .iter()
            .filter(|definition| werkzeuge::sichtbar(definition.name, self.ausfuehren))
            .map(werkzeuge::als_tool)
            .collect();
        // `blender_profile` kommt aus dem Kern: bei jedem Tool dasselbe lesende
        // Werkzeug.
        alle.push(profile_tool(&self.zugang));
        alle
    }

    /// Ein Werkzeug aufrufen. Auch der Weg, den die Tests nehmen.
    pub async fn aufrufen(&self, name: &str, roh: Option<JsonObject>) -> Ergebnis {
        let aufruf = Aufruf::neu(name, roh)?;
        let Some(definition) = werkzeuge::definition(name) else {
            return match name {
                "blender_profile" => profile_antwort(&self.zugang),
                sonst => Err(McpError::invalid_params(
                    format!("Unbekanntes Werkzeug „{sonst}“."),
                    None,
                )),
            };
        };

        // Der Schalter blendet die beiden Werkzeuge aus der Liste aus; ein
        // Aufruf darauf bekommt den Hinweis statt einer Anfrage.
        if werkzeuge::AUSFUEHREN_WERKZEUGE.contains(&name) && !self.ausfuehren {
            return Ok(antwort(ausgeblendet(name)));
        }

        match name {
            "blender_status" => Ok(antwort(self.status_text())),
            "execute_blender_code" => self.execute(&aufruf).await,
            "execute_blender_code_for_cli" => self.execute_cli(&aufruf).await,
            "search_api_docs" | "search_manual_docs" | "get_python_api_docs" => {
                self.doku(name, &aufruf)
            }
            "get_screenshot_of_area_as_image" | "get_screenshot_of_window_as_image" => {
                self.screenshot(definition, &aufruf).await
            }
            _ if name.ends_with("_for_cli") => self.skript_for_cli(definition, &aufruf).await,
            // Ohne Parameter ist der Aufruf `main(None)`, mit Parametern
            // `main(Params(...))` – entschieden an der Tabelle, nicht an einer
            // zweiten Liste von Namen.
            _ if definition.parameter.is_empty() => self.skript_ohne_parameter(definition).await,
            _ => self.skript_mit_parametern(definition, &aufruf).await,
        }
    }

    /// `blender_status`: antwortet das Add-on, wo liegt Blender, ist der Host
    /// der eigene Rechner?
    fn status_text(&self) -> String {
        let mut text = format!(
            "Blender MCP add-on at {} – {}. Python code is {}.\n",
            self.ziel.als_text(),
            if self.ziel.ist_loopback() {
                "this machine"
            } else {
                "another machine"
            },
            if self.ausfuehren {
                "enabled"
            } else {
                "switched off"
            }
        );

        let abfrage = "import bpy\n\
                       result = {\"version\": bpy.app.version_string, \"filepath\": bpy.data.filepath, \
                       \"is_dirty\": bpy.data.is_dirty}\n";
        match addon::senden_mit(&self.ziel, abfrage, true, KURZE_FRIST) {
            Ok(antwort) if antwort.ist_ok() => {
                let ergebnis = antwort.ergebnis().ok();
                let version = ergebnis
                    .and_then(|ergebnis| ergebnis.get("version"))
                    .and_then(Value::as_str)
                    .unwrap_or("unknown");
                text.push_str(&format!("Connected: Blender {version}.\n"));
                let datei = ergebnis
                    .and_then(|ergebnis| ergebnis.get("filepath"))
                    .and_then(Value::as_str)
                    .filter(|datei| !datei.is_empty());
                match datei {
                    Some(datei) => text.push_str(&format!("Open file: {datei}")),
                    None => text.push_str("No file open"),
                }
                let schmutzig = ergebnis
                    .and_then(|ergebnis| ergebnis.get("is_dirty"))
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if schmutzig {
                    text.push_str(" (unsaved changes)");
                }
                text.push('\n');
            }
            Ok(antwort) => text.push_str(&format!(
                "The add-on answered with an error: {}\n",
                antwort.meldung_oder_standard()
            )),
            Err(fehler) => text.push_str(&format!("Not connected. {fehler}\n")),
        }

        match self.programm() {
            Some(fund) if fund.pfad.is_file() => text.push_str(&format!(
                "Blender program for _for_cli: {} (found via {})\n",
                fund.pfad.display(),
                fund.weg.als_text()
            )),
            _ => text.push_str(&format!(
                "Blender program for _for_cli: not found. Looked at {}. Set the `path` field \
                 (BLENDER_PATH) to the Blender executable.\n",
                finden::WEGE
            )),
        }
        if !self.ausfuehren {
            text.push_str(&format!(
                "`execute_blender_code` and `execute_blender_code_for_cli` are hidden. Switch on \
                 `execute_code` ({AUSFUEHREN}) in the quiver window to use them.\n"
            ));
        }
        if let Some(warnung) = werkzeug::warnung_fremder_host(&self.ziel) {
            text.push_str(&warnung);
            text.push('\n');
        }
        text.push_str(&format!(
            "Add-on and instructions: {}",
            werkzeug::ADDON_SEITE
        ));
        text
    }

    /// Das Blender-Programm: das Feld `path`, das laufende Blender, der
    /// Suchpfad, die üblichen Orte – in dieser Reihenfolge.
    ///
    /// Gefragt wird einmal je Prozess: die Antwort gilt bis zum Ende.
    fn programm(&self) -> Option<&Fund> {
        if let Some(fest) = &self.fest {
            return Some(fest);
        }
        self.gefunden
            .get_or_init(|| {
                let umgebung = finden::Umgebung::aus_prozess();
                finden::finden(&umgebung, self.einstellung.as_deref(), || {
                    finden::laufendes_blender(&self.ziel)
                })
            })
            .as_ref()
    }

    /// Der Pfad, mit dem die `_for_cli`-Werkzeuge arbeiten; ohne Fund der
    /// blosse Name, damit die Meldung ihn nennen kann.
    fn programm_pfad(&self) -> PathBuf {
        self.programm()
            .map(|fund| fund.pfad.clone())
            .unwrap_or_else(|| PathBuf::from(finden::NAME))
    }

    /// `execute_blender_code`: beliebiger Python-Code im verbundenen Blender.
    async fn execute(&self, aufruf: &Aufruf) -> Ergebnis {
        let code = aufruf.text("code")?;
        let ziel = self.ziel.clone();
        let antwort = tokio::task::spawn_blocking(move || addon::senden(&ziel, &code, false))
            .await
            .map_err(blockierfehler)??;
        Ok(json_antwort(&antwort))
    }

    /// `execute_blender_code_for_cli`: derselbe Code in einem
    /// Hintergrund-Blender.
    async fn execute_cli(&self, aufruf: &Aufruf) -> Ergebnis {
        let blend_file = aufruf.text("blend_file")?;
        let code = aufruf.text("code")?;
        let programm = self.programm_pfad();
        self.mit_blend(&blend_file, move |pfad| {
            Ok(cli::ausfuehren(&programm, pfad, &code, frist_cli())?)
        })
        .await
    }

    /// Ein Tool-Skript ohne Parameter im verbundenen Blender.
    async fn skript_ohne_parameter(&self, definition: &Definition) -> Ergebnis {
        let skript = skript(definition, None)?;
        self.send_skript(&skript).await
    }

    /// Ein Tool-Skript mit Parametern im verbundenen Blender.
    async fn skript_mit_parametern(&self, definition: &Definition, aufruf: &Aufruf) -> Ergebnis {
        let werte = aufruf.werte_fuer(definition)?;
        let skript = skript(definition, Some(&werte))?;
        self.send_skript(&skript).await
    }

    /// Ein `_for_cli`-Skript in einem Hintergrund-Blender.
    async fn skript_for_cli(&self, definition: &Definition, aufruf: &Aufruf) -> Ergebnis {
        let blend_file = aufruf.text("blend_file")?;
        let werte = aufruf.werte_fuer(definition)?;
        let skript = skript(definition, Some(&werte))?;
        let programm = self.programm_pfad();
        self.mit_blend(&blend_file, move |pfad| {
            Ok(cli::ausfuehren(&programm, pfad, &skript, frist_cli())?)
        })
        .await
    }

    /// Ein Bild-Werkzeug: das Add-on liefert PNG als Base64.
    async fn screenshot(&self, definition: &Definition, aufruf: &Aufruf) -> Ergebnis {
        let werte = aufruf.werte_fuer(definition)?;
        let skript = skript(definition, Some(&werte))?;
        let ziel = self.ziel.clone();
        let antwort = tokio::task::spawn_blocking(move || addon::senden(&ziel, &skript, true))
            .await
            .map_err(blockierfehler)??;
        antwort.pruefe_ok().map_err(mcp_fehler)?;
        let ergebnis = antwort.ergebnis().map_err(mcp_fehler)?;
        if ergebnis.get("status").and_then(Value::as_str) != Some("ok") {
            let meldung = ergebnis
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("Unknown error");
            return Err(McpError::internal_error(meldung.to_string(), None));
        }
        let bild = ergebnis
            .get("image_base64")
            .and_then(Value::as_str)
            .ok_or_else(|| McpError::internal_error("The add-on sent no image.", None))?;
        if !ist_base64(bild) {
            return Err(McpError::internal_error(
                "The add-on sent an image that is not base64.",
                None,
            ));
        }
        Ok(CallToolResult::success(vec![ContentBlock::image(
            bild,
            "image/png",
        )]))
    }

    /// Die beiden Suchwerkzeuge und die API-Dokumentation.
    fn doku(&self, name: &str, aufruf: &Aufruf) -> Ergebnis {
        let wert = match name {
            "get_python_api_docs" => doku::api::dokumentation(&aufruf.text("identifier")?),
            _ => {
                let scope = if name == "search_api_docs" {
                    "api"
                } else {
                    "manual"
                };
                doku::suche::suchen(
                    &aufruf.text("query")?,
                    scope,
                    aufruf.ganz("max_results")?,
                    aufruf.ganz("context")?,
                    aufruf.ganz_oder_nichts("index")?,
                )
            }
        }
        .map_err(|fehler| McpError::invalid_params(fehler.to_string(), None))?;
        Ok(wert_antwort(wert))
    }

    /// Ein Tool-Skript senden und die Antwort des Add-ons als JSON liefern.
    async fn send_skript(&self, skript: &str) -> Ergebnis {
        let ziel = self.ziel.clone();
        let skript = skript.to_string();
        let antwort = tokio::task::spawn_blocking(move || addon::senden(&ziel, &skript, true))
            .await
            .map_err(blockierfehler)??;
        Ok(json_antwort(&antwort))
    }

    /// Den Code mit einer `.blend`-Datei ausführen, die den Stand des laufenden
    /// Blender hat (`synced_blend_for_cli`), in einem Hintergrund-Blender.
    async fn mit_blend<F>(&self, blend_file: &str, arbeit: F) -> Ergebnis
    where
        F: FnOnce(&str) -> Result<Map<String, Value>, Fehler> + Send + 'static,
    {
        let ziel = self.ziel.clone();
        let blend_file = blend_file.to_string();
        let ergebnis = tokio::task::spawn_blocking(move || {
            cli::mit_synchronem_blend(&ziel, &blend_file, arbeit)
        })
        .await
        .map_err(blockierfehler)??;
        Ok(wert_antwort(Value::Object(ergebnis)))
    }
}

/// Das fertige Tool-Skript oder ein Fehler, der auf einen Baufehler deutet.
fn skript(
    definition: &Definition,
    werte: Option<&[(&'static str, crate::python::Wert)]>,
) -> Result<String, McpError> {
    toolcode::skript(definition.name, werte).ok_or_else(|| {
        McpError::internal_error(
            format!("No tool code bundled for `{}`.", definition.name),
            None,
        )
    })
}

/// Ein Fehler aus dem blockierenden Teil.
fn blockierfehler(fehler: tokio::task::JoinError) -> McpError {
    McpError::internal_error(fehler.to_string(), None)
}

/// Ein Fehler aus dem Protokoll als MCP-Fehler.
fn mcp_fehler<E: std::fmt::Display>(fehler: E) -> McpError {
    McpError::internal_error(fehler.to_string(), None)
}

/// Wie lange ein Hintergrund-Blender höchstens laufen darf.
fn frist_cli() -> Duration {
    Duration::from_secs_f64(cli::FRIST_SEKUNDEN)
}

/// Die Antwort des Add-ons als JSON-Text.
fn json_antwort(antwort: &Antwort) -> CallToolResult {
    wert_antwort(antwort.als_wert())
}

/// Ein JSON-Wert als Textinhalt.
///
/// Die Vorlage liefert ein `dict`; MCP-Clients lesen es als JSON. Hier steht es
/// als Text, damit jeder Client dasselbe sieht – eckige Klammern und
/// Anführungszeichen inklusive.
fn wert_antwort(wert: Value) -> CallToolResult {
    let text = serde_json::to_string_pretty(&wert)
        .unwrap_or_else(|fehler| format!("{{\"error\": \"{fehler}\"}}"));
    CallToolResult::success(vec![ContentBlock::text(text)])
}

/// Ist *text* Base64? Prüft nur die Zeichen, nicht die Auffüllung.
fn ist_base64(text: &str) -> bool {
    !text.is_empty()
        && text.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || byte == b'+' || byte == b'/' || byte == b'='
        })
}

/// Der Hinweis, wenn `execute_blender_code` ausgeblendet ist.
fn ausgeblendet(name: &str) -> String {
    format!(
        "„{name}“ ist ausgeblendet. Mit diesem Werkzeug läuft beliebiger Python-Code in Blender; \
         bitte im quiver-Fenster unter Tools → {TITEL} das Feld „Python-Code ausführen“ \
         ({AUSFUEHREN}) einschalten. Ohne diesen Schalter geht keine Anfrage hinaus."
    )
}

/// Die Instruktionen aus `data/prompts.yml` (`initial_instructions`).
///
/// Der Block ist ein YAML-`|`-Text. Gelesen wird er ohne YAML-Bibliothek: die
/// Datei hat genau diesen einen Schlüssel, und ein Fehler hier wäre ein
/// Baufehler.
pub fn instruktionen() -> String {
    const PROMPTS: &str = include_str!("../data/prompts.yml");
    let mut zeilen = PROMPTS.lines();
    let mut gefunden = false;
    for zeile in zeilen.by_ref() {
        if zeile.trim_end() == "initial_instructions: |" {
            gefunden = true;
            break;
        }
    }
    if !gefunden {
        return String::new();
    }
    let mut text: Vec<&str> = Vec::new();
    for zeile in zeilen {
        if zeile.trim().is_empty() {
            text.push("");
            continue;
        }
        text.push(zeile.strip_prefix("  ").unwrap_or(zeile));
    }
    while text.last() == Some(&"") {
        text.pop();
    }
    text.join("\n")
}

impl ServerHandler for BlenderServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(quiver_tools_kern::mcp::server_info(&self.zugang))
            .with_instructions(instruktionen())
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

/// Ein Fehler des Add-ons, der bis hierher durchgereicht wird.
impl From<AddonFehler> for McpError {
    fn from(fehler: AddonFehler) -> Self {
        McpError::internal_error(fehler.to_string(), None)
    }
}

/// Jeder Fehler dieses Werkzeugs als MCP-Fehler.
impl From<Fehler> for McpError {
    fn from(fehler: Fehler) -> Self {
        McpError::internal_error(fehler.to_string(), None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn die_instruktionen_kommen_aus_den_prompts() {
        let text = instruktionen();
        assert!(
            text.starts_with("You have access to Blender tools"),
            "{}",
            &text[..40.min(text.len())]
        );
        assert!(text.contains("Bundled Manuals"), "{text}");
        assert!(text.contains("data/api/"), "{text}");
        assert!(!text.contains("initial_instructions"), "{text}");
        assert!(!text.ends_with('\n'), "{text}");
    }

    #[test]
    fn der_hinweis_nennt_feld_und_ort() {
        let text = ausgeblendet("execute_blender_code");
        assert!(text.contains("execute_blender_code"), "{text}");
        assert!(text.contains("Python-Code ausführen"), "{text}");
        assert!(text.contains(AUSFUEHREN), "{text}");
        assert!(text.contains(TITEL), "{text}");
    }

    #[test]
    fn base64_wird_geprueft() {
        assert!(ist_base64("iVBORw0KGgo="));
        assert!(ist_base64("AAAA+/=="));
        assert!(!ist_base64(""));
        assert!(!ist_base64("kein bild"));
        assert!(!ist_base64("mit\nzeilen"));
    }
}
