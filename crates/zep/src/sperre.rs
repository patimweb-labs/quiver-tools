// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Der Sperrzustand der Routine (Aufgabe 06, „Sperrschutz").
//!
//! ZEP sperrt ein Konto nach fünf Fehlversuchen. Darum: je Fehlschlag der
//! Routine **ein** Versuch, danach ist die Routine gesperrt – auch über einen
//! Neustart hinweg, weil der Zustand in einer Datei liegt. Frei wird sie erst
//! wieder durch eine erfolgreiche Anmeldung über den Knopf (den Befehl
//! `quiver-zep anmelden`).
//!
//! In der Datei steht nur ein Grund und ein Zeitstempel, **nie** ein Wert aus
//! dem Zugang.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Der Sperrzustand als kleine Datei.
#[derive(Debug, Clone)]
pub struct Sperre {
    /// Der neue Name.
    pfad: PathBuf,
    /// Der bisherige Name daneben; bei [`Sperre::aus_datei`] derselbe Pfad.
    pfad_alt: PathBuf,
}

/// Was in der Datei steht.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct Zustand {
    /// Warum gesperrt wurde – ein Satz, der dem User weiterhilft.
    grund: String,
    /// Sekunden seit dem 1.1.1970 (nur zur Information).
    zeit: u64,
}

/// Der Name der Sperrdatei im Zustandsordner.
pub const DATEI: &str = "routine-locked.json";
/// Der bisherige Name derselben Datei.
pub const DATEI_ALT: &str = "routine-gesperrt.json";

impl Sperre {
    /// Die Sperre im Zustandsordner des Werkzeugs.
    ///
    /// Liegt dort noch die Datei unter ihrem deutschen Namen, wird sie
    /// umbenannt; ein Fehler dabei hält den Start nicht auf, weil
    /// [`Sperre::grund`] beide Namen liest.
    pub fn im_ordner(ordner: impl AsRef<Path>) -> Sperre {
        let ordner = ordner.as_ref();
        if let Err(fehler) = quiver_tools_kern::umzug::datei(ordner, DATEI_ALT, DATEI) {
            tracing::warn!(
                "{} ließ sich nicht umbenennen: {fehler}",
                ordner.join(DATEI_ALT).display()
            );
        }
        Sperre {
            pfad: ordner.join(DATEI),
            pfad_alt: ordner.join(DATEI_ALT),
        }
    }

    /// Die Sperre in genau dieser Datei (Tests, Sonderfälle).
    pub fn aus_datei(pfad: impl Into<PathBuf>) -> Sperre {
        let pfad = pfad.into();
        Sperre {
            pfad_alt: pfad.clone(),
            pfad,
        }
    }

    /// Der Pfad der Datei.
    pub fn pfad(&self) -> &Path {
        &self.pfad
    }

    /// Der Grund, falls die Routine gesperrt ist.
    ///
    /// Eine unlesbare Datei gilt als gesperrt: im Zweifel keinen weiteren
    /// Anmeldeversuch wagen.
    pub fn grund(&self) -> Option<String> {
        let roh = self.lesen()?;
        if roh.trim().is_empty() {
            return None;
        }
        match serde_json::from_str::<Zustand>(&roh) {
            Ok(zustand) => Some(zustand.grund),
            Err(_) => Some("Die Routine ist gesperrt (Zustand unlesbar).".to_string()),
        }
    }

    /// Der Name, der gerade gilt: der neue, wenn er brauchbar ist, sonst der
    /// alte. Wird bei jedem Zugriff neu bestimmt – ein gescheiterter Umzug
    /// darf den Sperrzustand nicht in einer leeren Datei verstecken.
    fn aktueller_pfad(&self) -> PathBuf {
        quiver_tools_kern::umzug::pfad(&self.pfad_alt, &self.pfad)
    }

    /// Der Inhalt der Datei; `None`, wenn es sie nicht gibt.
    fn lesen(&self) -> Option<String> {
        std::fs::read_to_string(self.aktueller_pfad()).ok()
    }

    /// Ist die Routine gesperrt?
    pub fn ist_gesperrt(&self) -> bool {
        self.grund().is_some()
    }

    /// Sperren – nach einem fehlgeschlagenen Versuch. Gibt den Pfad zurück,
    /// damit eine Meldung sagen kann, wo der Zustand liegt.
    pub fn sperren(&self, grund: &str) -> anyhow::Result<()> {
        if let Some(ordner) = self.pfad.parent() {
            std::fs::create_dir_all(ordner)?;
        }
        let zustand = Zustand {
            grund: grund.to_string(),
            zeit: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|dauer| dauer.as_secs())
                .unwrap_or_default(),
        };
        std::fs::write(self.aktueller_pfad(), serde_json::to_vec_pretty(&zustand)?)?;
        Ok(())
    }

    /// Die Sperre aufheben (nach einer erfolgreichen Anmeldung).
    ///
    /// Entfernt beide Namen: bliebe der alte liegen, wäre die Routine beim
    /// nächsten Start wieder gesperrt, obwohl die Anmeldung geklappt hat.
    pub fn loesen(&self) -> anyhow::Result<()> {
        for pfad in [
            self.aktueller_pfad(),
            self.pfad_alt.clone(),
            self.pfad.clone(),
        ] {
            match std::fs::remove_file(pfad) {
                Ok(()) => {}
                Err(fehler) if fehler.kind() == std::io::ErrorKind::NotFound => {}
                Err(fehler) => return Err(fehler.into()),
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sperren_und_loesen_ueber_die_datei() {
        let ordner = tempfile::tempdir().unwrap();
        let sperre = Sperre::im_ordner(ordner.path());
        assert!(!sperre.ist_gesperrt());
        assert_eq!(sperre.grund(), None);

        sperre
            .sperren("Das Passwort wurde abgelehnt.")
            .expect("sperren schlägt fehl");
        assert!(sperre.ist_gesperrt());
        assert_eq!(
            sperre.grund().as_deref(),
            Some("Das Passwort wurde abgelehnt.")
        );
        // Eine zweite Sperre liest denselben Zustand (wie nach einem Neustart).
        let nochmal = Sperre::aus_datei(sperre.pfad().to_path_buf());
        assert!(nochmal.ist_gesperrt());

        sperre.loesen().expect("loesen schlägt fehl");
        assert!(!sperre.ist_gesperrt());
        // Zweimal lösen ist kein Fehler.
        sperre.loesen().expect("loesen schlägt fehl");
    }

    #[test]
    fn eine_kaputte_datei_gilt_als_gesperrt() {
        let ordner = tempfile::tempdir().unwrap();
        let sperre = Sperre::im_ordner(ordner.path());
        std::fs::write(sperre.pfad(), "{kein json").unwrap();
        assert!(sperre.ist_gesperrt());
        assert!(sperre.grund().unwrap().contains("unlesbar"));

        std::fs::write(sperre.pfad(), "   ").unwrap();
        assert!(!sperre.ist_gesperrt(), "leere Datei ist keine Sperre");
    }

    #[test]
    fn die_datei_enthaelt_keinen_zugang() {
        let ordner = tempfile::tempdir().unwrap();
        let sperre = Sperre::im_ordner(ordner.path());
        sperre.sperren("Ein Versuch, dann Pause.").unwrap();
        let inhalt = std::fs::read_to_string(sperre.pfad()).unwrap();
        assert!(inhalt.contains("Ein Versuch, dann Pause."));
        assert!(!inhalt.contains("passwort"));
        assert_eq!(
            sperre.pfad().file_name().unwrap().to_str().unwrap(),
            "routine-locked.json"
        );
    }

    /// Eine bestehende Installation hat die Datei noch unter dem deutschen
    /// Namen: sie wird umbenannt und weiter gelesen.
    #[test]
    fn der_deutsche_name_wird_umbenannt_und_weiter_gelesen() {
        let ordner = tempfile::tempdir().unwrap();
        std::fs::write(
            ordner.path().join("routine-gesperrt.json"),
            b"{\"grund\":\"gesperrt\",\"zeit\":1}",
        )
        .unwrap();

        let sperre = Sperre::im_ordner(ordner.path());
        assert!(!ordner.path().join(DATEI_ALT).exists(), "umbenannt");
        assert!(ordner.path().join(DATEI).exists());
        assert_eq!(sperre.grund().as_deref(), Some("gesperrt"));
    }

    /// Liegen beide Namen vor, gewinnt der neue; das Alte bleibt unter seinem
    /// Namen liegen, es wird nichts beiseitegelegt.
    #[test]
    fn bei_beiden_namen_gewinnt_der_neue_und_nichts_wird_beiseitegelegt() {
        let ordner = tempfile::tempdir().unwrap();
        std::fs::write(
            ordner.path().join(DATEI_ALT),
            b"{\"grund\":\"alt\",\"zeit\":1}",
        )
        .unwrap();
        std::fs::write(ordner.path().join(DATEI), b"{\"grund\":\"neu\",\"zeit\":2}").unwrap();

        let sperre = Sperre::im_ordner(ordner.path());
        assert_eq!(sperre.grund().as_deref(), Some("neu"));
        assert!(ordner.path().join(DATEI_ALT).exists());
        assert!(
            std::fs::read_dir(ordner.path())
                .unwrap()
                .flatten()
                .all(|eintrag| !eintrag.file_name().to_string_lossy().contains(".old-")),
            "es wurde etwas beiseitegelegt"
        );
    }

    /// Ein gescheiterter Dateiumzug: der neue Name ist leer, der alte trägt den
    /// Zustand – gelesen wird der alte, und `loesen` räumt beide ab.
    #[test]
    fn ein_leerer_neuer_name_verdeckt_den_alten_zustand_nicht() {
        let ordner = tempfile::tempdir().unwrap();
        std::fs::write(
            ordner.path().join(DATEI_ALT),
            b"{\"grund\":\"alt\",\"zeit\":1}",
        )
        .unwrap();
        std::fs::write(ordner.path().join(DATEI), b"").unwrap();

        let sperre = Sperre::im_ordner(ordner.path());
        assert_eq!(sperre.grund().as_deref(), Some("alt"));
        sperre.loesen().unwrap();
        assert!(!ordner.path().join(DATEI).exists());
        assert!(!ordner.path().join(DATEI_ALT).exists());
    }
}
