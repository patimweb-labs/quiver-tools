// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Der Dataverse-Client: der **einzige** Ort mit Netzverkehr.
//!
//! Was hier festgelegt ist (und ein Werkzeug nicht vergessen kann):
//!
//! - **Bearer-Token** aus der Anmeldung, je Anfrage frisch geholt. Das Token
//!   steht nur in der Kopfzeile – nie in einer Antwort, einem Fehler, einem Log.
//! - **OData-Köpfe** (`OData-MaxVersion`, `OData-Version`, `Accept`) und
//!   `Prefer` für die formatierten Werte, die der User in Dynamics sieht.
//! - **401** heißt: das Token gilt nicht mehr. Es wird **einmal** verworfen und
//!   mit einem neuen Token wiederholt; danach ist es ein Anmeldefehler.
//! - **429** (Dynamics-Schutzgrenze) wird bei lesenden Anfragen höchstens
//!   zweimal mit `Retry-After` wiederholt. Ein Anlegen wird **nie** wiederholt:
//!   ob es ankam, weiß nur der Server.
//! - **Keine Weiterleitung**: das ist die Regel des Kerns (`net::client`), damit
//!   das Token nur an den eingetragenen Host geht.

use std::time::Duration;

use m365_anmeldung::{AnmeldeFehler, Anmeldung as AnmeldeGang, Token};
use quiver_tools_kern::net;
use reqwest::{Client, Method, StatusCode};
use serde_json::Value;

use crate::daten;
use crate::fehler::DynamicsFehler;
use crate::odata::Abfrage;

/// Die OData-Version, die dieses Werkzeug spricht.
pub const ODATA_VERSION: &str = "4.0";

/// So viele formatierten Werte will jede lesende Antwort.
const PREFER_LESEN: &str =
    "odata.include-annotations=\"OData.Community.Display.V1.FormattedValue\"";

/// So oft eine lesende Anfrage bei `429` wiederholt wird.
const WIEDERHOLUNGEN: u32 = 2;

/// So lange wird bei `429` höchstens gewartet.
const WARTEN_HOECHSTENS: Duration = Duration::from_secs(5);

/// Das angemeldete Konto – Name und Mail, nie ein Token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Konto {
    /// Anzeigename (`fullname`, sonst der Anmeldename, sonst die Id).
    pub name: String,
    /// Mail oder Anmeldename, falls bekannt.
    pub mail: Option<String>,
    /// Die Organisations-Id aus `WhoAmI`.
    pub organisation: String,
}

impl Konto {
    /// Für die Zeile „Verbindung testen“: die Mail, sonst der Name.
    pub fn kurz(&self) -> &str {
        self.mail.as_deref().unwrap_or(&self.name)
    }

    /// Ein Satz für `status`, `anmelden` und `dynamics_benutzer`.
    pub fn satz(&self) -> String {
        match &self.mail {
            Some(mail) => format!(
                "Angemeldet als {} ({mail}), Organisation {}",
                self.name, self.organisation
            ),
            None => format!(
                "Angemeldet als {}, Organisation {}",
                self.name, self.organisation
            ),
        }
    }
}

/// Der Zugang zu einer Dataverse-Umgebung.
pub struct Dataverse<A: AnmeldeGang> {
    basis: String,
    http: Client,
    anmeldung: A,
}

impl<A: AnmeldeGang> Dataverse<A> {
    /// Ein Client für die Web-API einer Organisation.
    pub fn neu(basis: impl Into<String>, anmeldung: A) -> anyhow::Result<Self> {
        let http = net::client("quiver-dynamics").map_err(|fehler| anyhow::anyhow!("{fehler}"))?;
        Ok(Self {
            basis: basis.into().trim_end_matches('/').to_string(),
            http,
            anmeldung,
        })
    }

    /// Die Web-API-Adresse (Tests, Logs).
    pub fn basis(&self) -> &str {
        &self.basis
    }

    /// Ein lesender Aufruf.
    pub async fn holen(&self, pfad: &str, abfrage: &Abfrage) -> Result<Value, DynamicsFehler> {
        self.anfrage(Method::GET, pfad, abfrage, None).await
    }

    /// Ein anlegender Aufruf (`POST`).
    pub async fn anlegen(&self, pfad: &str, rumpf: &Value) -> Result<Value, DynamicsFehler> {
        self.anfrage(Method::POST, pfad, &Abfrage::neu(), Some(rumpf))
            .await
    }

    /// Wer ist angemeldet? `WhoAmI` und der Name des Benutzers.
    ///
    /// Zwei Aufrufe, weil `WhoAmI` nur Ids liefert: erst die Id, dann den
    /// Datensatz dazu. Das ist der ehrliche Test der Anmeldung.
    pub async fn konto(&self) -> Result<Konto, DynamicsFehler> {
        let ich = self.holen("WhoAmI", &Abfrage::neu()).await?;
        let id = daten::text(&ich, "UserId").ok_or_else(|| DynamicsFehler::Antwort {
            text: "Dynamics 365 hat auf WhoAmI ohne UserId geantwortet.".to_string(),
        })?;

        let person = self
            .holen(
                &format!("systemusers({id})"),
                &Abfrage::neu().select(&["fullname", "domainname", "internalemailaddress"]),
            )
            .await?;

        Ok(Konto {
            name: daten::anzeige(&person, "fullname")
                .or_else(|| daten::anzeige(&person, "domainname"))
                .unwrap_or_else(|| id.clone()),
            mail: daten::anzeige(&person, "internalemailaddress")
                .or_else(|| daten::anzeige(&person, "domainname")),
            organisation: daten::text(&ich, "OrganizationId").unwrap_or_default(),
        })
    }

    /// [`Dataverse::konto`] als ein Satz: „Angemeldet als …“.
    pub async fn wer(&self) -> Result<String, DynamicsFehler> {
        Ok(self.konto().await?.satz())
    }

    /// Eine Anfrage mit Anmeldung, OData-Köpfen und den zwei Wiederholungen.
    async fn anfrage(
        &self,
        methode: Method,
        pfad: &str,
        abfrage: &Abfrage,
        rumpf: Option<&Value>,
    ) -> Result<Value, DynamicsFehler> {
        let adresse = format!(
            "{}/{}",
            self.basis,
            pfad.trim_start_matches('/').trim_end_matches('/')
        );
        let lesend = methode == Method::GET;
        let mut erneuerbar = true;
        let mut wiederholungen = 0;

        loop {
            let token = self.token().await?;
            let mut anfrage = self
                .http
                .request(methode.clone(), &adresse)
                .header("Authorization", format!("Bearer {token}"))
                .header("Accept", "application/json")
                .header("OData-MaxVersion", ODATA_VERSION)
                .header("OData-Version", ODATA_VERSION)
                .header(
                    "Prefer",
                    if lesend {
                        PREFER_LESEN
                    } else {
                        "return=representation"
                    },
                );
            if !abfrage.paare().is_empty() {
                anfrage = anfrage.query(abfrage.paare());
            }
            if let Some(rumpf) = rumpf {
                anfrage = anfrage.json(rumpf);
            }

            let antwort = anfrage
                .send()
                .await
                .map_err(|fehler| DynamicsFehler::netz(&fehler))?;
            let status = antwort.status();

            // Ein abgelaufenes Token ist kein Anmeldefehler: einmal erneuern.
            if status == StatusCode::UNAUTHORIZED {
                if erneuerbar {
                    erneuerbar = false;
                    self.anmeldung.verwerfen();
                    tracing::info!("Token abgelehnt (401), wird einmal erneuert");
                    continue;
                }
                return Err(DynamicsFehler::NichtAngemeldet);
            }

            // Dynamics-Schutzgrenze: nur lesend und nur mit Wartezeit wiederholen.
            if status == StatusCode::TOO_MANY_REQUESTS && lesend && wiederholungen < WIEDERHOLUNGEN
            {
                wiederholungen += 1;
                let warten = wartezeit(antwort.headers());
                tracing::info!("Dynamics meldet 429, warte {warten:?}");
                tokio::time::sleep(warten).await;
                continue;
            }

            return self.auswerten(antwort).await;
        }
    }

    /// Ein Access-Token, ohne es je zu protokollieren.
    async fn token(&self) -> Result<String, DynamicsFehler> {
        match self.anmeldung.access_token().await {
            Ok(Token::Bereit(token)) => Ok(token),
            Ok(Token::WartetAufBrowser) => Err(DynamicsFehler::WartetAufBrowser),
            Err(AnmeldeFehler::ZustimmungFehlt) => Err(DynamicsFehler::ZustimmungFehlt),
            Err(fehler) => {
                tracing::info!("Kein gültiges Token: {fehler}");
                Err(DynamicsFehler::NichtAngemeldet)
            }
        }
    }

    /// Rumpf und Status einer Antwort in einen Wert oder einen Fehler übersetzen.
    async fn auswerten(&self, antwort: reqwest::Response) -> Result<Value, DynamicsFehler> {
        let status = antwort.status();
        let rumpf = antwort
            .text()
            .await
            .map_err(|fehler| DynamicsFehler::Netz {
                text: fehler.to_string(),
            })?;

        if !status.is_success() {
            return Err(DynamicsFehler::aus_antwort(status.as_u16(), &rumpf));
        }
        // 204 No Content: angelegt, aber nichts zurück (ohne `Prefer`).
        if rumpf.trim().is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_str(&rumpf).map_err(|fehler| DynamicsFehler::Antwort {
            text: format!("Die Antwort von Dynamics 365 war kein lesbares JSON: {fehler}"),
        })
    }
}

/// Wie lange nach einem `429` gewartet wird: `Retry-After` in Sekunden, sonst 1 s.
fn wartezeit(kopfzeilen: &reqwest::header::HeaderMap) -> Duration {
    kopfzeilen
        .get(reqwest::header::RETRY_AFTER)
        .and_then(|wert| wert.to_str().ok())
        .and_then(|text| text.trim().parse::<u64>().ok())
        .map(Duration::from_secs)
        .unwrap_or(Duration::from_secs(1))
        .min(WARTEN_HOECHSTENS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use m365_anmeldung::{KeinBrowser, Konfig, SpeicherTresor};

    fn anmeldung() -> m365_anmeldung::EntraAnmeldung<SpeicherTresor, KeinBrowser> {
        let konfig = Konfig {
            client_id: "test-client".to_string(),
            tenant: "organizations".to_string(),
            scopes: vec!["https://contoso.crm.dynamics.com/user_impersonation".to_string()],
            authority: "http://127.0.0.1:9".to_string(),
            warten: Duration::from_millis(1),
            lauscher_hoechstens: Duration::from_millis(1),
        };
        m365_anmeldung::EntraAnmeldung::mit_festem_token(
            konfig,
            SpeicherTresor::neu(),
            KeinBrowser::neu(),
            Some("token-aus-dem-test".to_string()),
        )
        .expect("Anmeldung baut")
    }

    #[test]
    fn die_basis_verliert_den_schraegstrich() {
        let client = Dataverse::neu(
            "https://contoso.crm.dynamics.com/api/data/v9.2/",
            anmeldung(),
        )
        .expect("Client baut");
        assert_eq!(
            client.basis(),
            "https://contoso.crm.dynamics.com/api/data/v9.2"
        );
    }

    #[test]
    fn das_konto_nennt_mail_oder_name() {
        let mit_mail = Konto {
            name: "Ada Lovelace".to_string(),
            mail: Some("ada@firma.example".to_string()),
            organisation: "org-1".to_string(),
        };
        assert_eq!(mit_mail.kurz(), "ada@firma.example");
        assert_eq!(
            mit_mail.satz(),
            "Angemeldet als Ada Lovelace (ada@firma.example), Organisation org-1"
        );
        let ohne = Konto {
            mail: None,
            ..mit_mail
        };
        assert_eq!(ohne.kurz(), "Ada Lovelace");
        assert_eq!(
            ohne.satz(),
            "Angemeldet als Ada Lovelace, Organisation org-1"
        );
    }

    #[test]
    fn die_wartezeit_kommt_aus_retry_after_und_ist_begrenzt() {
        let mut kopfzeilen = reqwest::header::HeaderMap::new();
        kopfzeilen.insert(reqwest::header::RETRY_AFTER, "2".parse().unwrap());
        assert_eq!(wartezeit(&kopfzeilen), Duration::from_secs(2));

        kopfzeilen.insert(reqwest::header::RETRY_AFTER, "600".parse().unwrap());
        assert_eq!(wartezeit(&kopfzeilen), WARTEN_HOECHSTENS);

        assert_eq!(
            wartezeit(&reqwest::header::HeaderMap::new()),
            Duration::from_secs(1)
        );
    }
}
