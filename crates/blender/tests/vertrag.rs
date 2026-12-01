// SPDX-License-Identifier: GPL-3.0-or-later
//
// Portierung von Blender Lab `blender_mcp` (Blender Authors), GPL-3.0-or-later.

//! Der Vertrag mit dem Original: Namen, Beschreibungen und Parameter.
//!
//! `original_werkzeuge.json` ist der Abzug von `EXPECTED_TOOLS` aus
//! `tests/test_tool_listing.py` der Vorlage (Version 1.0.2, Commit dbbf836).
//! Dort steht die Werkzeugliste so, wie der MCP-Server des Originals sie
//! ausliefert: Name, Beschreibung (der Python-Docstring samt Zeilenumbruch am
//! Anfang und Ende) und das JSON-Schema der Parameter.
//!
//! Verglichen wird, was ein Agent sieht und benutzt: der Name, die Beschreibung
//! und je Parameter der Name, der Typ, die Pflicht und – bei einer Auswahl –
//! die erlaubten Werte. Nicht verglichen wird der Titel des Schemas
//! (`<name>Arguments`), den pydantic bildet; er sagt nichts über den Aufruf.

use quiver_blender::werkzeug::Blender;
use quiver_blender::{BlenderServer, Zugang};
use rmcp::model::Tool;
use serde_json::{json, Value};

/// Der Abzug aus der Vorlage.
const ORIGINAL: &str = include_str!("original_werkzeuge.json");

fn original() -> Vec<Value> {
    serde_json::from_str(ORIGINAL).expect("der Abzug aus der Vorlage ist JSON")
}

fn server() -> BlenderServer {
    let zugang = Zugang::mit_umgebung(&Blender, |_| None);
    BlenderServer::neu(zugang)
}

/// Die Werkzeuge, die es auch im Original gibt (ohne die beiden Zusätze).
fn eigene_werkzeuge() -> Vec<Tool> {
    server()
        .werkzeuge()
        .into_iter()
        .filter(|tool| tool.name != "blender_profile" && tool.name != "blender_status")
        .collect()
}

#[test]
fn es_sind_dieselben_werkzeuge_in_derselben_reihenfolge() {
    let vorlage: Vec<String> = original()
        .iter()
        .map(|eintrag| eintrag["name"].as_str().unwrap().to_string())
        .collect();
    let unsere: Vec<String> = eigene_werkzeuge()
        .iter()
        .map(|tool| tool.name.to_string())
        .collect();
    assert_eq!(unsere, vorlage);
    assert_eq!(unsere.len(), 26, "die Vorlage hat 26 Werkzeuge");
}

#[test]
fn die_beschreibungen_sind_wortgleich() {
    let vorlage = original();
    for tool in eigene_werkzeuge() {
        let eintrag = vorlage
            .iter()
            .find(|eintrag| eintrag["name"] == json!(tool.name.as_ref()))
            .unwrap_or_else(|| panic!("{} fehlt in der Vorlage", tool.name));
        let erwartet = eintrag["description"].as_str().unwrap();
        let unsere = tool.description.as_deref().unwrap_or_default();
        assert_eq!(unsere, erwartet, "{}", tool.name);
    }
}

#[test]
fn die_parameter_sind_dieselben() {
    let vorlage = original();
    for tool in eigene_werkzeuge() {
        let eintrag = vorlage
            .iter()
            .find(|eintrag| eintrag["name"] == json!(tool.name.as_ref()))
            .unwrap();
        let erwartet = &eintrag["inputSchema"];
        let unsere = &*tool.input_schema;

        assert_eq!(
            unsere.get("type").and_then(Value::as_str),
            Some("object"),
            "{}",
            tool.name
        );

        let leer = serde_json::Map::new();
        let erwartete_parameter = erwartet["properties"].as_object().unwrap_or(&leer);
        let unsere_parameter = unsere
            .get("properties")
            .and_then(Value::as_object)
            .unwrap_or(&leer);
        assert_eq!(
            unsere_parameter.len(),
            erwartete_parameter.len(),
            "{}: {} statt {} Parameter",
            tool.name,
            unsere_parameter.len(),
            erwartete_parameter.len()
        );

        for (name, schema) in erwartete_parameter {
            let eigenes = unsere_parameter
                .get(name)
                .unwrap_or_else(|| panic!("{}: Parameter `{name}` fehlt", tool.name));
            assert_eq!(
                eigener_typ(eigenes),
                eigener_typ(schema),
                "{}: Typ von `{name}`",
                tool.name
            );
            // Eine Auswahl hat dieselben Möglichkeiten.
            let erwartete_auswahl: Option<Vec<&str>> = schema["enum"]
                .as_array()
                .map(|werte| werte.iter().filter_map(Value::as_str).collect());
            if let Some(erwartet) = erwartete_auswahl {
                let unsere_auswahl: Vec<&str> = eigenes["enum"]
                    .as_array()
                    .map(|werte| werte.iter().filter_map(Value::as_str).collect())
                    .unwrap_or_default();
                assert_eq!(
                    unsere_auswahl, erwartet,
                    "{}: Auswahl von `{name}`",
                    tool.name
                );
            }
            // Der Standardwert gehört zum Vertrag: ein Agent lässt ihn weg.
            if let Some(standard) = schema.get("default") {
                assert_eq!(
                    eigenes.get("default"),
                    Some(standard),
                    "{}: Standard von `{name}`",
                    tool.name
                );
            }
        }

        // Dieselben Pflichtparameter, in derselben Reihenfolge.
        let erwartete_pflicht: Vec<&str> = erwartet["required"]
            .as_array()
            .map(|werte| werte.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let unsere_pflicht: Vec<&str> = unsere
            .get("required")
            .and_then(Value::as_array)
            .map(|werte| werte.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        assert_eq!(unsere_pflicht, erwartete_pflicht, "{}", tool.name);
    }
}

/// Der Typ eines Parameters, auch wenn er als `anyOf` (Zahl oder nichts)
/// geschrieben ist.
fn eigener_typ(schema: &Value) -> String {
    if let Some(typ) = schema.get("type").and_then(Value::as_str) {
        return typ.to_string();
    }
    if let Some(zweige) = schema.get("anyOf").and_then(Value::as_array) {
        let typen: Vec<&str> = zweige
            .iter()
            .filter_map(|zweig| zweig.get("type").and_then(Value::as_str))
            .collect();
        return typen.join("|");
    }
    "?".to_string()
}

/// Jedes Werkzeug trägt einen Titel und eine Kennzeichnung – die Liste zeigt
/// beides im quiver-Fenster und in jedem MCP-Client.
#[test]
fn jedes_werkzeug_traegt_titel_und_kennzeichnung() {
    let mut titel: Vec<String> = Vec::new();
    for tool in eigene_werkzeuge() {
        let eigener = tool
            .title
            .clone()
            .unwrap_or_else(|| panic!("{} hat keinen Titel", tool.name));
        assert!(!eigener.is_empty(), "{}", tool.name);
        assert!(!titel.contains(&eigener), "Titel doppelt: {eigener}");
        titel.push(eigener);

        let annotationen = tool
            .annotations
            .unwrap_or_else(|| panic!("{} hat keine Kennzeichnung", tool.name));
        assert!(
            annotationen.read_only_hint.is_some(),
            "{}: read_only_hint fehlt",
            tool.name
        );
    }
}
