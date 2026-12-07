// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Das Werkzeug „Excalidraw“ (Aufgabe 17).
//!
//! Es gibt **keine** Zugangsdaten: das Werkzeug arbeitet auf Dateien in einem
//! Arbeitsordner. Der User trägt im quiver-Fenster nur zwei Dinge ein: den
//! Ordner (Pflicht) und ob geschrieben werden darf (Standard: an).

use quiver_diagramm::ablage::Ablage;
use quiver_tools_kern::{Bericht, Feld, FeldArt, Profil, Werkzeug};

use crate::datei::ENDUNG;

/// Kurzname: Teil der Werkzeugnamen (`excalidraw_status`) und des Programms.
pub const NAME: &str = "excalidraw";
/// Anzeigename im quiver-Fenster und in MCP.
pub const TITEL: &str = "Excalidraw";
/// Feld „Arbeitsordner“.
pub const ORDNER: &str = "folder";
/// Feld „Schreiben erlauben“.
pub const SCHREIBEN: &str = "write";

/// Das Excalidraw-Werkzeug.
#[derive(Debug, Clone, Copy, Default)]
pub struct Excalidraw;

impl Werkzeug for Excalidraw {
    fn name(&self) -> &'static str {
        NAME
    }

    fn titel(&self) -> &'static str {
        TITEL
    }

    fn beschreibung(&self) -> &'static str {
        "Excalidraw-Dateien lokal im Arbeitsordner: aus einer Beschreibung (Knoten, Kanten, \
         Gruppen) erzeugen, lesen, Elemente ändern, hinzufügen und entfernen, als Bild (SVG/PNG) \
         ansehen und in den Arbeitsordner exportieren. Alles ohne Anmeldung und ohne Netz; \
         geöffnet wird die Datei von Hand auf excalidraw.com."
    }

    fn felder(&self) -> Vec<Feld> {
        vec![
            Feld {
                name: ORDNER,
                titel: "Arbeitsordner",
                art: FeldArt::Ordner,
                pflicht: true,
                standard: None,
                hilfe: "In diesem Ordner liegen die Diagramme; Pfade nach außen sind gesperrt.",
                link: None,
            },
            Feld {
                name: SCHREIBEN,
                titel: "Schreiben erlauben",
                art: FeldArt::Schalter,
                pflicht: false,
                standard: Some("an"),
                hilfe: "Erlaubt Anlegen, Ändern, Hinzufügen, Entfernen und Exportieren im \
                        Arbeitsordner. Ist der Schalter aus, ändern die Werkzeuge nichts.",
                link: None,
            },
        ]
    }

    /// Kein Knopf „Verbindung testen“: Excalidraw-Dateien liegen in einem
    /// Ordner dieses Geräts, ohne Adresse, Konto oder Zertifikat.
    fn verbindungstest(&self) -> bool {
        false
    }

    /// `quiver-excalidraw testen`: den Arbeitsordner öffnen und zählen.
    async fn testen(&self, profil: &Profil) -> anyhow::Result<String> {
        let ordner = ordner(profil).ok_or_else(|| {
            anyhow::anyhow!(
                "{} (Feld „{ORDNER}“ fehlt.)",
                quiver_tools_kern::hinweis_zugang(TITEL)
            )
        })?;
        let ablage = Ablage::neu(ordner, ENDUNG)?;
        let dateien = ablage.liste()?;
        let mut bericht = Bericht::neu();
        bericht.ok(
            format!("Arbeitsordner {}", ablage.wurzel().display()),
            format!("{} .{ENDUNG}-Datei(en)", dateien.len()),
        );
        Ok(format!(
            "{}\n- Schreiben ist {}.",
            bericht.text(),
            if schreiben_an(profil) { "an" } else { "aus" }
        ))
    }
}

/// Der Arbeitsordner aus dem Zugang.
pub fn ordner(profil: &Profil) -> Option<&str> {
    profil
        .werte
        .get(ORDNER)
        .map(|wert| wert.trim())
        .filter(|wert| !wert.is_empty())
}

/// Ist der Schalter „schreiben“ an? Fehlt er, gilt sein Standard (an).
pub fn schreiben_an(profil: &Profil) -> bool {
    match profil.werte.get(SCHREIBEN) {
        None => true,
        Some(wert) => !matches!(
            wert.trim().to_ascii_lowercase().as_str(),
            "aus" | "nein" | "false" | "0" | "off"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn profil(werte: &[(&str, &str)]) -> Profil {
        let mut profil = Profil::leer();
        profil.werte = werte
            .iter()
            .map(|(name, wert)| ((*name).to_string(), (*wert).to_string()))
            .collect::<BTreeMap<_, _>>();
        profil
    }

    #[test]
    fn das_werkzeug_hat_genau_zwei_felder_und_keine_zugaenge() {
        let werkzeug = Excalidraw;
        assert_eq!(werkzeug.name(), "excalidraw");
        assert_eq!(werkzeug.titel(), "Excalidraw");
        assert!(
            werkzeug.mehrfach().is_none(),
            "ein Arbeitsordner, keine Liste"
        );
        let felder = werkzeug.felder();
        assert_eq!(
            felder.iter().map(|feld| feld.name).collect::<Vec<_>>(),
            vec!["folder", "write"]
        );
        assert_eq!(felder[0].art, FeldArt::Ordner);
        assert!(felder[0].pflicht);
        assert_eq!(felder[1].art, FeldArt::Schalter);
        assert_eq!(felder[1].standard, Some("an"));
        assert!(felder.iter().all(|feld| !feld.hilfe.is_empty()));
    }

    #[test]
    fn der_schalter_ist_ohne_angabe_an() {
        assert!(schreiben_an(&profil(&[("folder", "/tmp/x")])));
        assert!(schreiben_an(&profil(&[("write", "an")])));
        assert!(!schreiben_an(&profil(&[("write", "aus")])));
        assert!(!schreiben_an(&profil(&[("write", " false ")])));
        assert!(!schreiben_an(&profil(&[("write", "nein")])));
        assert!(schreiben_an(&profil(&[("write", "ja")])));
    }

    #[test]
    fn der_ordner_wird_getrimmt_und_leer_ist_nichts() {
        assert_eq!(ordner(&profil(&[("folder", " /tmp/x ")])), Some("/tmp/x"));
        assert_eq!(ordner(&profil(&[("folder", "   ")])), None);
        assert_eq!(ordner(&profil(&[])), None);
    }

    #[test]
    fn ohne_ordner_sagt_testen_was_fehlt() {
        let laufzeit = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let fehler = laufzeit
            .block_on(Excalidraw.testen(&profil(&[])))
            .unwrap_err();
        assert!(fehler.to_string().contains("quiver-Fenster"), "{fehler}");
    }

    /// Die erste Zeile von `testen` ist die Zusammenfassung für das
    /// quiver-Fenster; die Zahl der Dateien steht darin.
    #[test]
    fn testen_meldet_ordnung_und_dateien_in_der_ersten_zeile() {
        let ordner = tempfile::tempdir().unwrap();
        std::fs::write(ordner.path().join("a.excalidraw"), b"{}").unwrap();
        let laufzeit = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let text = laufzeit
            .block_on(
                Excalidraw.testen(&profil(&[("folder", &ordner.path().display().to_string())])),
            )
            .expect("testen");
        let erste = text.lines().next().unwrap_or_default();
        assert!(erste.starts_with("OK · Arbeitsordner "), "{text}");
        assert!(erste.contains("1 .excalidraw-Datei(en)"), "{text}");
        assert!(erste.ends_with(" ms"), "{text}");
        assert!(text.contains("Schreiben ist an"), "{text}");
    }
}
