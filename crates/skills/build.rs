// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Bettet die Skills aus `quellen/` ins Programm ein (ADR 0017).
//!
//! Jede Quelle ist ein Ordner unter `quellen/` mit einer `QUELLE.toml` (URL,
//! Commit, Datum, Lizenz) und einem Baum, in dem jedes Verzeichnis mit
//! `SKILL.md` ein Skill ist. Der Build
//!
//! 1. liest die Metadaten der Quelle,
//! 2. prüft das Frontmatter jeder `SKILL.md` (Name und Beschreibung, mit
//!    demselben Leser, den auch das Programm benutzt),
//! 3. packt jede Datei mit gzip nach `OUT_DIR` und
//! 4. schreibt `quellen.rs`, das `src/eingebettet.rs` einbindet.
//!
//! Die Reihenfolge ist die der Ordnernamen: bei gleichem Skill-Namen gewinnt
//! die **erste** Quelle, und der Build sagt es als Warnung.
//!
//! Komprimiert wird, weil der Text sonst rund dreimal so viel Platz im Programm
//! braucht (rund 240 KB roh gegen rund 85 KB gepackt).

#[path = "src/frontmatter.rs"]
mod frontmatter;

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use flate2::write::GzEncoder;
use flate2::Compression;

/// Die Datei, die ein Verzeichnis zum Skill macht.
const SKILL_DATEI: &str = "SKILL.md";
/// Eine einzelne Skill-Datei ist klein; alles darüber ist ein Fehler im Baum.
const MAX_DATEI: u64 = 4 * 1024 * 1024;

/// Die Metadaten einer Quelle aus `QUELLE.toml`.
struct Quelle {
    id: String,
    url: String,
    commit: String,
    datum: String,
    lizenz: String,
    urheber: String,
    lizenz_datei: String,
    /// Der Ordner der Quelle; dort liegt auch die Lizenzdatei.
    ordner: PathBuf,
}

/// Ein Skill, wie er eingebettet wird.
struct Skill {
    quelle: String,
    name: String,
    beschreibung: String,
    kategorie: String,
    /// Der Ordner des Skills; alle Dateien darin gehören dazu.
    ordner: PathBuf,
}

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let quellen_ordner = manifest.join("quellen");

    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/frontmatter.rs");
    println!("cargo:rerun-if-changed={}", quellen_ordner.display());

    let mut quellen = Vec::new();
    let mut skills = Vec::new();
    for ordner in unterordner(&quellen_ordner) {
        let quelle = quelle_lesen(&ordner);
        for skill in skills_lesen(&ordner, &quelle) {
            skills.push(skill);
        }
        quellen.push(quelle);
    }

    // Bei Namensgleichheit gewinnt die erste Quelle (Reihenfolge der
    // Ordnernamen, dann der Pfad im Baum).
    let mut gesehen: BTreeSet<String> = BTreeSet::new();
    let mut behalten = Vec::new();
    for skill in skills {
        if gesehen.insert(skill.name.clone()) {
            behalten.push(skill);
        } else {
            println!(
                "cargo:warning=Skill „{}“ aus Quelle „{}“ wird übersprungen: der Name kommt \
                 schon aus einer früheren Quelle.",
                skill.name, skill.quelle
            );
        }
    }

    let gepackt_ordner = out.join("quellen");
    fs::create_dir_all(&gepackt_ordner).expect("OUT_DIR/quellen");

    let mut code = String::new();
    code.push_str("// Erzeugt von build.rs – nicht von Hand ändern.\n");
    code.push_str("pub static QUELLEN: &[Quelle] = &[\n");
    for (nummer, quelle) in quellen.iter().enumerate() {
        let lizenz_pfad = quelle.ordner.join(&quelle.lizenz_datei);
        let lizenz_text = fs::read(&lizenz_pfad)
            .unwrap_or_else(|fehler| panic!("{} fehlt: {fehler}", lizenz_pfad.display()));
        let lizenz_text = ablage(
            &gepackt_ordner,
            &format!("lizenz-{nummer}.gz"),
            &lizenz_text,
        );
        let _ = writeln!(
            code,
            "    Quelle {{\n        id: {},\n        url: {},\n        commit: {},\n        \
             datum: {},\n        lizenz: {},\n        urheber: {},\n        lizenz_text: \
             include_bytes!({}),\n    }},",
            literal(&quelle.id),
            literal(&quelle.url),
            literal(&quelle.commit),
            literal(&quelle.datum),
            literal(&quelle.lizenz),
            literal(&quelle.urheber),
            literal(&lizenz_text),
        );
    }
    code.push_str("];\n\npub static SKILLS: &[Skill] = &[\n");

    for (nummer, skill) in behalten.iter().enumerate() {
        let _ = writeln!(
            code,
            "    Skill {{\n        quelle: {},\n        name: {},\n        beschreibung: {},\n        \
             kategorie: {},\n        dateien: &[",
            literal(&skill.quelle),
            literal(&skill.name),
            literal(&skill.beschreibung),
            literal(&skill.kategorie),
        );
        for (datei_nummer, pfad) in skill.dateien().iter().enumerate() {
            let inhalt = fs::read(pfad).unwrap_or_else(|fehler| {
                panic!("{} lässt sich nicht lesen: {fehler}", pfad.display())
            });
            let relativ = pfad
                .strip_prefix(&skill.ordner)
                .expect("Datei liegt im Skill-Ordner");
            let relativ = relativ.to_string_lossy().replace('\\', "/");
            let name = format!("{nummer}-{datei_nummer}.gz");
            let ziel = ablage(&gepackt_ordner, &name, &inhalt);
            let _ = writeln!(
                code,
                "            Datei {{ pfad: {}, gepackt: include_bytes!({}) }},",
                literal(&relativ),
                literal(&ziel),
            );
        }
        code.push_str("        ],\n    },\n");
    }
    code.push_str("];\n");

    fs::write(out.join("quellen.rs"), code).expect("quellen.rs");
}

/// Lädt die Metadaten einer Quelle und prüft die Pflichtfelder.
fn quelle_lesen(ordner: &Path) -> Quelle {
    let pfad = ordner.join("QUELLE.toml");
    let text = fs::read_to_string(&pfad)
        .unwrap_or_else(|fehler| panic!("{} fehlt oder ist unlesbar: {fehler}", pfad.display()));
    let wert = |name: &str| -> Option<String> {
        text.lines()
            .filter_map(|zeile| {
                let zeile = zeile.trim();
                if zeile.starts_with('#') {
                    return None;
                }
                let (schluessel, rest) = zeile.split_once('=')?;
                if schluessel.trim() != name {
                    return None;
                }
                Some(rest.trim().trim_matches('"').to_string())
            })
            .next()
            .filter(|wert| !wert.is_empty())
    };
    let id = ordner
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_string();
    let mut fehlend = Vec::new();
    let mut pflicht = |name: &str| match wert(name) {
        Some(wert) => wert,
        None => {
            fehlend.push(name.to_string());
            String::new()
        }
    };
    let url = pflicht("url");
    let commit = pflicht("commit");
    let datum = pflicht("datum");
    let lizenz = pflicht("lizenz");
    let urheber = pflicht("urheber");
    let lizenz_datei = wert("lizenz_datei").unwrap_or_else(|| "LICENSE".to_string());
    if !fehlend.is_empty() {
        panic!(
            "{}: im QUELLE.toml fehlt {}",
            pfad.display(),
            fehlend.join(", ")
        );
    }
    let lizenz_pfad = ordner.join(&lizenz_datei);
    if !lizenz_pfad.is_file() {
        panic!("{}: die Lizenzdatei fehlt", lizenz_pfad.display());
    }
    Quelle {
        id,
        url,
        commit,
        datum,
        lizenz,
        urheber,
        lizenz_datei,
        ordner: ordner.to_path_buf(),
    }
}

/// Alle Skills einer Quelle: jedes Verzeichnis mit `SKILL.md`.
fn skills_lesen(ordner: &Path, quelle: &Quelle) -> Vec<Skill> {
    let mut aus = Vec::new();
    for skill_ordner in skill_ordner(ordner) {
        let datei = skill_ordner.join(SKILL_DATEI);
        let text = fs::read_to_string(&datei).unwrap_or_else(|fehler| {
            panic!("{} lässt sich nicht lesen: {fehler}", datei.display())
        });
        let Some(frontmatter) = frontmatter::lesen(&text) else {
            panic!(
                "{}: im Frontmatter fehlen „name“ und/oder „description“",
                datei.display()
            );
        };
        if !name_sicher(&frontmatter.name) {
            panic!(
                "{}: der Name „{}“ ist kein gültiger Skill-Name (nur a-z, 0-9 und „-“, nicht am \
                 Rand).",
                datei.display(),
                frontmatter.name
            );
        }
        aus.push(Skill {
            quelle: quelle.id.clone(),
            name: frontmatter.name,
            beschreibung: frontmatter.description,
            kategorie: kategorie(ordner, &skill_ordner),
            ordner: skill_ordner,
        });
    }
    aus
}

impl Skill {
    /// Alle Dateien des Skills, `SKILL.md` zuerst, dann alphabetisch.
    fn dateien(&self) -> Vec<PathBuf> {
        let mut alle = dateien(&self.ordner);
        alle.sort_by_key(|pfad| {
            let relativ = pfad.strip_prefix(&self.ordner).unwrap_or(pfad);
            let ist_skill = relativ == Path::new(SKILL_DATEI);
            (!ist_skill, relativ.to_path_buf())
        });
        alle
    }
}

/// Die Kategorie aus dem Pfad: `skills/engineering/tdd` → `engineering`.
fn kategorie(wurzel: &Path, skill_ordner: &Path) -> String {
    let relativ = skill_ordner.strip_prefix(wurzel).unwrap_or(skill_ordner);
    let teile: Vec<String> = relativ
        .components()
        .map(|teil| teil.as_os_str().to_string_lossy().to_string())
        .collect();
    let teile = if teile.first().map(String::as_str) == Some("skills") {
        &teile[1..]
    } else {
        &teile[..]
    };
    match teile.len() {
        0 | 1 => "general".to_string(),
        _ => teile[..teile.len() - 1].join("/"),
    }
}

/// Ein Skill-Name ist ein sicherer Ordnername: nur `a-z`, `0-9` und `-`.
fn name_sicher(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 100
        && !name.starts_with('-')
        && !name.ends_with('-')
        && name.chars().all(|zeichen| {
            zeichen.is_ascii_lowercase() || zeichen.is_ascii_digit() || zeichen == '-'
        })
}

/// Packt `inhalt` nach `ordner/name.gz` und gibt den Pfad für `include_bytes!`.
fn ablage(ordner: &Path, name: &str, inhalt: &[u8]) -> String {
    if inhalt.len() as u64 > MAX_DATEI {
        panic!("{name} ist größer als {MAX_DATEI} Byte");
    }
    let mut schreiber = GzEncoder::new(Vec::new(), Compression::best());
    schreiber.write_all(inhalt).expect("gzip");
    let gepackt = schreiber.finish().expect("gzip");
    let ziel = ordner.join(name);
    fs::write(&ziel, gepackt)
        .unwrap_or_else(|fehler| panic!("{} lässt sich nicht schreiben: {fehler}", ziel.display()));
    ziel.to_string_lossy().to_string()
}

/// Ein Rust-String-Literal.
fn literal(wert: &str) -> String {
    format!("{wert:?}")
}

/// Die Unterordner eines Ordners, alphabetisch.
fn unterordner(ordner: &Path) -> Vec<PathBuf> {
    let mut aus: Vec<PathBuf> = fs::read_dir(ordner)
        .unwrap_or_else(|fehler| panic!("{} fehlt: {fehler}", ordner.display()))
        .filter_map(|eintrag| eintrag.ok().map(|eintrag| eintrag.path()))
        .filter(|pfad| pfad.is_dir())
        .collect();
    aus.sort();
    aus
}

/// Alle Dateien unterhalb von `ordner`, alphabetisch.
fn dateien(ordner: &Path) -> Vec<PathBuf> {
    let mut aus = Vec::new();
    sammeln(ordner, &mut aus);
    aus.sort();
    aus
}

fn sammeln(ordner: &Path, aus: &mut Vec<PathBuf>) {
    let Ok(eintraege) = fs::read_dir(ordner) else {
        return;
    };
    let mut pfade: Vec<PathBuf> = eintraege
        .filter_map(|eintrag| eintrag.ok().map(|eintrag| eintrag.path()))
        .collect();
    pfade.sort();
    for pfad in pfade {
        if pfad.is_dir() {
            sammeln(&pfad, aus);
        } else if pfad.is_file() {
            aus.push(pfad);
        }
    }
}

/// Alle Ordner unterhalb von `ordner`, die eine `SKILL.md` enthalten.
fn skill_ordner(ordner: &Path) -> Vec<PathBuf> {
    let mut aus: Vec<PathBuf> = dateien(ordner)
        .into_iter()
        .filter(|datei| datei.file_name().and_then(|name| name.to_str()) == Some(SKILL_DATEI))
        .filter_map(|datei| datei.parent().map(Path::to_path_buf))
        .collect();
    aus.sort();
    aus
}
