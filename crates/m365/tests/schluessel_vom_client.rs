// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Der Vertrag „Schlüssel vom Client“ mit einem **echten Prozess**:
//! `quiver-m365` startet mit `QUIVER_KEY=stdin` und
//! `QUIVER_TOOL_DATA=<temp>`, bekommt die Schlüsselzeile und danach MCP.
//!
//! Nur temp-Ordner, kein Home, kein Dienst: `M365_TRESOR=speicher` hält den
//! Test von jeder Tresor-Datei fern.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

/// So lange darf der Kindprozess für eine Antwort brauchen.
const GEDULD: Duration = Duration::from_secs(60);

/// Ein gültiger Schlüssel: 64 Kleinbuchstaben-Hex.
const SCHLUESSEL: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

struct Kind {
    kind: Child,
    zeilen: mpsc::Receiver<String>,
    fehler: std::sync::Arc<std::sync::Mutex<String>>,
}

impl Kind {
    fn starte(daten: &std::path::Path) -> Kind {
        let mut befehl = Command::new(env!("CARGO_BIN_EXE_quiver-m365"));
        // Nichts aus der Umgebung des Testlaufs soll hineinspielen – vor allem
        // kein echter Datenordner und kein echter Tresor.
        for name in [
            "M365_CLIENT_ID",
            "M365_TENANT",
            "M365_SCOPES",
            "M365_AUTHORITY",
            "M365_ACCESS_TOKEN",
            "M365_TRESOR",
            "M365_BROWSER",
            "QUIVER_KEY",
            "QUIVER_TOOL_DATA",
        ] {
            befehl.env_remove(name);
        }
        befehl
            .env("M365_TRESOR", "speicher")
            .env("QUIVER_KEY", "stdin")
            .env("QUIVER_TOOL_DATA", daten);

        let mut kind = befehl
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("quiver-m365 startet nicht");

        let stdout = kind.stdout.take().unwrap();
        let stderr = kind.stderr.take().unwrap();
        let fehler: std::sync::Arc<std::sync::Mutex<String>> = Default::default();
        {
            let fehler = std::sync::Arc::clone(&fehler);
            std::thread::spawn(move || {
                for zeile in BufReader::new(stderr).lines().map_while(Result::ok) {
                    if let Ok(mut fach) = fehler.lock() {
                        fach.push_str(&zeile);
                        fach.push('\n');
                    }
                }
            });
        }
        let (sender, zeilen) = mpsc::channel::<String>();
        std::thread::spawn(move || {
            for zeile in BufReader::new(stdout).lines().map_while(Result::ok) {
                if sender.send(zeile).is_err() {
                    break;
                }
            }
        });
        Kind {
            kind,
            zeilen,
            fehler,
        }
    }

    fn schreibe(&mut self, text: &str) {
        let stdin = self.kind.stdin.as_mut().expect("stdin ist zu");
        stdin.write_all(text.as_bytes()).expect("schreibbar");
        stdin.flush().expect("flushbar");
    }

    fn stderr(&self) -> String {
        self.fehler
            .lock()
            .map(|fach| fach.clone())
            .unwrap_or_default()
    }

    /// Die nächste Zeile, die als JSON lesbar ist.
    fn antwort(&self, id: u64) -> Value {
        let grenze = Instant::now() + GEDULD;
        while Instant::now() < grenze {
            let Ok(zeile) = self.zeilen.recv_timeout(Duration::from_millis(200)) else {
                continue;
            };
            let Ok(wert) = serde_json::from_str::<Value>(&zeile) else {
                continue;
            };
            if wert.get("id").and_then(Value::as_u64) == Some(id) {
                return wert;
            }
        }
        panic!(
            "keine Antwort auf {id} innerhalb von {} s; stderr:\n{}",
            GEDULD.as_secs(),
            self.stderr()
        );
    }
}

impl Drop for Kind {
    fn drop(&mut self) {
        let _ = self.kind.kill();
        let _ = self.kind.wait();
    }
}

fn initialize() -> String {
    json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": { "name": "quiver-test", "version": "0" }
        }
    })
    .to_string()
}

/// Schlüsselzeile, dann MCP: der Handschlag gelingt, der Schlüssel steht nach
/// dem Start nirgends auf der Platte.
#[test]
fn mit_schluesselzeile_startet_der_mcp_server() {
    let daten = tempfile::tempdir().expect("temp-Ordner");
    let mut kind = Kind::starte(daten.path());

    kind.schreibe(&format!("{SCHLUESSEL}\n"));
    kind.schreibe(&format!("{}\n", initialize()));

    let antwort = kind.antwort(1);
    assert_eq!(
        antwort["result"]["serverInfo"]["name"],
        json!("quiver-m365"),
        "{antwort}"
    );

    // Kein Byte des Schlüssels in irgendeiner Datei des Datenordners.
    let mut gefunden = Vec::new();
    if let Ok(eintraege) = std::fs::read_dir(daten.path()) {
        for eintrag in eintraege.flatten() {
            let pfad = eintrag.path();
            if pfad.is_file() {
                if let Ok(inhalt) = std::fs::read(&pfad) {
                    if inhalt
                        .windows(SCHLUESSEL.len())
                        .any(|fenster| fenster == SCHLUESSEL.as_bytes())
                    {
                        gefunden.push(pfad);
                    }
                }
            }
        }
    }
    assert!(gefunden.is_empty(), "Schlüssel in Dateien: {gefunden:?}");
    assert!(
        !daten.path().join("tresor/tresor.schluessel").exists(),
        "mit dem Schlüssel vom Client entsteht keine Schlüsseldatei"
    );
}

/// Ohne die Schlüsselzeile endet das Programm mit einer Meldung – kein
/// Rückfall auf einen Dateischlüssel, kein MCP.
#[test]
fn ohne_schluesselzeile_endet_das_programm_mit_einer_meldung() {
    let daten = tempfile::tempdir().expect("temp-Ordner");
    let mut kind = Kind::starte(daten.path());
    // stdin schließen: der Leser bekommt sofort EOF.
    drop(kind.kind.stdin.take());

    let status = kind.kind.wait().expect("wartbar");
    assert!(!status.success(), "Exit war {status:?}");

    // Der Faden am stderr braucht einen Moment, bis die Pipe leer ist.
    let grenze = Instant::now() + Duration::from_secs(10);
    let mut fehler = kind.stderr();
    while !fehler.contains("quiver-Fenster") && Instant::now() < grenze {
        std::thread::sleep(Duration::from_millis(20));
        fehler = kind.stderr();
    }
    assert!(fehler.contains("quiver-Fenster"), "stderr: {fehler}");
    assert!(!fehler.contains(SCHLUESSEL), "der Schlüssel steht im Log");
}
