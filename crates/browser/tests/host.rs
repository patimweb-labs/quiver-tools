// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Der echte Native Host als Prozess, die Erweiterung als Attrappe auf
//! stdin/stdout, ein MCP-Prozess über die Brücke – auf Linux, macOS und
//! Windows gleich (Unix-Socket bzw. Named Pipe).

use std::process::Stdio;
use std::time::Duration;

use quiver_browser::bruecke::{info_lesen, Verbindung};
use quiver_browser::nachricht;
use quiver_browser::orte::{Treffpunkt, ERWEITERUNGS_ID, TREFFPUNKT_TEST};
use serde_json::{json, Value};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

fn host(ordner: &std::path::Path, herkunft: &str) -> Child {
    Command::new(env!("CARGO_BIN_EXE_quiver-browser"))
        .arg(herkunft)
        .env(TREFFPUNKT_TEST, ordner)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .kill_on_drop(true)
        .spawn()
        .expect("Host startet")
}

async fn warten_auf_info(treffpunkt: &Treffpunkt) {
    for _ in 0..100 {
        if info_lesen(&treffpunkt.info).is_some() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("bruecke.json erscheint nicht");
}

/// Die Attrappe der Erweiterung: meldet sich und beantwortet Befehle.
async fn erweiterung(mut ein: ChildStdout, mut aus: ChildStdin) {
    nachricht::schreiben(
        &mut aus,
        &json!({"art": "hallo", "version": "0.13.0", "browser": "Attrappe"}),
    )
    .await
    .unwrap();
    while let Ok(Some(n)) = nachricht::lesen(&mut ein).await {
        if n.get("art").and_then(Value::as_str) == Some("willkommen") {
            continue;
        }
        let id = n["id"].clone();
        let antwort = match n["befehl"].as_str() {
            Some("hallo") => json!({"id": id, "ok": {"version": "0.13.0", "browser": "Attrappe"}}),
            Some("lesen") => {
                json!({"id": id, "ok": {"text": format!("gelesen: {}", n["args"]["filter"])}})
            }
            Some(andere) => {
                json!({"id": id, "fehler": {"code": "ref_veraltet", "text": format!("{andere} geht nicht")}})
            }
            None => continue,
        };
        nachricht::schreiben(&mut aus, &antwort).await.unwrap();
    }
}

#[tokio::test]
async fn ein_aufruf_geht_hin_und_zurueck() {
    let ordner = tempfile::tempdir().unwrap();
    let treffpunkt = Treffpunkt::im_ordner(ordner.path());
    let mut kind = host(
        ordner.path(),
        &format!("chrome-extension://{ERWEITERUNGS_ID}/"),
    );
    let (ein, aus) = (kind.stdout.take().unwrap(), kind.stdin.take().unwrap());
    let attrappe = tokio::spawn(erweiterung(ein, aus));
    warten_auf_info(&treffpunkt).await;

    let v = Verbindung::verbinden(&treffpunkt).await.expect("verbunden");
    assert_eq!(v.hallo().await.unwrap().browser, "Attrappe");
    let a = v
        .rufen("lesen", json!({"filter": "bedienbar"}))
        .await
        .unwrap();
    assert_eq!(a["text"], "gelesen: \"bedienbar\"");
    let f = v.rufen("klicken", json!({})).await.unwrap_err();
    assert_eq!(f.code, "ref_veraltet");

    // Ein zweiter MCP-Prozess gleichzeitig.
    let zweite = Verbindung::verbinden(&treffpunkt)
        .await
        .expect("zweite Verbindung");
    assert!(zweite
        .rufen("lesen", json!({"filter": "alle"}))
        .await
        .is_ok());

    // Browser zu: stdin endet, der Host räumt auf.
    attrappe.abort();
    drop(attrappe);
    let status = tokio::time::timeout(Duration::from_secs(10), kind.wait())
        .await
        .expect("Host endet")
        .unwrap();
    assert!(status.success());
    assert!(
        info_lesen(&treffpunkt.info).is_none(),
        "Info-Datei weggeräumt"
    );
}

#[tokio::test]
async fn ein_falsches_token_wird_abgewiesen() {
    let ordner = tempfile::tempdir().unwrap();
    let treffpunkt = Treffpunkt::im_ordner(ordner.path());
    let mut kind = host(
        ordner.path(),
        &format!("chrome-extension://{ERWEITERUNGS_ID}/"),
    );
    let (ein, aus) = (kind.stdout.take().unwrap(), kind.stdin.take().unwrap());
    let _attrappe = tokio::spawn(erweiterung(ein, aus));
    warten_auf_info(&treffpunkt).await;

    let mut info = info_lesen(&treffpunkt.info).unwrap();
    info.token = "falsch".into();
    std::fs::write(&treffpunkt.info, serde_json::to_vec(&info).unwrap()).unwrap();
    let fehler = Verbindung::verbinden(&treffpunkt)
        .await
        .err()
        .expect("abgewiesen");
    assert_eq!(fehler.code, "token");
}

#[tokio::test]
async fn eine_fremde_erweiterung_bekommt_keinen_host() {
    let ordner = tempfile::tempdir().unwrap();
    let mut kind = host(
        ordner.path(),
        "chrome-extension://abcdefghijklmnopabcdefghijklmnop/",
    );
    let status = tokio::time::timeout(Duration::from_secs(10), kind.wait())
        .await
        .unwrap()
        .unwrap();
    assert!(!status.success());
    assert!(info_lesen(&Treffpunkt::im_ordner(ordner.path()).info).is_none());
}

#[tokio::test]
async fn ohne_host_meldet_die_bruecke_erweiterung_fehlt() {
    let ordner = tempfile::tempdir().unwrap();
    let f = Verbindung::verbinden(&Treffpunkt::im_ordner(ordner.path()))
        .await
        .err()
        .unwrap();
    assert_eq!(f.code, "erweiterung_fehlt");
}
