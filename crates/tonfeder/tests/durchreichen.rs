// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Der Vermittler gegen eine Attrappe von Tonfeders MCP-Server (axum auf dem
//! Loopback): durchreichen, Token falsch, Tonfeder zu.

use axum::http::{HeaderMap, StatusCode};
use axum::routing::post;
use axum::{Json, Router};
use quiver_tonfeder::{Tonfeder, TonfederServer, Werkzeug, Zugang};
use serde_json::{json, Value};

const TOKEN: &str = "streng-geheim-4711";

/// Antwortet wie Tonfeder: Bearer prüfen, `tools/list`, `tools/call`.
async fn tonfeder(kopf: HeaderMap, Json(anfrage): Json<Value>) -> (StatusCode, Json<Value>) {
    let erwartet = format!("Bearer {TOKEN}");
    if kopf.get("authorization").and_then(|w| w.to_str().ok()) != Some(erwartet.as_str()) {
        return (StatusCode::UNAUTHORIZED, Json(json!({})));
    }
    let ergebnis = match anfrage["method"].as_str() {
        Some("initialize") => json!({
            "protocolVersion": "2025-06-18",
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "tonfeder", "title": "Tonfeder", "version": "9.9.9" }
        }),
        Some("tools/list") => json!({ "tools": [{
            "name": "gespraeche_liste",
            "description": "Liste",
            "inputSchema": { "type": "object", "properties": {} }
        }]}),
        Some("tools/call") => json!({ "content": [{
            "type": "text",
            "text": format!("aufgerufen: {} {}", anfrage["params"]["name"], anfrage["params"]["arguments"])
        }]}),
        _ => {
            return (
                StatusCode::OK,
                Json(json!({"jsonrpc":"2.0","id":1,"error":{"code":-32601,"message":"unbekannt"}})),
            )
        }
    };
    (
        StatusCode::OK,
        Json(json!({ "jsonrpc": "2.0", "id": anfrage["id"], "result": ergebnis })),
    )
}

async fn attrappe() -> String {
    let horcher = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let adresse = horcher.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(horcher, Router::new().route("/mcp", post(tonfeder)))
            .await
            .unwrap();
    });
    format!("http://{adresse}/mcp")
}

fn zugang(url: &str, token: &str) -> Zugang {
    let (url, token) = (url.to_string(), token.to_string());
    Zugang::mit_umgebung(&Tonfeder, move |name| match name {
        "TONFEDER_URL" => Some(url.clone()),
        "TONFEDER_TOKEN" => Some(token.clone()),
        _ => None,
    })
}

fn text(ergebnis: &rmcp::model::CallToolResult) -> String {
    ergebnis.content[0].as_text().unwrap().text.clone()
}

#[tokio::test]
async fn reicht_liste_und_aufruf_durch() {
    let server = TonfederServer::neu(zugang(&attrappe().await, TOKEN));
    let namen: Vec<String> = server
        .werkzeuge()
        .await
        .into_iter()
        .map(|w| w.name.to_string())
        .collect();
    assert_eq!(namen, vec!["gespraeche_liste", "tonfeder_profile"]);

    let argumente = json!({ "anzahl": 3 }).as_object().cloned();
    let ergebnis = server.aufrufen("gespraeche_liste", argumente).await;
    assert_eq!(
        text(&ergebnis),
        r#"aufgerufen: "gespraeche_liste" {"anzahl":3}"#
    );
}

#[tokio::test]
async fn falsches_token_wird_ein_hinweis() {
    let server = TonfederServer::neu(zugang(&attrappe().await, "falsch"));
    let ergebnis = server.aufrufen("gespraeche_liste", None).await;
    let text = text(&ergebnis);
    assert!(text.contains("Token kopieren"), "{text}");
    assert!(!text.contains("falsch"), "{text}");
}

#[tokio::test]
async fn tonfeder_zu_gibt_hinweis_und_ersatzliste() {
    // Ein Port, auf dem sicher niemand lauscht: binden, merken, freigeben.
    let frei = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/mcp", frei.local_addr().unwrap());
    drop(frei);

    let server = TonfederServer::neu(zugang(&url, TOKEN));
    assert_eq!(server.werkzeuge().await.len(), 4);
    let text = text(&server.aufrufen("gespraech_lesen", None).await);
    assert!(text.contains("Tonfeder starten"), "{text}");
    assert!(!text.contains(TOKEN), "{text}");
}

#[tokio::test]
async fn testen_meldet_version_und_werkzeuge() {
    let url = attrappe().await;
    let profil = zugang(&url, TOKEN).profil().unwrap();
    let meldung = Tonfeder.testen(&profil).await.unwrap();
    assert!(
        meldung.starts_with("OK · Tonfeder 9.9.9 · 1 Werkzeuge · "),
        "{meldung}"
    );

    let falsch = zugang(&url, "falsch").profil().unwrap();
    let fehler = Tonfeder.testen(&falsch).await.unwrap_err().to_string();
    assert!(fehler.contains("Token"), "{fehler}");
}

#[test]
fn ohne_token_kommt_der_hinweis_auf_das_quiver_fenster() {
    let zugang = Zugang::mit_umgebung(&Tonfeder, |_| None);
    let server = TonfederServer::neu(zugang);
    let laufzeit = tokio::runtime::Runtime::new().unwrap();
    let text = text(&laufzeit.block_on(server.aufrufen("gespraeche_liste", None)));
    assert!(text.contains("Tools → Tonfeder"), "{text}");
}
