// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Das Werkzeug „Dynamics 365" (SPEC §2).
//!
//! Drei Felder im quiver-Fenster, sonst nichts:
//!
//! | Feld | Warum |
//! |---|---|
//! | [`FELD_URL`] | die Organisation; daraus entstehen Web API **und** Token-Audience |
//! | [`FELD_TENANT`] | welcher Mandant sich anmeldet (leer: das Konto entscheidet) |
//! | [`FELD_SCHREIBEN`] | ohne diesen Schalter ändert kein Agent etwas (Standard: aus) |
//!
//! Zugangsdaten gibt es keine: die Anmeldung läuft über Entra ID im Browser
//! (siehe [`crate::anmeldung`]), ausgelöst im quiver-Fenster über den Knopf
//! „Anmelden“ – nie aus einem Werkzeugaufruf.

use std::time::Duration;

use quiver_tools_kern::{Bericht, Feld, FeldArt, Profil, Werkzeug};

use crate::anmeldung::{self, BrowserWahl, TresorWahl};
use crate::client::Dataverse;

/// Kurzname: Teil der Werkzeugnamen (`dynamics_kunden`) und des Programms.
pub const NAME: &str = "dynamics";
/// Anzeigename im quiver-Fenster und in MCP.
pub const TITEL: &str = "Dynamics 365";

/// Feld: die Anwendungs-ID der App-Registrierung (vom Server).
pub const FELD_CLIENT_ID: &str = "client_id";
/// Feld: die Organisations-URL.
pub const FELD_URL: &str = "url";
/// Feld: der Mandant (Tenant-ID).
pub const FELD_TENANT: &str = "tenant";
/// Feld: Schreiben erlauben.
pub const FELD_SCHREIBEN: &str = "schreiben";

/// Der Hinweis, den ein gesperrtes Werkzeug zurückgibt.
pub fn hinweis_gesperrt(werkzeug: &str) -> String {
    format!(
        "„{werkzeug}“ ändert etwas in Dynamics 365. Bitte im quiver-Fenster unter Tools → \
         {TITEL} das Feld „{TITEL_SCHREIBEN}“ einschalten – ohne diesen Schalter geht keine \
         ändernde Anfrage hinaus."
    )
}

/// Die Beschriftung des Schalters (aus dem Kern, damit alle Tools gleich heißen).
pub const TITEL_SCHREIBEN: &str = quiver_tools_kern::TITEL_SCHREIBEN;

/// Das Werkzeug Dynamics 365.
#[derive(Debug, Clone, Copy, Default)]
pub struct Dynamics;

impl Werkzeug for Dynamics {
    fn name(&self) -> &'static str {
        NAME
    }

    fn titel(&self) -> &'static str {
        TITEL
    }

    fn beschreibung(&self) -> &'static str {
        "Dynamics 365 Sales über die Dataverse-Web API: Kunden, Kontakte, Verkaufschancen, Leads \
         und den Verlauf lesen. Notizen und Aufgaben anlegen nur, wenn der Schalter „schreiben“ \
         an ist. Angemeldet wird sich einmal im quiver-Fenster über Microsoft Entra ID."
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
                        (dieselbe wie bei Microsoft 365, mit dem Recht Dynamics CRM → \
                        user_impersonation). Gibt die Verwaltung vor.",
                link: None,
            },
            Feld {
                name: FELD_URL,
                titel: "Adresse",
                art: FeldArt::Url,
                pflicht: true,
                standard: None,
                hilfe: "Die Adresse eurer Organisation, z. B. \
                        https://crm-neoimpulse.crm4.dynamics.com – die App-Adresse aus dem \
                        Browser darf hineinkopiert werden, Pfad und Abfrage werden verworfen. \
                        Der Admin setzt sie im Satz, für alle Geräte gleich.",
                link: None,
            },
            Feld {
                name: FELD_TENANT,
                titel: "Mandant (Tenant-ID)",
                art: FeldArt::Text,
                pflicht: false,
                standard: Some(crate::umgebung::STANDARD_TENANT),
                hilfe: "Standard `organizations`: der Mandant des Kontos, das sich anmeldet. \
                        Eine feste Tenant-ID verhindert, dass sich jemand mit einem fremden \
                        Konto anmeldet. Der Admin setzt sie im Satz.",
                link: None,
            },
            Feld {
                name: FELD_SCHREIBEN,
                titel: TITEL_SCHREIBEN,
                art: FeldArt::Schalter,
                pflicht: false,
                standard: Some("aus"),
                hilfe: "Erlaubt Notizen und Aufgaben anzulegen. Lesen geht immer. Diesen \
                        Schalter setzt der User am Gerät, nicht der Admin.",
                link: None,
            },
        ]
    }

    /// `url` und `tenant` sind für alle Geräte einer Firma gleich – sie gehören
    /// in den Satz (Quelle `server`), nicht in die Konfiguration jedes Users.
    fn felder_vom_server(&self) -> &'static [&'static str] {
        &[FELD_CLIENT_ID, FELD_URL, FELD_TENANT]
    }

    /// Die drei Wege, die quiver im Fenster als Knopf anbietet.
    fn anmeldung(&self) -> Option<quiver_tools_kern::Anmeldung> {
        Some(quiver_tools_kern::Anmeldung {
            anmelden: vec!["anmelden".to_string()],
            status: vec!["status".to_string()],
            abmelden: vec!["abmelden".to_string()],
        })
    }

    /// `quiver-dynamics testen` – der Knopf „Verbindung testen“ im
    /// quiver-Fenster (docs/verbindung.md).
    ///
    /// Öffnet **keinen** Browser: der Client wartet höchstens 30 s, eine
    /// Anmeldung dauert länger. Ohne gültige Anmeldung kommt die rote Zeile mit
    /// dem Hinweis auf „Anmelden“; mit Anmeldung `WhoAmI` und die Zeile
    /// `OK · <Organisation> · <Konto> · <ms> ms`.
    async fn testen(&self, profil: &Profil) -> anyhow::Result<String> {
        let ziel =
            anmeldung::Ziel::aus_profil(profil).map_err(|fehler| anyhow::anyhow!("{fehler}"))?;
        let anmeldung = anmeldung::bauen(
            &ziel,
            TresorWahl::aus_umgebung(),
            BrowserWahl::aus_wert(None),
            anmeldung::AUFRUF_WARTEN,
        )?;
        let client = Dataverse::neu(ziel.api_basis(), anmeldung)?;
        let konto = client
            .konto()
            .await
            .map_err(|fehler| anyhow::anyhow!("{fehler}"))?;
        let mut bericht = Bericht::neu();
        bericht.ok(host(&ziel.ursprung), konto.kurz());
        Ok(bericht.text())
    }
}

/// Der Host einer Organisations-URL für die Zeile im Fenster.
fn host(ursprung: &str) -> &str {
    ursprung
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or(ursprung)
}

impl BrowserWahl {
    /// Ein Browser, der wirklich aufgeht – nur für `anmelden`, also für einen
    /// Menschen am Gerät, der auf „Anmelden“ geklickt hat.
    pub fn mit_browser() -> Self {
        BrowserWahl::aus_wert(Some("erlaubt"))
    }
}

/// Die Wartezeit eines Werkzeugaufrufs (Tests dürfen sie kürzen).
pub fn aufruf_warten() -> Duration {
    anmeldung::AUFRUF_WARTEN
}

#[cfg(test)]
mod tests {
    use super::*;
    use quiver_tools_kern::hinweis_zugang;

    #[test]
    fn das_werkzeug_beschreibt_seine_felder() {
        let werkzeug = Dynamics;
        assert_eq!(werkzeug.name(), "dynamics");
        assert_eq!(werkzeug.titel(), "Dynamics 365");
        assert!(werkzeug.beschreibung().contains("Dataverse"));
        assert!(werkzeug.beschreibung().contains("schreiben"));

        let felder = werkzeug.felder();
        assert_eq!(
            felder.iter().map(|feld| feld.name).collect::<Vec<_>>(),
            vec!["client_id", "url", "tenant", "schreiben"]
        );
        // Wie bei quiver-m365: keine eingebaute Anwendungs-ID.
        assert_eq!(felder[0].art, FeldArt::Text);
        assert!(felder[0].pflicht);
        assert_eq!(felder[0].standard, None);
        assert_eq!(felder[1].art, FeldArt::Url);
        assert!(felder[1].pflicht);
        assert_eq!(felder[1].standard, None);
        assert_eq!(felder[2].art, FeldArt::Text);
        assert!(!felder[2].pflicht);
        // Wie bei quiver-m365: der Mandant hat einen Standard.
        assert_eq!(felder[2].standard, Some("organizations"));
        assert_eq!(felder[3].art, FeldArt::Schalter);
        assert_eq!(felder[3].standard, Some("aus"));
        // Alle Hilfe-Texte erklären das Feld, keiner ist leer.
        assert!(felder.iter().all(|feld| !feld.hilfe.is_empty()));
        // Kein Feld ist ein Geheimnis: es gibt keine Zugangsdaten.
        assert!(felder.iter().all(|feld| feld.art != FeldArt::Passwort));
    }

    #[test]
    fn die_adresse_und_der_mandant_kommen_vom_server() {
        // Für alle Geräte gleich → Satz (der Admin setzt sie), nicht der User.
        assert_eq!(
            Dynamics.felder_vom_server(),
            &["client_id", "url", "tenant"]
        );
        // Der Schreibschalter bleibt eine Entscheidung des Users am Gerät.
        assert!(!Dynamics.felder_vom_server().contains(&FELD_SCHREIBEN));
    }

    #[test]
    fn das_werkzeug_hat_genau_die_drei_anmeldewege() {
        let anmeldung = Dynamics.anmeldung().expect("Anmeldung nötig");
        assert_eq!(anmeldung.anmelden, vec!["anmelden".to_string()]);
        assert_eq!(anmeldung.status, vec!["status".to_string()]);
        assert_eq!(anmeldung.abmelden, vec!["abmelden".to_string()]);
    }

    #[test]
    fn der_hinweis_nennt_das_feld_und_das_fenster() {
        let text = hinweis_gesperrt("dynamics_notiz_anlegen");
        assert!(text.contains("dynamics_notiz_anlegen"), "{text}");
        assert!(text.contains("quiver-Fenster"), "{text}");
        assert!(text.contains("Schreiben erlauben"), "{text}");
    }

    #[test]
    fn die_zeile_nennt_den_host_ohne_schema() {
        assert_eq!(
            host("https://crm-neoimpulse.crm4.dynamics.com"),
            "crm-neoimpulse.crm4.dynamics.com"
        );
        assert_eq!(host("http://127.0.0.1:8080"), "127.0.0.1:8080");
    }

    /// Der Knopf „Verbindung testen“ öffnet nie einen Browser: ohne Anmeldung
    /// kommt sofort die Zeile mit dem Hinweis auf „Anmelden“.
    #[tokio::test]
    async fn testen_ohne_anmeldung_nennt_den_knopf_und_oeffnet_nichts() {
        let mut profil = Profil::leer();
        for (name, wert) in [
            (FELD_CLIENT_ID, "test-client"),
            (FELD_URL, "https://contoso.crm.dynamics.com"),
        ] {
            profil.werte.insert(name.to_string(), wert.to_string());
        }
        // Speicher-Tresor: nie die echte Datei des Users.
        std::env::set_var("DYNAMICS_VAULT", "memory");
        let fehler = Dynamics.testen(&profil).await.unwrap_err().to_string();
        assert!(fehler.contains("Anmelden"), "{fehler}");
        assert!(
            fehler.contains("bitte") || fehler.contains("Bitte"),
            "{fehler}"
        );
    }

    #[test]
    fn es_gibt_keine_mehrfach_zugaenge() {
        assert_eq!(Dynamics.mehrfach(), None);
    }

    #[test]
    fn hinweis_bei_fehlendem_zugang_nennt_den_titel() {
        let text = hinweis_zugang(TITEL);
        assert!(text.contains("Zugang fehlt"), "{text}");
        assert!(text.contains("Dynamics 365"), "{text}");
    }
}
