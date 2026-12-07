// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Das Werkzeug „Skills“ (Aufgabe 22).
//!
//! Es gibt **keine** Zugangsdaten: die Skills liegen im Programm. Der User
//! entscheidet im quiver-Fenster über zwei Dinge:
//!
//! | Feld | Bedeutung |
//! |---|---|
//! | `install` | dürfen `skill_install` und `skill_uninstall` überhaupt erscheinen? Standard **aus** |
//! | `filter` | Kategorien oder Namen, kommagetrennt; leer heißt alle |

use quiver_tools_kern::{Bericht, Feld, FeldArt, Profil, Werkzeug};

use crate::katalog::Katalog;

/// Kurzname: Teil der Werkzeugnamen (`skills_list`) und des Programms.
pub const NAME: &str = "skills";
/// Anzeigename im quiver-Fenster und in MCP.
pub const TITEL: &str = "Skills";
/// Feld „Installieren erlauben“ (Standard aus).
pub const INSTALL: &str = "install";
/// Feld „Filter“ (Kategorien oder Namen).
pub const FILTER: &str = "filter";

/// Das Skills-Werkzeug.
#[derive(Debug, Clone, Copy, Default)]
pub struct Skills;

impl Werkzeug for Skills {
    fn name(&self) -> &'static str {
        NAME
    }

    fn titel(&self) -> &'static str {
        TITEL
    }

    fn beschreibung(&self) -> &'static str {
        "Agent-Skills aus eingebetteten Quellen lesen und auf Wunsch in den Skill-Ordner eines \
         Agenten legen. Alles ohne Anmeldung und ohne Netz; die Quellen stecken im Programm und \
         werden nie ausgeführt."
    }

    fn felder(&self) -> Vec<Feld> {
        vec![
            Feld {
                name: INSTALL,
                titel: "Installieren erlauben",
                art: FeldArt::Schalter,
                pflicht: false,
                standard: Some("aus"),
                hilfe: "Erlaubt das Ablegen eines Skills in den Skills-Ordner von Claude Code \
                        oder pi und das Entfernen eines so abgelegten Skills. Ist der Schalter \
                        aus, gibt es diese beiden Werkzeuge nicht.",
                link: None,
            },
            Feld {
                name: FILTER,
                titel: "Filter",
                art: FeldArt::Text,
                pflicht: false,
                standard: None,
                hilfe: "Kategorien oder Namen, kommagetrennt (z. B. „engineering, tdd“). Leer \
                        bedeutet: alle Skills.",
                link: None,
            },
        ]
    }

    /// Kein Knopf „Verbindung testen“: die Skills sind in das Programm
    /// eingebettet; es gibt keine Adresse und kein Konto.
    fn verbindungstest(&self) -> bool {
        false
    }

    /// `quiver-skills testen`: zählen, was eingebettet ist, und den Schalter
    /// nennen. Es gibt nichts zu verbinden – der Test ist eine Auskunft.
    async fn testen(&self, profil: &Profil) -> anyhow::Result<String> {
        let filter = profil.werte.get(FILTER).cloned().unwrap_or_default();
        let katalog = Katalog::aus_filter(&filter);
        if katalog.anzahl() == 0 {
            anyhow::bail!("{}", crate::fehler::Fehler::LeererFilter(filter.clone()));
        }
        let quellen = katalog
            .quellen()
            .iter()
            .map(|quelle| format!("{}@{} ({})", quelle.id, quelle.commit, quelle.lizenz))
            .collect::<Vec<_>>()
            .join(", ");
        let filter = if katalog.filter().is_empty() {
            "keiner".to_string()
        } else {
            katalog.filter()
        };
        let mut bericht = Bericht::neu();
        bericht.ok(
            format!("{} Skills", katalog.anzahl()),
            format!("Filter {filter}"),
        );
        Ok(format!(
            "{}\n- Quellen: {quellen}; Installieren ist {}.",
            bericht.text(),
            if install_an(profil) { "an" } else { "aus" }
        ))
    }
}

/// Ist der Schalter `install` ausdrücklich eingeschaltet?
///
/// Den Schalter liest der Kern: nur `true`, `an`, `ja`, `1`, `ein` oder `on`
/// zählen. Ohne Feld und bei jedem anderen Wert bleibt er aus.
pub fn install_an(profil: &Profil) -> bool {
    quiver_tools_kern::schalter_aus(profil.werte.get(INSTALL).map(String::as_str))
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
    fn das_werkzeug_hat_genau_zwei_felder() {
        let felder = Skills.felder();
        assert_eq!(
            felder.iter().map(|feld| feld.name).collect::<Vec<_>>(),
            vec![INSTALL, FILTER]
        );
        assert_eq!(felder[0].art, FeldArt::Schalter);
        assert_eq!(felder[0].standard, Some("aus"));
        assert_eq!(felder[1].art, FeldArt::Text);
        assert!(felder.iter().all(|feld| !feld.hilfe.is_empty()));
        assert!(Skills.mehrfach().is_none());
    }

    #[test]
    fn der_installationsschalter_ist_im_zweifel_aus() {
        assert!(!install_an(&profil(&[])));
        assert!(!install_an(&profil(&[(INSTALL, "false")])));
        assert!(install_an(&profil(&[(INSTALL, "true")])));
        assert!(install_an(&profil(&[(INSTALL, " an ")])));
    }

    #[test]
    fn testen_zaehlt_die_skills_und_nennt_den_schalter() {
        let laufzeit = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let meldung = laufzeit.block_on(Skills.testen(&profil(&[]))).unwrap();
        let erste = meldung.lines().next().unwrap_or_default();
        // Die erste Zeile ist die Zusammenfassung für das quiver-Fenster.
        assert!(erste.starts_with("OK · "), "{meldung}");
        assert!(erste.contains(" Skills · Filter keiner · "), "{meldung}");
        assert!(erste.ends_with(" ms"), "{meldung}");
        assert!(meldung.contains("mattpocock@"), "{meldung}");
        assert!(meldung.contains("Installieren ist aus"), "{meldung}");

        let gefiltert = laufzeit
            .block_on(Skills.testen(&profil(&[(FILTER, "misc")])))
            .unwrap();
        assert!(gefiltert.contains("Filter misc"), "{gefiltert}");

        let leer = laufzeit.block_on(Skills.testen(&profil(&[(FILTER, "quatsch")])));
        assert!(leer.is_err(), "{leer:?}");
    }
}
