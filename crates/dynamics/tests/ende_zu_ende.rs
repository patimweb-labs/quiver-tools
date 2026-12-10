// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Der Weg von mcp-quiver ins Programm: `eintrag`, `--help`, `--version` und
//! die Anmelde-Wege ohne gültige Umgebung.
//!
//! Hier läuft das **echte** Programm (kein Testaufbau): geprüft wird, was
//! quiver beim Einlesen des Bibliothekseintrags sieht und was ein User auf der
//! Kommandozeile sieht.

use std::process::Command;

use serde_json::Value;

/// Das Programm, das Cargo für diesen Test gebaut hat.
fn programm() -> Command {
    let mut befehl = Command::new(env!("CARGO_BIN_EXE_quiver-dynamics"));
    // Ohne Umgebung, damit kein Test von außen beeinflusst wird.
    for name in [
        "DYNAMICS_URL",
        "DYNAMICS_TENANT",
        "DYNAMICS_SCHREIBEN",
        "DYNAMICS_TRESOR",
        "DYNAMICS_VAULT",
        "DYNAMICS_BROWSER",
        "DYNAMICS_ACCESS_TOKEN",
        "DYNAMICS_CLIENT_ID",
    ] {
        befehl.env_remove(name);
    }
    befehl
}

fn laufen(argumente: &[&str]) -> (i32, String, String) {
    let ausgabe = programm()
        .args(argumente)
        .output()
        .expect("Programm startet");
    (
        ausgabe.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&ausgabe.stdout).to_string(),
        String::from_utf8_lossy(&ausgabe.stderr).to_string(),
    )
}

#[test]
fn der_eintrag_beschreibt_laufzeit_felder_und_anmeldung() {
    let (code, stdout, stderr) = laufen(&["eintrag", "--befehl", "/opt/quiver-dynamics"]);
    assert_eq!(code, 0, "{stderr}");

    let eintrag: Value = serde_json::from_str(&stdout).expect("gültiges JSON");
    assert_eq!(eintrag["id"], "dynamics");
    assert_eq!(eintrag["titel"], "Dynamics 365");
    assert_eq!(eintrag["herkunft"], "eigen");
    assert_eq!(eintrag["laufzeit"]["art"], "stdio");
    assert_eq!(eintrag["laufzeit"]["befehl"], "/opt/quiver-dynamics");

    // Die Felder, die der User im quiver-Fenster sieht.
    let felder: Vec<String> = eintrag["felder"]
        .as_array()
        .expect("Felder")
        .iter()
        .map(|feld| feld["name"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(felder, vec!["client_id", "url", "tenant", "schreiben"]);

    // Anwendungs-ID, Adresse und Mandant setzt der Admin im Satz – für alle
    // Geräte gleich. Eine Anwendungs-ID ist nicht eingebaut.
    assert_eq!(eintrag["felder"][0]["quelle"], "server");
    assert_eq!(eintrag["felder"][0]["pflicht"], true);
    assert!(eintrag["felder"][0]["standard"].is_null());
    assert_eq!(eintrag["felder"][1]["quelle"], "server");
    assert_eq!(eintrag["felder"][2]["quelle"], "server");
    assert_eq!(eintrag["felder"][2]["standard"], "organizations");
    // Der Schreibschalter gehört dem User am Gerät.
    assert_eq!(eintrag["felder"][3]["quelle"], "client");
    assert_eq!(eintrag["felder"][3]["standard"], "aus");

    // Die Umgebung verweist auf die Felder – das ist der Vertrag mit quiver.
    let umgebung = eintrag["laufzeit"]["umgebung"]
        .as_object()
        .expect("Umgebung");
    assert_eq!(umgebung["DYNAMICS_CLIENT_ID"], "${client_id}");
    assert_eq!(umgebung["DYNAMICS_URL"], "${url}");
    assert_eq!(umgebung["DYNAMICS_TENANT"], "${tenant}");
    assert_eq!(umgebung["DYNAMICS_SCHREIBEN"], "${schreiben}");

    // Die drei Anmelde-Wege, die quiver als Knopf anbietet.
    assert_eq!(eintrag["anmeldung"]["anmelden"][0], "anmelden");
    assert_eq!(eintrag["anmeldung"]["status"][0], "status");
    assert_eq!(eintrag["anmeldung"]["abmelden"][0], "abmelden");

    // Kein Feld ist ein Geheimnis: es gibt keine Zugangsdaten, nichts wandert
    // in die Tresor-Datei. Die Anmeldung liegt im Browser-Ablauf.
    for feld in eintrag["felder"].as_array().unwrap() {
        assert_ne!(feld["quelle"], "geheim", "{feld}");
    }
}

#[test]
fn die_hilfe_nennt_die_drei_anmelde_wege() {
    let (code, stdout, _) = laufen(&["--help"]);
    assert_eq!(code, 0);
    assert!(stdout.contains("quiver-dynamics anmelden"), "{stdout}");
    assert!(stdout.contains("quiver-dynamics status"), "{stdout}");
    assert!(stdout.contains("quiver-dynamics abmelden"), "{stdout}");
    assert!(stdout.contains("quiver-dynamics testen"), "{stdout}");
    assert!(stdout.contains("quiver-fenster") || stdout.contains("quiver-Fenster"));
}

#[test]
fn die_version_ist_die_des_pakets() {
    let (code, stdout, _) = laufen(&["--version"]);
    assert_eq!(code, 0);
    assert_eq!(
        stdout.trim(),
        format!("dynamics {}", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn ohne_zugang_sagt_status_was_fehlt() {
    // `status` ohne Adresse: das Feld fehlt, also Exit 2 mit Hinweis.
    let (code, _, stderr) = laufen(&["status"]);
    assert_eq!(code, 2, "{stderr}");
    assert!(stderr.contains("Dynamics 365"), "{stderr}");
}

#[test]
fn ein_unbekanntes_argument_wird_gemeldet() {
    let (code, _, stderr) = laufen(&["quatsch"]);
    assert_eq!(code, 2);
    assert!(stderr.contains("quatsch"), "{stderr}");
}
