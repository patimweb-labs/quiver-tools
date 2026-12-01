// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Was im Programm steckt: das gepackte Archiv aus Node, rea und dem Einstieg.
//!
//! `verteilung/rea-bauen.sh` legt die Nutzlast in `rea/nutzlast/` ab, `build.rs`
//! packt sie und reicht Pfad und Summe als Umgebungswerte herein. Ohne Nutzlast
//! (also bei `cargo test` und jedem Bau ohne rea) ist das Archiv leer, und das
//! Programm sagt das beim Start.

/// Das komprimierte Archiv (xz) mit der Nutzlast dieses Ziels.
pub static ARCHIV: &[u8] = include_bytes!(env!("QUIVER_REA_ARCHIV"));

/// Ist eine echte Nutzlast eingebettet?
pub fn eingebettet() -> bool {
    env!("QUIVER_REA_NUTZLAST") == "1"
}

/// SHA-256 des Archivs, wie `build.rs` ihn beim Packen berechnet hat.
pub fn summe() -> &'static str {
    env!("QUIVER_REA_SUMME")
}

/// Die Version von rea (npm `rea-agents`) in diesem Programm.
pub fn rea_version() -> &'static str {
    env!("QUIVER_REA_VERSION")
}

/// Die eingebettete Node-Laufzeit.
pub fn node_version() -> &'static str {
    env!("QUIVER_REA_NODE")
}

/// Name des Node-Programms im entpackten Baum.
pub fn node_name() -> &'static str {
    if cfg!(windows) {
        "node.exe"
    } else {
        "node"
    }
}

/// Der Ordnername dieses Stands: Werkzeugversion und Inhaltssumme.
///
/// Ein anderes Archiv bekommt einen anderen Ordner; ein alter Stand bleibt
/// dadurch liegen, statt einen halb überschriebenen Baum zu hinterlassen.
pub fn kennung() -> String {
    let version = env!("CARGO_PKG_VERSION");
    let summe = summe();
    let kurz = &summe[..summe.len().min(16)];
    format!("{version}-{kurz}")
}

/// Wie groß das eingebettete Archiv ist (Bytes).
pub fn archiv_bytes() -> u64 {
    ARCHIV.len() as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn die_kennung_traegt_version_und_summe() {
        let kennung = kennung();
        assert!(kennung.starts_with(env!("CARGO_PKG_VERSION")));
        assert!(kennung.len() <= env!("CARGO_PKG_VERSION").len() + 1 + 16);
        // Ohne Nutzlast heißt die Summe „keins“ — auch dann eine gültige Kennung.
        assert!(kennung.contains('-'));
    }

    #[test]
    fn ohne_nutzlast_ist_das_archiv_leer_und_das_ist_bekannt() {
        // In der CI ohne `rea/nutzlast/` ist das der Normalfall; mit Nutzlast ist
        // das Archiv groß. Beides muss zusammenpassen.
        assert_eq!(eingebettet(), !ARCHIV.is_empty() && summe() != "keins");
    }
}
