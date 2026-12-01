// SPDX-License-Identifier: GPL-3.0-or-later
//
// Portierung von Blender Lab `blender_mcp` (Blender Authors), GPL-3.0-or-later.

//! Die Werkzeuge des Originals – Namen, Titel, Kennzeichnung und Parameter.
//!
//! Diese Tabelle ist die **eine** Quelle für `tools/list` und für den
//! Verteiler: das JSON-Schema wird aus ihr gebaut, und die Werte eines Aufrufs
//! werden über dieselben Einträge gelesen. Ein Parameter, der im Schema steht,
//! kann darum nicht im Code fehlen (und umgekehrt) – der Vertragstest
//! `tests/vertrag.rs` vergleicht die Liste zusätzlich mit dem Abzug aus der
//! Vorlage (`tests/original_werkzeuge.json`).
//!
//! Gegenüber dem Original kommen drei Dinge hinzu, die kein Werkzeug des
//! Originals verändert:
//!
//! | Werkzeug | Warum |
//! |---|---|
//! | `blender_status` | sagt, ob das Add-on antwortet, wo es liegt und ob der Host der eigene Rechner ist |
//! | `blender_profile` | kommt aus dem Kern und zeigt die Felder ohne Geheimnisse |
//! | der Schalter `BLENDER_EXECUTE_CODE` | blendet `execute_blender_code` und `execute_blender_code_for_cli` aus (ADR 0015) |

use rmcp::model::{JsonObject, Tool, ToolAnnotations};
use serde_json::{Map, Value};

/// Ist das Werkzeug lesend oder verändernd?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Art {
    Lesend,
    Veraendernd,
}

/// Die Art eines Parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParameterArt {
    Text,
    Ganz,
    Wahr,
    /// Feste Auswahl aus Zeichenketten.
    Auswahl(&'static [&'static str]),
    /// Eine ganze Zahl oder nichts.
    GanzOderNichts,
}

/// Ein Parameter eines Werkzeugs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Parameter {
    pub name: &'static str,
    pub art: ParameterArt,
    pub pflicht: bool,
    /// Steht der Wert im Tool-Skript (`Params(...)`)?
    ///
    /// `blend_file` ist **nein**: es sagt, welche Datei der Hintergrund-Blender
    /// öffnet, und taucht im Python-`Params` der Vorlage nicht auf.
    pub an_skript: bool,
}

const fn text(name: &'static str) -> Parameter {
    Parameter {
        name,
        art: ParameterArt::Text,
        pflicht: true,
        an_skript: true,
    }
}

/// Ein Pflichttext, der nur dem Werkzeug gilt (nicht dem Tool-Skript).
const fn nur_argument(name: &'static str) -> Parameter {
    Parameter {
        name,
        art: ParameterArt::Text,
        pflicht: true,
        an_skript: false,
    }
}

const fn zahl(name: &'static str) -> Parameter {
    Parameter {
        name,
        art: ParameterArt::Ganz,
        pflicht: false,
        an_skript: true,
    }
}

const fn nichts(name: &'static str) -> Parameter {
    Parameter {
        name,
        art: ParameterArt::GanzOderNichts,
        pflicht: false,
        an_skript: true,
    }
}

const fn schalter(name: &'static str) -> Parameter {
    Parameter {
        name,
        art: ParameterArt::Wahr,
        pflicht: false,
        an_skript: true,
    }
}

const fn auswahl(name: &'static str, werte: &'static [&'static str]) -> Parameter {
    Parameter {
        name,
        art: ParameterArt::Auswahl(werte),
        pflicht: true,
        an_skript: true,
    }
}

/// Die Flächen, die das Add-on aufnehmen kann (`AreaUIType` der Vorlage).
pub const AREA_UI_TYPES: &[&str] = &[
    "VIEW_3D",
    "IMAGE_EDITOR",
    "UV",
    "ShaderNodeTree",
    "CompositorNodeTree",
    "GeometryNodeTree",
    "TextureNodeTree",
    "SEQUENCE_EDITOR",
    "CLIP_EDITOR",
    "DOPESHEET_EDITOR",
    "GRAPH_EDITOR",
    "NLA_EDITOR",
    "TEXT_EDITOR",
    "CONSOLE",
    "INFO",
    "TOPBAR",
    "STATUSBAR",
    "OUTLINER",
    "PROPERTIES",
    "FILE_BROWSER",
    "SPREADSHEET",
    "PREFERENCES",
];

const BLEND_DATEI: &[Parameter] = &[nur_argument("blend_file")];
const NUR_NAME: &[Parameter] = &[text("name")];

/// Ein Werkzeug, wie es in der Liste steht.
#[derive(Debug, Clone, Copy)]
pub struct Definition {
    pub name: &'static str,
    /// Anzeigename in der Werkzeugliste (`annotations.title`).
    pub titel: &'static str,
    pub art: Art,
    pub parameter: &'static [Parameter],
}

/// Welche Werkzeuge der Schalter `execute_code` ausblendet.
pub const AUSFUEHREN_WERKZEUGE: &[&str] = &["execute_blender_code", "execute_blender_code_for_cli"];

/// Die Werkzeuge des Originals in seiner Reihenfolge, davor `blender_status`.
pub const DEFINITIONEN: &[Definition] = &[
    Definition {
        name: "blender_status",
        titel: "Status",
        art: Art::Lesend,
        parameter: &[],
    },
    Definition {
        name: "execute_blender_code",
        titel: "Execute Python Code",
        art: Art::Veraendernd,
        parameter: &[text("code")],
    },
    Definition {
        name: "execute_blender_code_for_cli",
        titel: "Execute Python Code for Command-Line",
        art: Art::Veraendernd,
        parameter: &[text("blend_file"), text("code")],
    },
    Definition {
        name: "get_blendfile_summary_datablocks",
        titel: "Get Blend-File Data-blocks Summary",
        art: Art::Lesend,
        parameter: &[],
    },
    Definition {
        name: "get_blendfile_summary_datablocks_for_cli",
        titel: "Get Blend-File Data-blocks Summary for Command-Line",
        art: Art::Lesend,
        parameter: BLEND_DATEI,
    },
    Definition {
        name: "get_blendfile_summary_missing_files",
        titel: "Get Blend-File Missing Files Summary",
        art: Art::Lesend,
        parameter: &[],
    },
    Definition {
        name: "get_blendfile_summary_missing_files_for_cli",
        titel: "Get Blend-File Missing Files Summary for Command-Line",
        art: Art::Lesend,
        parameter: BLEND_DATEI,
    },
    Definition {
        name: "get_blendfile_summary_of_linked_libraries",
        titel: "Get Blend-File Linked Library Summary",
        art: Art::Lesend,
        parameter: &[],
    },
    Definition {
        name: "get_blendfile_summary_of_linked_libraries_for_cli",
        titel: "Get Blend-File Linked Library Summary for Command-Line",
        art: Art::Lesend,
        parameter: BLEND_DATEI,
    },
    Definition {
        name: "get_blendfile_summary_path_info",
        titel: "Get Blend-File Path Info Summary",
        art: Art::Lesend,
        parameter: &[],
    },
    Definition {
        name: "get_blendfile_summary_path_info_for_cli",
        titel: "Get Blend-File Path Info Summary for Command-Line",
        art: Art::Lesend,
        parameter: BLEND_DATEI,
    },
    Definition {
        name: "get_blendfile_summary_usage_guess",
        titel: "Get Blend-File Usage Summary",
        art: Art::Lesend,
        parameter: &[],
    },
    Definition {
        name: "get_blendfile_summary_usage_guess_for_cli",
        titel: "Get Blend-File Usage Summary for Command-Line",
        art: Art::Lesend,
        parameter: BLEND_DATEI,
    },
    Definition {
        name: "get_object_detail_summary",
        titel: "Get Object Detail Summary",
        art: Art::Lesend,
        parameter: NUR_NAME,
    },
    Definition {
        name: "get_objects_summary",
        titel: "Get Objects Summary",
        art: Art::Lesend,
        parameter: &[],
    },
    Definition {
        name: "get_python_api_docs",
        titel: "Get Python API Docs",
        art: Art::Lesend,
        parameter: &[text("identifier")],
    },
    Definition {
        name: "get_screenshot_of_area_as_image",
        titel: "Get Area Screenshot",
        art: Art::Lesend,
        parameter: &[
            auswahl("area_ui_type", AREA_UI_TYPES),
            zahl("size_limit_in_bytes"),
        ],
    },
    Definition {
        name: "get_screenshot_of_window_as_image",
        titel: "Get Window Screenshot",
        art: Art::Lesend,
        parameter: &[zahl("size_limit_in_bytes")],
    },
    Definition {
        name: "get_screenshot_of_window_as_json",
        titel: "Get Screenshot as JSON",
        art: Art::Lesend,
        parameter: &[],
    },
    Definition {
        name: "jump_to_tab_by_name",
        titel: "Switch to Workspace",
        art: Art::Veraendernd,
        parameter: NUR_NAME,
    },
    Definition {
        name: "jump_to_tab_by_space_type",
        titel: "Switch to Matching Workspace",
        art: Art::Veraendernd,
        parameter: &[text("space_type"), schalter("allow_edits")],
    },
    Definition {
        name: "jump_to_view3d_object_by_name",
        titel: "Focus on Object",
        art: Art::Veraendernd,
        parameter: &[text("name"), schalter("allow_edits")],
    },
    Definition {
        name: "jump_to_view3d_object_data_by_name",
        titel: "Focus on Object Data",
        art: Art::Veraendernd,
        parameter: &[text("name"), schalter("allow_edits")],
    },
    Definition {
        name: "render_thumbnail_to_path",
        titel: "Render Thumbnail to Path",
        art: Art::Veraendernd,
        parameter: &[text("output_path")],
    },
    Definition {
        name: "render_viewport_to_path",
        titel: "Render Viewport to Path",
        art: Art::Lesend,
        parameter: &[text("output_path")],
    },
    Definition {
        name: "search_api_docs",
        titel: "Search API Docs",
        art: Art::Lesend,
        parameter: &[
            text("query"),
            zahl("max_results"),
            zahl("context"),
            nichts("index"),
        ],
    },
    Definition {
        name: "search_manual_docs",
        titel: "Search User Manual",
        art: Art::Lesend,
        parameter: &[
            text("query"),
            zahl("max_results"),
            zahl("context"),
            nichts("index"),
        ],
    },
];

/// Die Beschreibung von `blender_status` – der einzige Zusatz gegenüber der
/// Vorlage.
pub const BESCHREIBUNG_STATUS: &str = "\nReport whether the Blender MCP add-on \
    answers, which Blender version is there, which file is open, where the Blender \
    program for the `_for_cli` tools is, and whether Python code is allowed. \
    Warns when the host is not this machine – the add-on has no sign-in.\n";

/// Die Beschreibung eines Werkzeugs (wortgleich aus der Vorlage).
pub fn beschreibung(name: &str) -> &'static str {
    if name == "blender_status" {
        return BESCHREIBUNG_STATUS;
    }
    crate::texte::BESCHREIBUNGEN
        .iter()
        .find(|(eintrag, _)| *eintrag == name)
        .map(|(_, text)| *text)
        .unwrap_or("")
}

/// Die Definition zu einem Namen.
pub fn definition(name: &str) -> Option<&'static Definition> {
    DEFINITIONEN.iter().find(|eintrag| eintrag.name == name)
}

/// Ist das Werkzeug mit diesem Schalter in der Liste?
pub fn sichtbar(name: &str, ausfuehren: bool) -> bool {
    ausfuehren || !AUSFUEHREN_WERKZEUGE.contains(&name)
}

/// Der Standardwert eines Parameters (die Vorlage nennt ihn im Schema).
pub fn standard(parameter: &Parameter) -> Value {
    match parameter.art {
        ParameterArt::Ganz => Value::from(0),
        ParameterArt::Wahr => Value::from(false),
        ParameterArt::GanzOderNichts => Value::Null,
        _ => Value::Null,
    }
}

/// Der Standardwert, wenn die Vorlage einen anderen als 0 nennt.
pub fn standard_abweichend(name: &str) -> Option<i64> {
    match name {
        "max_results" => Some(20),
        _ => None,
    }
}

/// „area_ui_type“ → „Area Ui Type“ (so schreibt pydantic den Titel).
fn titel_aus_name(name: &str) -> String {
    name.split('_')
        .map(|teil| {
            let mut zeichen = teil.chars();
            match zeichen.next() {
                Some(erstes) => erstes.to_uppercase().collect::<String>() + zeichen.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Das JSON-Schema eines Parameters.
fn parameter_schema(parameter: &Parameter) -> Value {
    let titel = titel_aus_name(parameter.name);
    let mut eigenschaften = Map::new();
    match parameter.art {
        ParameterArt::Text => {
            eigenschaften.insert("type".into(), Value::from("string"));
            eigenschaften.insert("title".into(), Value::from(titel));
        }
        ParameterArt::Ganz => {
            eigenschaften.insert("type".into(), Value::from("integer"));
            eigenschaften.insert(
                "default".into(),
                Value::from(standard_abweichend(parameter.name).unwrap_or(0)),
            );
            eigenschaften.insert("title".into(), Value::from(titel));
        }
        ParameterArt::Wahr => {
            eigenschaften.insert("type".into(), Value::from("boolean"));
            eigenschaften.insert("default".into(), Value::from(false));
            eigenschaften.insert("title".into(), Value::from(titel));
        }
        ParameterArt::Auswahl(werte) => {
            eigenschaften.insert("type".into(), Value::from("string"));
            eigenschaften.insert(
                "enum".into(),
                Value::Array(werte.iter().map(|wert| Value::from(*wert)).collect()),
            );
            eigenschaften.insert("title".into(), Value::from(titel));
        }
        ParameterArt::GanzOderNichts => {
            eigenschaften.insert(
                "anyOf".into(),
                serde_json::json!([{"type": "integer"}, {"type": "null"}]),
            );
            eigenschaften.insert("default".into(), Value::Null);
            eigenschaften.insert("title".into(), Value::from(titel));
        }
    }
    Value::Object(eigenschaften)
}

/// Das `inputSchema` eines Werkzeugs, so wie die Vorlage es meldet.
pub fn schema(definition: &Definition) -> JsonObject {
    let mut eigenschaften = Map::new();
    let mut pflicht: Vec<Value> = Vec::new();
    for parameter in definition.parameter {
        eigenschaften.insert(parameter.name.to_string(), parameter_schema(parameter));
        if parameter.pflicht {
            pflicht.push(Value::from(parameter.name));
        }
    }
    let mut wurzel = Map::new();
    wurzel.insert("type".into(), Value::from("object"));
    wurzel.insert("properties".into(), Value::Object(eigenschaften));
    if !pflicht.is_empty() {
        wurzel.insert("required".into(), Value::Array(pflicht));
    }
    wurzel.insert(
        "title".into(),
        Value::from(format!("{}Arguments", definition.name)),
    );
    serde_json::from_value(Value::Object(wurzel)).expect("Schema ist ein Objekt")
}

/// Ein [`Tool`] aus einer Definition.
pub fn als_tool(definition: &Definition) -> Tool {
    let lesend = definition.art == Art::Lesend;
    Tool::new(
        definition.name,
        beschreibung(definition.name),
        schema(definition),
    )
    .with_title(definition.titel)
    .annotate(ToolAnnotations::from_raw(
        Some(definition.titel.to_string()),
        Some(lesend),
        Some(!lesend),
        Some(lesend),
        Some(false),
    ))
}

/// Die Argumente eines Aufrufs, gelesen über die Parametertabelle.
///
/// Damit gibt es **einen** Weg von JSON zu Werten: was das Schema ankündigt,
/// wird hier angenommen, ein unbekannter Name ist ein Fehler.
#[derive(Debug)]
pub struct Aufruf {
    name: String,
    definition: Option<&'static Definition>,
    werte: Map<String, Value>,
}

impl Aufruf {
    /// Die Argumente zu einem Werkzeugnamen. Unbekannte Namen bleiben erlaubt –
    /// der Verteiler antwortet darauf selbst.
    pub fn neu(name: &str, roh: Option<JsonObject>) -> Result<Self, rmcp::ErrorData> {
        let werte = roh.unwrap_or_default();
        let definition = definition(name);
        if let Some(definition) = definition {
            if let Some(unbekannt) = werte
                .keys()
                .find(|schluessel| !definition.parameter.iter().any(|p| p.name == **schluessel))
            {
                return Err(rmcp::ErrorData::invalid_params(
                    format!("Unbekannter Parameter `{unbekannt}` für `{name}`."),
                    None,
                ));
            }
        }
        Ok(Aufruf {
            name: name.to_string(),
            definition,
            werte,
        })
    }

    fn parameter(&self, name: &str) -> Result<Parameter, rmcp::ErrorData> {
        let definition = self
            .definition
            .ok_or_else(|| self.fehler(name, "es gibt kein solches Werkzeug"))?;
        definition
            .parameter
            .iter()
            .find(|parameter| parameter.name == name)
            .copied()
            .ok_or_else(|| self.fehler(name, "dieser Parameter ist nicht vorgesehen"))
    }

    fn fehler(&self, name: &str, warum: &str) -> rmcp::ErrorData {
        rmcp::ErrorData::invalid_params(
            format!("Parameter `{name}` fehlt oder passt nicht ({warum})."),
            None,
        )
    }

    /// Ein Pflichttext.
    pub fn text(&self, name: &str) -> Result<String, rmcp::ErrorData> {
        let parameter = self.parameter(name)?;
        match self.werte.get(name) {
            Some(Value::String(wert)) => Ok(wert.clone()),
            Some(_) => Err(self.fehler(name, "erwartet wird eine Zeichenkette")),
            None if parameter.pflicht => Err(self.fehler(name, "erwartet wird eine Zeichenkette")),
            None => Ok(String::new()),
        }
    }

    /// Eine ganze Zahl mit dem Standard der Vorlage.
    pub fn ganz(&self, name: &str) -> Result<i64, rmcp::ErrorData> {
        match self.werte.get(name) {
            Some(Value::Null) | None => Ok(standard_abweichend(name).unwrap_or(0)),
            Some(wert) => wert
                .as_i64()
                .ok_or_else(|| self.fehler(name, "erwartet wird eine ganze Zahl")),
        }
    }

    /// Eine ganze Zahl oder nichts.
    pub fn ganz_oder_nichts(&self, name: &str) -> Result<Option<i64>, rmcp::ErrorData> {
        match self.werte.get(name) {
            Some(Value::Null) | None => Ok(None),
            Some(wert) => wert
                .as_i64()
                .map(Some)
                .ok_or_else(|| self.fehler(name, "erwartet wird eine ganze Zahl oder nichts")),
        }
    }

    /// Ein Schalter mit dem Standard `false`.
    pub fn wahr(&self, name: &str) -> Result<bool, rmcp::ErrorData> {
        match self.werte.get(name) {
            Some(Value::Null) | None => Ok(false),
            Some(wert) => wert
                .as_bool()
                .ok_or_else(|| self.fehler(name, "erwartet wird wahr oder falsch")),
        }
    }

    /// Alle Parameter eines Werkzeugs als `Params(...)`-Werte für das
    /// Tool-Skript. Werkzeuge ohne Parameter bekommen eine leere Liste.
    pub fn werte_fuer(
        &self,
        definition: &Definition,
    ) -> Result<Vec<(&'static str, crate::python::Wert)>, rmcp::ErrorData> {
        debug_assert_eq!(definition.name, self.name.as_str());
        let mut werte = Vec::new();
        for parameter in definition.parameter {
            // `blend_file` und Verwandte gelten dem Werkzeug, nicht dem Skript.
            if !parameter.an_skript {
                continue;
            }
            let wert = match parameter.art {
                ParameterArt::Text => crate::python::Wert::Text(self.text(parameter.name)?),
                ParameterArt::Auswahl(_) => crate::python::Wert::Text(self.text(parameter.name)?),
                ParameterArt::Ganz => crate::python::Wert::Ganz(self.ganz(parameter.name)?),
                ParameterArt::Wahr => crate::python::Wert::Wahr(self.wahr(parameter.name)?),
                ParameterArt::GanzOderNichts => {
                    crate::python::Wert::Ganz(self.ganz_oder_nichts(parameter.name)?.unwrap_or(0))
                }
            };
            werte.push((parameter.name, wert));
        }
        Ok(werte)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn die_liste_traegt_alle_werkzeuge_des_originals() {
        assert_eq!(
            DEFINITIONEN.len(),
            27,
            "26 aus der Vorlage plus blender_status"
        );
        for name in crate::texte::BESCHREIBUNGEN.iter().map(|(name, _)| *name) {
            assert!(definition(name).is_some(), "{name} fehlt");
            assert!(!beschreibung(name).is_empty(), "{name}");
        }
    }

    #[test]
    fn jedes_werkzeug_hat_eine_beschreibung() {
        for definition in DEFINITIONEN {
            assert!(
                !beschreibung(definition.name).is_empty(),
                "{}: keine Beschreibung",
                definition.name
            );
            // Die Vorlage schreibt Docstrings mit Zeilenumbruch am Anfang und
            // am Ende; `blender_status` folgt dem.
            assert!(
                beschreibung(definition.name).starts_with('\n'),
                "{}",
                definition.name
            );
        }
    }

    #[test]
    fn die_beschreibungen_stehen_in_der_reihenfolge_der_vorlage() {
        // `blender_status` ist der einzige Zusatz und steht vorn.
        let ohne_status: Vec<&str> = DEFINITIONEN
            .iter()
            .map(|eintrag| eintrag.name)
            .filter(|name| *name != "blender_status")
            .collect();
        let vorlage: Vec<&str> = crate::texte::BESCHREIBUNGEN
            .iter()
            .map(|(name, _)| *name)
            .collect();
        assert_eq!(ohne_status, vorlage);
    }

    #[test]
    fn nur_die_beiden_execute_werkzeuge_haengen_am_schalter() {
        assert_eq!(
            AUSFUEHREN_WERKZEUGE,
            &["execute_blender_code", "execute_blender_code_for_cli"]
        );
        assert!(sichtbar("execute_blender_code", true));
        assert!(!sichtbar("execute_blender_code", false));
        assert!(!sichtbar("execute_blender_code_for_cli", false));
        for name in [
            "blender_status",
            "get_objects_summary",
            "get_python_api_docs",
            "jump_to_tab_by_name",
            "search_api_docs",
            "render_thumbnail_to_path",
        ] {
            assert!(sichtbar(name, false), "{name} darf nicht verschwinden");
        }
    }

    #[test]
    fn die_lesenden_tragen_read_only_und_die_aendernden_destructive() {
        for definition in DEFINITIONEN {
            let tool = als_tool(definition);
            let annotationen = tool.annotations.expect("Kennzeichnung");
            let lesend = definition.art == Art::Lesend;
            assert_eq!(
                annotationen.read_only_hint,
                Some(lesend),
                "{}",
                definition.name
            );
            assert_eq!(
                annotationen.destructive_hint,
                Some(!lesend),
                "{}",
                definition.name
            );
            assert_eq!(annotationen.open_world_hint, Some(false));
        }
    }

    /// Genau die Werkzeuge, die im Original verändernd sind, sind es auch hier.
    #[test]
    fn die_aendernden_sind_die_des_originals() {
        let mut veraendernd: Vec<&str> = DEFINITIONEN
            .iter()
            .filter(|eintrag| eintrag.art == Art::Veraendernd)
            .map(|eintrag| eintrag.name)
            .collect();
        veraendernd.sort_unstable();
        assert_eq!(
            veraendernd,
            vec![
                "execute_blender_code",
                "execute_blender_code_for_cli",
                "jump_to_tab_by_name",
                "jump_to_tab_by_space_type",
                "jump_to_view3d_object_by_name",
                "jump_to_view3d_object_data_by_name",
                "render_thumbnail_to_path",
            ]
        );
    }

    #[test]
    fn das_schema_nennt_jeden_parameter_und_die_pflicht() {
        let flaeche = definition("get_screenshot_of_area_as_image").unwrap();
        let eigenes = schema(flaeche);
        let eigenschaften = eigenes.get("properties").unwrap().as_object().unwrap();
        assert!(eigenschaften.contains_key("area_ui_type"));
        assert!(eigenschaften.contains_key("size_limit_in_bytes"));
        assert_eq!(
            eigenschaften["area_ui_type"]["enum"]
                .as_array()
                .unwrap()
                .len(),
            AREA_UI_TYPES.len()
        );
        assert_eq!(
            eigenes.get("required").unwrap().as_array().unwrap(),
            &vec![Value::from("area_ui_type")]
        );
        assert_eq!(
            eigenes.get("title").unwrap(),
            "get_screenshot_of_area_as_imageArguments"
        );

        let ohne = definition("get_objects_summary").unwrap();
        let leer = schema(ohne);
        assert!(leer.get("required").is_none());
        assert_eq!(
            leer.get("properties").unwrap().as_object().unwrap().len(),
            0
        );
    }

    #[test]
    fn titel_werden_wie_bei_pydantic_gebildet() {
        assert_eq!(titel_aus_name("area_ui_type"), "Area Ui Type");
        assert_eq!(titel_aus_name("size_limit_in_bytes"), "Size Limit In Bytes");
        assert_eq!(titel_aus_name("name"), "Name");
        assert_eq!(titel_aus_name("max_results"), "Max Results");
    }
}
