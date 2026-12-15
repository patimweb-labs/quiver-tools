// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Ende zu Ende gegen eine Attrappe auf dem Loopback: Seite lesen, in Stücken,
//! Weiterleitungen, Links, Suche über SearXNG – und die Sperre für interne
//! Adressen, wenn der Schalter aus ist.

use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::get;
use axum::Router;
use quiver_web::suche::Anbieter;
use quiver_web::ziel::Regeln;
use quiver_web::{Einstellungen, Web, WebServer, Zugang};
use rmcp::model::CallToolResult;
use serde_json::{json, Value};

const ARTIKEL: &str = r#"<!doctype html><html><head><title>Attrappe</title>
<script>var geheim = "SKRIPT";</script></head><body>
<nav><a href="/">Start</a> <a href="/links">Links</a> <a href="https://andere.example/">Fremd</a></nav>
<article><h1>Überschrift</h1>
<p>Erster Absatz mit ausreichend Text, damit die Leseansicht ihn als Hauptinhalt nimmt. Rust, MCP und quiver kommen darin vor, und noch einiges mehr.</p>
<p>Zweiter Absatz, ebenfalls lang genug, mit einem <a href="unterseite">Verweis</a> auf eine Unterseite und weiteren Wörtern für die Länge.</p>
<p>Dritter Absatz für die nötige Menge an Text, damit Readability sicher zufrieden ist und nichts verwirft.</p>
</article></body></html>"#;

async fn starten() -> String {
    let app = Router::new()
        .route(
            "/artikel",
            get(|| async { ([(header::CONTENT_TYPE, "text/html; charset=utf-8")], ARTIKEL) }),
        )
        .route("/umleitung", get(|| async { Redirect::temporary("/artikel") }))
        .route(
            "/fremd",
            get(|| async { Redirect::temporary("https://andere.example/ziel") }),
        )
        .route(
            "/lang",
            get(|| async { ([(header::CONTENT_TYPE, "text/plain")], "x".repeat(5000)) }),
        )
        .route(
            "/bild",
            get(|| async { ([(header::CONTENT_TYPE, "image/png")], vec![0u8; 10]) }),
        )
        .route(
            "/fehlt",
            get(|| async { StatusCode::NOT_FOUND.into_response() }),
        )
        .route(
            "/search",
            get(|abfrage: axum::extract::RawQuery| async move {
                let abfrage = abfrage.0.unwrap_or_default();
                let antwort: Response = if abfrage.contains("format=json") {
                    axum::Json(json!({"results": [
                        {"url": "https://docs.rs/tokio", "title": "tokio", "content": "async"},
                        {"url": "https://reddit.com/r/rust", "title": "reddit", "content": "x"},
                        {"url": format!("https://example.com/?{abfrage}"), "title": "echo", "content": ""}
                    ]}))
                    .into_response()
                } else {
                    StatusCode::FORBIDDEN.into_response()
                };
                antwort
            }),
        );
    let lauscher = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let adresse = lauscher.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(lauscher, app).await.unwrap() });
    format!("http://{adresse}")
}

fn server(basis: &str, intern: bool) -> WebServer {
    let zugang = Zugang::mit_umgebung(&Web, |_| None);
    WebServer::mit(
        zugang,
        Einstellungen {
            regeln: Regeln::neu(intern, "gesperrt.example"),
            suche: Ok(Some(Anbieter::Searxng {
                adresse: url::Url::parse(basis).unwrap(),
            })),
        },
    )
}

fn text(ergebnis: &CallToolResult) -> String {
    ergebnis
        .content
        .iter()
        .filter_map(|block| block.as_text().map(|t| t.text.clone()))
        .collect::<Vec<_>>()
        .join("\n")
}

async fn rufen(server: &WebServer, name: &str, argumente: Value) -> (String, bool) {
    let ergebnis = server
        .aufrufen(name, argumente.as_object().cloned())
        .await
        .expect("Aufruf");
    (text(&ergebnis), ergebnis.is_error == Some(true))
}

#[tokio::test]
async fn artikel_lesen_ohne_skript_mit_absoluten_links() {
    let basis = starten().await;
    let s = server(&basis, true);
    let (text, fehler) = rufen(&s, "web_lesen", json!({"url": format!("{basis}/artikel")})).await;
    assert!(!fehler, "{text}");
    assert!(text.contains("Type: HTML (article)"), "{text}");
    assert!(text.contains("Erster Absatz"), "{text}");
    assert!(text.contains(&format!("({basis}/unterseite)")), "{text}");
    assert!(!text.contains("SKRIPT"), "{text}");
    assert!(text.contains("<<<web-content"));
}

#[tokio::test]
async fn weiterleitung_auf_derselben_website_wird_verfolgt_fremde_gemeldet() {
    let basis = starten().await;
    let s = server(&basis, true);
    let (text, _) = rufen(
        &s,
        "web_lesen",
        json!({"url": format!("{basis}/umleitung")}),
    )
    .await;
    assert!(text.contains(&format!("URL: {basis}/artikel")), "{text}");

    let (text, fehler) = rufen(&s, "web_lesen", json!({"url": format!("{basis}/fremd")})).await;
    assert!(!fehler);
    assert!(
        text.contains("redirects to another host: https://andere.example/ziel"),
        "{text}"
    );
}

#[tokio::test]
async fn lange_seite_in_stuecken_und_grenzen() {
    let basis = starten().await;
    let s = server(&basis, true);
    let url = format!("{basis}/lang");
    let (erstes, _) = rufen(&s, "web_lesen", json!({"url": url, "max_length": 2000})).await;
    assert!(
        erstes.contains("5000 characters · showing 0–2000"),
        "{erstes}"
    );
    assert!(erstes.contains("start_index=2000"));
    let (zweites, _) = rufen(
        &s,
        "web_lesen",
        json!({"url": url, "max_length": 2000, "start_index": 4000}),
    )
    .await;
    assert!(zweites.contains("showing 4000–5000"), "{zweites}");

    let (bild, fehler) = rufen(&s, "web_lesen", json!({"url": format!("{basis}/bild")})).await;
    assert!(fehler && bild.contains("image/png"), "{bild}");
    let (fehlt, fehler) = rufen(&s, "web_lesen", json!({"url": format!("{basis}/fehlt")})).await;
    assert!(fehler && fehlt.contains("HTTP 404"), "{fehlt}");
}

#[tokio::test]
async fn interne_adresse_ohne_schalter_gesperrt_und_sperrliste_greift() {
    let basis = starten().await;
    let s = server(&basis, false);
    let (text, fehler) = rufen(&s, "web_lesen", json!({"url": format!("{basis}/artikel")})).await;
    assert!(fehler);
    assert!(text.contains("internal address"), "{text}");

    let (text, fehler) = rufen(
        &s,
        "web_lesen",
        json!({"url": "https://www.gesperrt.example/x"}),
    )
    .await;
    assert!(fehler && text.contains("block list"), "{text}");

    let (text, fehler) = rufen(&s, "web_lesen", json!({"url": "file:///etc/passwd"})).await;
    assert!(fehler && text.contains("Only http and https"), "{text}");
}

#[tokio::test]
async fn links_gefiltert() {
    let basis = starten().await;
    let s = server(&basis, true);
    let (text, _) = rufen(&s, "web_links", json!({"url": format!("{basis}/artikel")})).await;
    assert!(text.contains("4 of 4"), "{text}");
    let (text, _) = rufen(
        &s,
        "web_links",
        json!({"url": format!("{basis}/artikel"), "same_site": true}),
    )
    .await;
    assert!(text.contains("3 of 4 (filtered)"), "{text}");
    assert!(!text.contains("andere.example"));
}

#[tokio::test]
async fn suche_ueber_searxng_mit_domainfilter() {
    let basis = starten().await;
    let s = server(&basis, true);
    let (text, fehler) = rufen(
        &s,
        "web_suchen",
        json!({"query": "tokio", "exclude_domains": ["reddit.com"], "language": "de", "time_range": "week"}),
    )
    .await;
    assert!(!fehler, "{text}");
    assert!(text.contains("https://docs.rs/tokio"), "{text}");
    assert!(!text.contains("https://reddit.com"), "{text}");
    // Die Anfrage trägt Filter, Sprache und Zeitraum.
    assert!(text.contains("-site%3Areddit.com"), "{text}");
    assert!(text.contains("language=de"), "{text}");
    assert!(text.contains("time_range=month"), "{text}");
}

#[tokio::test]
async fn werkzeuge_lesend_und_suche_fehlt_wenn_aus() {
    let zugang = Zugang::mit_umgebung(&Web, |name| (name == "WEB_SEARCH").then(|| "aus".into()));
    let s = WebServer::neu(zugang);
    let namen: Vec<String> = s.werkzeuge().iter().map(|w| w.name.to_string()).collect();
    assert_eq!(namen, vec!["web_lesen", "web_links", "web_profile"]);
    for werkzeug in s.werkzeuge() {
        let hinweise = werkzeug.annotations.expect("Kennzeichnung");
        assert_eq!(hinweise.read_only_hint, Some(true), "{}", werkzeug.name);
    }
    let ohne = WebServer::neu(Zugang::mit_umgebung(&Web, |_| None));
    assert!(!ohne.werkzeuge().iter().any(|w| w.name == "web_suchen"));
    let mit_suche = WebServer::neu(Zugang::mit_umgebung(&Web, |name| {
        (name == "WEB_SEARXNG_URL").then(|| "https://suche.example.de".into())
    }));
    assert!(mit_suche
        .werkzeuge()
        .iter()
        .any(|werkzeug| werkzeug.name == "web_suchen"));
}
