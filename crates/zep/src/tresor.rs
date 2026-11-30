// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Wo das Refresh-Token liegt (Aufgabe 06): eigene verschlüsselte Datei
//! ([`DateiTresor`]), sonst nur im Arbeitsspeicher.
//!
//! Der Zugang selbst kommt als Umgebung aus quiver; hier liegt nur, was das
//! Werkzeug selbst behalten muss, damit es angemeldet bleibt: das (rotierende)
//! Refresh-Token und die einmalige Client-Registrierung.
//!
//! Dienst ist `quiver-zep`, Schlüssel ist die MCP-Adresse. Kein Wert dieses
//! Moduls erscheint je in einem Log oder einer Antwort.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Mutex;

/// Der Schlüssel des Refresh-Tokens: die MCP-Adresse, wie der User sie einträgt.
pub fn schluessel_refresh(url: &str) -> String {
    url.to_string()
}

/// Der Schlüssel der Client-Registrierung (DCR): kein Geheimnis, aber es gehört
/// zur Installation und nicht in eine Antwort.
pub fn schluessel_client(url: &str) -> String {
    format!("client-id:{url}")
}

/// Der Tresor, den die Umgebung wählt.
///
/// Normalfall ist die Tresor-Datei. `ZEP_VAULT=memory` legt die Werte nur in
/// den Arbeitsspeicher – für Testläufe und für einen Lauf ohne Tresor-Datei;
/// damit kommt kein Test je an die echte Tresor-Datei. Der alte Name
/// `ZEP_TRESOR` und der alte Wert `speicher` gelten weiter.
pub fn aus_umgebung() -> std::sync::Arc<dyn Tresor> {
    let roh = quiver_tools_kern::umgebung::env_with_legacy("ZEP_VAULT", "ZEP_TRESOR");
    aus_wert(roh.as_deref())
}

/// Die reine Regel: `memory` (Groß-/Kleinschreibung egal) → Arbeitsspeicher,
/// alles andere → Datei. Der frühere Wert `speicher` gilt weiter.
pub fn aus_wert(roh: Option<&str>) -> std::sync::Arc<dyn Tresor> {
    match roh.map(|wert| wert.trim().to_ascii_lowercase()) {
        Some(wert) if wert == "memory" || wert == "speicher" => {
            std::sync::Arc::new(SpeicherTresor::neu())
        }
        _ => std::sync::Arc::new(DateiTresor::standard()),
    }
}

/// Wo Werte liegen, die das Werkzeug über einen Neustart hinweg braucht.
pub trait Tresor: Send + Sync {
    fn lesen(&self, schluessel: &str) -> anyhow::Result<Option<String>>;
    fn schreiben(&self, schluessel: &str, wert: &str) -> anyhow::Result<()>;
    fn loeschen(&self, schluessel: &str) -> anyhow::Result<()>;
}

pub use crate::dateitresor::DateiTresor;

/// Der Ordnername im Datenordner des Clients.
pub const VAULT: &str = "vault";
/// Der bisherige Ordnername im Zustandsordner des Users.
const VAULT_ALT: &str = "tresor";

impl DateiTresor {
    /// Der Standard-Tresor des Werkzeugs.
    ///
    /// Mit Vertrag „Schlüssel vom Client“ liegt er unter
    /// `<QUIVER_TOOL_DATA>/vault`, verschlüsselt mit dem Schlüssel vom Client;
    /// ein vorhandener Tresor am alten Ort (Zustandsordner `…/quiver-zep`, dort
    /// unter `tresor`) wird einmalig übernommen. Ohne Vertrag bleibt es beim
    /// eigenen Ordner des Users mit eigener Schlüsseldatei.
    ///
    /// Die deutschen Dateinamen im Ordner (`tresor.json`, `tresor.schluessel`,
    /// `tresor.sperre`) werden beim Start auf die englischen umbenannt.
    pub fn standard() -> Self {
        match quiver_tools_kern::schluessel::auftrag() {
            quiver_tools_kern::schluessel::Vertrag::Gesetzt { schluessel, daten } => {
                let neu = DateiTresor::mit_client_schluessel(daten.join(VAULT), schluessel);
                for meldung in neu.namens_umzug() {
                    tracing::info!("{meldung}");
                }
                let alt = crate::werkzeug::alter_zustandsordner().join(VAULT_ALT);
                match neu.umzug_aus(&alt) {
                    Ok(true) => tracing::info!(
                        "Der Tresor aus {} wurde übernommen; der alte Ort ist leer.",
                        alt.display()
                    ),
                    Ok(false) => {}
                    Err(fehler) => eprintln!(
                        "Warnung: Der Tresor aus {} ließ sich nicht übernehmen: {fehler} Der \
                         alte bleibt unangetastet, das Werkzeug startet mit einem leeren Tresor.",
                        alt.display()
                    ),
                }
                neu
            }
            quiver_tools_kern::schluessel::Vertrag::Ungueltig { daten, grund } => {
                DateiTresor::unlesbar(
                    daten
                        .map(|ordner| ordner.join(VAULT))
                        .unwrap_or_else(|| crate::werkzeug::zustandsordner().join(VAULT_ALT)),
                    grund.start_text(),
                )
            }
            quiver_tools_kern::schluessel::Vertrag::NichtGesetzt => {
                let tresor =
                    DateiTresor::im_ordner(crate::werkzeug::zustandsordner().join(VAULT_ALT));
                for meldung in tresor.namens_umzug() {
                    tracing::info!("{meldung}");
                }
                tresor
            }
        }
    }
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

/// Werte nur im Arbeitsspeicher: für Tests und für einen Lauf ohne
/// Tresor-Datei. Nichts davon überlebt den Prozess.
pub struct SpeicherTresor {
    werte: Mutex<BTreeMap<String, String>>,
}

impl SpeicherTresor {
    pub fn neu() -> Self {
        Self {
            werte: Mutex::new(BTreeMap::new()),
        }
    }

    fn fach(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, String>> {
        // Ein vergifteter Sperrhahn enthält nur Text, keine Logik.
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

    const URL: &str = "https://zep.example.test/mandant/next/mcp";

    #[test]
    fn der_speicher_traegt_und_vergisst() {
        let tresor = SpeicherTresor::neu();
        assert_eq!(tresor.lesen(&schluessel_refresh(URL)).unwrap(), None);
        tresor.schreiben(&schluessel_refresh(URL), "rt-1").unwrap();
        assert_eq!(
            tresor.lesen(&schluessel_refresh(URL)).unwrap().as_deref(),
            Some("rt-1")
        );
        tresor.loeschen(&schluessel_refresh(URL)).unwrap();
        assert_eq!(tresor.lesen(&schluessel_refresh(URL)).unwrap(), None);
    }

    #[test]
    fn schluessel_sind_die_adresse_und_eine_eigene_fuer_die_client_id() {
        assert_eq!(schluessel_refresh(URL), URL);
        assert_eq!(schluessel_client(URL), format!("client-id:{URL}"));
        assert_ne!(schluessel_refresh(URL), schluessel_client(URL));
    }

    #[test]
    fn debug_nennt_nur_schluessel_und_nie_werte() {
        let tresor = SpeicherTresor::neu();
        tresor
            .schreiben(&schluessel_refresh(URL), "rt-nur-im-test")
            .unwrap();
        let text = format!("{tresor:?}");
        assert!(text.contains(URL));
        assert!(!text.contains("rt-nur-im-test"));
        assert!(format!("{:?}", SpeicherTresor::neu()).contains("schluessel"));
    }
}
