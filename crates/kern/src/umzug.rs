// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Umbenannte Dateien und Ordner im Datenordner.
//!
//! Die Namen auf der Platte sind englisch (`vault.json`, `vault.lock`, `keys/`,
//! `routine-locked.json`, `last-page.txt`). Eine bestehende Installation hat
//! die deutschen Namen; beim Start wird umbenannt – **nie** kopiert und **nie**
//! gelöscht, solange nicht feststeht, dass am neuen Ort alles liegt (das prüft
//! der Aufrufer, etwa beim Tresor über Zurücklesen und Vergleichen).
//!
//! Eine Regel für alle Fälle: liegt der alte und der neue Name vor, **gewinnt
//! der neue**. Der alte wird dann nicht gelöscht, sondern als
//! `<name>.old-<zeit>` daneben gelegt – so lässt sich jede Umstellung
//! nachvollziehen und von Hand zurücknehmen.
//!
//! Die Zeit im Namen ist UTC und plattformneutral (`20260131T120000Z`); es gibt
//! keinen Sonderfall je Betriebssystem.

use std::path::{Path, PathBuf};

/// Was ein Umzug getan hat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Umzug {
    /// Nichts zu tun: am alten Ort liegt nichts, oder alter und neuer Name sind
    /// derselbe.
    Nichts,
    /// Der alte Name ist jetzt der neue.
    Umbenannt,
    /// Beides lag vor: der neue Name gewinnt, der alte liegt jetzt hier.
    Beiseite(PathBuf),
}

/// Einen alten Dateinamen in `ordner` auf den neuen umbenennen.
pub fn datei(ordner: &Path, alt: &str, neu: &str) -> std::io::Result<Umzug> {
    if alt == neu {
        return Ok(Umzug::Nichts);
    }
    verschieben(&ordner.join(alt), &ordner.join(neu))
}

/// Einen alten Ordnernamen auf den neuen umbenennen (gleiche Regel).
pub fn ordner(alt: &Path, neu: &Path) -> std::io::Result<Umzug> {
    if alt == neu {
        return Ok(Umzug::Nichts);
    }
    verschieben(alt, neu)
}

/// Alte Namen durch neue ersetzen, alle in einem Ordner; Fehler sind eine
/// Warnung und halten den Start nicht auf (die Dateien lassen sich neu
/// erzeugen, ein Start mit dem alten Namen ist schlimmer als eine Warnung).
///
/// Gibt die Meldungen zurück; der Aufrufer schreibt sie ins Log.
pub fn dateien_umbenennen(ordner: &Path, paare: &[(&str, &str)]) -> Vec<String> {
    let mut meldungen = Vec::new();
    for (alt, neu) in paare {
        match datei(ordner, alt, neu) {
            Ok(Umzug::Nichts) => {}
            Ok(Umzug::Umbenannt) => {
                meldungen.push(format!("{alt} heißt jetzt {neu}."));
            }
            Ok(Umzug::Beiseite(pfad)) => {
                meldungen.push(format!(
                    "{neu} lag schon vor; {alt} liegt jetzt als {} daneben.",
                    pfad.display()
                ));
            }
            Err(fehler) => {
                meldungen.push(format!(
                    "{} ließ sich nicht in {neu} umbenennen: {fehler}",
                    ordner.join(alt).display()
                ));
            }
        }
    }
    meldungen
}

/// Der Name, unter dem ein verdrängter Eintrag liegen bleibt:
/// `<name>.old-<UTC-Zeit>`.
pub fn beiseite_name(pfad: &Path) -> PathBuf {
    beiseite_zu(pfad, &zeitstempel())
}

fn beiseite_zu(pfad: &Path, zeit: &str) -> PathBuf {
    let mut name = pfad.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".old-{zeit}"));
    pfad.with_file_name(name)
}

/// `von` nach `nach`: gibt es `nach` schon, wandert `von` als
/// `<von>.old-<zeit>` beiseite und `nach` bleibt, wie es ist.
fn verschieben(von: &Path, nach: &Path) -> std::io::Result<Umzug> {
    if !vorhanden(von) {
        return Ok(Umzug::Nichts);
    }
    if vorhanden(nach) {
        let ziel = beiseite_name(von);
        std::fs::rename(von, &ziel)?;
        return Ok(Umzug::Beiseite(ziel));
    }
    match std::fs::rename(von, nach) {
        Ok(()) => Ok(Umzug::Umbenannt),
        // Anderes Dateisystem (etwa eine Sicherung auf einem anderen Laufwerk):
        // kopieren, nachsehen, erst dann die Quelle entfernen.
        Err(fehler) if fehler.kind() == std::io::ErrorKind::CrossesDevices => {
            kopieren(von, nach)?;
            entfernen(von)?;
            Ok(Umzug::Umbenannt)
        }
        Err(fehler) => Err(fehler),
    }
}

/// Gibt es den Pfad – auch als symbolischen Link?
fn vorhanden(pfad: &Path) -> bool {
    std::fs::symlink_metadata(pfad).is_ok()
}

/// Eine Datei oder einen Ordner kopieren und die Kopie prüfen.
fn kopieren(von: &Path, nach: &Path) -> std::io::Result<()> {
    if von.is_dir() {
        std::fs::create_dir_all(nach)?;
        for eintrag in std::fs::read_dir(von)?.flatten() {
            kopieren(&eintrag.path(), &nach.join(eintrag.file_name()))?;
        }
        return Ok(());
    }
    std::fs::copy(von, nach)?;
    let gleich = std::fs::read(von)? == std::fs::read(nach)?;
    if gleich {
        Ok(())
    } else {
        Err(std::io::Error::other(format!(
            "{} und {} sind nach dem Kopieren nicht gleich",
            von.display(),
            nach.display()
        )))
    }
}

/// Eine Datei oder einen Ordner entfernen (Ordner nur, wenn er leer wird).
fn entfernen(pfad: &Path) -> std::io::Result<()> {
    if pfad.is_dir() {
        std::fs::remove_dir(pfad)
    } else {
        std::fs::remove_file(pfad)
    }
}

/// `20260131T120000Z` – UTC, ohne Abhängigkeit und ohne `cfg`.
pub fn zeitstempel() -> String {
    let sekunden = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|dauer| dauer.as_secs())
        .unwrap_or(0);
    zeitstempel_aus_sekunden(sekunden)
}

/// Die reine Umrechnung hinter [`zeitstempel`] (Tests).
pub fn zeitstempel_aus_sekunden(sekunden: u64) -> String {
    let tage = (sekunden / 86_400) as i64;
    let rest = sekunden % 86_400;
    let (jahr, monat, tag) = zivildatum(tage);
    format!(
        "{jahr:04}{monat:02}{tag:02}T{:02}{:02}{:02}Z",
        rest / 3600,
        (rest % 3600) / 60,
        rest % 60
    )
}

/// Tage seit dem 1.1.1970 → (Jahr, Monat, Tag) im gregorianischen Kalender.
///
/// Der übliche Weg über den „zivilen“ Kalender (Howard Hinnant): 400-Jahre-,
/// 100-Jahre- und 4-Jahres-Zyklen. Der Zähler beginnt am 1. März, damit der
/// Schalttag am Ende des Jahres steht und nicht mitten im Zyklus.
fn zivildatum(tage: i64) -> (i64, u32, u32) {
    let z = tage + 719_468;
    let zyklus = z.div_euclid(146_097);
    let tag_im_zyklus = z.rem_euclid(146_097);
    let jahr_im_zyklus = (tag_im_zyklus - tag_im_zyklus / 1460 + tag_im_zyklus / 36_524
        - tag_im_zyklus / 146_096)
        / 365;
    let tag_im_jahr =
        tag_im_zyklus - (365 * jahr_im_zyklus + jahr_im_zyklus / 4 - jahr_im_zyklus / 100);
    let monat_seit_maerz = (5 * tag_im_jahr + 2) / 153;
    let tag = tag_im_jahr - (153 * monat_seit_maerz + 2) / 5 + 1;
    let monat = if monat_seit_maerz < 10 {
        monat_seit_maerz + 3
    } else {
        monat_seit_maerz - 9
    };
    // Januar und Februar gehören noch zum Vorjahr.
    let jahr = jahr_im_zyklus + zyklus * 400 + i64::from(monat <= 2);
    (jahr, monat as u32, tag as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eine_datei_wird_umbenannt() {
        let ordner = tempfile::tempdir().unwrap();
        std::fs::write(ordner.path().join("tresor.json"), b"werte").unwrap();
        assert_eq!(
            datei(ordner.path(), "tresor.json", "vault.json").unwrap(),
            Umzug::Umbenannt
        );
        assert!(!ordner.path().join("tresor.json").exists());
        assert_eq!(
            std::fs::read(ordner.path().join("vault.json")).unwrap(),
            b"werte"
        );
    }

    #[test]
    fn ohne_alten_namen_bleibt_alles_wie_es_ist() {
        let ordner = tempfile::tempdir().unwrap();
        std::fs::write(ordner.path().join("vault.json"), b"werte").unwrap();
        assert_eq!(
            datei(ordner.path(), "tresor.json", "vault.json").unwrap(),
            Umzug::Nichts
        );
        assert_eq!(
            std::fs::read(ordner.path().join("vault.json")).unwrap(),
            b"werte"
        );
    }

    /// Beides liegt vor: der neue Name gewinnt, der alte bleibt als
    /// `<name>.old-<zeit>` erhalten – nichts wird gelöscht.
    #[test]
    fn bei_beiden_gewinnt_das_neue_und_das_alte_bleibt_liegen() {
        let ordner = tempfile::tempdir().unwrap();
        std::fs::write(ordner.path().join("tresor.json"), b"alt").unwrap();
        std::fs::write(ordner.path().join("vault.json"), b"neu").unwrap();
        let Umzug::Beiseite(pfad) = datei(ordner.path(), "tresor.json", "vault.json").unwrap()
        else {
            panic!("das Alte muss beiseite liegen");
        };
        assert!(pfad.exists());
        assert_eq!(std::fs::read(&pfad).unwrap(), b"alt");
        assert!(pfad
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("tresor.json.old-"));
        assert_eq!(
            std::fs::read(ordner.path().join("vault.json")).unwrap(),
            b"neu"
        );
        assert!(!ordner.path().join("tresor.json").exists());
    }

    #[test]
    fn ein_ordner_wird_umbenannt_und_ein_vorhandener_bleibt_stehen() {
        let ordner = tempfile::tempdir().unwrap();
        let alt = ordner.path().join("schluessel");
        let neu = ordner.path().join("keys");
        std::fs::create_dir_all(&alt).unwrap();
        std::fs::write(alt.join("web-01_ed25519.enc"), b"x").unwrap();
        assert_eq!(ordner_umbenennen(&alt, &neu), Umzug::Umbenannt);
        assert!(neu.join("web-01_ed25519.enc").exists());

        std::fs::create_dir_all(&alt).unwrap();
        std::fs::write(alt.join("db-02_ed25519.enc"), b"y").unwrap();
        let Umzug::Beiseite(pfad) = ordner_umbenennen(&alt, &neu) else {
            panic!("der alte Ordner muss beiseite liegen");
        };
        assert!(pfad.is_dir());
        assert!(pfad.join("db-02_ed25519.enc").exists());
        assert!(neu.join("web-01_ed25519.enc").exists());
        assert!(!alt.exists());
    }

    fn ordner_umbenennen(alt: &Path, neu: &Path) -> Umzug {
        ordner(alt, neu).unwrap()
    }

    #[test]
    fn alte_namen_werden_der_reihe_nach_ersetzt() {
        let ordner = tempfile::tempdir().unwrap();
        std::fs::write(ordner.path().join("routine-gesperrt.json"), b"{}").unwrap();
        std::fs::write(ordner.path().join("letzte-seite.txt"), b"seite").unwrap();
        let meldungen = dateien_umbenennen(
            ordner.path(),
            &[
                ("routine-gesperrt.json", "routine-locked.json"),
                ("letzte-seite.txt", "last-page.txt"),
            ],
        );
        assert_eq!(meldungen.len(), 2, "{meldungen:?}");
        assert!(ordner.path().join("routine-locked.json").exists());
        assert!(ordner.path().join("last-page.txt").exists());
        assert!(!ordner.path().join("routine-gesperrt.json").exists());
        assert!(!ordner.path().join("letzte-seite.txt").exists());
    }

    /// Ein Ordner, in dem es nichts umzubenennen gibt, meldet nichts.
    #[test]
    fn ein_leerer_ordner_meldet_nichts() {
        let ordner = tempfile::tempdir().unwrap();
        assert!(dateien_umbenennen(ordner.path(), &[("tresor.json", "vault.json")]).is_empty());
    }

    #[test]
    fn der_zeitstempel_ist_utc_und_plattformneutral() {
        assert_eq!(zeitstempel_aus_sekunden(0), "19700101T000000Z");
        // 2026-01-31 12:00:00 UTC
        assert_eq!(zeitstempel_aus_sekunden(1_769_860_800), "20260131T120000Z");
        // Schaltjahr: 2024-02-29 23:59:59 UTC
        assert_eq!(zeitstempel_aus_sekunden(1_709_251_199), "20240229T235959Z");
        // Jahreswechsel: 2025-12-31 23:59:59 UTC
        assert_eq!(zeitstempel_aus_sekunden(1_767_225_599), "20251231T235959Z");
    }

    #[test]
    fn der_beiseite_name_haengt_zeit_an_den_vollen_namen() {
        assert_eq!(
            beiseite_zu(Path::new("/d/vault.json"), "20260131T120000Z"),
            PathBuf::from("/d/vault.json.old-20260131T120000Z")
        );
    }
}
