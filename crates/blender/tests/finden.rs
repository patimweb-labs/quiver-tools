// SPDX-License-Identifier: GPL-3.0-or-later
//
// Portierung von Blender Lab `blender_mcp` (Blender Authors), GPL-3.0-or-later.

//! Die Frage an das laufende Blender: es nennt sein Programm, oder die Suche
//! geht weiter.
//!
//! Kein Test spricht mit einem echten Blender und keiner mit dem echten `HOME`:
//! das Add-on ist [`attrappe`], die Basisordner sind temporär.

mod attrappe;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use quiver_blender::finden::{self, Umgebung, Weg};
use serde_json::json;

use attrappe::{Attrappe, Verhalten};

/// Ein Fake-Programm an *relativ* unter *basis*.
fn fake(basis: &Path, relativ: &str) -> PathBuf {
    let pfad = basis.join(relativ);
    std::fs::create_dir_all(pfad.parent().expect("Ordner")).unwrap();
    std::fs::write(&pfad, b"").unwrap();
    pfad
}

/// Eine Umgebung, die nur den Suchpfad kennt – ohne Zuhause, ohne Programme.
fn nur_suchpfad(ordner: &Path) -> Umgebung {
    Umgebung {
        suchpfad: vec![ordner.to_path_buf()],
        ..Umgebung::default()
    }
}

#[test]
fn das_laufende_blender_nennt_sein_programm() {
    let ordner = tempfile::tempdir().unwrap();
    let programm = fake(ordner.path(), "Blender.app/Contents/MacOS/Blender");

    let attrappe = Attrappe::starten(Some(Verhalten::Antwort(json!({
        "status": "ok",
        "result": {"binary_path": programm.to_string_lossy()},
    }))));

    assert_eq!(
        finden::laufendes_blender(&attrappe.ziel()),
        Some(programm.clone())
    );

    // Über die Reihenfolge greift der zweite Weg.
    let fund = finden::finden(&Umgebung::default(), None, || {
        finden::laufendes_blender(&attrappe.ziel())
    })
    .expect("Fund");
    assert_eq!(fund.weg, Weg::Laufend);
    assert_eq!(fund.pfad, programm);

    // Gefragt wird nur nach dem Pfad, nicht nach beliebigem Code.
    let code = attrappe.letzter_code();
    assert!(code.contains("bpy.app.binary_path"), "{code}");
    assert_eq!(attrappe.letztes_strict_json(), Some(true));
}

/// Ein Pfad, den es nicht gibt, ist kein Fund.
#[test]
fn ein_binary_path_ohne_datei_zaehlt_nicht() {
    let attrappe = Attrappe::starten(Some(Verhalten::Antwort(json!({
        "status": "ok",
        "result": {"binary_path": "/gibt/es/nicht/blender"},
    }))));
    assert_eq!(finden::laufendes_blender(&attrappe.ziel()), None);
}

/// Ohne Add-on bleibt es bei einem Versuch und die Suche geht weiter.
#[test]
fn ohne_laufendes_blender_geht_die_suche_weiter() {
    let ordner = tempfile::tempdir().unwrap();
    let im_pfad = fake(ordner.path(), "bin/blender");
    let port = attrappe::toter_port();
    let ziel = quiver_blender::addon::Ziel {
        host: "127.0.0.1".to_string(),
        port,
    };
    let fund = finden::finden(&nur_suchpfad(&ordner.path().join("bin")), None, || {
        finden::laufendes_blender(&ziel)
    })
    .expect("über den PATH");
    assert_eq!(fund.weg, Weg::Suchpfad);
    assert_eq!(fund.pfad, im_pfad);
}

/// Ein schweigendes Add-on wird nach zwei Sekunden aufgegeben.
#[test]
fn ein_schweigendes_add_on_haelt_die_suche_nicht_auf() {
    let ordner = tempfile::tempdir().unwrap();
    let im_pfad = fake(ordner.path(), "bin/blender");
    let attrappe = Attrappe::starten(Some(Verhalten::Schweigen(Duration::from_secs(10))));

    let beginn = Instant::now();
    let fund = finden::finden(&nur_suchpfad(&ordner.path().join("bin")), None, || {
        finden::laufendes_blender(&attrappe.ziel())
    })
    .expect("über den PATH");
    let gedauert = beginn.elapsed();

    assert_eq!(fund.weg, Weg::Suchpfad);
    assert_eq!(fund.pfad, im_pfad);
    assert!(
        gedauert < Duration::from_secs(4),
        "die Frist von 2 s wurde nicht eingehalten: {gedauert:?}"
    );
}
