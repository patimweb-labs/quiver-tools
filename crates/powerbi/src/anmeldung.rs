// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Die Anmeldung an Microsoft Entra ID für Power BI.
//!
//! Dieselbe Umsetzung wie bei Microsoft 365 und Dynamics 365
//! ([`m365_anmeldung`]: Authorization Code + PKCE, Loopback, öffentlicher Client
//! ohne Secret), mit einer anderen Audience: `https://api.fabric.microsoft.com`.
//! Beide Server nennen diese Audience in ihren Metadaten (RFC 9728) – deshalb
//! genügt **eine** Anmeldung.
//!
//! Der Tresor gehört nur diesem Programm (wie ADR 0020 §3).

use std::time::Duration;

use m365_anmeldung::{
    Browser, DateiTresor, EntraAnmeldung, KeinBrowser, Konfig, OeffneBrowser, SpeicherTresor,
    Tresor,
};
use quiver_tools_kern::{net, Profil};

use crate::werkzeug::{FELD_CLIENT_ID, FELD_TENANT};

/// Präfix aller Umgebungsvariablen dieses Werkzeugs.
pub const PRAEFIX: &str = "POWERBI";
/// Der Programmname: Ordner des eigenen Tresors (ohne quiver).
pub const PROGRAMM: &str = "quiver-powerbi";
/// Mandant, wenn keiner eingetragen ist: das Konto entscheidet.
pub const STANDARD_TENANT: &str = "organizations";
/// Der Entra-Anmeldedienst.
pub const STANDARD_AUTHORITY: &str = "https://login.microsoftonline.com";
/// Fabric IQ: Berichte und Semantikmodelle lesen.
pub const STANDARD_LESEN: &str = "https://fabriciq.svc.cloud.microsoft/v1/mcp/fabriciq";
/// Power BI Authoring: Semantikmodelle bauen.
pub const STANDARD_BAUEN: &str = "https://api.fabric.microsoft.com/v1/mcp/powerbi/authoring";
/// Die Scopes, die beide Server in ihren Metadaten nennen.
pub const SCOPES: [&str; 2] = [
    "https://api.fabric.microsoft.com/.default",
    "offline_access",
];

/// So lange wartet `quiver-powerbi anmelden` auf die Rückleitung.
pub const ANMELDEN_WARTEN: Duration = Duration::from_secs(300);
/// So lange bleibt der Lauscher beim Anmelden höchstens offen.
pub const ANMELDEN_LAUSCHER: Duration = Duration::from_secs(600);
/// Wartezeit eines Werkzeugaufrufs (der Browser ist dort zu).
pub const AUFRUF_WARTEN: Duration = Duration::from_secs(45);

/// Die fertige Anmeldung dieses Werkzeugs.
pub type Anmeldung = EntraAnmeldung<TresorWahl, BrowserWahl>;

/// Wer sich wo anmeldet und welche Server angesprochen werden.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ziel {
    /// Die Anwendungs-ID der App-Registrierung (vom Server, Pflicht).
    pub client_id: String,
    /// Mandanten-ID oder `organizations`.
    pub mandant: String,
    /// Der Anmeldedienst.
    pub authority: String,
    /// Adresse des lesenden Servers.
    pub lesen: String,
    /// Adresse des Servers, der Modelle baut.
    pub bauen: String,
}

impl Ziel {
    /// Aus dem Zugang; die Adressen kommen aus der Umgebung oder dem Standard.
    pub fn aus_profil(profil: &Profil) -> Result<Ziel, String> {
        Ziel::mit_umgebung(profil, |name| std::env::var(name).ok())
    }

    /// Die reine Regel hinter [`Ziel::aus_profil`].
    pub fn mit_umgebung(
        profil: &Profil,
        lesen: impl Fn(&str) -> Option<String>,
    ) -> Result<Ziel, String> {
        let feld = |name: &str| {
            profil
                .werte
                .get(name)
                .map(|wert| wert.trim().to_string())
                .filter(|wert| !wert.is_empty())
        };
        let adresse = |name: &str, standard: &str| -> Result<String, String> {
            let roh = lesen(&format!("{PRAEFIX}_{name}"))
                .map(|wert| wert.trim().trim_end_matches('/').to_string())
                .filter(|wert| !wert.is_empty())
                .unwrap_or_else(|| standard.to_string());
            // Dorthin geht das Token: https, oder die Attrappe auf dem Loopback.
            net::adresse_erlaubt(&roh, false).map_err(|fehler| fehler.to_string())?;
            Ok(roh)
        };
        Ok(Ziel {
            client_id: feld(FELD_CLIENT_ID).ok_or_else(|| {
                format!(
                    "Für Power BI fehlt die Anwendungs-ID ({PRAEFIX}_CLIENT_ID). Sie kommt von \
                     deiner Firma – bitte in der Verwaltung beim Eintrag „Power BI“ vorgeben \
                     lassen."
                )
            })?,
            mandant: feld(FELD_TENANT).unwrap_or_else(|| STANDARD_TENANT.to_string()),
            authority: adresse("AUTHORITY", STANDARD_AUTHORITY)?,
            lesen: adresse("READ_URL", STANDARD_LESEN)?,
            bauen: adresse("AUTHORING_URL", STANDARD_BAUEN)?,
        })
    }
}

/// Wo das Refresh-Token liegt.
pub enum TresorWahl {
    /// Eigene verschlüsselte Datei (Standard).
    Datei(DateiTresor),
    /// Nur im Arbeitsspeicher (Tests, `POWERBI_VAULT=memory`).
    Speicher(SpeicherTresor),
}

impl TresorWahl {
    /// `memory` → Arbeitsspeicher, alles andere → Datei.
    pub fn aus_wert(roh: Option<&str>) -> Self {
        match roh.map(str::trim) {
            Some(wert) if wert.eq_ignore_ascii_case("memory") => {
                Self::Speicher(SpeicherTresor::neu())
            }
            _ => Self::Datei(DateiTresor::fuer_programm(PROGRAMM)),
        }
    }

    /// `POWERBI_VAULT` aus der Umgebung.
    pub fn aus_umgebung() -> Self {
        Self::aus_wert(std::env::var(format!("{PRAEFIX}_VAULT")).ok().as_deref())
    }

    fn innen(&self) -> &dyn Tresor {
        match self {
            Self::Datei(tresor) => tresor,
            Self::Speicher(tresor) => tresor,
        }
    }
}

impl Tresor for TresorWahl {
    fn lesen(&self, schluessel: &str) -> anyhow::Result<Option<String>> {
        self.innen().lesen(schluessel)
    }
    fn schreiben(&self, schluessel: &str, wert: &str) -> anyhow::Result<()> {
        self.innen().schreiben(schluessel, wert)
    }
    fn loeschen(&self, schluessel: &str) -> anyhow::Result<()> {
        self.innen().loeschen(schluessel)
    }
}

/// Darf ein Browser aufgehen? Nur bei `anmelden`, also für einen Menschen, der
/// im quiver-Fenster geklickt hat – nie aus einem Werkzeugaufruf.
pub enum BrowserWahl {
    /// `quiver-powerbi anmelden`.
    Erlaubt(OeffneBrowser),
    /// Alles andere.
    Aus(KeinBrowser),
}

impl BrowserWahl {
    /// Ein Browser, der wirklich aufgeht.
    pub fn erlaubt() -> Self {
        Self::Erlaubt(OeffneBrowser::neu())
    }
    /// Kein Browser.
    pub fn aus() -> Self {
        Self::Aus(KeinBrowser::neu())
    }
}

impl Browser for BrowserWahl {
    fn oeffnen(&self, url: &str) -> anyhow::Result<()> {
        match self {
            Self::Erlaubt(browser) => browser.oeffnen(url),
            Self::Aus(browser) => browser.oeffnen(url),
        }
    }
}

/// Baut die Anmeldung. Ohne Browser antwortet ein Aufruf ohne gültiges Token
/// sofort mit „nicht angemeldet“.
pub fn bauen(
    ziel: &Ziel,
    tresor: TresorWahl,
    browser: BrowserWahl,
    warten: Duration,
) -> anyhow::Result<Anmeldung> {
    let erlaubt = matches!(browser, BrowserWahl::Erlaubt(_));
    let konfig = Konfig {
        client_id: ziel.client_id.clone(),
        tenant: ziel.mandant.clone(),
        scopes: SCOPES.map(str::to_string).to_vec(),
        authority: ziel.authority.clone(),
        warten,
        lauscher_hoechstens: ANMELDEN_LAUSCHER,
    };
    let anmeldung = EntraAnmeldung::mit_praefix(konfig, tresor, browser, PRAEFIX)?;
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
            profil.werte.insert(name.to_string(), wert.to_string());
        }
        profil
    }

    #[test]
    fn die_standards_zeigen_auf_microsoft() {
        let ziel = Ziel::mit_umgebung(&profil(&[(FELD_CLIENT_ID, " app ")]), |_| None).unwrap();
        assert_eq!(ziel.client_id, "app");
        assert_eq!(ziel.mandant, "organizations");
        assert_eq!(ziel.authority, STANDARD_AUTHORITY);
        assert_eq!(ziel.lesen, STANDARD_LESEN);
        assert_eq!(ziel.bauen, STANDARD_BAUEN);
    }

    #[test]
    fn ohne_anwendungs_id_gibt_es_kein_ziel() {
        let fehler = Ziel::mit_umgebung(&Profil::leer(), |_| None).unwrap_err();
        assert!(fehler.contains("POWERBI_CLIENT_ID"), "{fehler}");
    }

    #[test]
    fn das_token_geht_nie_unverschluesselt_ins_netz() {
        let profil = profil(&[(FELD_CLIENT_ID, "app")]);
        for name in [
            "POWERBI_READ_URL",
            "POWERBI_AUTHORING_URL",
            "POWERBI_AUTHORITY",
        ] {
            let ergebnis = Ziel::mit_umgebung(&profil, |gefragt| {
                (gefragt == name).then(|| "http://powerbi.example.test/mcp".to_string())
            });
            assert!(ergebnis.is_err(), "{name}");
        }
    }

    #[test]
    fn der_tresor_ist_der_eigene() {
        let TresorWahl::Datei(tresor) = TresorWahl::aus_wert(None) else {
            panic!("ohne Wert muss es die Datei sein");
        };
        assert!(tresor.ordner().to_string_lossy().contains(PROGRAMM));
        assert!(matches!(
            TresorWahl::aus_wert(Some(" Memory ")),
            TresorWahl::Speicher(_)
        ));
    }
}
