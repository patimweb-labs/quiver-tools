// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Das Werkzeug „Power BI“ (SPEC §2): drei Felder, drei Anmeldewege, `testen`.

use std::sync::Arc;

use quiver_tools_kern::{schalter_aus, Bericht, Feld, FeldArt, Profil, Werkzeug};

use crate::anmeldung::{self, BrowserWahl, TresorWahl, Ziel};
use crate::vermittler::{Quelle, Vermittler};

/// Kurzname: Teil des Programms und von `powerbi_profile`.
pub const NAME: &str = "powerbi";
/// Anzeigename im quiver-Fenster und in MCP.
pub const TITEL: &str = "Power BI";

/// Feld: die Anwendungs-ID der App-Registrierung (vom Server).
pub const FELD_CLIENT_ID: &str = "client_id";
/// Feld: der Mandant (Tenant-ID).
pub const FELD_TENANT: &str = "tenant";
/// Feld: Schreiben erlauben – schaltet das Bauen von Modellen frei.
pub const FELD_SCHREIBEN: &str = quiver_tools_kern::FELD_SCHREIBEN;

/// Das Werkzeug Power BI.
#[derive(Debug, Clone, Copy, Default)]
pub struct PowerBi;

impl Werkzeug for PowerBi {
    fn name(&self) -> &'static str {
        NAME
    }

    fn titel(&self) -> &'static str {
        TITEL
    }

    fn beschreibung(&self) -> &'static str {
        "Power BI über die offiziellen Microsoft-Server: Berichte und Semantikmodelle finden, \
         Schema lesen und mit DAX abfragen. Mit dem Schalter „Schreiben erlauben“ auch Modelle \
         bauen und ändern. Angemeldet wird sich einmal im quiver-Fenster über Microsoft Entra ID."
    }

    fn felder(&self) -> Vec<Feld> {
        vec![
            Feld {
                name: FELD_CLIENT_ID,
                titel: "Anwendungs-ID",
                art: FeldArt::Text,
                pflicht: true,
                standard: None,
                hilfe: "Die Client-ID der App-Registrierung deiner Firma in Microsoft Entra \
                        (dieselbe wie bei Microsoft 365, mit den Rechten für Power BI Service). \
                        Gibt die Verwaltung vor.",
                link: None,
            },
            Feld {
                name: FELD_TENANT,
                titel: "Mandant (Tenant-ID)",
                art: FeldArt::Text,
                pflicht: false,
                standard: Some(anmeldung::STANDARD_TENANT),
                hilfe: "Standard `organizations`: der Mandant des Kontos, das sich anmeldet. \
                        Eine feste Tenant-ID verhindert, dass sich jemand mit einem fremden \
                        Konto anmeldet. Der Admin setzt sie im Satz.",
                link: None,
            },
            Feld {
                name: FELD_SCHREIBEN,
                titel: quiver_tools_kern::TITEL_SCHREIBEN,
                art: FeldArt::Schalter,
                pflicht: false,
                standard: Some("aus"),
                hilfe: "Erlaubt, Semantikmodelle zu bauen und zu ändern (Tabellen, Measures, \
                        Beziehungen). Änderungen wirken sofort im Power-BI-Dienst und lassen \
                        sich nicht immer zurücknehmen – vorher das Modell sichern. Lesen geht \
                        immer.",
                link: None,
            },
        ]
    }

    fn felder_vom_server(&self) -> &'static [&'static str] {
        &[FELD_CLIENT_ID, FELD_TENANT]
    }

    fn anmeldung(&self) -> Option<quiver_tools_kern::Anmeldung> {
        Some(quiver_tools_kern::Anmeldung {
            anmelden: vec!["anmelden".to_string()],
            status: vec!["status".to_string()],
            abmelden: vec!["abmelden".to_string()],
        })
    }

    /// Der Knopf „Verbindung testen“: holt die Werkzeugliste des lesenden
    /// Servers und – nur mit Schreibschalter – die des Servers zum Bauen.
    /// Öffnet nie einen Browser und ruft kein Werkzeug auf.
    async fn testen(&self, profil: &Profil) -> anyhow::Result<String> {
        let ziel = Ziel::aus_profil(profil).map_err(anyhow::Error::msg)?;
        let anmeldung = anmeldung::bauen(
            &ziel,
            TresorWahl::aus_umgebung(),
            BrowserWahl::aus(),
            anmeldung::AUFRUF_WARTEN,
        )?;
        let pruefen = |quelle| {
            let vermittler = Vermittler::neu(quelle, &ziel, anmeldung.clone(), Arc::default());
            async move { vermittler.werkzeuge().await.map(|liste| liste.len()) }
        };
        let mut bericht = Bericht::neu();
        // Nacheinander: das erste Token liegt dann für beide im Speicher.
        let anzahl = pruefen(Quelle::Lesen).await?;
        bericht.ok("Berichte und Modelle lesen", format!("{anzahl} Werkzeuge"));
        if schalter_aus(profil.werte.get(FELD_SCHREIBEN).map(String::as_str)) {
            let anzahl = pruefen(Quelle::Bauen).await?;
            bericht.ok("Modelle bauen", format!("{anzahl} Werkzeuge"));
        }
        Ok(bericht.text())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn die_felder_und_wer_sie_setzt() {
        let felder = PowerBi.felder();
        let namen: Vec<_> = felder.iter().map(|feld| feld.name).collect();
        assert_eq!(namen, ["client_id", "tenant", FELD_SCHREIBEN]);
        assert!(felder[0].pflicht);
        assert_eq!(felder[2].standard, Some("aus"));
        assert!(felder.iter().all(|feld| feld.art != FeldArt::Passwort));
        // Schreiben entscheidet der User am Gerät, nicht der Admin.
        assert_eq!(PowerBi.felder_vom_server(), ["client_id", "tenant"]);
    }
}
