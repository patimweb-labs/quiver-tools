// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Baut das eingebettete Archiv aus `rea/nutzlast/` (Aufgabe 20).
//!
//! `verteilung/rea-bauen.sh` legt die Nutzlast ab: das Node-Binary für dieses
//! Ziel, `node_modules` von rea und die Lizenzdateien. Dieses Skript packt sie
//! zu **einem** tar und komprimiert es mit xz; das Ergebnis wandert per
//! `include_bytes!` in das Programm.
//!
//! Liegt keine Nutzlast da — der Normalfall bei `cargo test` und bei jedem Bau
//! ohne rea —, entsteht ein leeres Archiv. Das Programm baut dann trotzdem, und
//! `quiver-rea` sagt beim Start, dass es mit `verteilung/rea-bauen.sh` gebaut
//! werden muss. So bleibt `cargo test --workspace` ohne Netz und ohne 300 MB
//! Nutzlast grün.
//!
//! Warum xz und nicht gzip: bei gleichem Inhalt 39 MB statt 76 MB; der Entpacker
//! (`lzma-rust2`) ist reines Rust. Die Alternativen stehen in
//! `docs/adr/0016-rea.md`.

use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use sha2::{Digest, Sha256};

/// Preset für xz. 6 ist die Voreinstellung von `xz`; 9 spart rund 2 MB, kostet
/// aber je Bau etliche Minuten mehr.
const PRESET: u32 = 6;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let wurzel = manifest
        .parent()
        .and_then(Path::parent)
        .expect("crates/rea liegt im Workspace")
        .to_path_buf();

    let quellig = wurzel.join("rea");
    let nutzlast = quellig.join("nutzlast");
    let stempel = nutzlast.join(".stempel");
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let archiv = out.join("archiv.xz");

    println!("cargo:rerun-if-changed={}", stempel.display());
    if !stempel.exists() {
        // Ohne Stempel gibt es keine Nutzlast; taucht das Verzeichnis später auf,
        // soll Cargo neu bauen.
        println!("cargo:rerun-if-changed={}", nutzlast.display());
    }

    let rea_version = rea_version(&quellig);
    let node_version = node_version(&quellig);

    let (summe, bytes, gepackt) = if stempel.exists() && nutzlast_vollstaendig(&nutzlast) {
        packen(&nutzlast, &archiv).unwrap_or_else(|fehler| panic!("Archiv bauen: {fehler}"))
    } else {
        File::create(&archiv).expect("leeres Archiv anlegen");
        (String::from("keins"), 0u64, false)
    };

    println!("cargo:rustc-env=QUIVER_REA_ARCHIV={}", archiv.display());
    println!(
        "cargo:rustc-env=QUIVER_REA_NUTZLAST={}",
        if gepackt { "1" } else { "0" }
    );
    println!("cargo:rustc-env=QUIVER_REA_SUMME={summe}");
    println!("cargo:rustc-env=QUIVER_REA_BYTES={bytes}");
    println!("cargo:rustc-env=QUIVER_REA_VERSION={rea_version}");
    println!("cargo:rustc-env=QUIVER_REA_NODE={node_version}");
    println!(
        "cargo:rerun-if-changed={}",
        quellig.join("node.lock.json").display()
    );
    println!(
        "cargo:rerun-if-changed={}",
        quellig.join("ghidra.lock.json").display()
    );
}

/// Die Nutzlast ist nur vollständig, wenn Node und rea beide da sind.
fn nutzlast_vollstaendig(nutzlast: &Path) -> bool {
    let node = if cfg!(windows) { "node.exe" } else { "node" };
    nutzlast.join(node).is_file()
        && nutzlast
            .join("rea/node_modules/rea-agents/package.json")
            .is_file()
}

/// `rea-agents`-Version aus `rea/package.json` — die eine Stelle dafür.
fn rea_version(quellig: &Path) -> String {
    let text = fs::read_to_string(quellig.join("package.json")).unwrap_or_default();
    let wert: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
    wert.pointer("/dependencies/rea-agents")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("0.0.0")
        .to_string()
}

/// Node-Version aus `rea/node.lock.json`.
fn node_version(quellig: &Path) -> String {
    let text = fs::read_to_string(quellig.join("node.lock.json")).unwrap_or_default();
    let wert: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
    wert.get("version")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("0.0.0")
        .to_string()
}

/// Verzeichnis als tar packen und mit xz komprimieren; liefert Summe und Größe
/// des fertigen Archivs.
fn packen(nutzlast: &Path, archiv: &Path) -> std::io::Result<(String, u64, bool)> {
    let roh = archiv.with_extension("tar");

    {
        let datei = File::create(&roh)?;
        let mut tar = tar::Builder::new(BufWriter::new(datei));
        // `follow_symlinks(false)` wäre falsch: `node_modules/.bin` enthält
        // Verweise, und die gehören in den Baum. Die Nutzlast hat keine.
        for eintrag in fs::read_dir(nutzlast)? {
            let eintrag = eintrag?;
            let name = eintrag.file_name();
            if name == ".stempel" {
                continue;
            }
            let pfad = eintrag.path();
            let ziel = PathBuf::from(&name);
            if pfad.is_dir() {
                tar.append_dir_all(&ziel, &pfad)?;
            } else {
                tar.append_path_with_name(&pfad, &ziel)?;
            }
        }
        let mut datei = tar.into_inner()?;
        datei.flush()?;
    }

    let mut summe = Sha256::new();
    {
        let mut quelle = BufReader::new(File::open(&roh)?);
        let ziel = BufWriter::new(File::create(archiv)?);
        let mut xz = lzma_rust2::XzWriter::new(ziel, lzma_rust2::XzOptions::with_preset(PRESET))
            .map_err(std::io::Error::other)?;
        let mut puffer = vec![0u8; 1 << 20];
        loop {
            let gelesen = quelle.read(&mut puffer)?;
            if gelesen == 0 {
                break;
            }
            summe.update(&puffer[..gelesen]);
            xz.write_all(&puffer[..gelesen])?;
        }
        xz.finish().map_err(std::io::Error::other)?;
    }
    fs::remove_file(&roh)?;

    let bytes = fs::metadata(archiv)?.len();
    let summe = summe
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    println!("cargo:warning=rea-Nutzlast gepackt: {bytes} Bytes");
    let _ = SystemTime::now();
    Ok((summe, bytes, true))
}
