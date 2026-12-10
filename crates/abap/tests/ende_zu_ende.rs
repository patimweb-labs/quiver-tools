// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Ende-zu-Ende: `quiver-abap` als **Kindprozess** über stdio (SPEC §7).
//!
//! So startet quiver das Programm wirklich: es setzt `QUIVER_ACCESS` und
//! spricht JSON-RPC auf stdin/stdout. Die Attrappe antwortet auf `127.0.0.1`;
//! ein echtes SAP-System ist nie im Spiel.

mod attrappe;

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use serde_json::{json, Value};

/// Wie lange auf eine Antwort des Kindprozesses gewartet wird.
const GEDULD: Duration = Duration::from_secs(30);

/// Ein laufendes `quiver-abap` mit stdin/stdout verbunden.
struct Kind {
    kind: Child,
    stdin: Option<ChildStdin>,
    empfaenger: mpsc::Receiver<String>,
}

impl Kind {
    /// Das Programm starten; `umgebung` sind die Paare, die quiver setzen würde.
    fn starte(umgebung: &[(&'static str, String)]) -> Kind {
        let mut befehl = Command::new(env!("CARGO_BIN_EXE_quiver-abap"));
        // Nichts aus der Umgebung des Testlaufs soll hineinspielen.
        befehl.env_remove("QUIVER_ACCESS");
        for (name, wert) in umgebung {
            befehl.env(name, wert);
        }
        let mut kind = befehl
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("quiver-abap startet nicht");

        let stdin = kind.stdin.take().unwrap();
        let stdout = kind.stdout.take().unwrap();

        let (sender, empfaenger) = mpsc::channel::<String>();
        std::thread::spawn(move || {
            for zeile in BufReader::new(stdout).lines().map_while(Result::ok) {
                if sender.send(zeile).is_err() {
                    break;
                }
            }
        });

        Kind {
            kind,
            stdin: Some(stdin),
            empfaenger,
        }
    }

    fn sende(&mut self, wert: Value) {
        let stdin = self.stdin.as_mut().expect("stdin ist schon geschlossen");
        writeln!(stdin, "{wert}").unwrap();
        stdin.flush().unwrap();
    }

    fn antwort(&self, id: u64) -> Value {
        loop {
            let zeile = self
                .empfaenger
                .recv_timeout(GEDULD)
                .unwrap_or_else(|_| panic!("keine Antwort auf Anfrage {id}"));
            let Ok(wert) = serde_json::from_str::<Value>(&zeile) else {
                continue;
            };
            if wert.get("id").and_then(Value::as_u64) == Some(id) {
                return wert;
            }
        }
    }

    /// Handschlag und `tools/list`; gibt die Werkzeuge zurück.
    fn begruessen(&mut self) -> Vec<Value> {
        self.sende(json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": { "name": "quiver-test", "version": "0" }
            }
        }));
        let handschlag = self.antwort(1);
        assert_eq!(
            handschlag["result"]["serverInfo"]["name"],
            json!("quiver-abap")
        );
        assert_eq!(handschlag["result"]["serverInfo"]["title"], json!("ABAP"));
        assert!(
            handschlag["result"]["capabilities"]["tools"].is_object(),
            "Werkzeuge fehlen in den Fähigkeiten: {handschlag}"
        );

        self.sende(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
        self.sende(json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/list",
            "params": {}
        }));
        let liste = self.antwort(2);
        liste["result"]["tools"]
            .as_array()
            .expect("tools fehlt")
            .clone()
    }

    /// Ein Werkzeug aufrufen und den Text zurückgeben.
    fn aufrufen(&mut self, id: u64, name: &str, argumente: Value) -> (String, bool) {
        self.sende(json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "tools/call",
            "params": { "name": name, "arguments": argumente }
        }));
        let antwort = self.antwort(id);
        let text = antwort["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or_else(|| panic!("kein Text in der Antwort: {antwort}"))
            .to_string();
        let fehler = antwort["result"]["isError"].as_bool().unwrap_or(false);
        (text, fehler)
    }

    /// Das Programm beenden und stderr einsammeln.
    fn beenden(mut self) -> String {
        drop(self.stdin.take());
        let ende = self.kind.wait().unwrap();
        assert!(ende.success(), "quiver-abap endete mit {ende:?}");
        let mut stderr = String::new();
        if let Some(mut rohr) = self.kind.stderr.take() {
            rohr.read_to_string(&mut stderr).unwrap();
        }
        stderr
    }
}

/// Die Namen der Werkzeuge aus `tools/list`.
fn namen(werkzeuge: &[Value]) -> Vec<String> {
    werkzeuge
        .iter()
        .map(|werkzeug| werkzeug["name"].as_str().unwrap().to_string())
        .collect()
}

/// Die Zugangsliste, die quiver setzen würde.
fn zugaenge(adresse: &str) -> Value {
    zugaenge_mit(adresse, true)
}

/// Dasselbe mit gewähltem Schalter `schreiben`.
fn zugaenge_mit(adresse: &str, schreiben: bool) -> Value {
    zugaenge_mit_schaltern(adresse, schreiben, schreiben)
}

/// Dasselbe mit beiden Schaltern einzeln – „Ausführen“ hängt nicht an
/// „Schreiben“.
fn zugaenge_mit_schaltern(adresse: &str, schreiben: bool, ausfuehren: bool) -> Value {
    let an_aus = |an: bool| if an { "an" } else { "aus" };
    json!([{
        "name": "dev-100",
        "werte": {
            "user": attrappe::BENUTZER,
            "url": adresse,
            "client": "100",
            "language": "DE",
            "password": attrappe::PASSWORT,
            "write": an_aus(schreiben),
            "execute": an_aus(ausfuehren),
        }
    }])
}

#[test]
fn kindprozess_listet_werkzeuge_und_liest_ein_objekt() {
    let laufzeit = tokio::runtime::Runtime::new().unwrap();
    laufzeit.block_on(async {
        let server = attrappe::Attrappe::starte().await;
        let umgebung = [("QUIVER_ACCESS", zugaenge(&server.adresse).to_string())];

        let mut kind = Kind::starte(&umgebung);
        let werkzeuge = kind.begruessen();
        let namen = namen(&werkzeuge);
        assert_eq!(namen.len(), 40, "unerwartete Werkzeuge: {namen:?}");
        for erwartet in [
            "abap_status",
            "abap_test_connection",
            "abap_search",
            "abap_object_structure",
            "abap_read",
            "abap_where_used",
            "abap_object_types",
            "abap_node_contents",
            "abap_table",
            "abap_query",
            "abap_syntax_check",
            "abap_unit_test",
            "abap_atc",
            "abap_dumps",
            "abap_dump",
            "abap_traces",
            "abap_trace_hitlist",
            "abap_transports",
            "abap_transport_details",
            "abap_text_elements",
            "abap_ddic_get",
            "abap_messageclass_read",
            "abap_enhancement_read",
            "abap_table_settings",
            "abap_bsp_read",
            "abap_adt_get",
            "abap_lock",
            "abap_unlock",
            "abap_write",
            "abap_activate",
            "abap_create_object",
            "abap_set_text_elements",
            "abap_classrun",
            "abap_delete",
            "abap_ddic_put",
            "abap_messageclass_create",
            "abap_messages_set",
            "abap_package_create",
            "abap_change_package",
            "abap_profile",
        ] {
            assert!(namen.contains(&erwartet.to_string()), "{erwartet} fehlt");
        }

        // Die Annotationen stimmen: lesend, schreibend oder nur ändernd.
        for werkzeug in &werkzeuge {
            let name = werkzeug["name"].as_str().unwrap();
            let hinweise = &werkzeug["annotations"];
            let (lesend, destruktiv) = match name {
                "abap_write"
                | "abap_activate"
                | "abap_create_object"
                | "abap_set_text_elements"
                | "abap_classrun"
                | "abap_delete"
                | "abap_ddic_put"
                | "abap_messageclass_create"
                | "abap_messages_set"
                | "abap_package_create"
                | "abap_change_package" => (false, true),
                "abap_lock" | "abap_unlock" => (false, false),
                _ => (true, false),
            };
            assert_eq!(
                hinweise["readOnlyHint"].as_bool(),
                Some(lesend),
                "{name}: {hinweise}"
            );
            assert_eq!(
                hinweise["destructiveHint"].as_bool(),
                Some(destruktiv),
                "{name}: {hinweise}"
            );
        }

        let (status, fehler) = kind.aufrufen(3, "abap_status", json!({}));
        assert!(!fehler, "{status}");
        assert!(status.contains("dev-100"), "{status}");
        assert!(!status.contains(attrappe::PASSWORT), "{status}");

        // `abap_profile` kommt aus dem Kern und nennt bei einer Systemliste die
        // Systeme – ohne Passwort.
        let (profil, fehler) = kind.aufrufen(30, "abap_profile", json!({}));
        assert!(!fehler, "{profil}");
        assert!(profil.contains("dev-100"), "{profil}");
        assert!(!profil.contains(attrappe::PASSWORT), "{profil}");

        let (text, fehler) = kind.aufrufen(4, "abap_read", json!({ "name": "ZCL_DEMO" }));
        assert!(!fehler, "{text}");
        assert!(text.contains("CLASS zcl_demo DEFINITION"), "{text}");
        assert!(!text.contains(attrappe::PASSWORT), "{text}");

        let (text, fehler) = kind.aufrufen(5, "abap_table", json!({ "table": "SFLIGHT" }));
        assert!(!fehler, "{text}");
        assert!(text.contains("CARRID | CONNID"), "{text}");

        let stderr = kind.beenden();
        assert!(
            !stderr.contains(attrappe::PASSWORT),
            "Passwort auf stderr: {stderr}"
        );
    });
}

#[test]
fn kindprozess_sperrt_schreibt_aktiviert_und_gibt_frei() {
    let laufzeit = tokio::runtime::Runtime::new().unwrap();
    laufzeit.block_on(async {
        let server = attrappe::Attrappe::starte().await;
        let umgebung = [("QUIVER_ACCESS", zugaenge(&server.adresse).to_string())];

        let mut kind = Kind::starte(&umgebung);
        kind.begruessen();

        let (text, fehler) = kind.aufrufen(3, "abap_lock", json!({ "name": "ZCL_DEMO" }));
        assert!(!fehler, "{text}");
        assert!(text.contains("Lock-Handle: LH1"), "{text}");
        assert_eq!(server.offene_locks(), 1);

        let (text, fehler) = kind.aufrufen(
            4,
            "abap_write",
            json!({
                "name": "ZCL_DEMO",
                "source": "CLASS zcl_demo DEFINITION PUBLIC FINAL CREATE PUBLIC.\nENDCLASS.",
                "lockHandle": "LH1",
                // Absichtlich kürzer als die gespeicherte Demo-Quelle.
                "allow_shrink": true
            }),
        );
        assert!(!fehler, "{text}");
        assert!(text.contains("Quelltext geschrieben"), "{text}");
        assert!(text.contains("Lock bleibt"), "{text}");

        let (text, fehler) = kind.aufrufen(5, "abap_activate", json!({ "name": "ZCL_DEMO" }));
        assert!(!fehler, "{text}");
        assert!(text.contains("[E] Zeile 3"), "{text}");

        let (text, fehler) = kind.aufrufen(
            6,
            "abap_create_object",
            json!({
                "objectType": "PROG/P",
                "name": "ZREPORT",
                "parentName": "$TMP",
                "description": "Neuer Report"
            }),
        );
        assert!(!fehler, "{text}");
        assert!(text.contains("PROG/P ZREPORT in $TMP angelegt"), "{text}");

        let (text, fehler) = kind.aufrufen(
            7,
            "abap_unlock",
            json!({ "name": "ZCL_DEMO", "lockHandle": "LH1" }),
        );
        assert!(!fehler, "{text}");
        assert!(text.contains("freigegeben"), "{text}");
        assert_eq!(server.offene_locks(), 0);

        let stderr = kind.beenden();
        assert!(
            !stderr.contains(attrappe::PASSWORT),
            "Passwort auf stderr: {stderr}"
        );
    });
}

#[test]
fn ohne_schreiben_antwortet_der_kindprozess_ohne_anfrage() {
    let laufzeit = tokio::runtime::Runtime::new().unwrap();
    laufzeit.block_on(async {
        let server = attrappe::Attrappe::starte().await;
        let umgebung = [(
            "QUIVER_ACCESS",
            zugaenge_mit(&server.adresse, false).to_string(),
        )];

        let mut kind = Kind::starte(&umgebung);
        kind.begruessen();

        let (text, fehler) = kind.aufrufen(3, "abap_lock", json!({ "name": "ZCL_DEMO" }));
        assert!(!fehler, "{text}");
        assert!(text.contains("Schreiben ist für dev-100 aus"), "{text}");
        assert!(server.aufzeichnung.alle().is_empty());

        kind.beenden();
    });
}

#[test]
fn beenden_gibt_offene_locks_frei() {
    let laufzeit = tokio::runtime::Runtime::new().unwrap();
    laufzeit.block_on(async {
        let server = attrappe::Attrappe::starte().await;
        let umgebung = [("QUIVER_ACCESS", zugaenge(&server.adresse).to_string())];

        let mut kind = Kind::starte(&umgebung);
        kind.begruessen();

        let (text, fehler) = kind.aufrufen(3, "abap_lock", json!({ "name": "ZCL_DEMO" }));
        assert!(!fehler, "{text}");
        assert_eq!(server.offene_locks(), 1);

        // stdin zu heißt: das Programm endet – und gibt seine Locks frei.
        kind.beenden();
        assert_eq!(server.offene_locks(), 0, "Lock blieb beim Beenden stehen");
        assert_eq!(server.unlocks(), 1);
    });
}

#[test]
fn kindprozess_trennt_ausfuehren_von_schreiben() {
    let laufzeit = tokio::runtime::Runtime::new().unwrap();
    laufzeit.block_on(async {
        let server = attrappe::Attrappe::starte().await;
        // Schreiben aus, Ausführen an: genau die Lage, für die es den zweiten
        // Schalter gibt.
        let umgebung = [(
            "QUIVER_ACCESS",
            zugaenge_mit_schaltern(&server.adresse, false, true).to_string(),
        )];

        let mut kind = Kind::starte(&umgebung);
        kind.begruessen();

        // Löschen bleibt beim Schalter „schreiben“ – ohne Anfrage.
        let (text, fehler) = kind.aufrufen(3, "abap_delete", json!({ "name": "ZCL_DEMO" }));
        assert!(!fehler, "{text}");
        assert!(text.contains("Schreiben ist für dev-100 aus"), "{text}");
        assert!(server.aufzeichnung.alle().is_empty());

        // Der Lauf geht trotzdem: er hängt an „Ausführen“.
        let (text, fehler) = kind.aufrufen(4, "abap_classrun", json!({ "name": "YCL_DEMO_RUN" }));
        assert!(!fehler, "{text}");
        assert!(text.contains("OK\t100\tDEVELOPER"), "{text}");

        // Beide Schalter stehen in der Statuszeile.
        let (status, fehler) = kind.aufrufen(5, "abap_status", json!({}));
        assert!(!fehler, "{status}");
        assert!(status.contains("Schreiben aus"), "{status}");
        assert!(status.contains("Ausführen an"), "{status}");
        assert!(!status.contains(attrappe::PASSWORT), "{status}");

        kind.beenden();
    });
}

#[test]
fn kindprozess_loescht_und_gibt_die_sperre_nicht_doppelt_frei() {
    let laufzeit = tokio::runtime::Runtime::new().unwrap();
    laufzeit.block_on(async {
        let server = attrappe::Attrappe::starte().await;
        let umgebung = [("QUIVER_ACCESS", zugaenge(&server.adresse).to_string())];

        let mut kind = Kind::starte(&umgebung);
        kind.begruessen();

        let (text, fehler) = kind.aufrufen(3, "abap_delete", json!({ "name": "ZCL_DEMO" }));
        assert!(!fehler, "{text}");
        assert!(text.contains("ZCL_DEMO (CLAS/OC) ist gelöscht"), "{text}");
        assert!(text.contains("CLASS zcl_demo DEFINITION"), "{text}");
        assert!(!text.contains(attrappe::PASSWORT), "{text}");

        // SAP gibt die Sperre mit dem Objekt frei: die Sitzung vergisst sie,
        // darum geht beim Beenden kein `UNLOCK` mehr hinaus.
        assert_eq!(server.offene_locks(), 0);
        assert!(server.ist_geloescht("ZCL_DEMO"));
        kind.beenden();
        let entsperren = server
            .aufzeichnung
            .zu_mit("zcl_demo", "POST")
            .into_iter()
            .filter(|aufruf| aufruf.feld("_action") == Some("UNLOCK"))
            .count();
        assert_eq!(entsperren, 0, "ein gelöschtes Objekt wird nicht entsperrt");
    });
}

#[test]
fn ohne_zugaenge_kommt_der_hinweis_und_kein_fehler() {
    let mut kind = Kind::starte(&[]);

    let werkzeuge = kind.begruessen();
    assert_eq!(namen(&werkzeuge).len(), 40);
    let (text, fehler) = kind.aufrufen(3, "abap_read", json!({ "name": "ZCL_DEMO" }));
    assert!(!fehler, "{text}");
    assert!(text.contains("Zugang fehlt"), "{text}");
    assert!(text.contains("Tools → ABAP"), "{text}");

    let (status, fehler) = kind.aufrufen(4, "abap_status", json!({}));
    assert!(!fehler, "{status}");
    assert!(status.contains("Zugang fehlt"), "{status}");

    kind.beenden();
}

#[test]
fn eintrag_enthaelt_mehrfach_mit_elf_feldern() {
    let ausgabe = Command::new(env!("CARGO_BIN_EXE_quiver-abap"))
        .args(["eintrag", "--befehl", "/pfad/quiver-abap"])
        .output()
        .expect("quiver-abap eintrag startet nicht");
    assert!(
        ausgabe.status.success(),
        "eintrag endete mit {:?}: {}",
        ausgabe.status,
        String::from_utf8_lossy(&ausgabe.stderr)
    );

    let eintrag: Value = serde_json::from_slice(&ausgabe.stdout).expect("kein JSON");
    assert_eq!(eintrag["id"], json!("abap"));
    assert_eq!(eintrag["titel"], json!("ABAP"));
    assert_eq!(eintrag["version"], json!(env!("CARGO_PKG_VERSION")));
    assert_eq!(eintrag["herkunft"], json!("eigen"));
    assert_eq!(eintrag["laufzeit"]["art"], json!("stdio"));
    assert_eq!(eintrag["laufzeit"]["befehl"], json!("/pfad/quiver-abap"));
    // Der Eintrag selbst hat keine Felder und keine Umgebung …
    assert_eq!(eintrag["felder"].as_array().unwrap().len(), 0, "{eintrag}");
    assert_eq!(
        eintrag["laufzeit"]["umgebung"].as_object().unwrap().len(),
        0,
        "{eintrag}"
    );

    // … sondern eine Liste von Systemen mit elf Feldern.
    let mehrfach = &eintrag["mehrfach"];
    assert_eq!(mehrfach["titel"], json!("Systeme"));
    assert_eq!(mehrfach["einzahl"], json!("System"));
    let felder = mehrfach["felder"].as_array().unwrap();
    assert_eq!(felder.len(), 11, "{mehrfach}");
    let namen: Vec<&str> = felder
        .iter()
        .map(|feld| feld["name"].as_str().unwrap())
        .collect();
    // Die Namen bleiben die des Clients – ändern nur mit Client-Migration
    // (`crates/kern/tests/eintrag_namen.rs`).
    assert_eq!(
        namen,
        vec![
            "benutzer",
            "url",
            "mandant",
            "sprache",
            "passwort",
            "zertifikat_pruefen",
            "ca_zertifikat",
            "unverschluesselt_erlauben",
            "schreiben",
            "execute",
            "source_folder"
        ]
    );
    assert_eq!(felder[0]["quelle"], json!("client"));
    assert_eq!(felder[0]["pflicht"], json!(true));
    // Jedes Feld trägt Titel und Art; die Beschreibung ist nur die Hilfe.
    assert_eq!(felder[0]["titel"], json!("SAP-Benutzer"));
    assert_eq!(felder[0]["art"], json!("text"));
    assert_eq!(felder[1]["quelle"], json!("client"));
    assert_eq!(felder[1]["art"], json!("url"));
    assert_eq!(felder[2]["pflicht"], json!(true));
    assert_eq!(felder[2]["titel"], json!("Mandant"));
    assert_eq!(felder[3]["standard"], json!("DE"));
    assert_eq!(felder[4]["quelle"], json!("geheim"));
    assert_eq!(felder[4]["art"], json!("passwort"));
    assert_eq!(felder[5]["standard"], json!("an"));
    assert_eq!(felder[5]["art"], json!("schalter"));
    assert_eq!(felder[4]["titel"], json!("SAP-Passwort"));
    assert_eq!(
        felder[4]["beschreibung"],
        json!("Passwort des SAP-Benutzers")
    );
    // Der Schalter sagt ehrlich, was das Abschalten kostet (ADR 0018).
    let zertifikat = felder[5]["beschreibung"].as_str().unwrap();
    assert!(zertifikat.contains("Zertifikatsspeicher"));
    assert!(zertifikat.contains("Abhören"), "{zertifikat}");
    assert!(zertifikat.contains("CA-Zertifikat"), "{zertifikat}");
    // Härtung: eigenes CA-Zertifikat, http nur mit Schalter.
    assert_eq!(felder[6]["name"], json!("ca_zertifikat"));
    assert_eq!(felder[6]["art"], json!("text"));
    assert_eq!(felder[7]["name"], json!("unverschluesselt_erlauben"));
    assert_eq!(felder[7]["art"], json!("schalter"));
    assert_eq!(felder[7]["standard"], json!("aus"));
    // Der Schalter „schreiben“ steht am Ende und ist im Zweifel aus.
    assert_eq!(felder[8]["name"], json!("schreiben"));
    assert_eq!(felder[8]["art"], json!("schalter"));
    assert_eq!(felder[8]["standard"], json!("aus"));
    assert_eq!(felder[8]["pflicht"], json!(false));
    assert!(felder[8]["beschreibung"]
        .as_str()
        .unwrap()
        .contains("Produktivsysteme aus lassen"));
    // Die Beschreibung ist nur die Hilfe, der Titel steht in `titel`.
    assert_eq!(felder[8]["titel"], json!("Schreiben erlauben"));
    assert!(!felder[8]["beschreibung"]
        .as_str()
        .unwrap()
        .contains("Schreiben erlauben –"));
    // Der Schalter „Ausführen erlauben“ ist ein eigener Schalter, im Zweifel
    // aus, und sagt, dass er nicht an „Schreiben“ hängt (Paket A2).
    assert_eq!(felder[9]["name"], json!("execute"));
    assert_eq!(felder[9]["art"], json!("schalter"));
    assert_eq!(felder[9]["standard"], json!("aus"));
    assert_eq!(felder[9]["pflicht"], json!(false));
    assert_eq!(felder[9]["titel"], json!("Ausführen erlauben"));
    let ausfuehren = felder[9]["beschreibung"].as_str().unwrap();
    assert!(ausfuehren.contains("abap_classrun"), "{ausfuehren}");
    assert!(ausfuehren.contains("Rechten des Benutzers"), "{ausfuehren}");
    assert!(ausfuehren.contains("Unabhängig"), "{ausfuehren}");

    // Der Arbeitsordner für Quelltextdateien (Paket C, B4): Art „Ordner“,
    // optional, Quelle Client – und die Hilfe nennt `sourceFile`.
    assert_eq!(felder[10]["name"], json!("source_folder"));
    assert_eq!(felder[10]["art"], json!("ordner"));
    assert_eq!(felder[10]["quelle"], json!("client"));
    assert_eq!(felder[10]["pflicht"], json!(false));
    assert_eq!(
        felder[10]["titel"],
        json!("Arbeitsordner für Quelltextdateien")
    );
    let quellordner = felder[10]["beschreibung"].as_str().unwrap();
    assert!(quellordner.contains("sourceFile"), "{quellordner}");
    assert!(quellordner.contains("Symlinks"), "{quellordner}");
}

#[test]
fn testen_ohne_zugaenge_endet_mit_fehler_und_nennt_die_variable() {
    let ausgabe = Command::new(env!("CARGO_BIN_EXE_quiver-abap"))
        .arg("testen")
        .env_remove("QUIVER_ACCESS")
        .output()
        .expect("quiver-abap testen startet nicht");
    assert_eq!(ausgabe.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&ausgabe.stderr);
    assert!(stderr.contains("Zugang fehlt"), "{stderr}");
    assert!(stderr.contains("QUIVER_ACCESS"), "{stderr}");
}

#[test]
fn testen_meldet_sich_an_der_attrappe_an() {
    let laufzeit = tokio::runtime::Runtime::new().unwrap();
    laufzeit.block_on(async {
        let server = attrappe::Attrappe::starte().await;
        let ausgabe = Command::new(env!("CARGO_BIN_EXE_quiver-abap"))
            .arg("testen")
            .env("QUIVER_ACCESS", zugaenge(&server.adresse).to_string())
            .output()
            .expect("quiver-abap testen startet nicht");
        assert!(
            ausgabe.status.success(),
            "testen scheiterte: {}",
            String::from_utf8_lossy(&ausgabe.stderr)
        );
        let stdout = String::from_utf8_lossy(&ausgabe.stdout);
        // Die erste Zeile ist die Zusammenfassung für das quiver-Fenster:
        // System mit Mandant, SAP-Benutzer, Dauer – und sonst nichts.
        let erste = stdout.lines().next().unwrap_or_default();
        assert!(
            erste.starts_with("OK · dev-100 Mandant 100 · DEVELOPER · "),
            "{stdout}"
        );
        assert!(erste.ends_with(" ms"), "{stdout}");
        assert_eq!(stdout.lines().count(), 1, "{stdout}");
        assert!(!stdout.contains(attrappe::PASSWORT), "{stdout}");
    });
}

#[test]
fn testen_mit_falschem_passwort_nennt_die_ursache() {
    let laufzeit = tokio::runtime::Runtime::new().unwrap();
    laufzeit.block_on(async {
        let server = attrappe::Attrappe::starte().await;
        let mut zugaenge = zugaenge(&server.adresse);
        zugaenge[0]["werte"]["password"] = json!("falsch-4711");
        let ausgabe = Command::new(env!("CARGO_BIN_EXE_quiver-abap"))
            .arg("testen")
            .env("QUIVER_ACCESS", zugaenge.to_string())
            .output()
            .expect("quiver-abap testen startet nicht");
        assert_eq!(ausgabe.status.code(), Some(1));
        let stderr = String::from_utf8_lossy(&ausgabe.stderr);
        let erste = stderr.lines().next().unwrap_or_default();
        // 401: Ursache und Abhilfe in einer Zeile, kein Passwort.
        assert!(erste.contains("abgelehnt"), "{stderr}");
        assert!(erste.contains("Passwort"), "{stderr}");
        assert!(erste.contains("quiver-Fenster"), "{stderr}");
        assert!(!stderr.contains("falsch-4711"), "{stderr}");
        assert!(String::from_utf8_lossy(&ausgabe.stdout).is_empty());
    });
}

#[test]
fn testen_bei_nicht_erreichbarem_system_nennt_die_ursache() {
    // Ein Port auf dem Loopback, auf dem nichts lauscht: das System ist nicht
    // erreichbar, ohne dass ein echter Dienst im Spiel wäre.
    let laufzeit = tokio::runtime::Runtime::new().unwrap();
    laufzeit.block_on(async {
        // Port 1: dort lauscht nie etwas. Ein frei gewordener Zufallsport kann
        // ein parallel laufender Test (eigene Attrappe) sofort wieder belegen.
        let adresse = "http://127.0.0.1:1".to_string();
        let ausgabe = Command::new(env!("CARGO_BIN_EXE_quiver-abap"))
            .arg("testen")
            .env("QUIVER_ACCESS", zugaenge(&adresse).to_string())
            .output()
            .expect("quiver-abap testen startet nicht");
        assert_eq!(ausgabe.status.code(), Some(1));
        let stderr = String::from_utf8_lossy(&ausgabe.stderr);
        let erste = stderr.lines().next().unwrap_or_default();
        assert!(erste.contains("Verbindung"), "{stderr}");
        assert!(
            erste.contains("Port") || erste.contains("Adresse"),
            "{stderr}"
        );
    });
}

/// Ein System über `http://` mit „Unverschlüsselt erlauben“: die erste Zeile
/// nennt die Ursache des Fehlers, nicht den Hinweis auf die fehlende
/// Verschlüsselung. Sonst liest sich jeder Fehler wie „https ist Pflicht“.
#[test]
fn testen_ueber_http_nennt_die_ursache_nicht_die_verschluesselung() {
    // 0.0.0.0 ist kein Loopback (der Hinweis greift), und Port 1 antwortet
    // sofort mit einer Ablehnung statt erst nach der Frist.
    let mut zugaenge = zugaenge("http://0.0.0.0:1");
    zugaenge[0]["werte"]["allow_insecure"] = json!("an");
    let ausgabe = Command::new(env!("CARGO_BIN_EXE_quiver-abap"))
        .arg("testen")
        .env("QUIVER_ACCESS", zugaenge.to_string())
        .env_remove("RUST_LOG")
        .output()
        .expect("quiver-abap testen startet nicht");
    assert_eq!(ausgabe.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&ausgabe.stderr);
    let erste = stderr.lines().next().unwrap_or_default();
    assert!(!erste.is_empty(), "{stderr}");
    assert!(!erste.contains("Verschlüsselung"), "{stderr}");
    assert!(!erste.contains("https"), "{stderr}");
    assert!(!stderr.contains("gesperrt"), "{stderr}");
}

/// Der Eintrag trägt den Vertrag mit dem Client: `connectionTest`.
#[test]
fn der_eintrag_traegt_connection_test() {
    let ausgabe = Command::new(env!("CARGO_BIN_EXE_quiver-abap"))
        .arg("eintrag")
        .output()
        .unwrap();
    assert!(ausgabe.status.success());
    let eintrag: Value = serde_json::from_slice(&ausgabe.stdout).unwrap();
    assert_eq!(eintrag["connectionTest"], json!(["testen"]), "{eintrag}");
}

#[test]
fn hilfe_und_version_nennen_das_programm() {
    let hilfe = Command::new(env!("CARGO_BIN_EXE_quiver-abap"))
        .arg("--help")
        .output()
        .unwrap();
    assert!(hilfe.status.success());
    let text = String::from_utf8_lossy(&hilfe.stdout);
    assert!(text.contains("quiver-abap eintrag"), "{text}");
    assert!(text.contains("MCP über stdio"), "{text}");
    assert!(text.contains("QUIVER_ACCESS"), "{text}");

    let version = Command::new(env!("CARGO_BIN_EXE_quiver-abap"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(version.status.success());
    assert!(String::from_utf8_lossy(&version.stdout).starts_with("abap "));
}
