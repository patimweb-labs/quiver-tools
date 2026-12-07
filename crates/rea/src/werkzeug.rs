// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Das Werkzeug „rea“ (Aufgabe 20).
//!
//! Kein Zugang, kein Geheimnis: rea arbeitet auf Dateien, die der Agent im
//! Werkzeugaufruf nennt. Ein Feld gibt es trotzdem — **welche Werkzeug-Gruppen
//! rea anmelden soll**.
//!
//! rea liefert 255 Werkzeuge. Jedes davon kostet Kontext, weil sein Schema in
//! der Sitzung liegt. rea kennt dafür eine eigene, eingebaute Möglichkeit:
//! `REA_MCP_TOOL_FAMILIES` (in `dist/config/mcpToolFamilies.js`, geprüft gegen
//! die Liste in `dist/contracts/toolFamilyIds.js`). Ist die Variable nicht
//! gesetzt, meldet rea alle Gruppen an — das ist der Standard hier. Der Wert ist
//! eine kommagetrennte Liste von Gruppen-Kennungen; rea selbst weist unbekannte
//! Kennungen mit einer klaren Meldung ab.

use quiver_tools_kern::{Feld, FeldArt, Profil, Werkzeug};

/// Kurzname: Teil des Programms (`quiver-rea`) und der Umgebungsvariablen.
pub const NAME: &str = "rea";
/// Anzeigename im quiver-Fenster und in MCP.
pub const TITEL: &str = "Reverse Engineering";
/// Feld der Werkzeug-Gruppen; die Umgebungsvariable dazu ist
/// `REA_MCP_TOOL_FAMILIES` (reas eigener Name, `<NAME>_<FELD>`).
pub const FAMILIEN: &str = "mcp_tool_families";
/// Die Gruppen-Kennungen von rea 6.9.0, in der Reihenfolge des Katalogs.
pub const GRUPPEN: &[&str] = &[
    "direct",
    "enhanced",
    "native",
    "artifact",
    "managed",
    "firmware",
    "android",
    "pcap",
    "flutter",
    "frida",
    "apktool",
    "jeb",
    "adb",
    "browser",
    "electron",
    "javascript-runtime",
    "application",
    "session",
];

/// Das rea-Werkzeug.
#[derive(Debug, Clone, Copy, Default)]
pub struct Rea;

impl Werkzeug for Rea {
    fn name(&self) -> &'static str {
        NAME
    }

    fn titel(&self) -> &'static str {
        TITEL
    }

    fn beschreibung(&self) -> &'static str {
        "rea als MCP-Server: native Programme, Electron- und Web-Bundles, JavaScript, \
         Android-Pakete und Datenträger untersuchen. Alles lokal auf diesem Gerät; für native \
         Programme muss Ghidra, Hopper, IDA oder Kuna vorhanden sein (Ghidra und das JDK holt \
         quiver-rea auf Abruf). Kein Zugang, keine Anmeldung."
    }

    fn felder(&self) -> Vec<Feld> {
        vec![Feld {
            name: FAMILIEN,
            titel: "Werkzeug-Gruppen",
            art: FeldArt::Text,
            pflicht: false,
            standard: None,
            hilfe: "Leer = alle 255 Werkzeuge anmelden. Sonst eine kommagetrennte Liste, z. B. \
                    „native,direct“; jede Gruppe weniger kostet weniger Kontext. Kennungen: \
                    direct, enhanced, native, artifact, managed, firmware, android, pcap, \
                    flutter, frida, apktool, jeb, adb, browser, electron, javascript-runtime, \
                    application, session. rea weist unbekannte Kennungen selbst ab.",
            link: None,
        }]
    }

    /// Kein Knopf „Verbindung testen“: rea arbeitet nur auf Dateien dieses
    /// Geräts, ohne Adresse und ohne Anmeldung.
    fn verbindungstest(&self) -> bool {
        false
    }

    /// `quiver-rea testen`: Baum bereitstellen und die Laufzeit fragen.
    async fn testen(&self, _profil: &Profil) -> anyhow::Result<String> {
        crate::laufzeit::testen()
    }
}

/// Die Werkzeug-Gruppen, die der User eingetragen hat (leer = alle).
pub fn familien(profil: &Profil) -> Option<String> {
    profil
        .werte
        .get(FAMILIEN)
        .map(|wert| wert.trim().to_string())
        .filter(|wert| !wert.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rea_hat_genau_ein_feld_und_kein_geheimnis() {
        let felder = Rea.felder();
        assert_eq!(Rea.name(), "rea");
        assert_eq!(Rea.titel(), "Reverse Engineering");
        assert_eq!(felder.len(), 1);
        assert_eq!(felder[0].name, "mcp_tool_families");
        assert_eq!(felder[0].art, FeldArt::Text);
        assert!(!felder[0].pflicht);
        // Standard „alle“ heißt: kein Wert, kein Vorgabewert.
        assert_eq!(felder[0].standard, None);
        assert!(matches!(felder[0].art, FeldArt::Text));
        assert!(!matches!(felder[0].art, FeldArt::Passwort));
    }

    #[test]
    fn das_feld_erkl_rt_die_gruppen() {
        let hilfe = Rea.felder()[0].hilfe;
        // Jede bekannte Kennung steht im Hilfetext, damit der User nicht raten muss.
        for gruppe in GRUPPEN {
            assert!(hilfe.contains(gruppe), "„{gruppe}“ fehlt im Hilfetext");
        }
    }

    #[test]
    fn ein_leeres_feld_heisst_alle() {
        let leer = Profil::leer();
        assert_eq!(familien(&leer), None);

        let mut profil = Profil::leer();
        profil.werte.insert(FAMILIEN.to_string(), "  ".to_string());
        assert_eq!(familien(&profil), None);

        profil
            .werte
            .insert(FAMILIEN.to_string(), " native , direct ".to_string());
        assert_eq!(familien(&profil).as_deref(), Some("native , direct"));
    }

    #[test]
    fn der_eintrag_nennt_das_programm_und_die_umgebungsvariable() {
        let eintrag = quiver_tools_kern::eintrag(&Rea, None);
        assert_eq!(eintrag.id, "rea");
        assert_eq!(eintrag.felder.len(), 1);
        let quiver_tools_kern::Laufzeit::Stdio { befehl, umgebung } = &eintrag.laufzeit;
        assert_eq!(befehl, "quiver-rea");
        // Genau der Name, den rea selbst liest.
        assert_eq!(
            umgebung.get("REA_MCP_TOOL_FAMILIES").map(String::as_str),
            Some("${mcp_tool_families}")
        );
    }
}
