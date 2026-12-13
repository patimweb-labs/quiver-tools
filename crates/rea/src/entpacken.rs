// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Das eingebettete Archiv beim ersten Start entpacken (Aufgabe 20).
//!
//! Der Baum muss **echt auf der Platte** liegen: rea löst Katalogdateien,
//! Brücken-Skripte, Worker und `.node`-Dateien über `import.meta.url` auf, und
//! ein Kindprozess (`python`, ein Worker, `node-pty`) braucht Pfade, die es
//! öffnen kann. Deshalb entpackt dieses Modul das Archiv einmal nach
//! `<basis>/runtime/<version>-<summe>/` und startet rea von dort.
//!
//! Entpackt wird **nie halb**: erst in `<ziel>.tmp-…`, dann die Marke `.bereit`
//! schreiben, dann umbenennen. Ein abgebrochener Start hinterlässt einen
//! temporären Ordner, den der nächste Start wegwirft — und nie einen Baum, den
//! jemand für vollständig hält.

use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

/// Die Marke im Baum: erst danach gilt er als vollständig.
pub const MARKE: &str = ".bereit";

/// Fehler beim Entpacken.
#[derive(Debug, thiserror::Error)]
pub enum Fehler {
    #[error("das eingebettete Archiv ist leer — quiver-rea mit verteilung/rea-bauen.sh bauen")]
    KeinArchiv,
    #[error("Archiv defekt: {0}")]
    Archiv(#[from] io::Error),
    #[error("{0} ließ sich nicht anlegen: {1}")]
    Ordner(String, String),
    #[error("{ziel} ließ sich nicht anlegen: {grund}")]
    Umbenennen { ziel: String, grund: String },
    #[error("{datei} ließ sich nicht ausführbar machen: {grund}")]
    Rechte { datei: String, grund: String },
}

/// Den Baum bereitstellen und seinen Pfad zurückgeben.
///
/// Ist der Ordner schon da und trägt die Marke, passiert nichts — der zweite
/// Start ist damit sofort da.
pub fn bereitstellen(archiv: &[u8], ziel: &Path) -> Result<PathBuf, Fehler> {
    if ist_vollstaendig(ziel) {
        return Ok(ziel.to_path_buf());
    }
    if archiv.is_empty() {
        return Err(Fehler::KeinArchiv);
    }

    let eltern = ziel
        .parent()
        .ok_or_else(|| Fehler::Ordner(ziel.display().to_string(), "kein Elternordner".into()))?;
    fs::create_dir_all(eltern)
        .map_err(|fehler| Fehler::Ordner(eltern.display().to_string(), fehler.to_string()))?;

    // Reste früherer, abgebrochener Versuche wegwerfen.
    if let Ok(eintraege) = fs::read_dir(eltern) {
        let praefix = format!(
            "{}.tmp-",
            ziel.file_name().unwrap_or_default().to_string_lossy()
        );
        for eintrag in eintraege.flatten() {
            if eintrag.file_name().to_string_lossy().starts_with(&praefix) {
                let _ = fs::remove_dir_all(eintrag.path());
            }
        }
    }

    let vorlaeufig = eltern.join(format!(
        "{}.tmp-{}-{}",
        ziel.file_name().unwrap_or_default().to_string_lossy(),
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|dauer| dauer.as_millis())
            .unwrap_or_default()
    ));

    let ergebnis = entpacken_nach(archiv, &vorlaeufig);
    if let Err(fehler) = ergebnis {
        let _ = fs::remove_dir_all(&vorlaeufig);
        return Err(fehler);
    }

    // Die Marke liegt **im** Baum; sie entsteht vor dem Umbenennen, nie halb.
    let mut marke = File::create(vorlaeufig.join(MARKE)).map_err(Fehler::Archiv)?;
    marke
        .write_all(format!("{}\n", ziel.display()).as_bytes())
        .map_err(Fehler::Archiv)?;
    drop(marke);

    match fs::rename(&vorlaeufig, ziel) {
        Ok(()) => Ok(ziel.to_path_buf()),
        Err(_) if ist_vollstaendig(ziel) => {
            // Ein anderer Start war schneller (Windows: das Ziel existiert).
            let _ = fs::remove_dir_all(&vorlaeufig);
            Ok(ziel.to_path_buf())
        }
        Err(fehler) => {
            let _ = fs::remove_dir_all(&vorlaeufig);
            Err(Fehler::Umbenennen {
                ziel: ziel.display().to_string(),
                grund: fehler.to_string(),
            })
        }
    }
}

/// Ein Programm im Baum ausführbar halten (für den Eigentümer).
///
/// Der quiver-Client härtet seinen Datenordner bei jedem Werkzeugstart und
/// setzte dabei Dateien pauschal auf `0600` (mcp-quiver #97). Damit verlor die
/// Node-Laufzeit ihr x-Bit, und rea startete nie wieder. Diese Prüfung läuft
/// vor jedem Start und heilt einen solchen Baum, ohne dass der User den
/// Datenordner löschen muss. Gruppe und andere bleiben, wie sie sind; fehlt
/// das x-Bit, kommt nur `u+rwx` dazu. Ohne Modus-Bits (Windows) passiert nichts.
pub fn ausfuehrbar_halten(programm: &Path) -> Result<(), Fehler> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let rechte_fehler = |fehler: io::Error| Fehler::Rechte {
            datei: programm.display().to_string(),
            grund: fehler.to_string(),
        };
        let modus = fs::metadata(programm)
            .map_err(rechte_fehler)?
            .permissions()
            .mode();
        if modus & 0o100 == 0 {
            fs::set_permissions(programm, fs::Permissions::from_mode(modus | 0o700))
                .map_err(rechte_fehler)?;
        }
    }
    #[cfg(not(unix))]
    let _ = programm;
    Ok(())
}

/// Trägt der Ordner die Marke?
pub fn ist_vollstaendig(ziel: &Path) -> bool {
    ziel.join(MARKE).is_file()
}

/// xz entpacken und das tar auspacken.
fn entpacken_nach(archiv: &[u8], ziel: &Path) -> Result<(), Fehler> {
    fs::create_dir_all(ziel)
        .map_err(|fehler| Fehler::Ordner(ziel.display().to_string(), fehler.to_string()))?;

    let xz = lzma_rust2::XzReader::new(BufReader::new(archiv), false);
    // `tar` darf keine Pfade außerhalb des Ziels anlegen; `unpack` prüft das
    // selbst und verweigert `..` und absolute Namen.
    let mut tar = tar::Archive::new(xz);
    tar.set_overwrite(true);
    tar.set_preserve_permissions(true);
    tar.unpack(ziel).map_err(Fehler::Archiv)?;
    Ok(())
}

/// Das xz-Archiv aus einem Verzeichnis bauen — nur für Tests und Prüfungen.
///
/// `verteilung/rea-bauen.sh` packt über `build.rs`; dieses Gegenstück gibt es,
/// damit Tests ein kleines Archiv mit bekanntem Inhalt erzeugen können, ohne
/// 300 MB zu bewegen.
pub fn packen(quelle: &Path, senke: &mut impl Write) -> io::Result<()> {
    let mut tar = Vec::new();
    {
        let mut bauer = tar::Builder::new(&mut tar);
        for eintrag in fs::read_dir(quelle)? {
            let eintrag = eintrag?;
            let pfad = eintrag.path();
            let name = PathBuf::from(eintrag.file_name());
            if pfad.is_dir() {
                bauer.append_dir_all(&name, &pfad)?;
            } else {
                bauer.append_path_with_name(&pfad, &name)?;
            }
        }
        bauer.finish()?;
    }
    let mut xz =
        lzma_rust2::XzWriter::new(BufWriter::new(senke), lzma_rust2::XzOptions::with_preset(0))
            .map_err(io::Error::other)?;
    xz.write_all(&tar)?;
    xz.finish().map_err(io::Error::other)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn archiv_mit(dateien: &[(&str, &str)]) -> Vec<u8> {
        let quelle = tempfile::tempdir().unwrap();
        for (name, inhalt) in dateien {
            let pfad = quelle.path().join(name);
            if let Some(eltern) = pfad.parent() {
                fs::create_dir_all(eltern).unwrap();
            }
            fs::write(&pfad, inhalt).unwrap();
        }
        let mut bytes = Vec::new();
        packen(quelle.path(), &mut bytes).unwrap();
        bytes
    }

    #[test]
    fn entpackt_und_setzt_die_marke() {
        let ziel = tempfile::tempdir().unwrap();
        let ort = ziel.path().join("runtime/1-abc");
        let bytes = archiv_mit(&[
            ("node", "binär"),
            ("rea/node_modules/rea-agents/package.json", "{}"),
        ]);

        let pfad = bereitstellen(&bytes, &ort).unwrap();
        assert_eq!(pfad, ort);
        assert!(ist_vollstaendig(&ort));
        assert_eq!(fs::read_to_string(ort.join("node")).unwrap(), "binär");
        assert!(ort
            .join("rea/node_modules/rea-agents/package.json")
            .is_file());
        // Nichts Halbes bleibt liegen.
        let reste: Vec<_> = fs::read_dir(ziel.path().join("runtime"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|name| name.contains(".tmp-"))
            .collect();
        assert!(reste.is_empty(), "temporäre Ordner: {reste:?}");
    }

    #[test]
    fn der_zweite_start_entpackt_nicht_noch_einmal() {
        let ziel = tempfile::tempdir().unwrap();
        let ort = ziel.path().join("runtime/1-abc");
        let bytes = archiv_mit(&[("node", "alt")]);
        bereitstellen(&bytes, &ort).unwrap();

        // Ein anderes Archiv darf den fertigen Baum nicht anfassen.
        let neu = archiv_mit(&[("node", "neu")]);
        bereitstellen(&neu, &ort).unwrap();
        assert_eq!(fs::read_to_string(ort.join("node")).unwrap(), "alt");
    }

    #[test]
    fn ein_leeres_archiv_wird_gemeldet() {
        let ziel = tempfile::tempdir().unwrap();
        let fehler = bereitstellen(&[], &ziel.path().join("runtime/1-abc"));
        assert!(matches!(fehler, Err(Fehler::KeinArchiv)));
        assert!(!ziel.path().join("runtime").exists());
    }

    #[test]
    fn ein_defektes_archiv_laesst_nichts_liegen() {
        let ziel = tempfile::tempdir().unwrap();
        let mut kaputt = archiv_mit(&[("node", "binär")]);
        let mitte = kaputt.len() / 2;
        kaputt.truncate(mitte);

        let ort = ziel.path().join("runtime/1-abc");
        assert!(bereitstellen(&kaputt, &ort).is_err());
        assert!(!ort.exists());
        let reste: Vec<_> = fs::read_dir(ziel.path().join("runtime"))
            .map(|eintraege| {
                eintraege
                    .flatten()
                    .map(|e| e.file_name().to_string_lossy().to_string())
                    .collect()
            })
            .unwrap_or_default();
        assert!(reste.is_empty(), "liegengeblieben: {reste:?}");
    }

    #[test]
    fn reste_eines_abgebrochenen_starts_werden_weggeraeumt() {
        let ziel = tempfile::tempdir().unwrap();
        let runtime = ziel.path().join("runtime");
        let alt = runtime.join("1-abc.tmp-999-1");
        fs::create_dir_all(alt.join("node_modules")).unwrap();

        let ort = runtime.join("1-abc");
        bereitstellen(&archiv_mit(&[("node", "binär")]), &ort).unwrap();
        assert!(!alt.exists());
        assert!(ist_vollstaendig(&ort));
    }

    /// mcp-quiver #97: Der Client setzte `data/**` auf `0600`; der nächste
    /// Start muss `node` wieder ausführbar machen, ohne neu zu entpacken.
    #[cfg(unix)]
    #[test]
    fn ein_entzogenes_x_bit_wird_beim_naechsten_start_geheilt() {
        use std::os::unix::fs::PermissionsExt;
        let modus = |pfad: &Path| fs::metadata(pfad).unwrap().permissions().mode() & 0o777;

        let ziel = tempfile::tempdir().unwrap();
        let ort = ziel.path().join("runtime/1-abc");
        bereitstellen(&archiv_mit(&[("node", "binär")]), &ort).unwrap();
        let node = ort.join("node");
        fs::set_permissions(&node, fs::Permissions::from_mode(0o600)).unwrap();

        ausfuehrbar_halten(&node).unwrap();
        assert_eq!(modus(&node), 0o700);
        assert_eq!(fs::read_to_string(&node).unwrap(), "binär");

        // Ist das x-Bit da, bleibt alles, wie es ist.
        fs::set_permissions(&node, fs::Permissions::from_mode(0o755)).unwrap();
        ausfuehrbar_halten(&node).unwrap();
        assert_eq!(modus(&node), 0o755);
    }

    #[test]
    fn ein_fehlendes_programm_wird_gemeldet() {
        let ziel = tempfile::tempdir().unwrap();
        let ergebnis = ausfuehrbar_halten(&ziel.path().join("node"));
        if cfg!(unix) {
            assert!(matches!(ergebnis, Err(Fehler::Rechte { .. })));
        } else {
            assert!(ergebnis.is_ok());
        }
    }
}
