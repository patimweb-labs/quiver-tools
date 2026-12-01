// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! ZIP und tar.gz auspacken (Aufgabe 21).
//!
//! Ghidra kommt als ZIP (rund 543 MB, tausende Dateien), das JDK als tar.gz
//! bzw. unter Windows als ZIP. Beide Auspacker halten die Rechte fest: das JDK
//! bringt ausführbare Programme mit, und ohne Ausführungsrecht startet `java`
//! nicht.
//!
//! Reine Rust-Bibliotheken (`zip`, `tar`, `flate2`) — keine C-Abhängigkeit,
//! damit der Bau auf allen fünf Zielen gleich aussieht.

use std::fs::{self, File};
use std::io::{self, BufReader};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// ZIP auspacken.
pub fn zip_auspacken(archiv: &Path, ziel: &Path, abbruch: &AtomicBool) -> Result<(), String> {
    fs::create_dir_all(ziel).map_err(|fehler| format!("{}: {fehler}", ziel.display()))?;
    let datei = File::open(archiv).map_err(|fehler| format!("{}: {fehler}", archiv.display()))?;
    let mut zip = zip::ZipArchive::new(BufReader::new(datei))
        .map_err(|fehler| format!("{} ist kein lesbares ZIP: {fehler}", archiv.display()))?;

    for nummer in 0..zip.len() {
        if abbruch.load(Ordering::Relaxed) {
            return Err("entpacken abgebrochen".to_string());
        }
        let mut eintrag = zip
            .by_index(nummer)
            .map_err(|fehler| format!("Eintrag {nummer}: {fehler}"))?;
        // `enclosed_name` weist absolute Pfade und `..` ab.
        let Some(relativ) = eintrag.enclosed_name() else {
            return Err(format!(
                "{} enthält einen unsicheren Pfad: {}",
                archiv.display(),
                eintrag.name()
            ));
        };
        let pfad = ziel.join(&relativ);

        if eintrag.is_dir() {
            fs::create_dir_all(&pfad).map_err(|fehler| format!("{}: {fehler}", pfad.display()))?;
            continue;
        }
        if let Some(eltern) = pfad.parent() {
            fs::create_dir_all(eltern)
                .map_err(|fehler| format!("{}: {fehler}", eltern.display()))?;
        }

        let mut senke =
            File::create(&pfad).map_err(|fehler| format!("{}: {fehler}", pfad.display()))?;
        io::copy(&mut eintrag, &mut senke)
            .map_err(|fehler| format!("{}: {fehler}", pfad.display()))?;
        drop(senke);

        setze_rechte(&pfad, eintrag.unix_mode());
    }
    Ok(())
}

/// tar.gz auspacken.
pub fn tar_gz_auspacken(archiv: &Path, ziel: &Path) -> Result<(), String> {
    fs::create_dir_all(ziel).map_err(|fehler| format!("{}: {fehler}", ziel.display()))?;
    let datei = File::open(archiv).map_err(|fehler| format!("{}: {fehler}", archiv.display()))?;
    let entpacker = flate2::read::GzDecoder::new(BufReader::new(datei));
    let mut tar = tar::Archive::new(entpacker);
    tar.set_preserve_permissions(true);
    tar.unpack(ziel)
        .map_err(|fehler| format!("{} auspacken: {fehler}", archiv.display()))?;
    Ok(())
}

/// Rechte aus einem ZIP-Eintrag übernehmen (POSIX-Bits).
fn setze_rechte(pfad: &Path, modus: Option<u32>) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let Some(modus) = modus else { return };
        // Nur die unteren neun Bits: Typ-Bits gehören nicht in die Rechte.
        let rechte = fs::Permissions::from_mode(modus & 0o777);
        let _ = fs::set_permissions(pfad, rechte);
    }
    #[cfg(not(unix))]
    {
        let _ = (pfad, modus);
    }
}

/// Der Wurzelordner eines Archivs, das nur einen Ordner enthält.
pub fn ein_ordner(ordner: &Path) -> PathBuf {
    let mut eintraege = fs::read_dir(ordner)
        .map(|eintraege| {
            eintraege
                .flatten()
                .map(|eintrag| eintrag.path())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    if eintraege.len() == 1 && eintraege[0].is_dir() {
        eintraege.remove(0)
    } else {
        ordner.to_path_buf()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::sync::atomic::AtomicBool;

    fn zip_bauen(pfad: &Path, dateien: &[(&str, &str, u32)]) {
        let mut zip = zip::ZipWriter::new(File::create(pfad).unwrap());
        for (name, inhalt, rechte) in dateien {
            let optionen = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated)
                .unix_permissions(*rechte);
            zip.start_file(*name, optionen).unwrap();
            zip.write_all(inhalt.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    fn tar_gz_bauen(pfad: &Path, ordner: &str, dateien: &[(&str, &str)]) {
        let datei = File::create(pfad).unwrap();
        let gz = flate2::write::GzEncoder::new(datei, flate2::Compression::fast());
        let mut tar = tar::Builder::new(gz);
        for (name, inhalt) in dateien {
            let mut kopf = tar::Header::new_gnu();
            kopf.set_size(inhalt.len() as u64);
            kopf.set_mode(0o644);
            kopf.set_cksum();
            tar.append_data(&mut kopf, format!("{ordner}/{name}"), inhalt.as_bytes())
                .unwrap();
        }
        tar.into_inner().unwrap().finish().unwrap();
    }

    #[test]
    fn zip_auspacken_haelt_die_rechte() {
        let ziel = tempfile::tempdir().unwrap();
        let archiv = ziel.path().join("a.zip");
        zip_bauen(&archiv, &[("bin/java", "programm", 0o755)]);

        let raus = ziel.path().join("raus");
        let abbruch = AtomicBool::new(false);
        zip_auspacken(&archiv, &raus, &abbruch).unwrap();

        let java = raus.join("bin/java");
        assert_eq!(fs::read_to_string(&java).unwrap(), "programm");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let rechte = fs::metadata(&java).unwrap().permissions().mode();
            assert_eq!(rechte & 0o777, 0o755);
        }
    }

    #[test]
    fn ein_unsicherer_pfad_wird_abgewiesen() {
        let ziel = tempfile::tempdir().unwrap();
        let archiv = ziel.path().join("boese.zip");
        zip_bauen(&archiv, &[("../ausserhalb", "nein", 0o644)]);
        let raus = ziel.path().join("raus");
        let abbruch = AtomicBool::new(false);
        assert!(zip_auspacken(&archiv, &raus, &abbruch).is_err());
    }

    #[test]
    fn tar_gz_auspacken_findet_den_wurzelordner() {
        let ziel = tempfile::tempdir().unwrap();
        let archiv = ziel.path().join("jdk.tar.gz");
        tar_gz_bauen(
            &archiv,
            "jdk-21.0.13+9",
            &[
                ("bin/java", "programm"),
                ("release", "JAVA_VERSION=21.0.13"),
            ],
        );
        let raus = ziel.path().join("raus");
        tar_gz_auspacken(&archiv, &raus).unwrap();
        let wurzel = ein_ordner(&raus);
        assert_eq!(wurzel.file_name().unwrap(), "jdk-21.0.13+9");
        assert!(wurzel.join("bin/java").is_file());
    }

    #[test]
    fn ein_abbruch_haelt_das_auspacken_an() {
        let ziel = tempfile::tempdir().unwrap();
        let archiv = ziel.path().join("a.zip");
        zip_bauen(&archiv, &[("a", "1", 0o644), ("b", "2", 0o644)]);
        let raus = ziel.path().join("raus");
        let abbruch = AtomicBool::new(true);
        assert!(zip_auspacken(&archiv, &raus, &abbruch).is_err());
    }
}
