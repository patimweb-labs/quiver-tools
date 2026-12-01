// SPDX-License-Identifier: GPL-3.0-or-later
//
// Portierung von Blender Lab `blender_mcp` (Blender Authors), GPL-3.0-or-later.

//! Packt die mitgelieferte RST-Dokumentation (`data/api`, `data/manual`) in
//! **eine** gzip-Datei, die das Programm einbettet (ADR 0015).
//!
//! Warum beim Bauen und nicht als fertige Datei im Repo: die RST-Dateien
//! bleiben lesbar und nachvollziehbar, und die Packstufe lässt sich ändern,
//! ohne eine Binärdatei zu ersetzen. 16 MB Text werden zu rund 3,5 MB.
//!
//! Aufbau vor dem Packen, je Datei:
//!
//! ```text
//! u32 (LE) Länge des Pfads, Pfad als UTF-8 mit `/` als Trenner
//! u32 (LE) Länge des Inhalts, Inhalt als UTF-8
//! ```
//!
//! Die Reihenfolge ist die von `os.walk` in der Vorlage: erst die Dateien
//! eines Ordners (sortiert), dann seine Unterordner (sortiert, rekursiv). Sie
//! entscheidet bei gleichem Punktestand über die Reihenfolge der Treffer und
//! muss darum stabil bleiben.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use flate2::write::GzEncoder;
use flate2::Compression;

/// Die Ordner unter `data/`, die ins Programm wandern.
const QUELLEN: [&str; 2] = ["api", "manual"];

fn main() {
    for quelle in QUELLEN {
        println!("cargo:rerun-if-changed=data/{quelle}");
    }

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("data");
    let mut eintraege: Vec<(String, Vec<u8>)> = Vec::new();
    for quelle in QUELLEN {
        sammle(&data, &data.join(quelle), &mut eintraege);
    }

    let mut roh: Vec<u8> = Vec::new();
    for (pfad, inhalt) in &eintraege {
        roh.extend_from_slice(&(pfad.len() as u32).to_le_bytes());
        roh.extend_from_slice(pfad.as_bytes());
        roh.extend_from_slice(&(inhalt.len() as u32).to_le_bytes());
        roh.extend_from_slice(inhalt);
    }

    // Ohne Zeitstempel im Kopf, damit derselbe Eingang dieselbe Datei ergibt.
    let mut packer = GzEncoder::new(Vec::new(), Compression::best());
    packer.write_all(&roh).expect("Packen der Doku");
    let gepackt = packer.finish().expect("Packen der Doku");

    let ziel = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR")).join("doku.gz");
    fs::write(&ziel, &gepackt).expect("Schreiben der gepackten Doku");
}

/// Ein Ordner: erst die Dateien, dann die Unterordner – wie `os.walk`.
fn sammle(wurzel: &Path, ordner: &Path, ziel: &mut Vec<(String, Vec<u8>)>) {
    let Ok(eintraege) = fs::read_dir(ordner) else {
        return;
    };
    let mut dateien: Vec<PathBuf> = Vec::new();
    let mut unterordner: Vec<PathBuf> = Vec::new();
    for eintrag in eintraege.flatten() {
        let pfad = eintrag.path();
        if pfad.is_dir() {
            unterordner.push(pfad);
        } else if pfad.is_file() {
            dateien.push(pfad);
        }
    }
    dateien.sort();
    unterordner.sort();

    for datei in dateien {
        let Ok(relativ) = datei.strip_prefix(wurzel) else {
            continue;
        };
        let name = relativ.to_string_lossy().replace('\\', "/");
        // Kaputte UTF-8-Dateien bekommen das Ersatzzeichen – wie die Vorlage,
        // die mit `errors="replace"` liest.
        let inhalt = fs::read(&datei).unwrap_or_default();
        let text = String::from_utf8_lossy(&inhalt).into_owned();
        ziel.push((name, text.into_bytes()));
    }
    for unter in unterordner {
        sammle(wurzel, &unter, ziel);
    }
}
