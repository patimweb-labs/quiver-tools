// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Der Vertrag über die **eingebetteten Skills** (Aufgabe 22):
//!
//! - jede `SKILL.md` hat ein gültiges Frontmatter mit `name` und `description`,
//! - der Name ist über alle Quellen eindeutig und ein sicherer Ordnername,
//! - `in-progress` und `deprecated` der Vorlage sind nicht dabei,
//! - der Index (Name, Beschreibung) stimmt mit der Datei überein,
//! - `skills_list` und `skill_read` lesen, und ein Pfad verlässt den Skill nicht.

use std::collections::BTreeSet;

use quiver_skills::frontmatter;
use quiver_skills::katalog::LIZENZ_DATEI;
use quiver_skills::quelle;
use quiver_skills::Katalog;

#[test]
fn alle_skills_haben_gueltiges_frontmatter_und_einen_eindeutigen_namen() {
    let mut gesehen = BTreeSet::new();
    assert!(!quelle::skills().is_empty(), "kein Skill eingebettet");

    for skill in quelle::skills() {
        let datei = skill.skill_md().expect("SKILL.md");
        let text = datei.text().expect("Text der SKILL.md");
        let frontmatter = frontmatter::lesen(&text)
            .unwrap_or_else(|| panic!("{}: kein gültiges Frontmatter", skill.name));

        assert_eq!(
            frontmatter.name, skill.name,
            "Name im Index und in der Datei"
        );
        assert_eq!(
            frontmatter.description, skill.beschreibung,
            "{}: Beschreibung im Index und in der Datei",
            skill.name
        );
        assert!(
            !frontmatter.description.trim().is_empty(),
            "{}: leere Beschreibung",
            skill.name
        );
        assert!(
            frontmatter
                .name
                .chars()
                .all(|zeichen| zeichen.is_ascii_lowercase()
                    || zeichen.is_ascii_digit()
                    || zeichen == '-'),
            "{}: kein sicherer Ordnername",
            skill.name
        );
        assert!(
            gesehen.insert(skill.name),
            "der Name „{}“ kommt doppelt vor",
            skill.name
        );
    }
}

#[test]
fn in_progress_und_deprecated_sind_nicht_drin() {
    for skill in quelle::skills() {
        assert_ne!(
            skill.kategorie, "in-progress",
            "{}: unfertige Skills gehören nicht ins Programm",
            skill.name
        );
        assert_ne!(skill.kategorie, "deprecated", "{}: veraltet", skill.name);
        // Die Vorlage führt diese Skills ausdrücklich als unfertig.
        for unfertig in [
            "software-factory",
            "chief-of-staff",
            "writing-fragments",
            "writing-shape",
            "writing-beats",
            "loop-me",
            "setup-ts-deep-modules",
            "claude-handoff",
        ] {
            assert_ne!(skill.name, unfertig, "„{unfertig}“ ist in-progress");
        }
    }
}

#[test]
fn die_quelle_ist_die_festgelegte() {
    let quellen = quelle::quellen();
    assert_eq!(quellen.len(), 1, "eine Quelle: mattpocock");
    let quelle = quellen[0];
    assert_eq!(quelle.id, "mattpocock");
    assert_eq!(quelle.url, "https://github.com/mattpocock/skills");
    assert_eq!(quelle.commit, "5863806dd4e15c63174bee4e7515a4256792ecfa");
    assert_eq!(quelle.lizenz, "MIT");
    assert_eq!(quelle.urheber, "Copyright (c) 2026 Matt Pocock");
    let text = quelle.lizenz_als_text().expect("Lizenz");
    assert!(text.contains("MIT License"), "{text}");
}

#[test]
fn jede_kategorie_der_vorlage_ist_vertreten() {
    let katalog = Katalog::alle();
    let kategorien: Vec<&str> = katalog.kategorien().iter().map(|(name, _)| *name).collect();
    assert_eq!(kategorien, vec!["engineering", "misc", "productivity"]);
    assert!(katalog.anzahl() >= 30, "{} Skills", katalog.anzahl());
}

#[test]
fn skills_list_zeigt_quelle_lizenz_und_dateien() {
    let text = Katalog::alle().liste(None);
    assert!(text.contains("mattpocock"), "{text}");
    assert!(text.contains("MIT"), "{text}");
    assert!(text.contains("Copyright (c) 2026 Matt Pocock"), "{text}");
    assert!(
        text.contains("5863806dd4e15c63174bee4e7515a4256792ecfa"),
        "{text}"
    );
    // Die Zusatzdateien stehen dabei, nicht nur die SKILL.md.
    assert!(text.contains("agents/openai.yaml"), "{text}");
    for skill in quelle::skills() {
        assert!(text.contains(&format!("- {} — ", skill.name)), "{skill:?}");
    }
}

#[test]
fn eine_suche_filtert_ueber_name_und_beschreibung() {
    let katalog = Katalog::alle();
    let nach_name = katalog.liste(Some("tdd"));
    assert!(nach_name.contains("1 of"), "{nach_name}");
    assert!(nach_name.contains("- tdd — "), "{nach_name}");

    let nach_beschreibung = katalog.liste(Some("test-driven"));
    assert!(
        nach_beschreibung.contains("- tdd — "),
        "{nach_beschreibung}"
    );

    let nichts = katalog.liste(Some("gibtsbestimmtnicht"));
    assert!(nichts.contains("No skill matches"), "{nichts}");
}

#[test]
fn der_filter_wirkt_auf_liste_und_lesen() {
    let gefiltert = Katalog::aus_filter("misc");
    let text = gefiltert.liste(None);
    assert!(text.contains("(filter: misc)"), "{text}");
    assert!(text.contains("- setup-pre-commit — "), "{text}");
    assert!(!text.contains("- tdd — "), "{text}");
    assert!(gefiltert.lesen("setup-pre-commit", None).is_ok());
    assert!(gefiltert.lesen("tdd", None).is_err());

    let nach_name = Katalog::aus_filter("tdd, handoff");
    assert_eq!(nach_name.anzahl(), 2);
    assert_eq!(
        nach_name
            .skills()
            .iter()
            .map(|skill| skill.name)
            .collect::<Vec<_>>(),
        vec!["tdd", "handoff"]
    );
}

#[test]
fn skill_read_liest_die_skill_md_und_zusatzdateien() {
    let katalog = Katalog::alle();
    let gelesen = katalog.lesen("tdd", None).expect("SKILL.md");
    assert_eq!(gelesen.datei, "SKILL.md");
    assert!(gelesen.inhalt.starts_with("---"), "{}", gelesen.inhalt);
    assert!(gelesen.text.contains("# tdd ("), "{}", gelesen.text);

    let zusatz = katalog
        .lesen("tdd", Some("mocking.md"))
        .expect("mocking.md");
    assert_eq!(zusatz.datei, "mocking.md");
    assert!(!zusatz.inhalt.is_empty());

    let lizenz = katalog.lesen("tdd", Some("LICENSE")).expect("LICENSE");
    assert!(lizenz.inhalt.contains("MIT License"), "{}", lizenz.inhalt);
}

#[test]
fn lesen_ausserhalb_der_liste_wird_abgelehnt() {
    let katalog = Katalog::alle();
    for pfad in [
        "../Cargo.toml",
        "/etc/passwd",
        "agents/../../SKILL.md",
        "nichtda.md",
        "",
    ] {
        let ergebnis = katalog.lesen("tdd", Some(pfad));
        match pfad {
            // Ein leerer Pfad bedeutet „SKILL.md“ – das ist in Ordnung.
            "" => assert!(ergebnis.is_ok()),
            _ => assert!(ergebnis.is_err(), "„{pfad}“ müsste abgelehnt werden"),
        }
    }
    assert!(katalog.lesen("gibtsnicht", None).is_err());
}

#[test]
fn jede_datei_aus_der_liste_laesst_sich_lesen() {
    for skill in quelle::skills() {
        for datei in skill.dateien {
            let gelesen = Katalog::alle()
                .lesen(skill.name, Some(datei.pfad))
                .unwrap_or_else(|fehler| panic!("{}: {fehler}", datei.pfad));
            assert!(!gelesen.inhalt.is_empty(), "{}: leer", datei.pfad);
        }
        // Die Lizenz der Quelle kommt zu jedem Skill dazu.
        assert!(
            Katalog::alle()
                .lesen(skill.name, Some(LIZENZ_DATEI))
                .is_ok(),
            "{}: LICENSE fehlt",
            skill.name
        );
    }
}

#[test]
fn skripte_liegen_als_text_im_katalog() {
    // Skripte werden ausgeliefert, aber nie ausgeführt: sie sind Text wie jede
    // andere Datei und haben keinen Vermerk, der auf Ausführung deutet.
    let katalog = Katalog::alle();
    let skript = katalog
        .lesen("wizard", Some("template.sh"))
        .expect("template.sh");
    assert!(skript.inhalt.contains("#!/"), "{}", skript.inhalt);
    assert!(skript.text.contains("file: template.sh"), "{}", skript.text);
}
