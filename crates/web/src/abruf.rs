// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Eine Seite holen (ADR 0022 §3 und §4).
//!
//! - Jeder Sprung geht durch [`Regeln::ziel`]: geprüft, aufgelöst, festgehalten.
//! - **Weiterleitungen** werden nur auf derselben Website verfolgt (gleicher
//!   Host, `www.` zählt nicht, `http` → `https` ja), höchstens
//!   [`MAX_UMLEITUNGEN`]. Führt eine auf einen anderen Host, kommt
//!   [`Abgerufen::Umleitung`] zurück: der Agent sieht, wohin es geht, und
//!   entscheidet selbst.
//! - **Keine Cookies, keine Anmeldung**, kein `Referer`.
//! - Gelesen wird höchstens [`quiver_tools_kern::net::MAX_BYTES`].

use std::time::Duration;

use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, ACCEPT_LANGUAGE, CONTENT_TYPE, LOCATION};
use url::Url;

use crate::fehler::Fehler;
use crate::ziel::Regeln;

/// Höchstens so viele Weiterleitungen auf derselben Website.
pub const MAX_UMLEITUNGEN: usize = 5;

/// Frist für einen Abruf (Verbindung, Antwort, Inhalt).
pub const FRIST: Duration = Duration::from_secs(30);

/// Was angenommen wird – HTML zuerst, dann was sich als Text lesen lässt.
const ANNEHMEN: &str = "text/html,application/xhtml+xml;q=0.9,text/plain;q=0.8,\
                        application/pdf;q=0.8,application/json;q=0.7,*/*;q=0.5";

/// Eine geholte Antwort mit Inhalt.
#[derive(Debug, Clone)]
pub struct Geladen {
    /// Die Adresse nach den Weiterleitungen.
    pub url: Url,
    /// Inhaltsart ohne Parameter, klein geschrieben (`text/html`).
    pub art: String,
    /// Zeichensatz aus `Content-Type`, falls genannt.
    pub zeichensatz: Option<String>,
    pub inhalt: Vec<u8>,
}

/// Ergebnis eines Abrufs.
#[derive(Debug, Clone)]
pub enum Abgerufen {
    Inhalt(Geladen),
    /// Die Seite leitet auf einen anderen Host weiter.
    Umleitung {
        von: Url,
        nach: Url,
    },
}

/// Der Abruf: Regeln und Kennung.
#[derive(Debug, Clone)]
pub struct Abruf {
    regeln: Regeln,
    kennung: String,
}

impl Abruf {
    pub fn neu(regeln: Regeln) -> Abruf {
        Abruf {
            regeln,
            kennung: kennung(),
        }
    }

    pub fn regeln(&self) -> &Regeln {
        &self.regeln
    }

    /// Eine Adresse holen, mit Weiterleitungen auf derselben Website.
    pub async fn holen(&self, start: &Url) -> Result<Abgerufen, Fehler> {
        let mut url = start.clone();
        for _ in 0..=MAX_UMLEITUNGEN {
            let ziel = self.regeln.ziel(&url).await?;
            let mut bauer = quiver_tools_kern::net::bauen(&self.kennung)
                .timeout(FRIST)
                .default_headers(kopfzeilen());
            if let Some(host) = ziel.url.host_str() {
                if !ziel.adressen.is_empty() {
                    bauer = bauer.resolve_to_addrs(host, &ziel.adressen);
                }
            }
            let client = bauer.build().map_err(|f| Fehler::Netz(f.to_string()))?;
            let antwort = client
                .get(ziel.url.clone())
                .send()
                .await
                .map_err(|f| Fehler::Netz(ohne_adresse(&f)))?;

            let status = antwort.status();
            if status.is_redirection() {
                let Some(nach) = antwort
                    .headers()
                    .get(LOCATION)
                    .and_then(|wert| wert.to_str().ok())
                    .and_then(|wert| ziel.url.join(wert).ok())
                else {
                    return Err(Fehler::Status {
                        status: status.as_u16(),
                        grund: " without a usable Location header".into(),
                    });
                };
                if gleiche_website(&ziel.url, &nach) {
                    url = nach;
                    continue;
                }
                return Ok(Abgerufen::Umleitung {
                    von: ziel.url,
                    nach,
                });
            }
            if !status.is_success() {
                return Err(Fehler::Status {
                    status: status.as_u16(),
                    grund: status
                        .canonical_reason()
                        .map(|grund| format!(" ({grund})"))
                        .unwrap_or_default(),
                });
            }

            let (art, zeichensatz) = inhaltsart(antwort.headers().get(CONTENT_TYPE));
            let inhalt = begrenzt_lesen(antwort).await?;
            return Ok(Abgerufen::Inhalt(Geladen {
                url: ziel.url,
                art,
                zeichensatz,
                inhalt,
            }));
        }
        Err(Fehler::ZuVieleUmleitungen(MAX_UMLEITUNGEN))
    }
}

/// `User-Agent`: ehrlich als Programm, aber so, dass Seiten mit
/// Browser-Erkennung nicht sofort abweisen.
pub fn kennung() -> String {
    format!(
        "Mozilla/5.0 (compatible; quiver-web/{}; +https://github.com/patimweb-labs/quiver-tools)",
        env!("CARGO_PKG_VERSION")
    )
}

fn kopfzeilen() -> HeaderMap {
    let mut kopf = HeaderMap::new();
    kopf.insert(ACCEPT, HeaderValue::from_static(ANNEHMEN));
    kopf.insert(
        ACCEPT_LANGUAGE,
        HeaderValue::from_static("de-DE,de;q=0.9,en;q=0.8"),
    );
    kopf
}

/// Dieselbe Website: gleicher Host ohne `www.`, gleicher oder Standard-Port.
pub fn gleiche_website(von: &Url, nach: &Url) -> bool {
    let host = |url: &Url| {
        url.host_str()
            .unwrap_or_default()
            .trim_end_matches('.')
            .trim_start_matches("www.")
            .to_ascii_lowercase()
    };
    let schema_ok = von.scheme() == nach.scheme() || nach.scheme() == "https";
    schema_ok && host(von) == host(nach)
}

fn inhaltsart(wert: Option<&HeaderValue>) -> (String, Option<String>) {
    let text = wert.and_then(|wert| wert.to_str().ok()).unwrap_or_default();
    let mut teile = text.split(';');
    let art = teile.next().unwrap_or_default().trim().to_ascii_lowercase();
    let zeichensatz = teile.find_map(|teil| {
        let (name, wert) = teil.split_once('=')?;
        name.trim()
            .eq_ignore_ascii_case("charset")
            .then(|| wert.trim().trim_matches('"').to_string())
    });
    (art, zeichensatz)
}

async fn begrenzt_lesen(mut antwort: reqwest::Response) -> Result<Vec<u8>, Fehler> {
    let max = quiver_tools_kern::net::MAX_BYTES;
    let max_mb = max / (1024 * 1024);
    if antwort.content_length().is_some_and(|laenge| laenge > max) {
        return Err(Fehler::ZuGross(max_mb));
    }
    let mut inhalt = Vec::new();
    while let Some(stueck) = antwort
        .chunk()
        .await
        .map_err(|f| Fehler::Netz(ohne_adresse(&f)))?
    {
        if inhalt.len() as u64 + stueck.len() as u64 > max {
            return Err(Fehler::ZuGross(max_mb));
        }
        inhalt.extend_from_slice(&stueck);
    }
    Ok(inhalt)
}

/// Der Fehlertext von reqwest ohne die Adresse (die kennt der Agent schon).
fn ohne_adresse(fehler: &reqwest::Error) -> String {
    let art = if fehler.is_timeout() {
        "timed out"
    } else if fehler.is_connect() {
        "could not connect"
    } else if fehler.is_body() || fehler.is_decode() {
        "the response broke off"
    } else {
        "network error"
    };
    let mut ursache = String::new();
    let mut quelle = std::error::Error::source(fehler);
    while let Some(innen) = quelle {
        ursache = innen.to_string();
        quelle = innen.source();
    }
    if ursache.is_empty() {
        art.to_string()
    } else {
        format!("{art} ({ursache})")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    #[test]
    fn gleiche_website_ignoriert_www_und_erlaubt_https() {
        assert!(gleiche_website(
            &url("http://example.com/a"),
            &url("https://www.example.com/b")
        ));
        assert!(gleiche_website(
            &url("https://www.example.com/"),
            &url("https://example.com/x")
        ));
        assert!(!gleiche_website(
            &url("https://example.com/"),
            &url("http://example.com/")
        ));
        assert!(!gleiche_website(
            &url("https://example.com/"),
            &url("https://evil.example.org/")
        ));
        assert!(!gleiche_website(
            &url("https://example.com/"),
            &url("https://sub.example.com/")
        ));
    }

    #[test]
    fn inhaltsart_trennt_zeichensatz() {
        let wert = HeaderValue::from_static("Text/HTML; Charset=\"ISO-8859-1\"");
        assert_eq!(
            inhaltsart(Some(&wert)),
            ("text/html".to_string(), Some("ISO-8859-1".to_string()))
        );
        assert_eq!(inhaltsart(None), (String::new(), None));
    }
}
