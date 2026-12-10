// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Die Anmeldung an Microsoft Entra ID für Dynamics 365.
//!
//! Es ist **dieselbe** Anmeldung wie bei Microsoft 365 (Authorization Code +
//! PKCE, Loopback, öffentlicher Client ohne Secret) – nur mit einem anderen
//! Ziel: statt Graph ist die Audience die Organisations-URL
//! (`https://<org>/user_impersonation`). Deshalb kommt die Umsetzung aus
//! [`m365_anmeldung`]; dieses Modul legt nur fest, *wofür* angemeldet wird und
//! wo das Refresh-Token liegt.
//!
//! | Frage | Antwort hier |
//! |---|---|
//! | Wofür? | [`Ziel`]: Organisations-URL und Mandant aus dem Zugang |
//! | Welche Scopes? | [`umgebung::scopes`] – die Organisation, nie Graph |
//! | Wo liegt das Refresh-Token? | [`TresorWahl`] – ein **eigener** Tresor, nicht der von `quiver-m365` |
//! | Darf ein Browser aufgehen? | [`BrowserWahl`] – im MCP-Betrieb nie |
//!
//! Warum ein eigener Tresor (ADR 0020 §3): unter quiver bekommt jedes
//! Programm seinen eigenen Datenordner und seinen eigenen Schlüssel vom Client
//! (SPEC §2e). Ein Tresor, den zwei Programme teilen, ist damit nicht lesbar –
//! und der Umzug vom alten Ort `…/quiver-m365/tresor` gehört allein
//! `quiver-m365`. Der User meldet sich darum für Dynamics 365 **einmal eigens**
//! an; Abmelden hier lässt Microsoft 365 unberührt.

use std::time::Duration;

use m365_anmeldung::{
    Browser as BrowserTrait, DateiTresor, EntraAnmeldung, KeinBrowser, Konfig, OeffneBrowser,
    SpeicherTresor, Tresor as TresorTrait,
};
use quiver_tools_kern::Profil;

use crate::fehler::DynamicsFehler;
use crate::umgebung::{self, PRAEFIX};
use crate::werkzeug::{FELD_CLIENT_ID, FELD_TENANT, FELD_URL};

/// Der Programmname: Ordner des eigenen Tresors (ohne quiver).
pub const PROGRAMM: &str = "quiver-dynamics";

/// So lange wartet `quiver-dynamics anmelden` auf die Rückleitung aus dem
/// Browser: der User sitzt davor, nicht ein Agent.
pub const ANMELDEN_WARTEN: Duration = Duration::from_secs(300);

/// So lange bleibt der Lauscher beim Anmelden höchstens offen.
pub const ANMELDEN_LAUSCHER: Duration = Duration::from_secs(600);

/// So lange wartet ein Werkzeugaufruf auf eine laufende Anmeldung (MCP-Betrieb:
/// der Browser ist zu, es wird sofort geantwortet).
pub const AUFRUF_WARTEN: Duration = Duration::from_secs(45);

/// Die fertige Anmeldung dieses Werkzeugs.
pub type Anmeldung = EntraAnmeldung<TresorWahl, BrowserWahl>;

/// Wohin angemeldet wird: eine Organisation, ein Mandant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ziel {
    /// Der Ursprung, z. B. `https://crm-neoimpulse.crm4.dynamics.com`.
    pub ursprung: String,
    /// Mandanten-ID oder `organizations`.
    pub mandant: String,
    /// Die Anwendungs-ID der App-Registrierung (vom Server, Pflicht).
    pub client_id: String,
}

impl Ziel {
    /// Aus dem Zugang: `url` und `tenant`. Die App-Adresse aus dem Browser darf
    /// eingetragen sein – Pfad und Abfrage fallen weg.
    pub fn aus_profil(profil: &Profil) -> Result<Ziel, DynamicsFehler> {
        let roh = profil
            .werte
            .get(FELD_URL)
            .map(String::as_str)
            .ok_or_else(|| DynamicsFehler::Adresse {
                text: format!(
                    "Im quiver-Fenster unter Tools → Dynamics 365 fehlt das Feld „Adresse“ \
                     ({PRAEFIX}_URL)."
                ),
            })?;
        let ursprung = umgebung::organisation(roh).map_err(|fehler| DynamicsFehler::Adresse {
            text: fehler.to_string(),
        })?;
        let client_id = profil
            .werte
            .get(FELD_CLIENT_ID)
            .map(|wert| wert.trim().to_string())
            .filter(|wert| !wert.is_empty())
            .ok_or_else(|| DynamicsFehler::Adresse {
                text: format!(
                    "Für Dynamics 365 fehlt die Anwendungs-ID ({PRAEFIX}_CLIENT_ID). Sie kommt \
                     von deiner Firma – bitte in der Verwaltung beim Eintrag „Dynamics 365“ \
                     vorgeben lassen."
                ),
            })?;
        Ok(Ziel {
            ursprung,
            mandant: umgebung::mandant(profil.werte.get(FELD_TENANT).map(String::as_str)),
            client_id,
        })
    }

    /// Die Web-API zu diesem Ziel.
    pub fn api_basis(&self) -> String {
        umgebung::api_basis(&self.ursprung)
    }
}

/// Wo das Refresh-Token liegt.
pub enum TresorWahl {
    /// Eigene verschlüsselte Datei (Standard).
    Datei(DateiTresor),
    /// Nur im Arbeitsspeicher (Tests, Entwicklung, `DYNAMICS_VAULT=memory`).
    Speicher(SpeicherTresor),
}

impl TresorWahl {
    /// Die reine Regel: `memory` oder `speicher` (Groß-/Kleinschreibung egal)
    /// → Speicher, alles andere → Datei.
    pub fn aus_wert(roh: Option<&str>) -> Self {
        match roh.map(|wert| wert.trim().to_ascii_lowercase()) {
            Some(wert) if wert == "memory" || wert == "speicher" => {
                Self::Speicher(SpeicherTresor::neu())
            }
            _ => Self::Datei(DateiTresor::fuer_programm(PROGRAMM)),
        }
    }

    /// `DYNAMICS_VAULT` aus der Umgebung; `DYNAMICS_TRESOR` gilt als alter
    /// Name weiter (docs/environment.md).
    pub fn aus_umgebung() -> Self {
        let roh = quiver_tools_kern::umgebung::env_with_legacy(
            &format!("{PRAEFIX}_VAULT"),
            &format!("{PRAEFIX}_TRESOR"),
        );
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

impl TresorTrait for TresorWahl {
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

/// Darf im MCP-Betrieb ein Browser aufgehen? Standard: **nein**.
///
/// Die Anmeldung löst der User im quiver-Fenster aus (Knopf „Anmelden“), nie
/// ein Agent über einen Werkzeugaufruf. Wer das Programm ohne quiver benutzt,
/// wählt mit `DYNAMICS_BROWSER=erlaubt` das alte Verhalten.
pub enum BrowserWahl {
    /// `DYNAMICS_BROWSER=erlaubt`.
    Erlaubt(OeffneBrowser),
    /// Standard: kein Browser, Anmeldung nur über `quiver-dynamics anmelden`.
    Aus(KeinBrowser),
}

impl BrowserWahl {
    /// Die reine Regel: `erlaubt` → Browser, alles andere → keiner.
    pub fn aus_wert(roh: Option<&str>) -> Self {
        match roh.map(|wert| wert.trim().to_ascii_lowercase()) {
            Some(wert) if wert == "erlaubt" => Self::Erlaubt(OeffneBrowser::neu()),
            _ => Self::Aus(KeinBrowser::neu()),
        }
    }

    /// `DYNAMICS_BROWSER` aus der Umgebung.
    pub fn aus_umgebung() -> Self {
        let roh = umgebung::wert(&format!("{PRAEFIX}_BROWSER"));
        Self::aus_wert(roh.as_deref())
    }

    /// Darf ein Browser aufgehen?
    pub fn erlaubt(&self) -> bool {
        matches!(self, Self::Erlaubt(_))
    }

    /// Nur für Tests und Logs: welcher Betrieb ist es?
    pub fn name(&self) -> &'static str {
        match self {
            Self::Erlaubt(_) => "erlaubt",
            Self::Aus(_) => "aus",
        }
    }
}

impl BrowserTrait for BrowserWahl {
    fn oeffnen(&self, url: &str) -> anyhow::Result<()> {
        match self {
            Self::Erlaubt(browser) => browser.oeffnen(url),
            Self::Aus(browser) => browser.oeffnen(url),
        }
    }
}

/// Die Entra-Konfiguration für ein Ziel.
pub fn konfig(ziel: &Ziel, warten: Duration) -> Konfig {
    Konfig {
        client_id: ziel.client_id.clone(),
        tenant: ziel.mandant.clone(),
        scopes: umgebung::scopes(&ziel.ursprung),
        authority: umgebung::authority(),
        warten,
        lauscher_hoechstens: ANMELDEN_LAUSCHER,
    }
}

/// Baut die Anmeldung: Konfiguration, Tresor, Browser.
///
/// Ist der Browser nicht erlaubt, antwortet jeder Aufruf ohne gültiges Token
/// sofort mit [`DynamicsFehler::NichtAngemeldet`] – es öffnet sich nichts.
pub fn bauen(
    ziel: &Ziel,
    tresor: TresorWahl,
    browser: BrowserWahl,
    warten: Duration,
) -> anyhow::Result<Anmeldung> {
    let erlaubt = browser.erlaubt();
    let anmeldung = EntraAnmeldung::mit_praefix(konfig(ziel, warten), tresor, browser, PRAEFIX)?;
    Ok(if erlaubt {
        anmeldung
    } else {
        anmeldung.ohne_browser()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profil(werte: &[(&str, &str)]) -> Profil {
        let mut profil = Profil::leer();
        for (name, wert) in werte {
            profil
                .werte
                .insert((*name).to_string(), (*wert).to_string());
        }
        profil
    }

    #[test]
    fn das_ziel_nimmt_die_app_adresse_aus_dem_browser() {
        let ziel = Ziel::aus_profil(&profil(&[
            (FELD_CLIENT_ID, "test-client"),
            (
                FELD_URL,
                "https://crm-neoimpulse.crm4.dynamics.com/main.aspx?appid=3530be26&forceUCI=1",
            ),
        ]))
        .unwrap();
        assert_eq!(ziel.ursprung, "https://crm-neoimpulse.crm4.dynamics.com");
        assert_eq!(ziel.mandant, "organizations");
        assert_eq!(
            ziel.api_basis(),
            "https://crm-neoimpulse.crm4.dynamics.com/api/data/v9.2"
        );
    }

    #[test]
    fn der_mandant_kommt_aus_dem_zugang() {
        let ziel = Ziel::aus_profil(&profil(&[
            (FELD_CLIENT_ID, "test-client"),
            (FELD_URL, "https://contoso.crm.dynamics.com"),
            (FELD_TENANT, "3c8a65a5-573a-4e62-b56c-748f9c048488"),
        ]))
        .unwrap();
        assert_eq!(ziel.mandant, "3c8a65a5-573a-4e62-b56c-748f9c048488");
    }

    #[test]
    fn ohne_anwendungs_id_gibt_es_kein_ziel() {
        let fehler = Ziel::aus_profil(&profil(&[(FELD_URL, "https://contoso.crm.dynamics.com")]))
            .unwrap_err()
            .to_string();
        assert!(fehler.contains("Anwendungs-ID"), "{fehler}");
        assert!(fehler.contains("DYNAMICS_CLIENT_ID"), "{fehler}");
    }

    #[test]
    fn ohne_adresse_gibt_es_kein_ziel() {
        let fehler = Ziel::aus_profil(&Profil::leer()).unwrap_err();
        let text = fehler.to_string();
        assert!(text.contains("Adresse"), "{text}");
        assert!(text.contains("quiver-Fenster"), "{text}");
    }

    #[test]
    fn die_konfiguration_zeigt_auf_die_organisation_nicht_auf_graph() {
        let ziel = Ziel {
            ursprung: "https://contoso.crm.dynamics.com".to_string(),
            mandant: "organizations".to_string(),
            client_id: "test-client".to_string(),
        };
        let konfig = konfig(&ziel, AUFRUF_WARTEN);
        assert_eq!(konfig.tenant, "organizations");
        assert_eq!(
            konfig.scopes,
            vec![
                "https://contoso.crm.dynamics.com/user_impersonation".to_string(),
                "offline_access".to_string()
            ]
        );
        assert_eq!(konfig.warten, AUFRUF_WARTEN);
    }

    #[test]
    fn speicher_wird_erkannt_sonst_datei() {
        assert_eq!(TresorWahl::aus_wert(Some("speicher")).name(), "speicher");
        assert_eq!(TresorWahl::aus_wert(Some("memory")).name(), "speicher");
        assert_eq!(TresorWahl::aus_wert(Some(" Speicher ")).name(), "speicher");
        assert_eq!(TresorWahl::aus_wert(None).name(), "datei");
        assert_eq!(TresorWahl::aus_wert(Some("")).name(), "datei");
    }

    #[test]
    fn der_browser_ist_im_zweifel_aus() {
        assert!(!BrowserWahl::aus_wert(None).erlaubt());
        assert!(!BrowserWahl::aus_wert(Some("nein")).erlaubt());
        assert_eq!(BrowserWahl::aus_wert(None).name(), "aus");
        for wert in ["erlaubt", " Erlaubt ", "ERLAUBT"] {
            assert!(BrowserWahl::aus_wert(Some(wert)).erlaubt(), "{wert}");
        }
    }

    #[test]
    fn der_speicher_tresor_haelt_werte() {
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

    #[test]
    fn die_datei_wahl_ist_der_eigene_tresor_nicht_der_von_m365() {
        let TresorWahl::Datei(tresor) = TresorWahl::aus_wert(None) else {
            panic!("ohne Wert muss es die Datei sein");
        };
        // Nur der Ort, nichts lesen oder schreiben: ohne Vertrag ist das der
        // echte Datenordner des Users.
        let ordner = tresor.ordner().to_string_lossy().to_string();
        assert!(ordner.contains("quiver-dynamics"), "{ordner}");
        assert!(!ordner.contains("quiver-m365"), "{ordner}");
    }

    /// Ohne Token und ohne Browser antwortet die Anmeldung sofort.
    #[tokio::test]
    async fn ohne_browser_und_ohne_token_ist_nicht_angemeldet() {
        use m365_anmeldung::{Anmeldung as _, Token};

        let ziel = Ziel {
            ursprung: "https://contoso.crm.dynamics.com".to_string(),
            mandant: "organizations".to_string(),
            client_id: "test-client".to_string(),
        };
        // Ein Token aus der Umgebung würde den Test verfälschen.
        let anmeldung = bauen(
            &ziel,
            TresorWahl::aus_wert(Some("speicher")),
            BrowserWahl::aus_wert(None),
            Duration::from_millis(1),
        )
        .expect("Anmeldung baut");

        match anmeldung.access_token().await {
            Ok(Token::Bereit(_)) => panic!("ohne Token darf nichts bereitstehen"),
            Ok(Token::WartetAufBrowser) => panic!("ohne Browser darf nichts warten"),
            Err(fehler) => assert_eq!(
                fehler.to_string(),
                "Nicht angemeldet",
                "unerwarteter Fehler: {fehler}"
            ),
        }
    }
}
