// SPDX-License-Identifier: GPL-3.0-or-later
//
// Portierung von Blender Lab `blender_mcp` (Blender Authors), GPL-3.0-or-later.

//! Die Lizenzlage dieser Kiste (ADR 0015).
//!
//! `quiver-blender` ist eine Ableitung von GPL-Code und steht darum unter
//! `GPL-3.0-or-later`. Damit das nicht nur in der Dokumentation steht, prüft
//! dieser Test drei Dinge:
//!
//! - die `Cargo.toml` sagt es,
//! - jede Quelldatei trägt den SPDX-Kopf,
//! - **kein** MIT-Crate des Arbeitsbereichs hängt an dieser Kiste.

use std::path::{Path, PathBuf};

fn kiste() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Alle Dateien unter *ordner* mit einer der Endungen.
fn sammle(ordner: &Path, endungen: &[&str], gefunden: &mut Vec<PathBuf>) {
    let Ok(eintraege) = std::fs::read_dir(ordner) else {
        return;
    };
    for eintrag in eintraege.flatten() {
        let pfad = eintrag.path();
        if pfad.is_dir() {
            sammle(&pfad, endungen, gefunden);
        } else if pfad
            .extension()
            .and_then(|endung| endung.to_str())
            .is_some_and(|endung| endungen.contains(&endung))
        {
            gefunden.push(pfad);
        }
    }
}

#[test]
fn die_cargo_toml_nennt_die_gpl_lizenz() {
    let manifest = std::fs::read_to_string(kiste().join("Cargo.toml")).expect("Cargo.toml");
    assert!(
        manifest.contains("license = \"GPL-3.0-or-later\""),
        "die Kiste muss ihre Lizenz selbst nennen:\n{manifest}"
    );
    assert!(
        std::fs::metadata(kiste().join("LICENSE")).is_ok(),
        "der GPL-Text gehört neben die Cargo.toml"
    );
    let text = std::fs::read_to_string(kiste().join("LICENSE")).expect("LICENSE");
    assert!(text.contains("GNU GENERAL PUBLIC LICENSE"), "kein GPL-Text");
    assert!(text.contains("Version 3"), "nicht Version 3");
}

#[test]
fn jede_quelldatei_traegt_den_spdx_kopf() {
    let mut dateien = Vec::new();
    sammle(&kiste().join("src"), &["rs", "py"], &mut dateien);
    sammle(&kiste().join("tests"), &["rs"], &mut dateien);
    dateien.push(kiste().join("build.rs"));
    assert!(dateien.len() > 20, "zu wenige Dateien gefunden");

    for datei in dateien {
        let text = std::fs::read_to_string(&datei).expect("Quelldatei lesbar");
        let kopf: String = text.lines().take(3).collect::<Vec<_>>().join("\n");
        assert!(
            kopf.contains("SPDX-License-Identifier: GPL-3.0-or-later"),
            "{}: der SPDX-Kopf fehlt",
            datei.display()
        );
        assert!(
            kopf.contains("Blender Authors"),
            "{}: der Vermerk auf die Vorlage fehlt",
            datei.display()
        );
    }
}

/// Keine MIT-Kiste darf an der GPL-Kiste hängen.
#[test]
fn keine_mit_kiste_haengt_an_der_gpl_kiste() {
    let crates = kiste().parent().expect("crates/").to_path_buf();
    let mut geprueft = 0;
    for eintrag in std::fs::read_dir(&crates).expect("crates/").flatten() {
        let manifest = eintrag.path().join("Cargo.toml");
        if !manifest.is_file() || eintrag.path() == kiste() {
            continue;
        }
        geprueft += 1;
        let text = std::fs::read_to_string(&manifest).expect("Cargo.toml");
        let name = eintrag
            .path()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .to_string();
        assert!(
            !text.contains("quiver-blender"),
            "{name} hängt an quiver-blender – dann wäre auch {name} eine Ableitung von GPL-Code"
        );
    }
    assert!(geprueft > 10, "nur {geprueft} Kisten geprüft");
}

/// Die Vorlage ist im Kopf der eingebetteten Python-Dateien vermerkt.
#[test]
fn das_eingebettete_python_ist_als_fremder_code_erkennbar() {
    let mut dateien = Vec::new();
    sammle(&kiste().join("src").join("code"), &["py"], &mut dateien);
    assert!(dateien.len() >= 20, "{} Dateien", dateien.len());
    for datei in dateien {
        let text = std::fs::read_to_string(&datei).expect("lesbar");
        assert!(
            text.starts_with("# SPDX-FileCopyrightText: 2026 Blender Authors"),
            "{}",
            datei.display()
        );
    }
}
