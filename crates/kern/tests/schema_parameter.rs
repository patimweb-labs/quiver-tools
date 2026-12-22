// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Der Vertrag zwischen JSON-Schema und Code über **alle** Programme.
//!
//! Jedes MCP-Werkzeug meldet ein `input_schema`. Ein Agent baut seinen Aufruf
//! aus genau diesem Schema. Darum muss jeder Name, der dort unter `properties`
//! steht, vom Code auch angenommen werden – sonst scheitert der Aufruf mit
//! „missing field“, obwohl der Agent alles richtig gemacht hat.
//!
//! Der Test baut je Werkzeug einen Aufruf **aus dem Schema**: jeder Name aus
//! `properties` mit einem Wert des dort genannten Typs, Aufzählungen mit ihrem
//! ersten erlaubten Wert. Ohne Zugang antworten die Werkzeuge mit einem Hinweis
//! statt zu arbeiten; geprüft wird allein, dass die Annahme der Parameter nicht
//! an einem Namen oder Typ aus dem Schema scheitert.
//!
//! Das Diagramm-Modell (`nodes`, `edges`, …) hat seinen eigenen Vertragstest in
//! den Kisten `drawio` und `excalidraw`, weil dort ein Arbeitsordner nötig ist.

use quiver_tools_kern::Zugang;
use rmcp::model::{CallToolResult, JsonObject, Tool};
use rmcp::ErrorData as McpError;
use serde_json::{json, Value};

/// Eine Meldung, die nach einem Fehler beim **Annehmen** der Parameter klingt.
const ANNAHME: [&str; 4] = [
    "missing field",
    "unknown field",
    "invalid type",
    "did not match any variant",
];

/// Was ein Programm mit einem Werkzeugaufruf tut (ohne Zugang).
type Aufruf =
    dyn Fn(&tokio::runtime::Runtime, &str, JsonObject) -> Result<CallToolResult, McpError>;

struct Programm {
    titel: &'static str,
    werkzeuge: Vec<Tool>,
    aufrufen: Box<Aufruf>,
}

fn ohne_zugang<W: quiver_tools_kern::Werkzeug>(werkzeug: &W) -> Zugang {
    Zugang::mit_umgebung(werkzeug, |_| None)
}

fn programme() -> Vec<Programm> {
    let mut alle = Vec::new();

    macro_rules! mit_zugang {
        ($titel:expr, $werkzeug:expr, $neu:expr) => {{
            let werkzeug = $werkzeug;
            let zugang = ohne_zugang(&werkzeug);
            let server = $neu(zugang);
            alle.push(Programm {
                titel: $titel,
                werkzeuge: server.werkzeuge(),
                aufrufen: Box::new(move |laufzeit, name, argumente| {
                    laufzeit.block_on(server.aufrufen(name, Some(argumente)))
                }),
            });
        }};
    }

    mit_zugang!(
        "Outline",
        quiver_outline::Outline,
        quiver_outline::OutlineServer::neu
    );
    mit_zugang!(
        "E-Mail",
        quiver_email::Email,
        quiver_email::EmailServer::neu
    );
    mit_zugang!("SSH", quiver_ssh::Ssh, quiver_ssh::SshServer::neu);
    mit_zugang!("ABAP", quiver_abap::Abap, quiver_abap::AbapServer::neu);
    mit_zugang!(
        "DevOps",
        quiver_devops::Devops,
        quiver_devops::DevopsServer::neu
    );
    mit_zugang!("Jira", quiver_jira::Jira, quiver_jira::JiraServer::neu);
    mit_zugang!(
        "Confluence",
        quiver_confluence::Confluence,
        quiver_confluence::ConfluenceServer::neu
    );
    mit_zugang!(
        "Zephyr",
        quiver_zephyr::Zephyr,
        quiver_zephyr::ZephyrServer::neu
    );
    mit_zugang!("ZEP", quiver_zep::Zep, quiver_zep::ZepServer::neu);
    mit_zugang!(
        "Power BI",
        quiver_powerbi::PowerBi,
        quiver_powerbi::PowerBiServer::neu
    );
    mit_zugang!(
        "Personio",
        quiver_personio::Personio,
        quiver_personio::PersonioServer::neu
    );
    mit_zugang!(
        "btp",
        quiver_sap::Sap::Btp,
        (|z| quiver_sap::Server(quiver_sap::Sap::Btp, z))
    );
    mit_zugang!(
        "cpi",
        quiver_sap::Sap::Cpi,
        (|z| quiver_sap::Server(quiver_sap::Sap::Cpi, z))
    );
    {
        let werkzeug = quiver_drawio::Drawio;
        let zugang = ohne_zugang(&werkzeug);
        let server = quiver_drawio::DrawioServer::neu(zugang);
        alle.push(Programm {
            titel: "draw.io",
            werkzeuge: server.werkzeuge(),
            // draw.io antwortet ohne Laufzeit; die Klammer bleibt trotzdem gleich.
            aufrufen: Box::new(move |_, name, argumente| server.aufrufen(name, Some(argumente))),
        });
    }
    mit_zugang!(
        "Excalidraw",
        quiver_excalidraw::Excalidraw,
        quiver_excalidraw::ExcalidrawServer::neu
    );
    {
        // Der Browser mit Zugang und Schreiben, aber einer Attrappe statt der
        // Erweiterung: so kommt jeder Aufruf bis zum Annehmen der Parameter.
        struct Still;
        impl quiver_browser::server::Kanal for Still {
            fn rufen<'a>(
                &'a self,
                _befehl: &'a str,
                _args: Value,
            ) -> quiver_browser::server::Zukunft<'a> {
                Box::pin(async { Ok(json!({})) })
            }
        }
        let zugang = Zugang::mit_umgebung(&quiver_browser::BrowserWerkzeug, |name| match name {
            "BROWSER_BROWSER" => Some("chromium".into()),
            "BROWSER_SCHREIBEN" | "BROWSER_JAVASCRIPT" => Some("an".into()),
            _ => None,
        });
        let server = quiver_browser::BrowserServer::mit(zugang, std::sync::Arc::new(Still));
        alle.push(Programm {
            titel: "Browser",
            werkzeuge: server.werkzeuge(),
            aufrufen: Box::new(move |laufzeit, name, argumente| {
                Ok(laufzeit.block_on(server.aufrufen(name, Some(argumente))))
            }),
        });
    }

    alle
}

fn werte(schema: &Value) -> Vec<Value> {
    if let Some(zweige) = schema["anyOf"].as_array() {
        for zweig in zweige {
            if zweig["type"] != json!("null") {
                return werte(zweig);
            }
        }
    }
    if let Some(zweige) = schema["oneOf"].as_array() {
        return zweige
            .iter()
            .filter_map(|zweig| zweig.get("const").cloned())
            .collect();
    }
    schema["enum"].as_array().cloned().unwrap_or_default()
}

/// Ein Wert, den dieses Schema erlaubt (nur Namen und Werte aus dem Schema).
///
/// `defs` ist das Wurzel-Schema: benannte Typen stehen dort unter `$defs` und
/// werden über `$ref` eingebunden.
fn beispiel(schema: &Value, defs: &Value, nummer: &mut usize) -> Value {
    if let Some(verweis) = schema["$ref"].as_str() {
        let name = verweis.rsplit('/').next().unwrap_or_default();
        if let Some(ziel) = defs["$defs"]
            .get(name)
            .or_else(|| defs["definitions"].get(name))
        {
            return beispiel(ziel, defs, nummer);
        }
    }
    let aufgezaehlt = werte(schema);
    if let Some(erstes) = aufgezaehlt.first() {
        return erstes.clone();
    }
    if let Some(zweige) = schema["anyOf"].as_array() {
        if let Some(zweig) = zweige.iter().find(|zweig| zweig["type"] != json!("null")) {
            return beispiel(zweig, defs, nummer);
        }
    }
    if let Some(zweige) = schema["oneOf"].as_array() {
        if let Some(zweig) = zweige.first() {
            return beispiel(zweig, defs, nummer);
        }
    }
    // Ein Wahlfeld steht manchmal als `["integer", "null"]`; dann zählt der Typ
    // ohne `null`.
    let mut art = schema["type"].clone();
    if let Some(typen) = art.as_array() {
        art = typen
            .iter()
            .find(|typ| *typ != &json!("null"))
            .cloned()
            .unwrap_or(Value::Null);
    }
    match art.as_str().unwrap_or_default() {
        "object" => {
            let mut objekt = serde_json::Map::new();
            for (name, feld) in schema["properties"].as_object().into_iter().flatten() {
                objekt.insert(name.clone(), beispiel(feld, defs, nummer));
            }
            Value::Object(objekt)
        }
        "array" => Value::Array(vec![beispiel(&schema["items"], defs, nummer)]),
        "integer" => json!(1),
        "number" => json!(1.0),
        "boolean" => json!(true),
        _ => {
            *nummer += 1;
            json!(format!("wert-{nummer}"))
        }
    }
}

#[test]
fn jeder_name_aus_dem_schema_wird_angenommen() {
    let laufzeit = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("Laufzeit");

    for programm in programme() {
        for werkzeug in &programm.werkzeuge {
            let schema = Value::Object(werkzeug.input_schema.as_ref().clone());
            assert_eq!(
                schema["type"], "object",
                "{}: „{}“ hat kein Objekt-Schema",
                programm.titel, werkzeug.name
            );
            let mut nummer = 0;
            let argumente = beispiel(&schema, &schema, &mut nummer);
            let argumente = argumente.as_object().cloned().unwrap_or_default();

            // Auch die Namen selbst noch einmal prüfen: sie müssen genau die
            // Eigenschaften sein, die der Aufruf oben mitgeschickt hat.
            let mut namen: Vec<&String> = argumente.keys().collect();
            namen.sort();
            let mut schema_namen: Vec<&String> = schema["properties"]
                .as_object()
                .map(|eigenschaften| eigenschaften.keys().collect())
                .unwrap_or_default();
            schema_namen.sort();
            assert_eq!(
                namen, schema_namen,
                "{}: „{}“ schickt andere Namen als das Schema nennt",
                programm.titel, werkzeug.name
            );

            let ergebnis = (programm.aufrufen)(&laufzeit, &werkzeug.name, argumente);
            let fehler = match ergebnis {
                Ok(_) => continue,
                Err(fehler) => fehler,
            };
            let text = fehler.message.to_lowercase();
            for marker in ANNAHME {
                assert!(
                    !text.contains(marker),
                    "{}: „{}“ nimmt die Namen aus dem Schema nicht an: {}",
                    programm.titel,
                    werkzeug.name,
                    fehler.message
                );
            }
        }
    }
}

/// Hermes nimmt eine Werkzeugliste nur mit Objekt-Schemas an und eine Antwort
/// nur mit `resultType`.
#[test]
fn jedes_werkzeug_passt_fuer_hermes() {
    let laufzeit = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    for programm in programme() {
        for werkzeug in &programm.werkzeuge {
            let wer = format!("{}: {}", programm.titel, werkzeug.name);
            assert_eq!(
                werkzeug.input_schema.get("type"),
                Some(&json!("object")),
                "{wer}"
            );
            if let Ok(antwort) = (programm.aufrufen)(&laufzeit, &werkzeug.name, JsonObject::new()) {
                assert_eq!(
                    serde_json::to_value(&antwort).unwrap()["resultType"],
                    "complete",
                    "{wer}"
                );
            }
        }
    }
}
