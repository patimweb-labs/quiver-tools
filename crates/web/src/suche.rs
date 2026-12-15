// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Im Web suchen (ADR 0022 §5): zwei Anbieter, ein Ergebnis.
//!
//! | Anbieter | Zugang | Preis |
//! |---|---|---|
//! | SearXNG | eigene Instanz (Adresse im Satz), JSON-API | muss betrieben werden; `json` in `search.formats` |
//! | Brave Search | API-Schlüssel (geheim) | kostet ab einer Menge, Konto bei Brave |
//!
//! Keine Suchmaschine, deren HTML-Seite ausgelesen wird (DuckDuckGo, Google):
//! sie sperren automatische Abfragen, und das zu umgehen ist nicht unsere
//! Sache (ADR 0022 §5).
//!
//! Die Domainfilter werden in die Anfrage geschrieben (`site:`) **und** auf die
//! Treffer angewendet: nicht jede Suchmaschine hält sich an `site:`.

use dom_query::Document;
use reqwest::header::{HeaderValue, ACCEPT};
use serde_json::Value;
use url::Url;

use crate::fehler::Fehler;

/// Feste Adresse von Brave Search.
pub const BRAVE: &str = "https://api.search.brave.com/res/v1/web/search";

/// Welche Suche.
#[derive(Clone, PartialEq, Eq)]
pub enum Anbieter {
    Searxng { adresse: Url },
    Brave { adresse: Url, schluessel: String },
}

impl std::fmt::Debug for Anbieter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

impl Anbieter {
    pub fn name(&self) -> &'static str {
        match self {
            Anbieter::Searxng { .. } => "SearXNG",
            Anbieter::Brave { .. } => "Brave Search",
        }
    }
}

/// Zeitraum der Treffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zeitraum {
    Tag,
    Woche,
    Monat,
    Jahr,
}

/// Eine Suchanfrage.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Anfrage {
    pub text: String,
    pub anzahl: usize,
    /// Sprache wie `de` oder `en`.
    pub sprache: Option<String>,
    pub zeitraum: Option<Zeitraum>,
    pub nur: Vec<String>,
    pub ohne: Vec<String>,
}

/// Ein Treffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Treffer {
    pub titel: String,
    pub url: String,
    pub auszug: String,
    pub datum: Option<String>,
}

impl Anfrage {
    /// Der Suchtext mit `site:`-Filtern.
    pub fn suchtext(&self) -> String {
        let mut text = self.text.trim().to_string();
        match self.nur.as_slice() {
            [] => {}
            [eine] => text.push_str(&format!(" site:{eine}")),
            mehrere => {
                let oder: Vec<String> = mehrere.iter().map(|d| format!("site:{d}")).collect();
                text.push_str(&format!(" ({})", oder.join(" OR ")));
            }
        }
        for domain in &self.ohne {
            text.push_str(&format!(" -site:{domain}"));
        }
        text
    }

    /// Passt der Treffer zu den Domainfiltern?
    pub fn passt(&self, url: &str) -> bool {
        let host = Url::parse(url)
            .ok()
            .and_then(|url| url.host_str().map(str::to_ascii_lowercase))
            .unwrap_or_default();
        let trifft = |domain: &String| host == *domain || host.ends_with(&format!(".{domain}"));
        (self.nur.is_empty() || self.nur.iter().any(trifft)) && !self.ohne.iter().any(trifft)
    }
}

/// Domains aus einer Liste: klein, ohne Schema, Pfad und `www.`.
pub fn domains(liste: &[String]) -> Vec<String> {
    liste
        .iter()
        .filter_map(|roh| {
            let roh = roh.trim().to_ascii_lowercase();
            let ohne_schema = roh.split("://").last().unwrap_or_default();
            let host = ohne_schema.split('/').next().unwrap_or_default();
            let host = host.trim_start_matches("*.").trim_start_matches("www.");
            (!host.is_empty()).then(|| host.to_string())
        })
        .collect()
}

/// Suchen und die Treffer gefiltert und gekürzt zurückgeben.
pub async fn suchen(anbieter: &Anbieter, anfrage: &Anfrage) -> Result<Vec<Treffer>, Fehler> {
    let client = quiver_tools_kern::net::client(&crate::abruf::kennung())
        .map_err(|f| Fehler::Netz(f.to_string()))?;
    let treffer = match anbieter {
        Anbieter::Searxng { adresse } => searxng(&client, adresse, anfrage).await?,
        Anbieter::Brave {
            adresse,
            schluessel,
        } => brave(&client, adresse, schluessel, anfrage).await?,
    };
    Ok(treffer
        .into_iter()
        .filter(|treffer| anfrage.passt(&treffer.url))
        .take(anfrage.anzahl)
        .collect())
}

async fn text_holen(antwort: reqwest::Response, anbieter: &str) -> Result<String, Fehler> {
    let status = antwort.status();
    if !status.is_success() {
        return Err(Fehler::Suche(format!(
            "{anbieter} answered with HTTP {}.{}",
            status.as_u16(),
            match status.as_u16() {
                401 | 403 if anbieter == "Brave Search" =>
                    " The API key in the quiver window is missing or wrong.",
                403 if anbieter == "SearXNG" =>
                    " The instance probably does not allow the JSON format: add `json` to \
                     `search.formats` in its settings.yml.",
                429 => " Too many searches – wait a little.",
                _ => "",
            }
        )));
    }
    quiver_tools_kern::net::text_begrenzt(antwort)
        .await
        .map_err(|f| Fehler::Suche(format!("{anbieter}: {f}")))
}

fn netz(anbieter: &str, fehler: reqwest::Error) -> Fehler {
    let art = if fehler.is_timeout() {
        "timed out"
    } else if fehler.is_connect() {
        "could not connect"
    } else {
        "network error"
    };
    Fehler::Suche(format!("{anbieter} could not be reached ({art})."))
}

// --------------------------------------------------------------- SearXNG

async fn searxng(
    client: &reqwest::Client,
    adresse: &Url,
    anfrage: &Anfrage,
) -> Result<Vec<Treffer>, Fehler> {
    let mut basis = adresse.clone();
    if !basis.path().ends_with('/') {
        basis.set_path(&format!("{}/", basis.path()));
    }
    let mut url = basis
        .join("search")
        .map_err(|_| Fehler::Suche("The SearXNG address is not valid.".into()))?;
    {
        let mut abfrage = url.query_pairs_mut();
        abfrage.append_pair("q", &anfrage.suchtext());
        abfrage.append_pair("format", "json");
        if let Some(sprache) = &anfrage.sprache {
            abfrage.append_pair("language", sprache);
        }
        if let Some(zeitraum) = anfrage.zeitraum {
            // SearXNG kennt keine Woche: dann der Monat.
            let wert = match zeitraum {
                Zeitraum::Tag => "day",
                Zeitraum::Woche | Zeitraum::Monat => "month",
                Zeitraum::Jahr => "year",
            };
            abfrage.append_pair("time_range", wert);
        }
    }
    let antwort = client
        .get(url)
        .header(ACCEPT, HeaderValue::from_static("application/json"))
        .send()
        .await
        .map_err(|f| netz("SearXNG", f))?;
    let text = text_holen(antwort, "SearXNG").await?;
    searxng_lesen(&text)
}

/// Die JSON-Antwort von SearXNG lesen.
pub fn searxng_lesen(text: &str) -> Result<Vec<Treffer>, Fehler> {
    let json: Value = serde_json::from_str(text)
        .map_err(|_| Fehler::Suche("SearXNG did not answer with JSON.".into()))?;
    Ok(json["results"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|treffer| {
            Some(Treffer {
                titel: einzeilig(treffer["title"].as_str().unwrap_or_default()),
                url: treffer["url"].as_str()?.to_string(),
                auszug: einzeilig(treffer["content"].as_str().unwrap_or_default()),
                datum: treffer["publishedDate"]
                    .as_str()
                    .filter(|datum| !datum.is_empty())
                    .map(str::to_string),
            })
        })
        .collect())
}

// ----------------------------------------------------------------- Brave

async fn brave(
    client: &reqwest::Client,
    adresse: &Url,
    schluessel: &str,
    anfrage: &Anfrage,
) -> Result<Vec<Treffer>, Fehler> {
    let mut url = adresse.clone();
    {
        let mut abfrage = url.query_pairs_mut();
        abfrage.append_pair("q", &anfrage.suchtext());
        abfrage.append_pair("count", &anfrage.anzahl.clamp(1, 20).to_string());
        if let Some(sprache) = &anfrage.sprache {
            abfrage.append_pair("search_lang", sprache);
        }
        if let Some(zeitraum) = anfrage.zeitraum {
            let wert = match zeitraum {
                Zeitraum::Tag => "pd",
                Zeitraum::Woche => "pw",
                Zeitraum::Monat => "pm",
                Zeitraum::Jahr => "py",
            };
            abfrage.append_pair("freshness", wert);
        }
    }
    let mut schluessel = HeaderValue::from_str(schluessel.trim())
        .map_err(|_| Fehler::Suche("The Brave API key contains invalid characters.".into()))?;
    schluessel.set_sensitive(true);
    let antwort = client
        .get(url)
        .header(ACCEPT, HeaderValue::from_static("application/json"))
        .header("X-Subscription-Token", schluessel)
        .send()
        .await
        .map_err(|f| netz("Brave Search", f))?;
    let text = text_holen(antwort, "Brave Search").await?;
    brave_lesen(&text)
}

/// Die JSON-Antwort von Brave Search lesen.
pub fn brave_lesen(text: &str) -> Result<Vec<Treffer>, Fehler> {
    let json: Value = serde_json::from_str(text)
        .map_err(|_| Fehler::Suche("Brave Search did not answer with JSON.".into()))?;
    Ok(json["web"]["results"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|treffer| {
            Some(Treffer {
                titel: einzeilig(&ohne_tags(treffer["title"].as_str().unwrap_or_default())),
                url: treffer["url"].as_str()?.to_string(),
                auszug: einzeilig(&ohne_tags(
                    treffer["description"].as_str().unwrap_or_default(),
                )),
                datum: treffer["age"]
                    .as_str()
                    .or_else(|| treffer["page_age"].as_str())
                    .map(str::to_string),
            })
        })
        .collect())
}

fn ohne_tags(text: &str) -> String {
    Document::from(format!("<p>{text}</p>").as_str())
        .select("p")
        .text()
        .to_string()
}

fn einzeilig(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suchtext_traegt_die_domainfilter() {
        let mut anfrage = Anfrage {
            text: " rust mcp ".into(),
            ..Anfrage::default()
        };
        assert_eq!(anfrage.suchtext(), "rust mcp");
        anfrage.nur = vec!["docs.rs".into()];
        anfrage.ohne = vec!["reddit.com".into()];
        assert_eq!(anfrage.suchtext(), "rust mcp site:docs.rs -site:reddit.com");
        anfrage.nur = vec!["a.de".into(), "b.de".into()];
        anfrage.ohne.clear();
        assert_eq!(anfrage.suchtext(), "rust mcp (site:a.de OR site:b.de)");
    }

    #[test]
    fn treffer_werden_nach_domains_gefiltert() {
        let anfrage = Anfrage {
            nur: domains(&["https://www.Docs.rs/x".into()]),
            ohne: domains(&["*.blog.docs.rs".into()]),
            ..Anfrage::default()
        };
        assert_eq!(anfrage.nur, vec!["docs.rs"]);
        assert!(anfrage.passt("https://docs.rs/tokio"));
        assert!(anfrage.passt("https://www.docs.rs/tokio"));
        assert!(!anfrage.passt("https://blog.docs.rs/a"));
        assert!(!anfrage.passt("https://notdocs.rs/"));
    }

    #[test]
    fn searxng_und_brave_json() {
        let sx = r#"{"results":[{"url":"https://a.de/","title":"A","content":"Text  a","publishedDate":"2026-12-01"},{"title":"ohne url"}]}"#;
        let treffer = searxng_lesen(sx).unwrap();
        assert_eq!(treffer.len(), 1);
        assert_eq!(treffer[0].auszug, "Text a");
        assert_eq!(treffer[0].datum.as_deref(), Some("2026-12-01"));

        let br = r#"{"web":{"results":[{"title":"<strong>B</strong> Seite","url":"https://b.de/","description":"mit <strong>fett</strong>","age":"2 days ago"}]}}"#;
        let treffer = brave_lesen(br).unwrap();
        assert_eq!(treffer[0].titel, "B Seite");
        assert_eq!(treffer[0].auszug, "mit fett");
        assert_eq!(treffer[0].datum.as_deref(), Some("2 days ago"));
        assert!(brave_lesen("kein json").is_err());
    }

    #[test]
    fn debug_zeigt_keinen_schluessel() {
        let anbieter = Anbieter::Brave {
            adresse: Url::parse(BRAVE).unwrap(),
            schluessel: "GEHEIM-123".into(),
        };
        assert_eq!(format!("{anbieter:?}"), "Brave Search");
    }
}
