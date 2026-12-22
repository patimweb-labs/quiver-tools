// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

use anyhow::{ensure, Context, Result};
use m365_anmeldung::DateiTresor;
use quiver_tools_kern::{self as kern, Feld, FeldArt, Profil, Werkzeug, Zugang};
use reqwest::{Client, RequestBuilder, Response};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    process::ExitCode,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

mod discovery;
mod login;
mod server;
pub use server::Server;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Sap {
    Btp,
    Cpi,
}

impl Werkzeug for Sap {
    fn name(&self) -> &'static str {
        match self {
            Self::Btp => "btp",
            Self::Cpi => "cpi",
        }
    }
    fn titel(&self) -> &'static str {
        match self {
            Self::Btp => "SAP BTP – Destinations",
            Self::Cpi => "SAP Integration Suite – Cloud Integration",
        }
    }
    fn beschreibung(&self) -> &'static str {
        match self {
            Self::Btp => "HTTP-Destinations auflisten und ohne Zugangsdaten anlegen.",
            Self::Cpi => "Pakete und iFlows lesen, freigegebene Parameter setzen.",
        }
    }
    fn felder(&self) -> Vec<Feld> {
        let mut fields = vec![
            Feld {
                name: "region",
                titel: "Cloud-Foundry-Region",
                art: FeldArt::Text,
                pflicht: true,
                standard: None,
                hilfe:
                    "Region inklusive Suffix, z. B. eu10-004 bei api.cf.eu10-004.hana.ondemand.com.",
                link: None,
            },
            Feld {
                name: "binding",
                titel: "Service-Key-GUID (optional)",
                art: FeldArt::Text,
                pflicht: false,
                standard: None,
                hilfe: "Leer lassen für die Auswahl nach der SAP-Anmeldung.",
                link: None,
            },
            Feld {
                name: kern::FELD_SCHREIBEN,
                titel: kern::TITEL_SCHREIBEN,
                art: FeldArt::Schalter,
                pflicht: false,
                standard: Some("aus"),
                hilfe: "Änderungen mit den Rechten des Service Keys erlauben.",
                link: None,
            },
        ];
        if *self == Self::Cpi {
            fields.push(Feld {
                name: "parameters",
                titel: "Änderbare iFlow-Parameter",
                art: FeldArt::Text,
                pflicht: false,
                standard: None,
                hilfe: "Kommagetrennt FlowID/Parametername. Keine Geheimnisse.",
                link: None,
            });
        }
        fields
    }
    fn anmeldung(&self) -> Option<kern::Anmeldung> {
        Some(kern::Anmeldung {
            anmelden: vec!["anmelden".into()],
            status: vec!["status".into()],
            abmelden: vec!["abmelden".into()],
        })
    }
    async fn testen(&self, p: &Profil) -> Result<String> {
        let s = self.session(p)?;
        server::probe(*self, &s).await?;
        Ok(format!("{} erreichbar", self.titel()))
    }
}

fn http() -> Result<Client> {
    Ok(Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(25))
        .build()?)
}
async fn send(request: RequestBuilder, step: &str) -> Result<Response> {
    let r = request
        .send()
        .await
        .map_err(|_| anyhow::anyhow!("{step}: Verbindung fehlgeschlagen"))?;
    ensure!(
        r.status().is_success(),
        "{step}: HTTP {}. Anmeldung und Berechtigungen prüfen.",
        r.status().as_u16()
    );
    Ok(r)
}
async fn json(request: RequestBuilder, step: &str) -> Result<Value> {
    send(request, step)
        .await?
        .json()
        .await
        .map_err(|_| anyhow::anyhow!("{step}: Ungültige JSON-Antwort"))
}
fn now() -> Result<u64> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())
}
#[derive(Serialize, Deserialize)]
struct Session {
    api: String,
    token: String,
    expires: u64,
}
const LOGIN: &str = "Bitte in Quiver erneut bei SAP anmelden.";
impl Sap {
    fn vault(self) -> DateiTresor {
        DateiTresor::fuer_programm(&format!("quiver-{}", self.name()))
    }
    fn session(self, p: &Profil) -> Result<Session> {
        let key = login::Target::new(self, p)?.key();
        let raw = self.vault().lesen(&key)?.context(LOGIN)?;
        let s: Session = serde_json::from_str(&raw).map_err(|_| anyhow::anyhow!(LOGIN))?;
        ensure!(s.expires > now()? + 30, LOGIN);
        Ok(s)
    }
    async fn command(self, cmd: &str) -> Result<()> {
        kern::schluessel::vertrag_pruefen().map_err(|e| anyhow::anyhow!("{}", e.start_text()))?;
        let p = Zugang::neu(&self).profil()?;
        let target = login::Target::new(self, &p)?;
        match cmd {
            "anmelden" => {
                let s = target.login().await?;
                server::probe(self, &s).await?;
                self.vault()
                    .schreiben(&target.key(), &serde_json::to_string(&s)?)?;
                println!("Bei SAP angemeldet.");
            }
            "abmelden" => {
                self.vault().loeschen(&target.key())?;
                println!("Lokal abgemeldet.");
            }
            _ => {
                self.session(&p)?;
                println!("Angemeldet.");
            }
        }
        Ok(())
    }
}
pub async fn start(sap: Sap) -> ExitCode {
    if let [cmd] = std::env::args().skip(1).collect::<Vec<_>>().as_slice() {
        if matches!(cmd.as_str(), "anmelden" | "abmelden" | "status") {
            return match sap.command(cmd).await {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::FAILURE
                }
            };
        }
    }
    kern::starten(sap, move |z| server::Server(sap, z)).await
}
