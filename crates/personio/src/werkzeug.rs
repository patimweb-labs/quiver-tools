// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Das Werkzeug „Personio“ (SPEC §2): zwei Felder, Anmeldung im Browser,
//! `testen`.

use std::sync::Arc;

use m365_anmeldung::{Browser, KeinBrowser, Tresor};
use quiver_tools_kern::{Bericht, Feld, FeldArt, Profil, Werkzeug, Zugang};

use crate::anmeldung::{self, Anmeldung, Ziel};
use crate::vermittler::Vermittler;

/// Kurzname: Teil des Programms und von `personio_profile`.
pub const NAME: &str = "personio";
/// Anzeigename im quiver-Fenster und in MCP.
pub const TITEL: &str = "Personio";

/// Feld: die OAuth-Client-ID aus Personio (kein Geheimnis, kein Secret).
pub const FELD_CLIENT_ID: &str = "client_id";
/// Feld: Schreiben erlauben – schaltet das verändernde Werkzeug frei.
pub const FELD_SCHREIBEN: &str = quiver_tools_kern::FELD_SCHREIBEN;

/// Wo die OAuth-Client-ID in Personio steht.
pub const HILFE_LINK: (&str, &str) = (
    "Personio-Hilfe",
    "https://support.personio.de/hc/de/articles/38314656674333-Personio-MCP-Server-einrichten",
);

/// Das Werkzeug Personio.
#[derive(Debug, Clone, Copy, Default)]
pub struct Personio;

impl Werkzeug for Personio {
    fn name(&self) -> &'static str {
        NAME
    }

    fn titel(&self) -> &'static str {
        TITEL
    }

    fn beschreibung(&self) -> &'static str {
        "Personio (HR) über den offiziellen Personio-MCP: Mitarbeitende, Abwesenheiten, \
         Abteilungen, Teams, Gehälter, Bewerbungen lesen. Mit dem Schalter „Schreiben erlauben“ \
         auch einen Abwesenheitsantrag stellen. Angemeldet wird sich einmal im quiver-Fenster im \
         Browser mit dem eigenen Personio-Konto."
    }

    fn felder(&self) -> Vec<Feld> {
        vec![
            Feld {
                name: FELD_CLIENT_ID,
                titel: "OAuth-Client-ID",
                art: FeldArt::Text,
                pflicht: true,
                standard: None,
                hilfe: "In Personio unter Persönliche Einstellungen → Personio MCP → Andere \
                        Clients die OAuth-Client-ID kopieren und hier einfügen. Sie ist kein \
                        Geheimnis; ein Client-Secret gibt es nicht. Voraussetzung: Ein Admin hat \
                        Personio MCP unter Einstellungen → Konto & Support → KI-Funktionen \
                        eingeschaltet (Tarif Core Pro).",
                link: Some(HILFE_LINK),
            },
            Feld {
                name: FELD_SCHREIBEN,
                titel: quiver_tools_kern::TITEL_SCHREIBEN,
                art: FeldArt::Schalter,
                pflicht: false,
                standard: Some("aus"),
                hilfe: "Erlaubt das verändernde Werkzeug des Personio-MCP (Abwesenheitsantrag \
                        stellen). Anträge brauchen in Personio weiterhin ihre Genehmigung. \
                        Standard: aus – lesende Werkzeuge sind nicht betroffen.",
                link: None,
            },
        ]
    }

    fn anmeldung(&self) -> Option<quiver_tools_kern::Anmeldung> {
        Some(quiver_tools_kern::Anmeldung {
            anmelden: vec!["anmelden".to_string()],
            status: vec!["status".to_string()],
            abmelden: vec!["abmelden".to_string()],
        })
    }

    /// Der Knopf „Verbindung testen“: holt die Werkzeugliste des Personio-MCP.
    /// Öffnet nie einen Browser und ruft kein Werkzeug auf.
    async fn testen(&self, profil: &Profil) -> anyhow::Result<String> {
        let ziel = Ziel::aus_profil(profil).map_err(anyhow::Error::msg)?;
        let anmeldung = Anmeldung::neu(
            ziel,
            crate::tresor::aus_umgebung(),
            Arc::new(KeinBrowser::neu()),
        )?;
        let vermittler = Vermittler::neu(anmeldung, Arc::default());
        let anzahl = vermittler
            .werkzeuge()
            .await
            .map_err(anyhow::Error::new)?
            .len();
        let mut bericht = Bericht::neu();
        bericht.ok("Personio-MCP", format!("{anzahl} Werkzeuge"));
        Ok(bericht.text())
    }
}

/// Die Anmeldung aus einem Zugang: Adresse, Client-ID und Tresor.
///
/// `None`, wenn der Zugang unvollständig oder die Adresse unbrauchbar ist –
/// dann antwortet jedes Werkzeug mit dem Hinweis auf das quiver-Fenster.
pub fn anmeldung_aus_zugang(
    zugang: &Zugang,
    tresor: Arc<dyn Tresor>,
    browser: Arc<dyn Browser>,
) -> Option<Anmeldung> {
    let profil = zugang.profil().ok()?;
    let ziel = Ziel::aus_profil(&profil)
        .inspect_err(|fehler| tracing::warn!(%fehler, "Kein Ziel für Personio"))
        .ok()?;
    Anmeldung::neu(ziel, tresor, browser)
        .inspect_err(|fehler| tracing::warn!(%fehler, "Anmeldung baut nicht"))
        .ok()
}

/// Die Anmeldung, wie `anmelden`, `status` und `abmelden` sie brauchen.
pub fn anmeldung_aus_profil(
    profil: &Profil,
    tresor: Arc<dyn Tresor>,
    browser: Arc<dyn Browser>,
) -> anyhow::Result<Anmeldung> {
    let ziel = Ziel::aus_profil(profil).map_err(anyhow::Error::msg)?;
    anmeldung::Anmeldung::neu(ziel, tresor, browser)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn die_felder_sind_client_id_und_schreibschalter() {
        let felder = Personio.felder();
        let namen: Vec<_> = felder.iter().map(|feld| feld.name).collect();
        assert_eq!(namen, [FELD_CLIENT_ID, FELD_SCHREIBEN]);
        assert!(felder[0].pflicht);
        // Die Client-ID ist kein Geheimnis: Personio gibt kein Secret heraus.
        assert_eq!(felder[0].art, FeldArt::Text);
        assert!(felder[0].link.is_some());
        assert_eq!(felder[1].standard, Some("aus"));
        // Die Client-ID trägt der User ein, nicht der Admin im Satz: sie steht
        // in seinen persönlichen Einstellungen.
        assert!(Personio.felder_vom_server().is_empty());
    }

    #[test]
    fn der_eintrag_traegt_die_anmeldung() {
        let anmeldung = Personio.anmeldung().expect("Anmeldung");
        assert_eq!(anmeldung.anmelden, ["anmelden"]);
        assert_eq!(anmeldung.status, ["status"]);
        assert_eq!(anmeldung.abmelden, ["abmelden"]);
    }
}
