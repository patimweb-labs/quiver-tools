// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Wo das Refresh-Token liegt: im eigenen verschlüsselten Tresor dieses
//! Programms, sonst nur im Arbeitsspeicher (`PERSONIO_VAULT=memory`).
//!
//! Der Zugang selbst kommt als Umgebung aus quiver; hier liegt nur, was das
//! Werkzeug selbst behalten muss, damit es angemeldet bleibt: das (rotierende)
//! Refresh-Token. Schlüssel ist die MCP-Adresse. Kein Wert dieses Moduls
//! erscheint je in einem Log oder einer Antwort.

use std::sync::Arc;

use m365_anmeldung::{DateiTresor, SpeicherTresor, Tresor};

use crate::anmeldung::PROGRAMM;

/// Der Tresor, den die Umgebung wählt.
///
/// Normalfall ist die Tresor-Datei. `PERSONIO_VAULT=memory` legt die Werte nur
/// in den Arbeitsspeicher – für Testläufe; damit kommt kein Test je an die
/// echte Tresor-Datei.
pub fn aus_umgebung() -> Arc<dyn Tresor> {
    aus_wert(std::env::var("PERSONIO_VAULT").ok().as_deref())
}

/// Die reine Regel: `memory` (Groß-/Kleinschreibung egal) → Arbeitsspeicher,
/// alles andere → Datei.
pub fn aus_wert(roh: Option<&str>) -> Arc<dyn Tresor> {
    match roh.map(|wert| wert.trim().to_ascii_lowercase()) {
        Some(wert) if wert == "memory" || wert == "speicher" => Arc::new(SpeicherTresor::neu()),
        _ => Arc::new(DateiTresor::fuer_programm(PROGRAMM)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_ist_der_speicher() {
        let tresor = aus_wert(Some(" Memory "));
        assert!(tresor.lesen("x").unwrap().is_none());
        tresor.schreiben("x", "wert").unwrap();
        assert_eq!(tresor.lesen("x").unwrap().as_deref(), Some("wert"));
    }

    #[test]
    fn der_speicher_traegt_und_vergisst() {
        let tresor = SpeicherTresor::neu();
        assert_eq!(tresor.lesen("schluessel").unwrap(), None);
        tresor.schreiben("schluessel", "wert").unwrap();
        assert_eq!(tresor.lesen("schluessel").unwrap().as_deref(), Some("wert"));
        tresor.loeschen("schluessel").unwrap();
        assert_eq!(tresor.lesen("schluessel").unwrap(), None);
    }
}
