// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! `quiver-rea` als MCP-Server: was durchgereicht wird, was es selbst
//! beantwortet — und dass ein Start mit `QUIVER_TOOL_DATA` nichts außerhalb
//! davon anlegt (Aufgabe 20, Teil B).
//!
//! Geprüft wird mit einer **Attrappe** statt mit rea: ein kleines Programm, das
//! sich wie reas MCP-Teil verhält (initialize, tools/list, tools/call). Damit
//! läuft der Test in Millisekunden und braucht weder die 300 MB Nutzlast noch
//! Netz. Dass das echte rea mit dem eingebetteten Node läuft und PTY-Ausgabe
//! liefert, prüft `verteilung/rea-rauchtest.sh`.

#![cfg(unix)]

use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::{Arc, Mutex};

use quiver_rea::ablage::Orte;
use quiver_rea::laufzeit::{self, Kind};

/// Eine Attrappe, die sich wie reas MCP-Teil verhält.
const ATTRAPPE: &str = r#"#!/bin/sh
# rea-Attrappe: antwortet auf initialize, tools/list und tools/call.
while IFS= read -r zeile; do
  case "$zeile" in
    *'"initialize"'*)
      echo '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-06-18","capabilities":{"tools":{}},"serverInfo":{"name":"rea","version":"6.9.0"}}}'
      ;;
    *'"tools/list"'*)
      echo '{"jsonrpc":"2.0","id":2,"result":{"tools":[{"name":"native_decompile","description":"attrappe","inputSchema":{"type":"object"}}]}}'
      ;;
    *'"tools/call"'*)
      echo '{"jsonrpc":"2.0","id":3,"result":{"content":[{"type":"text","text":"von-rea:" }],"isError":false}}'
      ;;
  esac
done
"#;

/// Ein Ausgang, den der Test nach dem Lauf lesen kann.
#[derive(Clone, Default)]
struct Sammler(Arc<Mutex<Vec<u8>>>);

impl Sammler {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().unwrap()).to_string()
    }
}

impl Write for Sammler {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Die Attrappe als „node“ in einem temporären Laufzeitordner ablegen.
fn attrappe(ordner: &Path) -> Kind {
    attrappe_mit(ordner, "")
}

/// Wie [`attrappe`], mit einem Zusatz nach dem Lesen (etwa `sleep 5`).
fn attrappe_mit(ordner: &Path, zusatz: &str) -> Kind {
    let laufzeit = ordner.join("runtime/0.5.1-test");
    std::fs::create_dir_all(laufzeit.join("rea")).unwrap();
    let node = laufzeit.join("node");
    std::fs::write(&node, format!("{ATTRAPPE}{zusatz}")).unwrap();
    std::fs::set_permissions(&node, std::fs::Permissions::from_mode(0o755)).unwrap();

    laufzeit::Kind {
        programm: node,
        argumente: vec!["rea.mjs".to_string(), "mcp".to_string()],
        umgebung: std::env::vars_os().collect(),
        arbeitsordner: laufzeit.join("rea"),
    }
}

fn orte(ordner: &Path) -> Orte {
    Orte::aus_werten(Some(ordner.display().to_string()), None, None, None).unwrap()
}

/// Anfragen an den Server, wie quiver sie schickt.
const ANFRAGEN: &str = concat!(
    r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"0"}}}"#,
    "\n",
    r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
    "\n",
    r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
    "\n",
    r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"native_decompile","arguments":{}}}"#,
    "\n",
);

#[test]
fn initialize_tools_list_und_durchgereichter_aufruf() {
    let ziel = tempfile::tempdir().unwrap();
    let start = attrappe(ziel.path());
    let sammler = Sammler::default();

    let status = laufzeit::weiterreichen_mit(
        start,
        &orte(ziel.path()),
        "0.5.1-test",
        std::io::Cursor::new(ANFRAGEN.as_bytes()),
        sammler.clone(),
    )
    .unwrap();
    assert_eq!(status, 0);

    let ausgabe = sammler.text();
    let zeilen: Vec<serde_json::Value> = ausgabe
        .lines()
        .filter(|zeile| !zeile.trim().is_empty())
        .map(|zeile| serde_json::from_str(zeile).expect("JSON-Zeile"))
        .collect();

    // Der Handschlag kommt von rea und wird nicht angefasst.
    let initialize = zeilen
        .iter()
        .find(|wert| wert["id"] == 1)
        .expect("initialize-Antwort");
    assert_eq!(initialize["result"]["serverInfo"]["name"], "rea");

    // `tools/list` kommt von rea — ergänzt um die drei Ghidra-Werkzeuge.
    let liste = zeilen
        .iter()
        .find(|wert| wert["id"] == 2)
        .expect("tools/list-Antwort");
    let namen: Vec<&str> = liste["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|werkzeug| werkzeug["name"].as_str().unwrap())
        .collect();
    assert!(namen.contains(&"native_decompile"), "names: {namen:?}");
    for eigen in ["ghidra_status", "ghidra_install", "ghidra_uninstall"] {
        assert!(namen.contains(&eigen), "„{eigen}“ fehlt in {namen:?}");
    }

    // Ein rea-Werkzeug wird durchgereicht: die Antwort kommt von der Attrappe.
    let aufruf = zeilen
        .iter()
        .find(|wert| wert["id"] == 3)
        .expect("tools/call-Antwort");
    assert_eq!(aufruf["result"]["content"][0]["text"], "von-rea:");
}

#[test]
fn ghidra_status_wird_hier_beantwortet_und_nicht_an_rea_gegeben() {
    let ziel = tempfile::tempdir().unwrap();
    let start = attrappe(ziel.path());
    let sammler = Sammler::default();
    let anfrage = format!(
        "{}\n{}\n",
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"0"}}}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"ghidra_status","arguments":{}}}"#
    );

    laufzeit::weiterreichen_mit(
        start,
        &orte(ziel.path()),
        "0.5.1-test",
        std::io::Cursor::new(anfrage.into_bytes()),
        sammler.clone(),
    )
    .unwrap();

    let ausgabe = sammler.text();
    let antwort = ausgabe
        .lines()
        .filter(|zeile| !zeile.trim().is_empty())
        .map(|zeile| serde_json::from_str::<serde_json::Value>(zeile).unwrap())
        .find(|wert| wert["id"] == 2)
        .expect("Antwort auf ghidra_status");

    let text = antwort["result"]["content"][0]["text"].as_str().unwrap();
    // Von hier und nicht von rea: der Stand nennt den Datenordner.
    assert!(text.contains(ziel.path().to_str().unwrap()), "text: {text}");
    assert!(text.contains("Ghidra"));
    assert!(text.contains("Temurin"));
}

#[test]
fn ein_abgebrochener_aufruf_wird_abgebrochen_gemeldet() {
    let ziel = tempfile::tempdir().unwrap();
    let start = attrappe(ziel.path());
    let sammler = Sammler::default();
    // Zuerst der Aufruf, dann der Abbruch — beides vor dem Ende des Eingangs.
    let anfrage = concat!(
        r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"ghidra_install","arguments":{}}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":7,"reason":"test"}}"#,
        "\n",
    );

    laufzeit::weiterreichen_mit(
        start,
        &orte(ziel.path()),
        "0.5.1-test",
        std::io::Cursor::new(anfrage.as_bytes()),
        sammler.clone(),
    )
    .unwrap();

    // Ohne `confirm` gibt es nur den Plan – kein Netz im Test. Geprüft wird:
    // Der Abbruch lässt nichts hängen (wir sind hier angekommen), es wurde
    // nichts geladen, und kommt eine Antwort, ist sie die auf genau diesen
    // Aufruf. Nach MCP darf eine abgebrochene Anfrage auch ohne Antwort bleiben.
    let ausgabe = sammler.text();
    for zeile in ausgabe.lines().filter(|zeile| !zeile.trim().is_empty()) {
        let wert: serde_json::Value = serde_json::from_str(zeile).unwrap();
        assert_eq!(wert["id"], 7, "fremde Antwort: {zeile}");
    }
    let abholung = ziel.path().join("abholung");
    let geladen = std::fs::read_dir(&abholung)
        .map(|eintraege| eintraege.count())
        .unwrap_or(0);
    assert_eq!(geladen, 0, "ohne confirm darf nichts geladen werden");
}

#[test]
fn unbekannte_methoden_gehen_an_rea() {
    let ziel = tempfile::tempdir().unwrap();
    let start = attrappe(ziel.path());
    let sammler = Sammler::default();
    let anfrage = concat!(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"0"}}}"#,
        "\n",
    );
    laufzeit::weiterreichen_mit(
        start,
        &orte(ziel.path()),
        "0.5.1-test",
        std::io::Cursor::new(anfrage.as_bytes()),
        sammler.clone(),
    )
    .unwrap();
    assert!(sammler.text().contains("serverInfo"));
}

/// Der Kindprozess bekommt ein HOME, das im Datenordner liegt.
#[test]
fn das_home_des_kindes_liegt_im_datenordner() {
    let ziel = tempfile::tempdir().unwrap();
    let start = attrappe(ziel.path());
    // Die Attrappe schreibt ihr HOME nach stderr — hier reicht der Blick in die
    // Umgebung, die `weiterreichen_mit` gesetzt bekommt.
    let umgebung = quiver_rea::umgebung::bauen(
        std::env::vars_os(),
        &quiver_rea::umgebung::aenderungen(&orte(ziel.path()), None, None),
    );
    let home = umgebung
        .iter()
        .find(|(name, _)| name == "HOME")
        .map(|(_, wert)| wert.to_string_lossy().to_string())
        .unwrap();
    assert!(home.starts_with(ziel.path().to_str().unwrap()), "{home}");
    assert!(start.programm.starts_with(ziel.path()));
}

/// Nach einem Lauf liegt nichts außerhalb des Datenordners — geprüft am
/// Verzeichnisbaum des temporären Zuhauses.
#[test]
fn ein_start_legt_nichts_ausserhalb_von_quiver_tool_data_an() {
    let ziel = tempfile::tempdir().unwrap();
    let daten = ziel.path().join("daten");
    let zuhause = ziel.path().join("zuhause");
    std::fs::create_dir_all(&daten).unwrap();
    std::fs::create_dir_all(&zuhause).unwrap();

    // Ein Kind, das nur seinen Handschlag macht und dann endet.
    let laufzeit = daten.join("runtime/0.5.1-test");
    std::fs::create_dir_all(laufzeit.join("rea")).unwrap();
    let node = laufzeit.join("node");
    std::fs::write(&node, ATTRAPPE).unwrap();
    std::fs::set_permissions(&node, std::fs::Permissions::from_mode(0o755)).unwrap();

    // Umgebung wie beim echten Start, aber mit dem temporären Zuhause.
    let aenderungen = quiver_rea::umgebung::aenderungen(&orte(&daten), None, None);
    let kind_umgebung = quiver_rea::umgebung::bauen(
        vec![
            ("HOME".into(), zuhause.clone().into_os_string()),
            ("PATH".into(), std::env::var_os("PATH").unwrap()),
        ],
        &aenderungen,
    );

    let sammler = Sammler::default();
    laufzeit::weiterreichen_mit(
        Kind {
            programm: node,
            argumente: vec!["rea.mjs".to_string(), "mcp".to_string()],
            umgebung: kind_umgebung,
            arbeitsordner: laufzeit.join("rea"),
        },
        &orte(&daten),
        "0.5.1-test",
        std::io::Cursor::new(ANFRAGEN.as_bytes()),
        sammler.clone(),
    )
    .unwrap();

    assert!(sammler.text().contains("serverInfo"));
    // Unter dem temporären Zuhause ist nichts entstanden.
    let uebrig: Vec<_> = std::fs::read_dir(&zuhause)
        .unwrap()
        .flatten()
        .map(|eintrag| eintrag.file_name().to_string_lossy().to_string())
        .collect();
    assert!(uebrig.is_empty(), "im Zuhause liegt: {uebrig:?}");
}

/// Alte `runtime`-Stände fliegen weg, sobald der neue läuft — der neue bleibt.
#[test]
fn alte_runtime_staende_werden_entfernt() {
    let ziel = tempfile::tempdir().unwrap();
    let runtime = ziel.path().join("runtime");
    let alt = runtime.join("0.4.9-aaaaaaaaaaaaaaaa");
    std::fs::create_dir_all(&alt).unwrap();
    std::fs::write(alt.join(".bereit"), "alt\n").unwrap();

    // Das Kind bleibt ein paar Sekunden am Leben, damit der Aufräumfaden es
    // als „läuft“ sieht — genau das ist die Bedingung fürs Wegräumen.
    let start = attrappe_mit(ziel.path(), "sleep 5\n");
    let sammler = Sammler::default();
    laufzeit::weiterreichen_mit(
        start,
        &orte(ziel.path()),
        "0.5.1-test",
        std::io::Cursor::new(ANFRAGEN.as_bytes()),
        sammler,
    )
    .unwrap();

    // Der Aufräumfaden prüft nach ein paar Sekunden, ob das Kind noch läuft.
    let frist = std::time::Instant::now() + std::time::Duration::from_secs(15);
    while alt.exists() && std::time::Instant::now() < frist {
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    assert!(!alt.exists(), "der alte Stand liegt noch da");
}
