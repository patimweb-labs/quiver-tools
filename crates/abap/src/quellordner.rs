// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Quelltext aus einer Datei im Arbeitsordner (Paket C, Punkt B4).
//!
//! Ein langer Quelltext über ein Werkzeug-Argument ist fehleranfällig: ein
//! Zeichen zu viel, und die Quelle ist eine andere. Darum dürfen `abap_write`
//! und `abap_syntax_check` statt `source` eine Datei nennen (`sourceFile`).
//!
//! Erlaubt ist **nur** eine Datei innerhalb des Arbeitsordners, den der User im
//! quiver-Fenster einträgt (Feld `source_folder`, Art „Ordner“). Geprüft wird
//! vor dem Lesen:
//!
//! - **Kein Ordner eingetragen** → klare Meldung, kein Lesen.
//! - **Kein `..` und kein `.`** in einem Abschnitt des Pfads; ein relativer Pfad
//!   beginnt im Ordner, ein absoluter darf nur innerhalb liegen.
//! - **Symlinks werden aufgelöst** ([`std::fs::canonicalize`]); der aufgelöste
//!   Pfad muss unter dem aufgelösten Ordner liegen. Damit führt auch ein
//!   Symlink nach draußen nirgendwohin.
//! - **Höchstens 2 MB** (dieselbe Grenze wie für `source`), **UTF-8** Pflicht.
//!
//! Die Zeilenenden werden wie bei `source` normalisiert; der Schutz gegen eine
//! zu kurze Quelle (`allow_shrink`) gilt unverändert.

use std::path::{Path, PathBuf};

/// Größengrenze einer Datei: dieselbe wie für `source` (2 MB).
pub const MAX_BYTES: u64 = crate::schreiben::MAX_QUELLE as u64;

/// Ein Arbeitsordner für Quelltextdateien.
#[derive(Debug, Clone)]
pub struct Quellordner {
    wurzel: PathBuf,
}

impl Quellordner {
    /// Der Ordner aus dem quiver-Fenster; `None` oder leer heißt: keiner.
    ///
    /// `~` am Anfang wird auf das Benutzerverzeichnis aufgelöst (`HOME` gilt
    /// auf jeder Plattform, es braucht kein `cfg`).
    pub fn neu(ordner: Option<&str>) -> Result<Quellordner, QuellordnerFehler> {
        let ordner = ordner.map(str::trim).unwrap_or_default();
        if ordner.is_empty() {
            return Err(QuellordnerFehler::NichtEingetragen);
        }
        let pfad = aufloesen(ordner);
        let wurzel = std::fs::canonicalize(&pfad).map_err(|fehler| QuellordnerFehler::Ordner {
            pfad: pfad.display().to_string(),
            grund: fehler.to_string(),
        })?;
        if !wurzel.is_dir() {
            return Err(QuellordnerFehler::Ordner {
                pfad: wurzel.display().to_string(),
                grund: "das ist kein Ordner".to_string(),
            });
        }
        Ok(Quellordner { wurzel })
    }

    /// Der Ordner, wie er auf der Platte heißt (aufgelöst).
    pub fn wurzel(&self) -> &Path {
        &self.wurzel
    }

    /// Eine Datei lesen – UTF-8, höchstens [`MAX_BYTES`], nur aus dem Ordner.
    ///
    /// Die Zeilenenden kommen normalisiert zurück (genau ein `\r\n` je Zeile),
    /// so wie `source` sie bekommt.
    pub fn lesen(&self, pfad: &str) -> Result<String, QuellordnerFehler> {
        let pfad = pfad.trim();
        if pfad.is_empty() {
            return Err(QuellordnerFehler::Pfad(
                "`sourceFile` darf nicht leer sein.".to_string(),
            ));
        }
        if pfad.chars().any(|zeichen| zeichen.is_control()) {
            return Err(QuellordnerFehler::Pfad(
                "`sourceFile` enthält ein Steuerzeichen.".to_string(),
            ));
        }
        // `..` und `.` in einem Abschnitt – auf jeder Plattform geprüft, weil
        // beide Schrägstriche als Trenner vorkommen können.
        for teil in pfad.split(['/', '\\']) {
            if teil == ".." || teil == "." {
                return Err(QuellordnerFehler::Ausbruch(pfad.to_string()));
            }
        }

        let roh = if Path::new(pfad).is_absolute() {
            PathBuf::from(pfad)
        } else {
            self.wurzel.join(pfad)
        };
        // Symlinks auflösen: erst danach lässt sich sagen, wo die Datei liegt.
        let echt = std::fs::canonicalize(&roh).map_err(|fehler| QuellordnerFehler::Datei {
            pfad: pfad.to_string(),
            grund: fehler.to_string(),
        })?;
        if !echt.starts_with(&self.wurzel) {
            return Err(QuellordnerFehler::Ausbruch(pfad.to_string()));
        }
        let daten = std::fs::metadata(&echt).map_err(|fehler| QuellordnerFehler::Datei {
            pfad: pfad.to_string(),
            grund: fehler.to_string(),
        })?;
        if !daten.is_file() {
            return Err(QuellordnerFehler::Datei {
                pfad: pfad.to_string(),
                grund: "das ist keine Datei".to_string(),
            });
        }
        if daten.len() > MAX_BYTES {
            return Err(QuellordnerFehler::ZuGross {
                pfad: pfad.to_string(),
                max_mb: MAX_BYTES / (1024 * 1024),
            });
        }

        let bytes = std::fs::read(&echt).map_err(|fehler| QuellordnerFehler::Datei {
            pfad: pfad.to_string(),
            grund: fehler.to_string(),
        })?;
        // Zwischen `metadata` und `read` kann die Datei wachsen – die Grenze
        // gilt für das, was wirklich gelesen wurde.
        if bytes.len() as u64 > MAX_BYTES {
            return Err(QuellordnerFehler::ZuGross {
                pfad: pfad.to_string(),
                max_mb: MAX_BYTES / (1024 * 1024),
            });
        }
        let inhalt = String::from_utf8(bytes).map_err(|_| QuellordnerFehler::KeinUtf8 {
            pfad: pfad.to_string(),
        })?;
        // Eine Byte-Order-Mark am Anfang gehört nicht zum Quelltext.
        let inhalt = inhalt.strip_prefix('\u{feff}').unwrap_or(&inhalt);
        Ok(crate::teile::zeilenenden(inhalt))
    }
}

/// Was beim Lesen einer Quelltextdatei schiefgeht.
///
/// Kein Text nennt einen Inhalt – nur den Pfad und den Grund.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum QuellordnerFehler {
    #[error(
        "Es ist kein Arbeitsordner für Quelltextdateien eingetragen – bitte im quiver-Fenster \
         unter Tools → ABAP → Systeme das Feld „Arbeitsordner für Quelltextdateien“ füllen. Ohne \
         diesen Ordner wird `sourceFile` nicht gelesen; der Quelltext geht dann über `source`."
    )]
    NichtEingetragen,
    #[error("Der Arbeitsordner „{pfad}“ lässt sich nicht öffnen: {grund}")]
    Ordner { pfad: String, grund: String },
    #[error("{0}")]
    Pfad(String),
    #[error("„{0}“ liegt außerhalb des Arbeitsordners – dort wird nicht gelesen.")]
    Ausbruch(String),
    #[error("„{pfad}“ ist größer als {max_mb} MB – bitte die Quelle teilen oder über `source` schicken.")]
    ZuGross { pfad: String, max_mb: u64 },
    #[error("„{pfad}“ ist kein UTF-8 – bitte die Datei als UTF-8 speichern.")]
    KeinUtf8 { pfad: String },
    #[error("„{pfad}“ lässt sich nicht lesen: {grund}")]
    Datei { pfad: String, grund: String },
}

/// `~` am Anfang auf `HOME` auflösen.
fn aufloesen(ordner: &str) -> PathBuf {
    match (ordner.strip_prefix("~/"), std::env::var_os("HOME")) {
        (Some(rest), Some(zuhause)) if !rest.is_empty() => PathBuf::from(zuhause).join(rest),
        _ => PathBuf::from(ordner),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// Ein eigener Ordner je Test, ohne zusätzliche Abhängigkeit.
    struct Ordner(PathBuf);

    impl Ordner {
        fn neu() -> Ordner {
            static ZAEHLER: AtomicUsize = AtomicUsize::new(0);
            let pfad = std::env::temp_dir().join(format!(
                "quiver-abap-quellordner-{}-{}",
                std::process::id(),
                ZAEHLER.fetch_add(1, Ordering::SeqCst)
            ));
            std::fs::create_dir_all(&pfad).unwrap();
            Ordner(pfad)
        }

        fn pfad(&self) -> &Path {
            &self.0
        }

        fn schreibe(&self, name: &str, inhalt: &[u8]) -> PathBuf {
            let ziel = self.0.join(name);
            if let Some(eltern) = ziel.parent() {
                std::fs::create_dir_all(eltern).unwrap();
            }
            std::fs::write(&ziel, inhalt).unwrap();
            ziel
        }
    }

    impl Drop for Ordner {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn eine_datei_im_ordner_wird_gelesen_und_normalisiert() {
        let ordner = Ordner::neu();
        ordner.schreibe("src/zcl_demo.clas.abap", b"CLASS zcl_demo.\r\nENDCLASS.\n");
        let quelle = quelle_fuer(&ordner)
            .lesen("src/zcl_demo.clas.abap")
            .unwrap();
        assert_eq!(quelle, "CLASS zcl_demo.\r\nENDCLASS.\r\n");

        // Ein absoluter Pfad in den Ordner ist erlaubt.
        let absolut = ordner.pfad().join("src/zcl_demo.clas.abap");
        assert_eq!(
            quelle_fuer(&ordner)
                .lesen(absolut.to_str().unwrap())
                .unwrap(),
            quelle
        );

        // Eine Byte-Order-Mark gehört nicht zum Quelltext.
        ordner.schreibe("bom.abap", "\u{feff}REPORT z.\r\n".as_bytes());
        assert_eq!(
            quelle_fuer(&ordner).lesen("bom.abap").unwrap(),
            "REPORT z.\r\n"
        );
    }

    /// Der Arbeitsordner des Testfalls.
    fn quelle_fuer(ordner: &Ordner) -> Quellordner {
        Quellordner::neu(Some(ordner.pfad().to_str().unwrap())).unwrap()
    }

    #[test]
    fn ohne_ordner_wird_nichts_gelesen() {
        for wert in [None, Some(""), Some("   ")] {
            assert_eq!(
                Quellordner::neu(wert).unwrap_err(),
                QuellordnerFehler::NichtEingetragen
            );
        }
        // Ein Ordner, den es nicht gibt, wird gemeldet – nicht angelegt.
        let fehlt = std::env::temp_dir().join("quiver-abap-gibt-es-nicht-4711");
        let fehler = Quellordner::neu(Some(fehlt.to_str().unwrap())).unwrap_err();
        assert!(
            matches!(fehler, QuellordnerFehler::Ordner { .. }),
            "{fehler:?}"
        );
    }

    #[test]
    fn ein_pfad_nach_aussen_wird_abgelehnt() {
        let ordner = Ordner::neu();
        ordner.schreibe("gut.abap", b"REPORT z.\r\n");
        let quelle = quelle_fuer(&ordner);
        for falsch in [
            "",
            "  ",
            "../raus.abap",
            "src/../../raus.abap",
            "./gut.abap",
            "a\0b.abap",
            "a\r\nb.abap",
            "gibtsnicht.abap",
            "src",
        ] {
            assert!(quelle.lesen(falsch).is_err(), "{falsch:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn ein_symlink_nach_draussen_wird_abgelehnt() {
        use std::os::unix::fs::symlink;
        let aussen = Ordner::neu();
        aussen.schreibe("geheim.abap", b"REPORT geheim.\r\n");
        let innen = Ordner::neu();
        symlink(
            aussen.pfad().join("geheim.abap"),
            innen.pfad().join("verweis.abap"),
        )
        .unwrap();
        symlink(aussen.pfad(), innen.pfad().join("verzeichnis")).unwrap();

        let quelle = quelle_fuer(&innen);
        let fehler = quelle.lesen("verweis.abap").unwrap_err();
        assert!(
            matches!(fehler, QuellordnerFehler::Ausbruch(_)),
            "{fehler:?}"
        );
        let fehler = quelle.lesen("verzeichnis/geheim.abap").unwrap_err();
        assert!(
            matches!(fehler, QuellordnerFehler::Ausbruch(_)),
            "{fehler:?}"
        );
        // Auch absolut genannt bleibt es draußen.
        let fehler = quelle
            .lesen(aussen.pfad().join("geheim.abap").to_str().unwrap())
            .unwrap_err();
        assert!(
            matches!(fehler, QuellordnerFehler::Ausbruch(_)),
            "{fehler:?}"
        );
    }

    #[test]
    fn eine_zu_grosse_datei_und_kein_utf8_werden_abgelehnt() {
        let ordner = Ordner::neu();
        let riesig = vec![b'a'; (MAX_BYTES + 1) as usize];
        ordner.schreibe("riesig.abap", &riesig);
        let quelle = quelle_fuer(&ordner);
        let fehler = quelle.lesen("riesig.abap").unwrap_err();
        assert!(
            matches!(fehler, QuellordnerFehler::ZuGross { .. }),
            "{fehler:?}"
        );

        // Genau an der Grenze ist erlaubt.
        let grenze = vec![b'a'; MAX_BYTES as usize];
        ordner.schreibe("grenze.abap", &grenze);
        assert_eq!(
            quelle.lesen("grenze.abap").unwrap().len(),
            MAX_BYTES as usize
        );

        // Latin-1 ist kein UTF-8.
        ordner.schreibe("latin1.abap", b"REPORT z. \" Gr\xfc\xdfe\r\n");
        let fehler = quelle.lesen("latin1.abap").unwrap_err();
        assert!(
            matches!(fehler, QuellordnerFehler::KeinUtf8 { .. }),
            "{fehler:?}"
        );
    }
}
