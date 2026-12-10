// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Was beim Sprechen mit Dynamics 365 schiefgehen kann.
//!
//! Zwei Regeln gelten für jeden Text aus diesem Modul: er enthält **kein
//! Token** und keine Kopfzeilen, und er sagt dem Agenten, was zu tun ist.
//! Dataverse antwortet auf Fehler mit JSON (`{"error":{"code","message"}}`),
//! ein Proxy oder eine Anmeldeseite dagegen mit HTML – beides wird zu einem
//! kurzen Satz.

/// Ein Fehler beim Sprechen mit Dataverse.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DynamicsFehler {
    /// Kein anwendbares Token: der User meldet sich im quiver-Fenster an.
    #[error(
        "Nicht angemeldet. Bitte im quiver-Fenster unter Tools → Dynamics 365 auf \
         „Anmelden“ klicken – ein Werkzeugaufruf öffnet keinen Browser."
    )]
    NichtAngemeldet,

    /// Der Mandant muss einmal zustimmen (AADSTS65001).
    #[error(
        "Die Zustimmung für Dynamics 365 fehlt in diesem Mandanten. Ein Administrator gibt sie \
         einmal frei; danach im quiver-Fenster erneut auf „Anmelden“ klicken."
    )]
    ZustimmungFehlt,

    /// Der Browser ist offen, die Anmeldung läuft noch.
    #[error("Die Anmeldung läuft im Browser – den Aufruf in einigen Sekunden wiederholen.")]
    WartetAufBrowser,

    /// Andere HTTP-Antwort.
    #[error("Dynamics 365 antwortete mit HTTP {status}: {text}")]
    Http { status: u16, text: String },

    /// Das Netz oder die Adresse stimmt nicht.
    #[error("Keine Verbindung zu Dynamics 365: {text}")]
    Netz { text: String },

    /// Eine Antwort hatte nicht die erwarteten Felder.
    #[error("{text}")]
    Antwort { text: String },

    /// Die Adresse im Feld `url` ist unbrauchbar.
    #[error("{text}")]
    Adresse { text: String },
}

impl DynamicsFehler {
    /// Ein Netzfehler ohne Kopfzeilen und ohne Token.
    pub fn netz(fehler: &reqwest::Error) -> DynamicsFehler {
        DynamicsFehler::Netz {
            text: fehler.to_string(),
        }
    }

    /// Aus einer Fehlerantwort einen kurzen Satz machen.
    ///
    /// Ist der Rumpf JSON mit `error.message`, zählt die Meldung von Dataverse;
    /// ein HTML-Rumpf (Proxy, Anmeldeseite) wird zu Text ohne Tags.
    pub fn aus_antwort(status: u16, rumpf: &str) -> DynamicsFehler {
        if let Ok(wert) = serde_json::from_str::<serde_json::Value>(rumpf) {
            if let Some(meldung) = crate::odata::fehler_text(&wert) {
                return DynamicsFehler::Http {
                    status,
                    text: kuerzen(&meldung, 300),
                };
            }
        }
        DynamicsFehler::Http {
            status,
            text: kuerzen(&ohne_html(rumpf), 300),
        }
    }
}

/// Sieht der Rumpf nach einer HTML-Seite aus?
pub fn ist_html(rumpf: &str) -> bool {
    let anfang = rumpf.trim_start().to_ascii_lowercase();
    anfang.starts_with("<!doctype html") || anfang.starts_with("<html") || anfang.contains("<html")
}

/// Grobe Kürzung für Fehlertexte.
fn kuerzen(text: &str, max: usize) -> String {
    let sauber = text.trim();
    if sauber.chars().count() <= max {
        return sauber.to_string();
    }
    let kurz: String = sauber.chars().take(max).collect();
    format!("{kurz} …")
}

/// HTML-Reste aus einem Fehlertext entfernen (Tags weg, Umbrüche zu Leerzeichen).
fn ohne_html(text: &str) -> String {
    let mut ergebnis = String::with_capacity(text.len());
    let mut im_tag = false;
    for zeichen in text.chars() {
        match zeichen {
            '<' => im_tag = true,
            '>' => im_tag = false,
            _ if im_tag => {}
            '\n' | '\r' | '\t' => ergebnis.push(' '),
            _ => ergebnis.push(zeichen),
        }
    }
    ergebnis.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eine_dataverse_meldung_wird_zu_einem_kurzen_satz() {
        let fehler = DynamicsFehler::aus_antwort(
            404,
            r#"{"error":{"code":"0x80040217","message":"Der Datensatz wurde nicht gefunden."}}"#,
        );
        assert_eq!(
            fehler,
            DynamicsFehler::Http {
                status: 404,
                text: "Der Datensatz wurde nicht gefunden.".into()
            }
        );
    }

    #[test]
    fn html_und_lange_texte_werden_gekuerzt() {
        assert!(ist_html(
            "<!DOCTYPE html><html><body>Anmelden</body></html>"
        ));
        assert!(ist_html("  <html lang=\"de\">"));
        assert!(!ist_html("{\"error\":{\"message\":\"nein\"}}"));

        let seite = format!("<html><body>{}</body></html>", "x".repeat(1000));
        let DynamicsFehler::Http { text, .. } = DynamicsFehler::aus_antwort(502, &seite) else {
            panic!("kein HTTP-Fehler");
        };
        assert!(text.chars().count() < 400, "{}", text.chars().count());
        assert!(text.ends_with('…'));
        assert!(!text.contains('<'), "{text}");
    }

    #[test]
    fn die_hinweise_nennen_das_quiver_fenster_und_kein_token() {
        let text = DynamicsFehler::NichtAngemeldet.to_string();
        assert!(text.contains("quiver-Fenster"), "{text}");
        assert!(text.contains("Dynamics 365"), "{text}");
        assert!(!text.to_lowercase().contains("bearer"), "{text}");

        let text = DynamicsFehler::ZustimmungFehlt.to_string();
        assert!(text.contains("Administrator"), "{text}");
    }
}
