// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! `quiver-powerbi` gegen eine Attrappe: beide Microsoft-Server und der
//! Token-Endpunkt von Entra auf `127.0.0.1`. Kein Test spricht mit Microsoft.
//!
//! Die Attrappe verhält sich im Entscheidenden wie das Original: der Server zum
//! Bauen merkt sich das verbundene Modell **in der MCP-Sitzung**, und jedes
//! abgelaufene Token bekommt `401`.

use std::collections::HashSet;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{Request, State};
use axum::http::{header, StatusCode};
use axum::middleware::{from_fn_with_state, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use m365_anmeldung::Tresor as _;
use quiver_powerbi::anmeldung::{self, BrowserWahl, TresorWahl, Ziel};
use quiver_powerbi::{PowerBi, PowerBiServer, Zugang};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, JsonObject,
    ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
    ToolAnnotations,
};
use rmcp::service::RequestContext;
use rmcp::transport::streamable_http_server::{
    session::local::LocalSessionManager, StreamableHttpServerConfig, StreamableHttpService,
};
use rmcp::{ErrorData, RoleServer, ServerHandler};
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

/// Kein echtes Geheimnis; darf in keiner Antwort auftauchen.
const REFRESH: &str = "refresh-geheim-4711";
const ACCESS: &str = "access-geheim-";

#[derive(Default)]
struct Zustand {
    gueltig: Mutex<HashSet<String>>,
    ausgestellt: AtomicUsize,
    anfragen_bauen: AtomicUsize,
    sitzungen_bauen: AtomicUsize,
    abgelehnt: AtomicUsize,
    ohne_fassung: AtomicUsize,
    gebaut: AtomicUsize,
    bauen_verboten: AtomicBool,
}

struct Attrappe {
    basis: String,
    zustand: Arc<Zustand>,
    ende: tokio::task::JoinHandle<()>,
}

impl Drop for Attrappe {
    fn drop(&mut self) {
        self.ende.abort();
    }
}

async fn token(State(zustand): State<Arc<Zustand>>, koerper: String) -> Json<Value> {
    assert!(koerper.contains(REFRESH), "unerwarteter Tausch");
    let nummer = zustand.ausgestellt.fetch_add(1, Ordering::SeqCst);
    let access = format!("{ACCESS}{nummer}");
    zustand.gueltig.lock().unwrap().insert(access.clone());
    Json(json!({
        "token_type": "Bearer", "access_token": access,
        "refresh_token": REFRESH, "expires_in": 3600,
    }))
}

async fn pruefen(State(zustand): State<Arc<Zustand>>, anfrage: Request, next: Next) -> Response {
    let bauen = anfrage.uri().path().starts_with("/bauen");
    let koepfe = anfrage.headers().clone();
    let kopf = |name: &str| {
        koepfe
            .get(name)
            .and_then(|wert| wert.to_str().ok())
            .unwrap_or_default()
            .to_string()
    };
    if bauen {
        zustand.anfragen_bauen.fetch_add(1, Ordering::SeqCst);
    } else if kopf("x-variants") != "Fabric.Routing.FabricIQ.V2" {
        zustand.ohne_fassung.fetch_add(1, Ordering::SeqCst);
    }
    let token = kopf("authorization").replace("Bearer ", "");
    if !zustand.gueltig.lock().unwrap().contains(&token) {
        zustand.abgelehnt.fetch_add(1, Ordering::SeqCst);
        return (
            StatusCode::UNAUTHORIZED,
            [(header::WWW_AUTHENTICATE, "Bearer error=\"invalid_token\"")],
        )
            .into_response();
    }
    if bauen && zustand.bauen_verboten.load(Ordering::SeqCst) {
        return (StatusCode::FORBIDDEN, "FeatureNotAvailable").into_response();
    }
    // Wie das Original: die neueste Fassung geht nicht über `initialize`.
    let (kopfteil, koerper) = anfrage.into_parts();
    let koerper = axum::body::to_bytes(koerper, usize::MAX).await.unwrap();
    let nachricht: Value = serde_json::from_slice(&koerper).unwrap_or_default();
    if nachricht["method"] == "initialize" && nachricht["params"]["protocolVersion"] == "2026-07-28"
    {
        return Json(json!({ "jsonrpc": "2.0", "id": nachricht["id"], "error": {
            "code": -32022, "message": "Protocol version is not available" } }))
        .into_response();
    }
    next.run(Request::from_parts(kopfteil, koerper.into()))
        .await
}

/// Ein Server je Sitzung: `modell` gehört der Sitzung.
struct Dienst {
    bauen: bool,
    modell: AtomicBool,
    zustand: Arc<Zustand>,
}

fn werkzeug(name: &'static str, lesend: Option<bool>) -> Tool {
    let schema: JsonObject =
        serde_json::from_value(json!({ "type": "object", "properties": {} })).unwrap();
    let mut werkzeug = Tool::new(name, "Attrappe", schema);
    werkzeug.annotations =
        lesend.map(|lesend| ToolAnnotations::from_raw(None, Some(lesend), None, None, None));
    werkzeug
}

impl ServerHandler for Dienst {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
    }

    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(match self.bauen {
            true => vec![
                werkzeug("connection_operations", None),
                werkzeug("measure_operations", None),
            ],
            false => vec![
                werkzeug("DiscoverArtifacts", Some(true)),
                werkzeug("ExecuteQuery", Some(true)),
                // Kennzeichnet sich als lesend, steht aber nicht in der festen Liste.
                werkzeug("NeuesWerkzeug", Some(true)),
            ],
        }))
    }

    async fn call_tool(
        &self,
        anfrage: CallToolRequestParams,
        _: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let text = match anfrage.name.as_ref() {
            "connection_operations" => {
                self.modell.store(true, Ordering::SeqCst);
                "verbunden".to_string()
            }
            "measure_operations" if self.modell.load(Ordering::SeqCst) => {
                self.zustand.gebaut.fetch_add(1, Ordering::SeqCst);
                "Measure angelegt".to_string()
            }
            "measure_operations" => "kein Modell verbunden".to_string(),
            name => format!("{name}: {}", json!(anfrage.arguments)),
        };
        Ok(CallToolResult::success(vec![ContentBlock::text(text)]).into())
    }
}

impl Attrappe {
    async fn starte() -> Attrappe {
        let zustand = Arc::new(Zustand::default());
        let dienst = |bauen: bool| {
            let zustand = Arc::clone(&zustand);
            let service: StreamableHttpService<Dienst, LocalSessionManager> =
                StreamableHttpService::new(
                    move || {
                        if bauen {
                            zustand.sitzungen_bauen.fetch_add(1, Ordering::SeqCst);
                        }
                        Ok(Dienst {
                            bauen,
                            modell: AtomicBool::new(false),
                            zustand: Arc::clone(&zustand),
                        })
                    },
                    Default::default(),
                    StreamableHttpServerConfig::default(),
                );
            service
        };
        let app = Router::new()
            .nest_service("/lesen", dienst(false))
            .nest_service("/bauen", dienst(true))
            .layer(from_fn_with_state(Arc::clone(&zustand), pruefen))
            .route("/organizations/oauth2/v2.0/token", post(token))
            .with_state(Arc::clone(&zustand));
        let lauscher = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let basis = format!("http://{}", lauscher.local_addr().unwrap());
        let ende = tokio::spawn(async move {
            axum::serve(lauscher, app).await.unwrap();
        });
        Attrappe {
            basis,
            zustand,
            ende,
        }
    }

    fn server(&self, schreiben: bool, angemeldet: bool) -> PowerBiServer {
        let zugang = Zugang::mit_umgebung(&PowerBi, |name| match name {
            "POWERBI_CLIENT_ID" => Some("test-client".to_string()),
            // Unter diesem Namen schickt quiver das Feld „schreiben“.
            "POWERBI_SCHREIBEN" if schreiben => Some("an".to_string()),
            _ => None,
        });
        let ziel = Ziel {
            client_id: "test-client".to_string(),
            mandant: "organizations".to_string(),
            authority: self.basis.clone(),
            lesen: format!("{}/lesen", self.basis),
            bauen: format!("{}/bauen", self.basis),
        };
        let tresor = TresorWahl::aus_wert(Some("memory"));
        if angemeldet {
            tresor
                .schreiben("organizations/test-client", REFRESH)
                .unwrap();
        }
        let anmeldung =
            anmeldung::bauen(&ziel, tresor, BrowserWahl::aus(), Duration::from_secs(1)).unwrap();
        PowerBiServer::mit_anmeldung(zugang, Some((ziel, anmeldung)))
    }

    fn zahl(&self, wahl: impl Fn(&Zustand) -> &AtomicUsize) -> usize {
        wahl(&self.zustand).load(Ordering::SeqCst)
    }
}

fn namen(server: &PowerBiServer) -> Vec<String> {
    let liste = server.werkzeuge();
    liste.iter().map(|tool| tool.name.to_string()).collect()
}

async fn text(server: &PowerBiServer, name: &str) -> String {
    let ergebnis = server.aufrufen(name, None).await.unwrap();
    // Die Attrappe antwortet auf älterem Protokoll ohne das Feld; Hermes
    // verlangt es.
    assert_eq!(
        ergebnis.result_type,
        Some(rmcp::model::ResultType::COMPLETE)
    );
    let text = ergebnis.content[0].as_text().unwrap().text.clone();
    assert!(!text.contains("geheim"), "Geheimnis in der Antwort: {text}");
    text
}

#[tokio::test]
async fn ohne_schalter_wird_nur_gelesen_und_der_bauserver_nie_gefragt() {
    let attrappe = Attrappe::starte().await;
    let server = attrappe.server(false, true);
    server.listen_holen().await;
    assert_eq!(
        namen(&server),
        [
            "DiscoverArtifacts",
            "ExecuteQuery",
            "NeuesWerkzeug",
            "powerbi_profile"
        ]
    );

    let argumente = json!({ "query": "EVALUATE Umsatz" });
    let ergebnis = server
        .aufrufen("ExecuteQuery", argumente.as_object().cloned())
        .await
        .unwrap();
    let antwort = &ergebnis.content[0].as_text().unwrap().text;
    assert!(antwort.contains("EVALUATE Umsatz"), "{antwort}");

    // Auch ein Werkzeug, das sich selbst „lesend“ nennt, bleibt zu.
    for name in ["measure_operations", "NeuesWerkzeug"] {
        let antwort = text(&server, name).await;
        assert!(antwort.contains("Schreiben erlauben"), "{name}: {antwort}");
    }
    assert!(text(&server, "powerbi_profile").await.contains("aus –"));
    assert_eq!(attrappe.zahl(|z| &z.anfragen_bauen), 0);
    assert_eq!(attrappe.zahl(|z| &z.ohne_fassung), 0);
}

#[tokio::test]
async fn mit_schalter_bleibt_das_modell_ueber_den_tokenwechsel_verbunden() {
    let attrappe = Attrappe::starte().await;
    let server = attrappe.server(true, true);
    server.listen_holen().await;
    assert!(namen(&server).contains(&"measure_operations".to_string()));
    let bau = server
        .werkzeuge()
        .into_iter()
        .find(|tool| tool.name == "measure_operations")
        .unwrap();
    assert_eq!(bau.annotations.unwrap().destructive_hint, Some(true));

    assert_eq!(text(&server, "connection_operations").await, "verbunden");
    // Das Token läuft mitten in der Arbeit ab.
    attrappe.zustand.gueltig.lock().unwrap().clear();
    assert_eq!(
        text(&server, "measure_operations").await,
        "Measure angelegt"
    );

    assert!(attrappe.zahl(|z| &z.abgelehnt) >= 1, "401 kam nie");
    assert_eq!(attrappe.zahl(|z| &z.gebaut), 1, "genau einmal ausgeführt");
    assert_eq!(attrappe.zahl(|z| &z.sitzungen_bauen), 1, "eine Sitzung");
}

#[tokio::test]
async fn faellt_das_bauen_aus_geht_das_lesen_weiter() {
    let attrappe = Attrappe::starte().await;
    attrappe
        .zustand
        .bauen_verboten
        .store(true, Ordering::SeqCst);
    let server = attrappe.server(true, true);
    server.listen_holen().await;
    assert!(text(&server, "DiscoverArtifacts")
        .await
        .contains("DiscoverArtifacts"));

    let profil = text(&server, "powerbi_profile").await;
    assert!(profil.contains("Mandanteneinstellung"), "{profil}");
    let fehler = server.aufrufen("measure_operations", None).await;
    assert!(fehler.unwrap_err().message.contains("Mandanteneinstellung"));

    // Schaltet der Admin frei, geht es ohne Neustart.
    attrappe
        .zustand
        .bauen_verboten
        .store(false, Ordering::SeqCst);
    assert_eq!(text(&server, "connection_operations").await, "verbunden");
}

#[tokio::test]
async fn ohne_anmeldung_kommt_der_hinweis_und_keine_anfrage() {
    let attrappe = Attrappe::starte().await;
    let server = attrappe.server(true, false);
    server.listen_holen().await;
    assert_eq!(namen(&server), ["powerbi_profile"]);
    let antwort = text(&server, "DiscoverArtifacts").await;
    assert!(antwort.contains("Anmelden"), "{antwort}");
    assert_eq!(attrappe.zahl(|z| &z.abgelehnt), 0);
    assert_eq!(attrappe.zahl(|z| &z.anfragen_bauen), 0);
}

/// So startet quiver das Programm: als Kindprozess mit den Feldern als Umgebung.
#[tokio::test]
async fn als_programm_ueber_stdio() {
    let attrappe = Attrappe::starte().await;
    let fest = format!("{ACCESS}fest");
    attrappe
        .zustand
        .gueltig
        .lock()
        .unwrap()
        .insert(fest.clone());
    let befehl = || {
        let mut befehl = tokio::process::Command::new(env!("CARGO_BIN_EXE_quiver-powerbi"));
        befehl
            .env("POWERBI_CLIENT_ID", "test-client")
            .env("POWERBI_SCHREIBEN", "an")
            .env("POWERBI_VAULT", "memory")
            .env("POWERBI_ACCESS_TOKEN", &fest)
            .env("POWERBI_READ_URL", format!("{}/lesen", attrappe.basis))
            .env("POWERBI_AUTHORING_URL", format!("{}/bauen", attrappe.basis))
            .stderr(Stdio::null())
            .kill_on_drop(true);
        befehl
    };

    let test = befehl().arg("testen").output().await.unwrap();
    let ausgabe = String::from_utf8(test.stdout).unwrap();
    assert!(test.status.success(), "{ausgabe}");
    assert!(ausgabe.starts_with("OK · 2 Zugänge"), "{ausgabe}");
    assert!(!ausgabe.contains("geheim"), "{ausgabe}");

    let mut kind = befehl()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = kind.stdin.take().unwrap();
    let mut zeilen = BufReader::new(kind.stdout.take().unwrap()).lines();
    for nachricht in [
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {},
            "clientInfo": {"name": "test", "version": "0"}}}),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}}),
    ] {
        stdin
            .write_all(format!("{nachricht}\n").as_bytes())
            .await
            .unwrap();
    }
    let liste = tokio::time::timeout(Duration::from_secs(30), async {
        while let Some(zeile) = zeilen.next_line().await.unwrap() {
            let wert: Value = serde_json::from_str(&zeile).unwrap();
            if wert["id"] == 2 {
                return wert.to_string();
            }
        }
        panic!("keine Werkzeugliste");
    })
    .await
    .unwrap();
    for name in ["ExecuteQuery", "measure_operations", "powerbi_profile"] {
        assert!(liste.contains(name), "{name} fehlt: {liste}");
    }
}
