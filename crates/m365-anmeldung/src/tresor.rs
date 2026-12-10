// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Wo das Refresh-Token liegt (SPEC.md §2): eigene verschlüsselte Datei
//! ([`DateiTresor`]), sonst nur im Speicher.

use std::collections::HashMap;
use std::fmt;
use std::path::PathBuf;
use std::sync::Mutex;

#[cfg(not(test))]
use quiver_tools_kern::schluessel::Vertrag;

use crate::Tresor;

pub use crate::dateitresor::DateiTresor;

impl DateiTresor {
    /// Der Standard-Tresor des Werkzeugs.
    ///
    /// Mit Vertrag „Schlüssel vom Client“ liegt er unter
    /// `<QUIVER_TOOL_DATA>/vault`, verschlüsselt mit dem Schlüssel vom Client;
    /// ein vorhandener Tresor am alten Ort (`…/quiver-m365/tresor`) wird
    /// einmalig übernommen. Ohne Vertrag bleibt es beim eigenen Ordner des
    /// Users (macOS: `~/Library/Application Support`, Linux: `~/.local/share`,
    /// Windows: `%APPDATA%`) mit eigener Schlüsseldatei.
    ///
    /// Die deutschen Dateinamen im Ordner (`tresor.json`, `tresor.schluessel`,
    /// `tresor.sperre`) werden beim Start auf die englischen umbenannt.
    ///
    /// Unter `cfg(test)` liegt er in einem temporären Ordner je Prozess: kein
    /// Unit-Test kommt so an die echte Tresor-Datei des Users (Aufgabe 11).
    #[cfg(not(test))]
    pub fn standard() -> Self {
        match quiver_tools_kern::schluessel::auftrag() {
            Vertrag::Gesetzt { schluessel, daten } => {
                let neu = DateiTresor::mit_client_schluessel(daten.join(VAULT), schluessel);
                for meldung in neu.namens_umzug() {
                    tracing::info!("{meldung}");
                }
                if let Some(alt) = alter_ort() {
                    match neu.umzug_aus(&alt) {
                        Ok(true) => tracing::info!(
                            "Der Tresor aus {} wurde übernommen; der alte Ort ist leer.",
                            alt.display()
                        ),
                        Ok(false) => {}
                        Err(fehler) => eprintln!(
                            "Warnung: Der Tresor aus {} ließ sich nicht übernehmen: {fehler} Der \
                             alte bleibt unangetastet, das Werkzeug startet mit einem leeren \
                             Tresor.",
                            alt.display()
                        ),
                    }
                }
                neu
            }
            Vertrag::Ungueltig { daten, grund } => DateiTresor::unlesbar(
                daten
                    .map(|ordner| ordner.join(VAULT))
                    .unwrap_or_else(zustandsordner),
                grund.start_text(),
            ),
            Vertrag::NichtGesetzt => {
                let tresor = DateiTresor::im_ordner(zustandsordner());
                for meldung in tresor.namens_umzug() {
                    tracing::info!("{meldung}");
                }
                tresor
            }
        }
    }

    /// Der eigene Tresor eines **anderen** Programms, das diese Anmeldung
    /// nutzt (z. B. `quiver-dynamics`).
    ///
    /// Wie [`DateiTresor::standard`], aber:
    ///
    /// - ohne Vertrag im Ordner `<Datenordner>/<programm>/vault` statt in dem
    ///   von `quiver-m365`;
    /// - **kein** Umzug vom alten Ort `…/quiver-m365/tresor`. Der gehört
    ///   `quiver-m365`; ein anderes Programm, das ihn übernähme, würde ihn
    ///   dort löschen und `quiver-m365` damit abmelden.
    ///
    /// Mit Vertrag liegt er unter `<QUIVER_TOOL_DATA>/vault` – das ist ohnehin
    /// der Ordner des Programms, mit seinem eigenen Schlüssel vom Client.
    #[cfg(not(test))]
    pub fn fuer_programm(programm: &str) -> Self {
        match quiver_tools_kern::schluessel::auftrag() {
            Vertrag::Gesetzt { schluessel, daten } => {
                DateiTresor::mit_client_schluessel(daten.join(VAULT), schluessel)
            }
            Vertrag::Ungueltig { daten, grund } => DateiTresor::unlesbar(
                daten
                    .map(|ordner| ordner.join(VAULT))
                    .unwrap_or_else(|| eigener_ordner(programm)),
                grund.start_text(),
            ),
            Vertrag::NichtGesetzt => DateiTresor::im_ordner(eigener_ordner(programm)),
        }
    }

    /// Im Test: ein temporärer Ordner je Prozess und Programm.
    #[cfg(test)]
    pub fn fuer_programm(programm: &str) -> Self {
        DateiTresor::im_ordner(eigener_ordner(programm))
    }

    /// Im Test: ein temporärer Ordner je Prozess, nie der echte Tresor.
    #[cfg(test)]
    pub fn standard() -> Self {
        DateiTresor::im_ordner(zustandsordner())
    }
}

/// Der Ordnername im Datenordner des Clients und im eigenen Ordner.
#[cfg(not(test))]
pub const VAULT: &str = "vault";

/// Der bisherige Ordnername (0.4.0 und früher).
#[cfg(not(test))]
const VAULT_ALT: &str = "tresor";

/// Der bisherige Ort des Tresors (vor dem Vertrag „Schlüssel vom Client“).
#[cfg(not(test))]
fn alter_ort() -> Option<PathBuf> {
    dirs::data_dir().map(|ordner| ordner.join("quiver-m365").join(VAULT_ALT))
}

/// Der Ordner des Standard-Tresors.
#[cfg(not(test))]
fn zustandsordner() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("quiver-m365")
        .join(VAULT)
}

/// Der Ordner des Tresors eines anderen Programms (ohne Vertrag).
#[cfg(not(test))]
fn eigener_ordner(programm: &str) -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join(programm)
        .join(VAULT)
}

/// Im Test ein temporärer Ordner je Prozess und Programm.
#[cfg(test)]
fn eigener_ordner(programm: &str) -> PathBuf {
    std::env::temp_dir().join(format!("{programm}-test-{}", std::process::id()))
}

/// Im Test ein temporärer Ordner je Prozess – nie der echte Tresor.
#[cfg(test)]
fn zustandsordner() -> PathBuf {
    std::env::temp_dir().join(format!("quiver-m365-test-{}", std::process::id()))
}

impl Tresor for DateiTresor {
    fn lesen(&self, schluessel: &str) -> anyhow::Result<Option<String>> {
        DateiTresor::lesen(self, schluessel)
    }
    fn schreiben(&self, schluessel: &str, wert: &str) -> anyhow::Result<()> {
        DateiTresor::schreiben(self, schluessel, wert)
    }
    fn loeschen(&self, schluessel: &str) -> anyhow::Result<()> {
        DateiTresor::loeschen(self, schluessel)
    }
}

/// Refresh-Token nur im Arbeitsspeicher (Tests, Entwicklung, `M365_TRESOR=speicher`).
pub struct SpeicherTresor {
    werte: Mutex<HashMap<String, String>>,
}

impl SpeicherTresor {
    pub fn neu() -> Self {
        Self {
            werte: Mutex::new(HashMap::new()),
        }
    }

    fn fach(&self) -> std::sync::MutexGuard<'_, HashMap<String, String>> {
        // Ein vergifteter Sperrhahn enthält nur Klartext-Schlüssel, keine Logik.
        self.werte
            .lock()
            .unwrap_or_else(|vergiftet| vergiftet.into_inner())
    }
}

impl Default for SpeicherTresor {
    fn default() -> Self {
        Self::neu()
    }
}

impl fmt::Debug for SpeicherTresor {
    /// Nie Werte, nur die Schlüssel.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let schluessel: Vec<String> = {
            let fach = self.fach();
            fach.keys().cloned().collect()
        };
        f.debug_struct("SpeicherTresor")
            .field("schluessel", &schluessel)
            .finish()
    }
}

impl Tresor for SpeicherTresor {
    fn lesen(&self, schluessel: &str) -> anyhow::Result<Option<String>> {
        Ok(self.fach().get(schluessel).cloned())
    }

    fn schreiben(&self, schluessel: &str, wert: &str) -> anyhow::Result<()> {
        self.fach().insert(schluessel.to_string(), wert.to_string());
        Ok(())
    }

    fn loeschen(&self, schluessel: &str) -> anyhow::Result<()> {
        self.fach().remove(schluessel);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// Wächter: `DateiTresor::standard()` zeigt im Test nie unter `HOME` – sonst
    /// schriebe ein Unit-Test in den echten Tresor des Users (Aufgabe 11).
    #[test]
    fn der_standard_tresor_liegt_im_test_nicht_unter_home() {
        let ordner = DateiTresor::standard().ordner().to_path_buf();
        for name in ["HOME", "USERPROFILE"] {
            let Some(heim) = std::env::var_os(name).filter(|wert| !wert.is_empty()) else {
                continue;
            };
            let heim = PathBuf::from(heim);
            assert!(
                !ordner.starts_with(&heim),
                "{ordner:?} liegt unter {name}={heim:?}"
            );
        }
        assert!(ordner.starts_with(std::env::temp_dir()), "{ordner:?}");
    }

    /// Ein anderes Programm bekommt einen eigenen Ordner – nie den von
    /// `quiver-m365`, den sonst beide beschrieben (und einer umzöge).
    #[test]
    fn ein_anderes_programm_hat_einen_eigenen_ordner() {
        let eigener = DateiTresor::fuer_programm("quiver-dynamics")
            .ordner()
            .to_path_buf();
        assert_ne!(eigener, DateiTresor::standard().ordner());
        assert!(
            eigener.to_string_lossy().contains("quiver-dynamics"),
            "{eigener:?}"
        );
        assert!(eigener.starts_with(std::env::temp_dir()), "{eigener:?}");
    }
}
