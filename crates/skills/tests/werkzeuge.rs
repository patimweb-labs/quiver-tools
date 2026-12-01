// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Die vier Werkzeuge über den Server (Aufgabe 22).
//!
//! Alles läuft gegen ein **temporäres Home**: `Heim::neu(tempdir)`. Das echte
//! `~/.claude` und `~/.pi` werden nie angefasst – die Tests setzen nicht einmal
//! `HOME`, sie geben das Home dem Server mit.

use std::fs;

use quiver_skills::install::{Markierung, MARKER};
use quiver_skills::server::INSTRUKTIONEN_GRENZE;
use quiver_skills::{Heim, Skills, SkillsServer, Zugang};
use rmcp::model::{JsonObject, Tool};
use serde_json::{json, Value};

/// Ein Zugang aus Paaren von Feldname und Wert – ohne die Prozessumgebung.
///
/// Der Kern fragt nach `SKILLS_<FELD>`; das Paar nennt nur das Feld.
fn zugang(werte: &[(&str, &str)]) -> Zugang {
    Zugang::mit_umgebung(&Skills, |variable| {
        werte
            .iter()
            .find(|(feld, _)| format!("SKILLS_{}", feld.to_uppercase()) == variable)
            .map(|(_, wert)| (*wert).to_string())
    })
}

/// Der Server mit einem temporären Home.
fn server(werte: &[(&str, &str)], heim: &std::path::Path) -> SkillsServer {
    SkillsServer::mit_home(zugang(werte), Some(Heim::neu(heim)))
}

/// Ein Werkzeug aufrufen und den Text der Antwort holen.
fn text(server: &SkillsServer, name: &str, argumente: Value) -> String {
    let roh: JsonObject = serde_json::from_value(argumente).expect("Argumente");
    let antwort = server
        .aufrufen(name, Some(roh))
        .unwrap_or_else(|fehler| panic!("{name}: {fehler}"));
    antwort.content[0].as_text().expect("Text").text.to_string()
}

/// Ein Werkzeug aufrufen, das scheitern muss.
fn fehler(server: &SkillsServer, name: &str, argumente: Value) -> String {
    let roh: JsonObject = serde_json::from_value(argumente).expect("Argumente");
    match server.aufrufen(name, Some(roh)) {
        Ok(antwort) => panic!("{name} hätte scheitern müssen: {antwort:?}"),
        Err(fehler) => fehler.message.to_string(),
    }
}

fn namen(werkzeuge: &[Tool]) -> Vec<String> {
    werkzeuge
        .iter()
        .map(|werkzeug| werkzeug.name.to_string())
        .collect()
}

#[test]
fn ohne_installationsschalter_fehlen_die_beiden_werkzeuge() {
    let heim = tempfile::tempdir().unwrap();
    let ohne = server(&[], heim.path());
    assert_eq!(namen(&ohne.werkzeuge()), vec!["skills_list", "skill_read"]);

    // Aufrufen geht auch nicht: das Werkzeug ist nicht da.
    let meldung = fehler(
        &ohne,
        "skill_install",
        json!({"name": "tdd", "agent": "pi"}),
    );
    assert!(meldung.contains("Unknown tool"), "{meldung}");

    let mit = server(&[("install", "true")], heim.path());
    assert_eq!(
        namen(&mit.werkzeuge()),
        vec![
            "skills_list",
            "skill_read",
            "skill_install",
            "skill_uninstall"
        ]
    );
    // „false“ ist aus, nur ein ausdrückliches „true“ zählt.
    let aus = server(&[("install", "false")], heim.path());
    assert_eq!(namen(&aus.werkzeuge()), vec!["skills_list", "skill_read"]);
}

#[test]
fn die_kennzeichnungen_stimmen() {
    let heim = tempfile::tempdir().unwrap();
    let server = server(&[("install", "true")], heim.path());
    for werkzeug in server.werkzeuge() {
        let annotationen = werkzeug.annotations.as_ref().expect("Kennzeichnung");
        let lesend = annotationen.read_only_hint;
        let zerstoerend = annotationen.destructive_hint;
        match werkzeug.name.as_ref() {
            "skills_list" | "skill_read" => {
                assert_eq!(lesend, Some(true), "{}", werkzeug.name);
                assert_eq!(zerstoerend, Some(false), "{}", werkzeug.name);
            }
            "skill_install" | "skill_uninstall" => {
                assert_eq!(lesend, Some(false), "{}", werkzeug.name);
                assert_eq!(zerstoerend, Some(true), "{}", werkzeug.name);
            }
            sonst => panic!("unbekanntes Werkzeug: {sonst}"),
        }
    }
}

#[test]
fn skills_list_und_skill_read_antworten_ueber_den_server() {
    let heim = tempfile::tempdir().unwrap();
    let server = server(&[], heim.path());

    let liste = text(&server, "skills_list", json!({}));
    assert!(liste.contains("mattpocock"), "{liste}");
    assert!(liste.contains("- tdd — "), "{liste}");

    let gefiltert = text(&server, "skills_list", json!({"query": "retro"}));
    assert!(gefiltert.contains("- retro — "), "{gefiltert}");

    let gelesen = text(&server, "skill_read", json!({"name": "tdd"}));
    assert!(gelesen.contains("file: SKILL.md"), "{gelesen}");

    let zusatz = text(
        &server,
        "skill_read",
        json!({"name": "tdd", "file": "tests.md"}),
    );
    assert!(zusatz.contains("file: tests.md"), "{zusatz}");
}

#[test]
fn der_filter_kommt_aus_der_umgebung() {
    let heim = tempfile::tempdir().unwrap();
    let server = server(&[("filter", "misc")], heim.path());
    let liste = text(&server, "skills_list", json!({}));
    assert!(liste.contains("(filter: misc)"), "{liste}");
    assert!(!liste.contains("- tdd — "), "{liste}");
    // Was der Filter verbirgt, ist auch nicht lesbar.
    let meldung = fehler(&server, "skill_read", json!({"name": "tdd"}));
    assert!(meldung.contains("tdd"), "{meldung}");
}

#[test]
fn ein_pfad_aus_dem_skill_heraus_wird_abgelehnt() {
    let heim = tempfile::tempdir().unwrap();
    let server = server(&[], heim.path());
    for pfad in [
        "../../../etc/passwd",
        "/etc/passwd",
        "agents/../../SKILL.md",
    ] {
        let meldung = fehler(&server, "skill_read", json!({"name": "tdd", "file": pfad}));
        assert!(
            meldung.contains("skill") || meldung.contains("Pfad"),
            "{pfad}: {meldung}"
        );
    }
}

#[test]
fn installieren_ohne_confirm_schreibt_nichts() {
    let heim = tempfile::tempdir().unwrap();
    let server = server(&[("install", "true")], heim.path());

    let plan = text(
        &server,
        "skill_install",
        json!({"name": "tdd", "agent": "claude_code"}),
    );
    assert!(plan.contains("Nothing has been written"), "{plan}");
    assert!(plan.contains("claude_code"), "{plan}");
    assert!(plan.contains("LICENSE"), "{plan}");
    assert!(!heim.path().join(".claude").exists(), "nichts angelegt");

    // Ohne confirm:true passiert auch beim zweiten Aufruf nichts.
    let plan = text(
        &server,
        "skill_install",
        json!({"name": "tdd", "agent": "claude_code", "confirm": false}),
    );
    assert!(plan.contains("Nothing has been written"), "{plan}");
    assert!(!heim.path().join(".claude").exists(), "nichts angelegt");
}

#[test]
fn installieren_mit_confirm_legt_den_skill_mit_markierung_ab() {
    let heim = tempfile::tempdir().unwrap();
    let server = server(&[("install", "true")], heim.path());

    let bericht = text(
        &server,
        "skill_install",
        json!({"name": "tdd", "agent": "pi", "confirm": true}),
    );
    assert!(bericht.contains("Installed skill „tdd“"), "{bericht}");

    let ziel = heim.path().join(".pi/agent/skills/tdd");
    assert!(ziel.join("SKILL.md").is_file());
    assert!(ziel.join("agents/openai.yaml").is_file());
    assert!(ziel.join("LICENSE").is_file());
    let markierung = Markierung::gelesen(&ziel.join(MARKER)).expect("Markierung");
    assert_eq!(markierung.quelle, "mattpocock");
    assert_eq!(markierung.name, "tdd");

    // Ein zweites Mal: der eigene Ordner darf ersetzt werden.
    let bericht = text(
        &server,
        "skill_install",
        json!({"name": "tdd", "agent": "pi", "confirm": true}),
    );
    assert!(bericht.contains("Installed skill „tdd“"), "{bericht}");
}

#[test]
fn ein_fremder_ordner_wird_nicht_ueberschrieben() {
    let heim = tempfile::tempdir().unwrap();
    let server = server(&[("install", "true")], heim.path());

    let ziel = heim.path().join(".claude/skills/tdd");
    fs::create_dir_all(&ziel).unwrap();
    fs::write(ziel.join("SKILL.md"), "von Hand geschrieben").unwrap();

    let plan = text(
        &server,
        "skill_install",
        json!({"name": "tdd", "agent": "claude_code"}),
    );
    assert!(plan.contains("stays untouched"), "{plan}");

    let meldung = fehler(
        &server,
        "skill_install",
        json!({"name": "tdd", "agent": "claude_code", "confirm": true}),
    );
    assert!(meldung.contains("quiver-skills"), "{meldung}");
    assert_eq!(
        fs::read_to_string(ziel.join("SKILL.md")).unwrap(),
        "von Hand geschrieben"
    );

    // Auch das Entfernen lässt den fremden Ordner stehen.
    let meldung = fehler(
        &server,
        "skill_uninstall",
        json!({"name": "tdd", "agent": "claude_code", "confirm": true}),
    );
    assert!(meldung.contains("quiver-skills"), "{meldung}");
    assert!(ziel.is_dir(), "der fremde Ordner bleibt");
}

#[test]
fn deinstallieren_entfernt_nur_markierte_ordner() {
    let heim = tempfile::tempdir().unwrap();
    let server = server(&[("install", "true")], heim.path());

    // Noch nichts da.
    let plan = text(
        &server,
        "skill_uninstall",
        json!({"name": "tdd", "agent": "pi"}),
    );
    assert!(plan.contains("does not exist"), "{plan}");

    text(
        &server,
        "skill_install",
        json!({"name": "tdd", "agent": "pi", "confirm": true}),
    );
    let ziel = heim.path().join(".pi/agent/skills/tdd");
    assert!(ziel.is_dir());

    // Erst der Plan: nichts entfernt.
    let plan = text(
        &server,
        "skill_uninstall",
        json!({"name": "tdd", "agent": "pi"}),
    );
    assert!(plan.contains("will be removed"), "{plan}");
    assert!(plan.contains("Nothing has been removed"), "{plan}");
    assert!(ziel.is_dir(), "der Plan entfernt nichts");

    let bericht = text(
        &server,
        "skill_uninstall",
        json!({"name": "tdd", "agent": "pi", "confirm": true}),
    );
    assert!(bericht.contains("Removed skill „tdd“"), "{bericht}");
    assert!(!ziel.exists(), "der Ordner ist weg");
}

#[test]
fn unbekannter_agent_und_unbekannter_skill_werden_abgelehnt() {
    let heim = tempfile::tempdir().unwrap();
    let server = server(&[("install", "true")], heim.path());

    let meldung = fehler(
        &server,
        "skill_install",
        json!({"name": "tdd", "agent": "codex", "confirm": true}),
    );
    assert!(meldung.contains("codex"), "{meldung}");
    assert!(meldung.contains("claude_code"), "{meldung}");
    assert!(meldung.contains("pi"), "{meldung}");

    let meldung = fehler(
        &server,
        "skill_install",
        json!({"name": "gibtsnicht", "agent": "pi", "confirm": true}),
    );
    assert!(meldung.contains("gibtsnicht"), "{meldung}");

    // Der Name darf den Zielordner nicht verlassen.
    let meldung = fehler(
        &server,
        "skill_uninstall",
        json!({"name": "../../etc", "agent": "pi", "confirm": true}),
    );
    assert!(
        meldung.contains("Pfad") || meldung.contains("path"),
        "{meldung}"
    );
}

#[test]
fn ein_noch_nicht_vorhandenes_home_wird_angelegt() {
    // Das Ziel darf tiefer liegen als das Home; fehlende Ordner entstehen beim
    // Ablegen. Es stürzt nichts ab und das echte Home bleibt unberührt.
    let heim = tempfile::tempdir().unwrap();
    let tief = heim.path().join("gibt/es/nicht");
    let server = SkillsServer::mit_home(zugang(&[("install", "true")]), Some(Heim::neu(&tief)));
    let bericht = text(
        &server,
        "skill_install",
        json!({"name": "handoff", "agent": "pi", "confirm": true}),
    );
    assert!(bericht.contains("Installed skill"), "{bericht}");
    assert!(tief.join(".pi/agent/skills/handoff/SKILL.md").is_file());
}

#[test]
fn die_instruktionen_bleiben_unter_der_grenze() {
    let heim = tempfile::tempdir().unwrap();
    for werte in [vec![], vec![("install", "true")], vec![("filter", "misc")]] {
        let server = server(&werte, heim.path());
        let instruktionen = server.instruktionen();
        assert!(
            instruktionen.chars().count() <= INSTRUKTIONEN_GRENZE,
            "{} Zeichen",
            instruktionen.chars().count()
        );
        assert!(instruktionen.contains("skills_list"), "{instruktionen}");
    }
}
