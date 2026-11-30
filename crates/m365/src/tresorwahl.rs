// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Wo das Refresh-Token liegt (SPEC.md §2): eigene verschlüsselte Datei oder – mit
//! `M365_VAULT=memory` – nur im Arbeitsspeicher.

use m365_anmeldung::{DateiTresor, SpeicherTresor, Tresor};

/// Die Wahl aus der Umgebung, als ein Typ (die Anmeldung ist generisch).
pub enum TresorWahl {
    /// Eigene verschlüsselte Datei (Standard).
    Datei(DateiTresor),
    /// Nur im Arbeitsspeicher (Tests, Entwicklung, `M365_VAULT=memory`).
    Speicher(SpeicherTresor),
}

impl TresorWahl {
    /// Die reine Regel: `memory` (Groß-/Kleinschreibung egal) → Speicher,
    /// alles andere → Datei. Der frühere Wert `speicher` gilt weiter.
    pub fn aus_wert(roh: Option<&str>) -> Self {
        match roh.map(|wert| wert.trim().to_ascii_lowercase()) {
            Some(wert) if wert == "memory" || wert == "speicher" => {
                Self::Speicher(SpeicherTresor::neu())
            }
            _ => Self::Datei(DateiTresor::standard()),
        }
    }

    /// `M365_VAULT` aus der Umgebung; der alte Name `M365_TRESOR` gilt weiter.
    pub fn aus_umgebung() -> Self {
        let roh = quiver_tools_kern::umgebung::env_with_legacy("M365_VAULT", "M365_TRESOR");
        Self::aus_wert(roh.as_deref())
    }

    /// Nur für Tests und Logs: welcher Tresor ist es?
    pub fn name(&self) -> &'static str {
        match self {
            Self::Datei(_) => "datei",
            Self::Speicher(_) => "speicher",
        }
    }
}

impl Tresor for TresorWahl {
    fn lesen(&self, schluessel: &str) -> anyhow::Result<Option<String>> {
        match self {
            Self::Datei(tresor) => tresor.lesen(schluessel),
            Self::Speicher(tresor) => tresor.lesen(schluessel),
        }
    }

    fn schreiben(&self, schluessel: &str, wert: &str) -> anyhow::Result<()> {
        match self {
            Self::Datei(tresor) => tresor.schreiben(schluessel, wert),
            Self::Speicher(tresor) => tresor.schreiben(schluessel, wert),
        }
    }

    fn loeschen(&self, schluessel: &str) -> anyhow::Result<()> {
        match self {
            Self::Datei(tresor) => tresor.loeschen(schluessel),
            Self::Speicher(tresor) => tresor.loeschen(schluessel),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speicher_wird_erkannt() {
        assert_eq!(TresorWahl::aus_wert(Some("memory")).name(), "speicher");
        assert_eq!(TresorWahl::aus_wert(Some(" Memory ")).name(), "speicher");
        // Der frühere Wert gilt weiter.
        assert_eq!(TresorWahl::aus_wert(Some("speicher")).name(), "speicher");
        assert_eq!(TresorWahl::aus_wert(Some(" Speicher ")).name(), "speicher");
    }

    #[test]
    fn sonst_datei() {
        assert_eq!(TresorWahl::aus_wert(None).name(), "datei");
        assert_eq!(TresorWahl::aus_wert(Some("")).name(), "datei");
        assert_eq!(TresorWahl::aus_wert(Some("datei")).name(), "datei");
    }

    #[test]
    fn speicher_tresor_haelt_werte() {
        let tresor = TresorWahl::aus_wert(Some("speicher"));
        assert!(tresor.lesen("a/b").expect("lesbar").is_none());
        tresor.schreiben("a/b", "geheim").expect("schreibbar");
        assert_eq!(
            tresor.lesen("a/b").expect("lesbar").as_deref(),
            Some("geheim")
        );
        tresor.loeschen("a/b").expect("loeschbar");
        assert!(tresor.lesen("a/b").expect("lesbar").is_none());
    }

    /// Nur der Pfad wird gebaut, nichts geschrieben: Unit-Tests hier berühren
    /// keine Datei. Der echte Tresor hängt an `m365-anmeldung`, das seine
    /// eigenen Tests über `cfg(test)` in einen temp-Ordner lenkt (Aufgabe 11).
    #[test]
    fn die_datei_wahl_baut_nur_den_pfad() {
        let TresorWahl::Datei(tresor) = TresorWahl::aus_wert(None) else {
            panic!("ohne Wert muss es die Datei sein");
        };
        assert!(
            tresor.ordner().ends_with("quiver-m365/vault"),
            "{tresor:?}"
        );
    }
}
