// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Das Werkzeug „Web“: Felder und Verbindungstest (ADR 0022 §6).
//!
//! | Feld | Art | Quelle | Bedeutung |
//! |---|---|---|---|
//! | `search` | Auswahl | Satz | Suchanbieter: automatisch (Standard), SearXNG, Brave Search, aus |
//! | `searxng_url` | Adresse | Satz | Adresse der eigenen SearXNG-Instanz |
//! | `brave_api_key` | Passwort | Tresor | Schlüssel für Brave Search |
//! | `blocklist` | Text | Satz | Domains, die nie gelesen werden |
//! | `allow_internal` | Schalter | Gerät | interne Adressen (Intranet) erlauben, Standard aus |
//!
//! Kein Schreibschalter: alle Werkzeuge lesen nur.

use quiver_tools_kern::{schalter_aus, Bericht, Feld, FeldArt, Profil, Werkzeug};
use url::Url;

use crate::suche::{self, Anbieter, Anfrage};
use crate::ziel::Regeln;

/// Kurzname: Programm `quiver-web`, Umgebung `WEB_*`.
pub const NAME: &str = "web";
/// Anzeigename.
pub const TITEL: &str = "Web";

pub const SUCHE: &str = "search";
pub const SEARXNG: &str = "searxng_url";
pub const BRAVE_SCHLUESSEL: &str = "brave_api_key";
pub const SPERRLISTE: &str = "blocklist";
pub const INTERN: &str = "allow_internal";

/// Das Web-Werkzeug.
#[derive(Debug, Clone, Copy, Default)]
pub struct Web;

impl Werkzeug for Web {
    fn name(&self) -> &'static str {
        NAME
    }

    fn titel(&self) -> &'static str {
        TITEL
    }

    fn beschreibung(&self) -> &'static str {
        "Webseiten lesen (als Markdown, auch PDF), Links einer Seite auflisten und im Web \
         suchen. Nur lesend, ohne Anmeldung und Cookies; interne Adressen sind gesperrt. Für \
         Seiten mit Anmeldung oder viel JavaScript: das Tool „Browser“."
    }

    fn felder(&self) -> Vec<Feld> {
        vec![
            Feld {
                name: SUCHE,
                titel: "Suche",
                art: FeldArt::Auswahl(vec![
                    ("automatisch".into(), "Automatisch".into()),
                    ("searxng".into(), "SearXNG (eigene Instanz)".into()),
                    ("brave".into(), "Brave Search (API-Schlüssel)".into()),
                    ("aus".into(), "Keine Suche".into()),
                ]),
                pflicht: false,
                standard: Some("automatisch"),
                hilfe: "Womit web_suchen sucht. Automatisch: SearXNG, wenn unten eine Adresse \
                        steht, sonst Brave Search mit Schlüssel, sonst keine Suche (Lesen geht \
                        immer).",
                link: None,
            },
            Feld {
                name: SEARXNG,
                titel: "SearXNG-Adresse",
                art: FeldArt::Url,
                pflicht: false,
                standard: None,
                hilfe: "Nur für SearXNG: die Adresse der Instanz mit https:// (z. B. \
                        https://suche.example.test). Dort muss in settings.yml unter \
                        search.formats auch json stehen.",
                link: None,
            },
            Feld {
                name: BRAVE_SCHLUESSEL,
                titel: "Brave-API-Schlüssel",
                art: FeldArt::Passwort,
                pflicht: false,
                standard: None,
                hilfe: "Nur für Brave Search: der Schlüssel aus dem Brave-Search-API-Konto.",
                link: Some((
                    "Schlüssel erstellen",
                    "https://api-dashboard.search.brave.com/app/keys",
                )),
            },
            Feld {
                name: SPERRLISTE,
                titel: "Gesperrte Seiten",
                art: FeldArt::Text,
                pflicht: false,
                standard: None,
                hilfe: "Domains, durch Komma getrennt (z. B. bank.de, admin.example.com). Diese \
                        Seiten und ihre Unterdomains liest das Tool nie.",
                link: None,
            },
            Feld {
                name: INTERN,
                titel: "Interne Adressen erlauben",
                art: FeldArt::Schalter,
                pflicht: false,
                standard: Some("aus"),
                hilfe: "Erlaubt Adressen im eigenen Netz (Intranet, localhost, 10.x, 192.168.x). \
                        Aus heißt: ein Agent kommt über dieses Gerät nur ins öffentliche \
                        Internet.",
                link: None,
            },
        ]
    }

    fn felder_vom_server(&self) -> &'static [&'static str] {
        &[SUCHE, SEARXNG, SPERRLISTE]
    }

    /// Die Suche einmal ausprobieren; ohne Suche nur die Einstellungen nennen.
    async fn testen(&self, profil: &Profil) -> anyhow::Result<String> {
        let wert = |feld: &str| {
            profil
                .werte
                .get(feld)
                .or_else(|| profil.geheim.get(feld))
                .cloned()
        };
        let einstellungen = Einstellungen::aus(wert);
        let mut bericht = Bericht::neu();
        match einstellungen.suche {
            Err(hinweis) => anyhow::bail!(hinweis),
            Ok(None) => bericht.ok("Lesen bereit", "Suche ist aus"),
            Ok(Some(anbieter)) => {
                let anfrage = Anfrage {
                    text: "quiver mcp".into(),
                    anzahl: 3,
                    ..Anfrage::default()
                };
                let treffer = suche::suchen(&anbieter, &anfrage)
                    .await
                    .map_err(|fehler| anyhow::anyhow!(fehler.to_string()))?;
                bericht.ok(
                    format!("Suche über {}", anbieter.name()),
                    format!("{} Treffer", treffer.len()),
                );
            }
        }
        if einstellungen.regeln.intern_erlauben {
            bericht.ok("Interne Adressen", "erlaubt");
        }
        Ok(bericht.text())
    }
}

/// Die Einstellungen aus dem Zugang.
#[derive(Debug, Clone)]
pub struct Einstellungen {
    pub regeln: Regeln,
    /// `Ok(None)`: Suche aus. `Err`: falsch eingerichtet, mit Hinweis.
    pub suche: Result<Option<Anbieter>, String>,
}

impl Einstellungen {
    /// Aus den Feldwerten (Name → Wert).
    pub fn aus(wert: impl Fn(&str) -> Option<String>) -> Einstellungen {
        let leer_ist_nichts = |feld: &str| wert(feld).filter(|text| !text.trim().is_empty());
        let regeln = Regeln::neu(
            schalter_aus(leer_ist_nichts(INTERN).as_deref()),
            &leer_ist_nichts(SPERRLISTE).unwrap_or_default(),
        );
        let wahl = leer_ist_nichts(SUCHE)
            .unwrap_or_else(|| "automatisch".into())
            .trim()
            .to_ascii_lowercase();
        let suche = match wahl.as_str() {
            "aus" | "off" | "keine" | "none" => Ok(None),
            "automatisch" | "auto" | "" => {
                if let Some(roh) = leer_ist_nichts(SEARXNG) {
                    quiver_tools_kern::net::adresse_erlaubt(&roh, false)
                        .map(|adresse| Some(Anbieter::Searxng { adresse }))
                        .map_err(|fehler| format!("SearXNG-Adresse: {fehler}"))
                } else if let Some(schluessel) = leer_ist_nichts(BRAVE_SCHLUESSEL) {
                    Ok(Some(Anbieter::Brave {
                        adresse: Url::parse(suche::BRAVE).expect("feste Adresse"),
                        schluessel,
                    }))
                } else {
                    Ok(None)
                }
            }
            "searxng" => match leer_ist_nichts(SEARXNG) {
                None => Err(
                    "SearXNG is selected as search, but the quiver entry has no \
                             „SearXNG-Adresse“. The admin sets it in the quiver library."
                        .to_string(),
                ),
                Some(roh) => quiver_tools_kern::net::adresse_erlaubt(&roh, false)
                    .map(|adresse| Some(Anbieter::Searxng { adresse }))
                    .map_err(|fehler| format!("SearXNG-Adresse: {fehler}")),
            },
            "brave" => match leer_ist_nichts(BRAVE_SCHLUESSEL) {
                None => Err(
                    "Brave Search is selected, but „Brave-API-Schlüssel“ is empty in \
                             the quiver window."
                        .to_string(),
                ),
                Some(schluessel) => Ok(Some(Anbieter::Brave {
                    adresse: Url::parse(suche::BRAVE).expect("feste Adresse"),
                    schluessel,
                })),
            },
            sonst => Err(format!(
                "Unknown search „{sonst}“ – allowed: automatisch, searxng, brave, aus."
            )),
        };
        Einstellungen { regeln, suche }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn mit(paare: &[(&str, &str)]) -> Einstellungen {
        let werte: HashMap<String, String> = paare
            .iter()
            .map(|(name, wert)| (name.to_string(), wert.to_string()))
            .collect();
        Einstellungen::aus(|feld| werte.get(feld).cloned())
    }

    #[test]
    fn ohne_werte_keine_suche_und_nur_oeffentlich() {
        let e = mit(&[]);
        assert!(matches!(e.suche, Ok(None)));
        assert!(!e.regeln.intern_erlauben);
        assert!(e.regeln.sperrliste.is_empty());
    }

    #[test]
    fn automatisch_nimmt_searxng_vor_brave() {
        assert!(matches!(
            mit(&[
                (SEARXNG, "https://suche.example.de"),
                (BRAVE_SCHLUESSEL, "k")
            ])
            .suche,
            Ok(Some(Anbieter::Searxng { .. }))
        ));
        assert!(matches!(
            mit(&[(BRAVE_SCHLUESSEL, "k")]).suche,
            Ok(Some(Anbieter::Brave { .. }))
        ));
        assert!(mit(&[(SEARXNG, "http://10.0.0.1")]).suche.is_err());
    }

    #[test]
    fn searxng_braucht_eine_https_adresse() {
        assert!(mit(&[(SUCHE, "searxng")]).suche.is_err());
        assert!(mit(&[(SUCHE, "searxng"), (SEARXNG, "http://10.0.0.1")])
            .suche
            .is_err());
        assert!(matches!(
            mit(&[(SUCHE, "searxng"), (SEARXNG, "https://suche.example.de")]).suche,
            Ok(Some(Anbieter::Searxng { .. }))
        ));
    }

    #[test]
    fn brave_braucht_den_schluessel_und_aus_ist_aus() {
        assert!(mit(&[(SUCHE, "brave")]).suche.is_err());
        assert!(matches!(
            mit(&[(SUCHE, "brave"), (BRAVE_SCHLUESSEL, "k")]).suche,
            Ok(Some(Anbieter::Brave { .. }))
        ));
        assert!(matches!(mit(&[(SUCHE, "aus")]).suche, Ok(None)));
        assert!(mit(&[(SUCHE, "google")]).suche.is_err());
    }

    #[test]
    fn schalter_und_sperrliste_kommen_an() {
        let e = mit(&[(INTERN, "an"), (SPERRLISTE, "bank.de, intern.de")]);
        assert!(e.regeln.intern_erlauben);
        assert_eq!(e.regeln.sperrliste, vec!["bank.de", "intern.de"]);
    }

    #[test]
    fn felder_und_quellen() {
        let felder = Web.felder();
        let namen: Vec<_> = felder.iter().map(|feld| feld.name).collect();
        assert_eq!(
            namen,
            vec![SUCHE, SEARXNG, BRAVE_SCHLUESSEL, SPERRLISTE, INTERN]
        );
        assert!(felder.iter().all(|feld| !feld.pflicht));
        assert_eq!(felder[2].art, FeldArt::Passwort);
    }
}
