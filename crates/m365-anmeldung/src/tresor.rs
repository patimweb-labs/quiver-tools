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
                ordner_umbenennen();
                let tresor = DateiTresor::im_ordner(zustandsordner());
                for meldung in tresor.namens_umzug() {
                    tracing::info!("{meldung}");
                }
                tresor
            }
        }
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

/// Den eigenen Ordner von `quiver-m365/tresor` auf `quiver-m365/vault`
/// umbenennen; liegt schon etwas am neuen Ort, gewinnt das Neue und der alte
/// Ordner bleibt als `tresor.old-<zeit>` daneben liegen.
#[cfg(not(test))]
fn ordner_umbenennen() {
    let Some(basis) = dirs::data_dir() else {
        return;
    };
    let basis = basis.join("quiver-m365");
    match quiver_tools_kern::umzug::ordner(&basis.join(VAULT_ALT), &basis.join(VAULT)) {
        Ok(quiver_tools_kern::umzug::Umzug::Nichts) => {}
        Ok(quiver_tools_kern::umzug::Umzug::Umbenannt) => {
            tracing::info!("quiver-m365/tresor heißt jetzt quiver-m365/vault.")
        }
        Ok(quiver_tools_kern::umzug::Umzug::Beiseite(pfad)) => tracing::info!(
            "quiver-m365/vault lag schon vor; quiver-m365/tresor liegt jetzt als {} daneben.",
            pfad.display()
        ),
        Err(fehler) => tracing::warn!("Der Tresor-Ordner ließ sich nicht umbenennen: {fehler}"),
    }
}

/// Der Ordner des Standard-Tresors.
#[cfg(not(test))]
fn zustandsordner() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("quiver-m365")
        .join(VAULT)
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
}
