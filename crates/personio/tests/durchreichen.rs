// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! `quiver-personio` gegen eine Attrappe: Metadaten, Anmeldedienst und der
//! Personio-MCP auf `127.0.0.1`. Kein Test spricht mit Personio.
//!
//! Die Attrappe verhält sich im Entscheidenden wie das Original:
//!
//! - Der Anmeldedienst (eigener Ursprung, wie `login.personio.com`) nennt eine
//!   Authorize-Adresse **ohne** `audience`; die Metadaten am Ursprung der
//!   MCP-Adresse nennen dieselbe Adresse **mit** `audience`. Der Anmeldedienst
//!   lehnt jede Anfrage ohne diese Audience ab.
//! - Der MCP verlangt einen `Bearer` mit gültigem Token und lehnt ein
//!   abgelaufenes mit `401` ab.
//! - Ein Werkzeug ändert etwas (`create_absence_request`); die beiden anderen
//!   sind als lesend gekennzeichnet.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{Form, Query, Request, State};
use axum::http::{header, StatusCode};
use axum::middleware::{from_fn_with_state, Next};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use m365_anmeldung::{Anmeldung as _, Browser, KeinBrowser, SpeicherTresor, Token};
use quiver_personio::anmeldung::{Anmeldung, Ziel};
use quiver_personio::server::PersonioServer;
use quiver_personio::{Personio, Zugang};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ErrorData, JsonObject,
    ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
    ToolAnnotations,
};
use rmcp::service::RequestContext;
use rmcp::transport::streamable_http_server::{
    session::local::LocalSessionManager, StreamableHttpServerConfig, StreamableHttpService,
};
use rmcp::{RoleServer, ServerHandler};
use serde_json::{json, Value};

/// Kein echtes Geheimnis; darf in keiner Antwort auftauchen.
const ACCESS: &str = "access-geheim-";
const REFRESH: &str = "refresh-geheim-";
const CLIENT_ID: &str = "quiver-test-client";
const AUDIENCE: &str = "https://app.personio.com/mcp";

#[derive(Default)]
struct Zustand {
    /// Gültige Access-Tokens.
    gueltig: Mutex<HashSet<String>>,
    /// Gültige Refresh-Tokens (Rotation: jedes nur einmal).
    refreshes: Mutex<HashSet<String>>,
    /// Ausgegebene Codes → code_challenge.
    codes: Mutex<HashMap<String, String>>,
    ausgestellt: AtomicUsize,
    code_nummer: AtomicUsize,
    /// Anfragen an den MCP (jede).
    aufrufe: AtomicUsize,
    /// Abgelehnte Anfragen (401).
    abgelehnt: AtomicUsize,
    /// Ausgeführte Abwesenheitsanträge.
    geschrieben: AtomicUsize,
    /// Erneuerungen über das Refresh-Token.
    erneuerungen: AtomicUsize,
    /// Anmeldungen über den Browser-Ablauf.
    anmeldungen: AtomicUsize,
}

/// Was alle Wege der Attrappe brauchen.
#[derive(Clone)]
struct Geteilt {
    zustand: Arc<Zustand>,
    mcp_basis: String,
    as_basis: String,
}

impl Zustand {
    fn token_ausstellen(&self) -> Json<Value> {
        let nummer = self.ausgestellt.fetch_add(1, Ordering::SeqCst);
        let access = format!("{ACCESS}{nummer}");
        let refresh = format!("{REFRESH}{nummer}");
        self.gueltig.lock().unwrap().insert(access.clone());
        self.refreshes.lock().unwrap().insert(refresh.clone());
        Json(json!({
            "token_type": "Bearer",
            "access_token": access,
            "refresh_token": refresh,
            "expires_in": 3600,
        }))
    }
}

struct Attrappe {
    mcp_basis: String,
    zustand: Arc<Zustand>,
    ende: Vec<tokio::task::JoinHandle<()>>,
}

impl Drop for Attrappe {
    fn drop(&mut self) {
        for ende in &self.ende {
            ende.abort();
        }
    }
}

fn oauth_fehler(code: &str) -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({ "error": code, "error_description": "Attrappe" })),
    )
        .into_response()
}

/// Der Anmeldedienst: prüft die Anfrage wie das Original und leitet mit Code
/// zurück. Ohne `audience` antwortet er mit 400.
async fn authorize(
    State(geteilt): State<Geteilt>,
    Query(abfrage): Query<HashMap<String, String>>,
) -> Response {
    let wert = |name: &str| abfrage.get(name).map(String::as_str).unwrap_or_default();
    if wert("response_type") != "code" {
        return (StatusCode::BAD_REQUEST, "response_type").into_response();
    }
    if wert("client_id") != CLIENT_ID {
        return (StatusCode::BAD_REQUEST, "client_id").into_response();
    }
    if wert("audience") != AUDIENCE {
        return (StatusCode::BAD_REQUEST, "audience fehlt").into_response();
    }
    if !wert("scope").split(' ').any(|scope| scope == "mcp:access") {
        return (StatusCode::BAD_REQUEST, "scope mcp:access fehlt").into_response();
    }
    if wert("code_challenge_method") != "S256" || wert("code_challenge").is_empty() {
        return (StatusCode::BAD_REQUEST, "PKCE fehlt").into_response();
    }
    if wert("state").is_empty() {
        return (StatusCode::BAD_REQUEST, "state fehlt").into_response();
    }
    let redirect_uri = wert("redirect_uri");
    if !redirect_uri.starts_with("http://127.0.0.1:") {
        return (StatusCode::BAD_REQUEST, "redirect_uri").into_response();
    }

    let code = format!(
        "code-{}",
        geteilt.zustand.code_nummer.fetch_add(1, Ordering::SeqCst)
    );
    geteilt
        .zustand
        .codes
        .lock()
        .unwrap()
        .insert(code.clone(), wert("code_challenge").to_string());
    geteilt.zustand.anmeldungen.fetch_add(1, Ordering::SeqCst);
    Redirect::to(&format!(
        "{redirect_uri}?code={code}&state={}",
        wert("state")
    ))
    .into_response()
}

/// Der Token-Endpunkt: Code-Tausch mit PKCE-Prüfung und Erneuerung mit Rotation.
async fn token(
    State(geteilt): State<Geteilt>,
    Form(felder): Form<HashMap<String, String>>,
) -> Response {
    let zustand = &geteilt.zustand;
    let wert = |name: &str| felder.get(name).cloned().unwrap_or_default();
    if wert("client_id") != CLIENT_ID {
        return oauth_fehler("invalid_client");
    }
    match wert("grant_type").as_str() {
        "authorization_code" => {
            let Some(challenge) = zustand.codes.lock().unwrap().remove(&wert("code")) else {
                return oauth_fehler("invalid_grant");
            };
            if wert("redirect_uri").is_empty() {
                return oauth_fehler("invalid_request");
            }
            if quiver_personio::pkce::challenge(&wert("code_verifier")) != challenge {
                return oauth_fehler("invalid_grant");
            }
            zustand.token_ausstellen().into_response()
        }
        "refresh_token" => {
            if !zustand
                .refreshes
                .lock()
                .unwrap()
                .remove(&wert("refresh_token"))
            {
                return oauth_fehler("invalid_grant");
            }
            zustand.erneuerungen.fetch_add(1, Ordering::SeqCst);
            zustand.token_ausstellen().into_response()
        }
        _ => oauth_fehler("unsupported_grant_type"),
    }
}

/// Der MCP verlangt ein gültiges Token; sonst `401` mit Challenge.
async fn pruefen(State(zustand): State<Arc<Zustand>>, anfrage: Request, next: Next) -> Response {
    zustand.aufrufe.fetch_add(1, Ordering::SeqCst);
    let token = anfrage
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|wert| wert.to_str().ok())
        .unwrap_or_default()
        .replace("Bearer ", "");
    if !zustand.gueltig.lock().unwrap().contains(&token) {
        zustand.abgelehnt.fetch_add(1, Ordering::SeqCst);
        return (
            StatusCode::UNAUTHORIZED,
            [(header::WWW_AUTHENTICATE, "Bearer error=\"invalid_token\"")],
        )
            .into_response();
    }
    next.run(anfrage).await
}

fn werkzeug(name: &'static str, lesend: bool) -> Tool {
    let schema: JsonObject =
        serde_json::from_value(json!({ "type": "object", "properties": {} })).unwrap();
    let mut werkzeug = Tool::new(name, "Attrappe", schema);
    werkzeug.annotations = Some(ToolAnnotations::from_raw(
        None,
        Some(lesend),
        None,
        Some(lesend),
        None,
    ));
    werkzeug
}

/// Der Personio-MCP der Attrappe: zwei lesende Werkzeuge und eines, das ändert.
struct Dienst {
    zustand: Arc<Zustand>,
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
        Ok(ListToolsResult::with_all_items(vec![
            werkzeug("read_employees", true),
            werkzeug("read_absences", true),
            werkzeug("create_absence_request", false),
        ]))
    }

    async fn call_tool(
        &self,
        anfrage: CallToolRequestParams,
        _: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let name = anfrage.name.to_string();
        let text = match name.as_str() {
            "create_absence_request" => {
                self.zustand.geschrieben.fetch_add(1, Ordering::SeqCst);
                "Antrag gestellt".to_string()
            }
            sonst => format!("ok:{sonst}"),
        };
        Ok(CallToolResult::success(vec![ContentBlock::text(text)]).into())
    }
}

impl Attrappe {
    async fn starte() -> Attrappe {
        let zustand = Arc::new(Zustand::default());
        let lauscher_mcp = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mcp_basis = format!("http://{}", lauscher_mcp.local_addr().unwrap());
        let lauscher_as = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let as_basis = format!("http://{}", lauscher_as.local_addr().unwrap());
        let geteilt = Geteilt {
            zustand: Arc::clone(&zustand),
            mcp_basis: mcp_basis.clone(),
            as_basis: as_basis.clone(),
        };

        // Der MCP-Ursprung (wie app.personio.com): geschützte Ressource,
        // Server-Metadaten mit audience und der MCP selbst.
        let mcp_app = Router::new()
            .route(
                "/.well-known/oauth-protected-resource/mcp",
                get(|State(g): State<Geteilt>| async move {
                    Json(json!({
                        "resource": format!("{}/mcp", g.mcp_basis),
                        "authorization_servers": [g.as_basis],
                        "bearer_methods_supported": ["header"],
                        "scopes_supported": ["openid", "offline_access", "mcp:access"],
                    }))
                }),
            )
            .route(
                "/.well-known/oauth-authorization-server",
                get(|State(g): State<Geteilt>| async move {
                    Json(json!({
                        "issuer": format!("{}/", g.mcp_basis),
                        "authorization_endpoint": format!(
                            "{}/authorize?audience={AUDIENCE}", g.as_basis
                        ),
                        "token_endpoint": format!("{}/token", g.as_basis),
                        "code_challenge_methods_supported": ["S256"],
                        "token_endpoint_auth_methods_supported": ["none"],
                    }))
                }),
            )
            .with_state(geteilt.clone())
            .merge(
                Router::new()
                    .nest_service(
                        "/mcp",
                        StreamableHttpService::new(
                            {
                                let zustand = Arc::clone(&zustand);
                                move || {
                                    Ok(Dienst {
                                        zustand: Arc::clone(&zustand),
                                    })
                                }
                            },
                            Arc::new(LocalSessionManager::default()),
                            StreamableHttpServerConfig::default(),
                        ),
                    )
                    // Nur der MCP verlangt ein Token; die Metadaten sind offen.
                    .layer(from_fn_with_state(Arc::clone(&zustand), pruefen)),
            );

        // Der Anmeldedienst (wie login.personio.com): eigene Metadaten ohne
        // audience, Authorize und Token.
        let as_app = Router::new()
            .route(
                "/.well-known/oauth-authorization-server",
                get(|State(g): State<Geteilt>| async move {
                    Json(json!({
                        "issuer": format!("{}/", g.as_basis),
                        "authorization_endpoint": format!("{}/authorize", g.as_basis),
                        "token_endpoint": format!("{}/token", g.as_basis),
                        "code_challenge_methods_supported": ["S256", "plain"],
                        "token_endpoint_auth_methods_supported": ["none"],
                    }))
                }),
            )
            .route("/authorize", get(authorize))
            .route("/token", post(token))
            .with_state(geteilt);

        let ende_mcp = tokio::spawn(async move {
            axum::serve(lauscher_mcp, mcp_app).await.unwrap();
        });
        let ende_as = tokio::spawn(async move {
            axum::serve(lauscher_as, as_app).await.unwrap();
        });
        Attrappe {
            mcp_basis,
            zustand,
            ende: vec![ende_mcp, ende_as],
        }
    }
}

/// Ein Browser, der die Anmeldeseite „öffnet“: er ruft die Authorize-Adresse
/// ab und folgt der Rückleitung an den Loopback-Lauscher.
struct BrowserAttrappe;

impl Browser for BrowserAttrappe {
    fn oeffnen(&self, url: &str) -> anyhow::Result<()> {
        let url = url.to_string();
        tokio::spawn(async move {
            let http = reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .unwrap();
            let antwort = http.get(&url).send().await.expect("Authorize");
            assert!(
                antwort.status().is_redirection(),
                "Authorize antwortet {}",
                antwort.status()
            );
            let ziel = antwort
                .headers()
                .get(header::LOCATION)
                .expect("Location")
                .to_str()
                .unwrap()
                .to_string();
            let _ = http.get(&ziel).send().await;
        });
        Ok(())
    }
}

fn zugang(schreiben: bool) -> Zugang {
    Zugang::mit_umgebung(&Personio, |name| match name {
        "PERSONIO_CLIENT_ID" => Some(CLIENT_ID.to_string()),
        // Unter diesem Namen schickt quiver das Feld „schreiben“.
        "PERSONIO_WRITE" if schreiben => Some("an".to_string()),
        _ => None,
    })
}

async fn text(server: &PersonioServer, name: &str) -> String {
    let ergebnis = server.aufrufen(name, None).await.unwrap();
    assert_eq!(
        ergebnis.result_type,
        Some(rmcp::model::ResultType::COMPLETE)
    );
    let text = ergebnis.content[0].as_text().unwrap().text.clone();
    assert!(!text.contains("geheim"), "Geheimnis in der Antwort: {text}");
    text
}

#[tokio::test]
async fn anmelden_durchreichen_und_schreibschutz() {
    let attrappe = Attrappe::starte().await;
    // Die Anmeldung liest die MCP-Adresse aus der Umgebung (wie quiver sie setzt).
    std::env::set_var("PERSONIO_URL", format!("{}/mcp", attrappe.mcp_basis));

    let tresor: Arc<dyn m365_anmeldung::Tresor> = Arc::new(SpeicherTresor::neu());
    let ziel = Ziel {
        mcp: format!("{}/mcp", attrappe.mcp_basis),
        client_id: CLIENT_ID.to_string(),
        scopes: vec![
            "openid".to_string(),
            "offline_access".to_string(),
            "mcp:access".to_string(),
        ],
        umleitungen: vec!["http://127.0.0.1:0/callback".to_string()],
        warten: Duration::from_secs(10),
        lauscher_hoechstens: Duration::from_secs(10),
        takt: Duration::from_secs(3600),
    };

    // 1. Anmelden im „Browser“: die Attrappe prüft audience, scope und PKCE.
    let anmeldung = Anmeldung::neu(ziel.clone(), tresor.clone(), Arc::new(BrowserAttrappe))
        .unwrap()
        .mit_browser();
    let token = anmeldung.access_token().await.expect("Anmeldung");
    assert!(matches!(token, Token::Bereit(_)));
    assert_eq!(attrappe.zustand.anmeldungen.load(Ordering::SeqCst), 1);
    // Das Refresh-Token liegt im Tresor, das Access-Token nicht.
    let gespeichert = tresor.lesen(&ziel.mcp).unwrap().expect("Refresh-Token");
    assert!(gespeichert.starts_with(REFRESH), "{gespeichert}");

    // 2. Der Server nutzt dieselbe Anmeldung (ohne Browser) und reicht durch.
    let server =
        PersonioServer::mit_diensten(zugang(false), tresor.clone(), Arc::new(KeinBrowser::neu()));
    assert!(server.liste_holen().await, "Werkzeugliste nicht geholt");
    let namen: Vec<String> = server
        .werkzeuge()
        .iter()
        .map(|werkzeug| werkzeug.name.to_string())
        .collect();
    assert_eq!(
        namen,
        [
            "read_employees",
            "read_absences",
            "create_absence_request",
            "personio_profile"
        ]
    );

    // Lesen geht durch.
    assert_eq!(text(&server, "read_employees").await, "ok:read_employees");

    // Schreiben ist ohne Schalter gesperrt – und es geht keine Anfrage hinaus.
    let vorher = attrappe.zustand.aufrufe.load(Ordering::SeqCst);
    let gesperrt = text(&server, "create_absence_request").await;
    assert!(gesperrt.contains("Schreiben erlauben"), "{gesperrt}");
    assert!(gesperrt.contains("quiver-Fenster"), "{gesperrt}");
    assert_eq!(attrappe.zustand.aufrufe.load(Ordering::SeqCst), vorher);
    assert_eq!(attrappe.zustand.geschrieben.load(Ordering::SeqCst), 0);

    // Das Profil nennt den Zustand, kein Geheimnis.
    let profil = text(&server, "personio_profile").await;
    assert!(profil.contains("bereit, 3 Werkzeuge"), "{profil}");
    assert!(profil.contains("Schreiben: aus"), "{profil}");

    // 3. Mit Schalter geht der Antrag durch – genau einmal.
    let server_an =
        PersonioServer::mit_diensten(zugang(true), tresor.clone(), Arc::new(KeinBrowser::neu()));
    assert!(server_an.liste_holen().await);
    assert_eq!(
        text(&server_an, "create_absence_request").await,
        "Antrag gestellt"
    );
    assert_eq!(attrappe.zustand.geschrieben.load(Ordering::SeqCst), 1);
    assert!(text(&server_an, "personio_profile")
        .await
        .contains("Schreiben: an"));

    // 4. Ein unbekanntes Werkzeug geht nicht hinaus.
    let vorher = attrappe.zustand.aufrufe.load(Ordering::SeqCst);
    let unbekannt = server_an.aufrufen("gibtsnicht", None).await;
    assert!(
        unbekannt.is_err(),
        "unbekanntes Werkzeug muss ein Fehler sein"
    );
    assert_eq!(attrappe.zustand.aufrufe.load(Ordering::SeqCst), vorher);

    // 5. Das Access-Token läuft ab: 401 → erneuern → einmal wiederholen.
    attrappe.zustand.gueltig.lock().unwrap().clear();
    let vorher_abgelehnt = attrappe.zustand.abgelehnt.load(Ordering::SeqCst);
    let vorher_erneuert = attrappe.zustand.erneuerungen.load(Ordering::SeqCst);
    assert_eq!(text(&server_an, "read_absences").await, "ok:read_absences");
    assert!(
        attrappe.zustand.abgelehnt.load(Ordering::SeqCst) > vorher_abgelehnt,
        "401 kam nie"
    );
    assert_eq!(
        attrappe.zustand.erneuerungen.load(Ordering::SeqCst),
        vorher_erneuert + 1
    );
}

#[tokio::test]
async fn ohne_anmeldung_nur_profil_und_hinweis() {
    let attrappe = Attrappe::starte().await;
    let server = PersonioServer::mit_diensten(
        zugang(false),
        Arc::new(SpeicherTresor::neu()),
        Arc::new(KeinBrowser::neu()),
    );
    // Kein Refresh-Token im Tresor, kein Browser im MCP-Betrieb: der Hinweis.
    let antwort = text(&server, "read_employees").await;
    assert!(antwort.contains("Personio-Anmeldung nötig"), "{antwort}");
    assert!(antwort.contains("Tools → Personio"), "{antwort}");
    // Die Werkzeugliste bleibt leer: kein Zugriff ohne Anmeldung.
    let namen: Vec<String> = server
        .werkzeuge()
        .iter()
        .map(|werkzeug| werkzeug.name.to_string())
        .collect();
    assert_eq!(namen, ["personio_profile"]);
    assert_eq!(attrappe.zustand.aufrufe.load(Ordering::SeqCst), 0);
    assert_eq!(attrappe.zustand.anmeldungen.load(Ordering::SeqCst), 0);
}

#[test]
fn die_anmeldung_braucht_eine_client_id() {
    let fehler = Ziel::mit_umgebung(&quiver_tools_kern::Profil::leer(), |_| None).unwrap_err();
    assert!(fehler.contains("PERSONIO_CLIENT_ID"), "{fehler}");
    // Und das Profil-Tool sagt, was fehlt.
    let laufzeit = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    laufzeit.block_on(async {
        let server = PersonioServer::mit_diensten(
            Zugang::mit_umgebung(&Personio, |_| None),
            Arc::new(SpeicherTresor::neu()),
            Arc::new(KeinBrowser::neu()),
        );
        assert!(text(&server, "personio_profile")
            .await
            .contains("Zugang fehlt"));
    });
}
