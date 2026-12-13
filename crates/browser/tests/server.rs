// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Der MCP-Server gegen eine Attrappe des Browsers: Sperren, Aufzeichnung,
//! Skript und Abspielen – ohne echten Browser.

use std::sync::{Arc, Mutex};

use quiver_browser::bruecke::Fehler;
use quiver_browser::server::{Kanal, Zukunft};
use quiver_browser::{BrowserServer, BrowserWerkzeug};
use quiver_tools_kern::Zugang;
use rmcp::model::{CallToolResult, JsonObject};
use serde_json::{json, Value};

type Antworter = dyn Fn(&str, &Value) -> Result<Value, Fehler> + Send + Sync;

struct Attrappe {
    aufrufe: Mutex<Vec<(String, Value)>>,
    antworten: Box<Antworter>,
}

impl Kanal for Attrappe {
    fn rufen<'a>(&'a self, befehl: &'a str, args: Value) -> Zukunft<'a> {
        self.aufrufe
            .lock()
            .unwrap()
            .push((befehl.to_string(), args.clone()));
        let a = (self.antworten)(befehl, &args);
        Box::pin(async move { a })
    }
}

fn ziel(rolle: &str, name: &str, geheim: bool) -> Value {
    json!({
        "rolle": rolle, "name": name, "geheim": geheim, "tag": "input", "typ": "",
        "selektoren": [
            {"art": "rolle", "rolle": rolle, "name": name, "eindeutig": true},
            {"art": "css", "wert": "form > input:nth-of-type(2)", "eindeutig": true}
        ]
    })
}

/// Antworten wie die echte Erweiterung (gekürzt).
fn wie_browser(befehl: &str, args: &Value) -> Result<Value, Fehler> {
    Ok(match befehl {
        "oeffnen" => {
            json!({"tab": 7, "url": args["url"], "titel": "Anmelden", "schritt": {"art": "oeffnen", "url": args["url"]}})
        }
        "tippen" => {
            let geheim = args["ref"] == "r2";
            let name = if geheim { "Passwort" } else { "E-Mail" };
            json!({"tab": 7, "ziel": ziel("textbox", name, geheim), "schritt": {"art": "fuellen", "ziel": ziel("textbox", name, geheim), "ersetzen": args["ersetzen"], "absenden": false}})
        }
        "klicken" => {
            json!({"tab": 7, "ziel": ziel("button", "Anmelden", false), "schritt": {"art": "klicken", "ziel": ziel("button", "Anmelden", false), "anzahl": 1, "knopf": "links"}})
        }
        "pruefen" => {
            json!({"tab": 7, "erfuellt": true, "ist": null, "schritt": {"art": "pruefen", "pruefung": {"art": args["art"], "erwartet": args["erwartet"], "ziel": null}}})
        }
        "finden" => json!({"ref": "r9"}),
        "lesen" => {
            json!({"tab": 7, "titel": "Anmelden", "url": "https://example.com", "text": "textbox \"E-Mail\" [r1]"})
        }
        _ => return Err(Fehler::neu("ref_veraltet", "Marke r1 gibt es nicht mehr")),
    })
}

fn server(umgebung: &[(&str, &str)]) -> (BrowserServer, Arc<Attrappe>) {
    let werte: Vec<(String, String)> = umgebung
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    let zugang = Zugang::mit_umgebung(&BrowserWerkzeug, move |name| {
        werte
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
    });
    let attrappe = Arc::new(Attrappe {
        aufrufe: Mutex::new(Vec::new()),
        antworten: Box::new(wie_browser),
    });
    (BrowserServer::mit(zugang, attrappe.clone()), attrappe)
}

fn args(wert: Value) -> Option<JsonObject> {
    match wert {
        Value::Object(o) => Some(o),
        _ => None,
    }
}

fn text(e: &CallToolResult) -> String {
    e.content
        .iter()
        .filter_map(|c| c.as_text().map(|t| t.text.clone()))
        .collect::<Vec<_>>()
        .join("\n")
}

const MIT_SCHREIBEN: &[(&str, &str)] =
    &[("BROWSER_BROWSER", "chromium"), ("BROWSER_SCHREIBEN", "an")];

#[tokio::test]
async fn ohne_zugang_nur_der_hinweis() {
    let (s, a) = server(&[]);
    let e = s.aufrufen("browser_lesen", args(json!({}))).await;
    assert!(text(&e).contains("Zugang fehlt"), "{}", text(&e));
    assert!(
        a.aufrufe.lock().unwrap().is_empty(),
        "kein Browser angesprochen"
    );
}

#[tokio::test]
async fn ohne_schreiben_kein_klick() {
    let (s, a) = server(&[("BROWSER_BROWSER", "chromium")]);
    let e = s
        .aufrufen("browser_klicken", args(json!({"ref": "r1"})))
        .await;
    assert!(text(&e).contains("Schreiben erlauben"), "{}", text(&e));
    assert!(a.aufrufe.lock().unwrap().is_empty());
    // Lesen geht.
    let e = s
        .aufrufen("browser_lesen", args(json!({"filter": "bedienbar"})))
        .await;
    assert!(text(&e).contains("[r1]"));
    let (befehl, mitgeschickt) = a.aufrufe.lock().unwrap()[0].clone();
    assert_eq!(befehl, "lesen");
    assert_eq!(mitgeschickt["filter"], "bedienbar");
    assert!(
        mitgeschickt["regeln"]["sperrliste"].is_array(),
        "Regeln gehen mit"
    );
}

#[tokio::test]
async fn gesperrte_seiten_und_falsche_adressen_gehen_nicht_hinaus() {
    let (s, a) = server(&[
        ("BROWSER_BROWSER", "chromium"),
        ("BROWSER_BLOCKLIST", "bank.de"),
    ]);
    let e = s
        .aufrufen(
            "browser_oeffnen",
            args(json!({"url": "https://online.bank.de/"})),
        )
        .await;
    assert!(text(&e).starts_with("[seite_gesperrt]"), "{}", text(&e));
    let e = s
        .aufrufen(
            "browser_oeffnen",
            args(json!({"url": "javascript:alert(1)"})),
        )
        .await;
    assert!(text(&e).starts_with("[adresse]"), "{}", text(&e));
    assert!(a.aufrufe.lock().unwrap().is_empty());
}

#[tokio::test]
async fn javascript_braucht_den_eigenen_schalter() {
    let (s, a) = server(MIT_SCHREIBEN);
    let e = s.aufrufen("browser_js", args(json!({"code": "1+1"}))).await;
    assert!(text(&e).starts_with("[javascript_aus]"), "{}", text(&e));
    assert!(a.aufrufe.lock().unwrap().is_empty());
}

#[tokio::test]
async fn fehler_kommen_als_text_mit_code() {
    let (s, _) = server(MIT_SCHREIBEN);
    let e = s
        .aufrufen("browser_scrollen", args(json!({"ref": "r1"})))
        .await;
    assert_eq!(e.is_error, Some(true));
    assert!(text(&e).starts_with("[ref_veraltet]"));
}

/// Der ganze Weg: anmelden, prüfen, Code – das Passwort taucht nirgends auf.
#[tokio::test]
async fn aufzeichnen_und_als_skript_ohne_geheimnis() {
    let (s, _) = server(MIT_SCHREIBEN);
    s.aufrufen(
        "browser_oeffnen",
        args(json!({"url": "https://example.com/login"})),
    )
    .await;
    s.aufrufen("browser_abschnitt", args(json!({"name": "anmelden"})))
        .await;
    s.aufrufen(
        "browser_tippen",
        args(json!({"ref": "r1", "text": "kim@example.com", "ersetzen": true})),
    )
    .await;
    s.aufrufen(
        "browser_tippen",
        args(json!({"ref": "r2", "text": "hunter2", "ersetzen": true})),
    )
    .await;
    s.aufrufen("browser_klicken", args(json!({"ref": "r3"})))
        .await;
    s.aufrufen(
        "browser_pruefen",
        args(json!({"art": "text_sichtbar", "erwartet": "Willkommen"})),
    )
    .await;

    let liste = text(&s.aufrufen("browser_aufzeichnung", args(json!({}))).await);
    assert!(
        liste.contains("$PASSWORT") && !liste.contains("hunter2"),
        "{liste}"
    );

    for format in ["playwright", "selenium"] {
        for art in ["test", "skript"] {
            let e = s
                .aufrufen(
                    "browser_als_skript",
                    args(json!({"format": format, "art": art, "name": "Anmelden"})),
                )
                .await;
            let code = text(&e);
            assert!(!code.contains("hunter2"), "{format}/{art}: {code}");
            assert!(code.contains("PASSWORT"), "{format}/{art}");
            assert!(
                !code.contains("example.com/login"),
                "ab dem Abschnitt: {code}"
            );
        }
    }
    let alles = text(
        &s.aufrufen(
            "browser_als_skript",
            args(json!({"format": "playwright", "name": "x", "ab_abschnitt": "fehlt"})),
        )
        .await,
    );
    assert!(alles.starts_with("[abschnitt_fehlt]"));
}

#[tokio::test]
async fn speichern_braucht_einen_ordner() {
    let (s, _) = server(MIT_SCHREIBEN);
    s.aufrufen(
        "browser_oeffnen",
        args(json!({"url": "https://example.com"})),
    )
    .await;
    let e = s
        .aufrufen(
            "browser_skript_speichern",
            args(json!({"format": "selenium", "name": "x"})),
        )
        .await;
    assert!(text(&e).starts_with("[ordner_fehlt]"), "{}", text(&e));

    let ordner = tempfile::tempdir().unwrap();
    let pfad = ordner.path().to_string_lossy().into_owned();
    let (s, _) = server(&[
        ("BROWSER_BROWSER", "chromium"),
        ("BROWSER_SCHREIBEN", "an"),
        ("BROWSER_SCRIPT_FOLDER", &pfad),
    ]);
    s.aufrufen(
        "browser_oeffnen",
        args(json!({"url": "https://example.com"})),
    )
    .await;
    let e = s
        .aufrufen(
            "browser_skript_speichern",
            args(json!({"format": "selenium", "name": "Start"})),
        )
        .await;
    assert!(text(&e).starts_with("Gespeichert:"), "{}", text(&e));
    assert!(ordner.path().join("test_start.py").is_file());
}

#[tokio::test]
async fn ohne_mitschreiben_bleibt_die_aufzeichnung_leer() {
    let (s, _) = server(&[("BROWSER_BROWSER", "chromium"), ("BROWSER_RECORD", "aus")]);
    s.aufrufen(
        "browser_oeffnen",
        args(json!({"url": "https://example.com"})),
    )
    .await;
    let e = s
        .aufrufen(
            "browser_als_skript",
            args(json!({"format": "playwright", "name": "x"})),
        )
        .await;
    assert!(text(&e).starts_with("[leer]"), "{}", text(&e));
}

#[tokio::test]
async fn der_stapel_haelt_beim_ersten_fehler() {
    let (s, a) = server(MIT_SCHREIBEN);
    let e = s
        .aufrufen(
            "browser_stapel",
            args(json!({"schritte": [
                {"werkzeug": "browser_lesen", "argumente": {}},
                {"werkzeug": "browser_scrollen", "argumente": {"ref": "r1"}},
                {"werkzeug": "browser_lesen", "argumente": {}}
            ]})),
        )
        .await;
    assert_eq!(e.is_error, Some(true));
    assert!(text(&e).contains("Angehalten nach diesem Fehler"));
    assert_eq!(
        a.aufrufe.lock().unwrap().len(),
        2,
        "der dritte Schritt lief nicht"
    );
}

#[tokio::test]
async fn abspielen_findet_ueber_selektoren() {
    let (s, a) = server(MIT_SCHREIBEN);
    s.aufrufen(
        "browser_oeffnen",
        args(json!({"url": "https://example.com/login"})),
    )
    .await;
    s.aufrufen(
        "browser_tippen",
        args(json!({"ref": "r1", "text": "kim@example.com", "ersetzen": true})),
    )
    .await;
    s.aufrufen("browser_klicken", args(json!({"ref": "r3"})))
        .await;
    a.aufrufe.lock().unwrap().clear();

    let e = s
        .aufrufen("browser_skript_abspielen", args(json!({})))
        .await;
    assert!(
        text(&e).starts_with("Alle 3 Schritte abgespielt"),
        "{}",
        text(&e)
    );
    let befehle: Vec<String> = a
        .aufrufe
        .lock()
        .unwrap()
        .iter()
        .map(|(b, _)| b.clone())
        .collect();
    assert_eq!(
        befehle,
        ["oeffnen", "finden", "tippen", "finden", "klicken"]
    );
    let (_, klick) = a.aufrufe.lock().unwrap()[4].clone();
    assert_eq!(klick["ref"], "r9", "die gefundene Marke");
}

#[tokio::test]
async fn abspielen_ueberspringt_geheimes_ehrlich() {
    let (s, a) = server(MIT_SCHREIBEN);
    s.aufrufen(
        "browser_tippen",
        args(json!({"ref": "r2", "text": "hunter2"})),
    )
    .await;
    s.aufrufen("browser_klicken", args(json!({"ref": "r3"})))
        .await;
    a.aufrufe.lock().unwrap().clear();
    let e = s
        .aufrufen("browser_skript_abspielen", args(json!({})))
        .await;
    let t = text(&e);
    assert!(
        t.starts_with("1 Schritte abgespielt, 1 übersprungen"),
        "{t}"
    );
    assert!(t.contains("⚠") && !t.contains("hunter2"), "{t}");
    let befehle: Vec<String> = a
        .aufrufe
        .lock()
        .unwrap()
        .iter()
        .map(|(b, _)| b.clone())
        .collect();
    assert!(
        !befehle.contains(&"tippen".to_string()),
        "nichts Falsches getippt: {befehle:?}"
    );
}

#[tokio::test]
async fn status_nennt_verbindung_und_schalter() {
    let (s, _) = server(&[
        ("BROWSER_BROWSER", "brave"),
        ("BROWSER_BLOCKLIST", "bank.de"),
    ]);
    let t = text(&s.aufrufen("browser_status", args(json!({}))).await);
    assert!(
        t.starts_with("Nicht verbunden: [ref_veraltet]"),
        "die Attrappe kennt hallo nicht: {t}"
    );
    assert!(
        t.contains("Browser: Brave")
            && t.contains("Schreiben: aus")
            && t.contains("Gesperrt: bank.de"),
        "{t}"
    );
}

#[test]
fn jedes_werkzeug_ist_gekennzeichnet() {
    let (s, _) = server(&[]);
    for w in s.werkzeuge() {
        let h = w.annotations.as_ref().expect("Annotationen");
        let lesend = h.read_only_hint.expect("read_only_hint");
        assert_eq!(h.destructive_hint, Some(!lesend), "{}", w.name);
        assert_eq!(
            w.input_schema.get("type"),
            Some(&json!("object")),
            "{}",
            w.name
        );
    }
}
