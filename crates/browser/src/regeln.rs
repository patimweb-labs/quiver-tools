// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Reine Regeln: Sperrliste und erlaubte Adressen.
//!
//! Die Erweiterung prüft dieselbe Sperrliste vor jeder Aktion (sie sieht
//! jede Navigation); hier wird schon vor dem Senden abgelehnt, was sicher
//! gesperrt ist.

/// Die Sperrliste aus dem Feld: Komma, Semikolon oder Zeilenumbruch,
/// Kleinbuchstaben, ohne Schema, Pfad und führendes `*.`.
pub fn sperrliste_lesen(roh: &str) -> Vec<String> {
    let mut liste: Vec<String> = roh
        .split([',', ';', '\n', ' '])
        .map(|teil| {
            let teil = teil.trim().to_ascii_lowercase();
            let teil = teil
                .strip_prefix("https://")
                .or_else(|| teil.strip_prefix("http://"))
                .unwrap_or(&teil)
                .to_string();
            let teil = teil.split('/').next().unwrap_or("").to_string();
            teil.trim_start_matches("*.").trim_matches('.').to_string()
        })
        .filter(|teil| !teil.is_empty())
        .collect();
    liste.dedup();
    liste
}

/// Ist diese Adresse gesperrt (Domain selbst oder Unterdomain)?
pub fn gesperrt(adresse: &str, sperrliste: &[String]) -> bool {
    let Some(host) = url::Url::parse(adresse)
        .ok()
        .and_then(|url| url.host_str().map(str::to_ascii_lowercase))
    else {
        return false;
    };
    sperrliste
        .iter()
        .any(|domain| host == *domain || host.ends_with(&format!(".{domain}")))
}

/// Darf `browser_oeffnen` diese Adresse ansteuern? Nur http(s), `file:` und
/// `about:blank`; `javascript:`, `data:` und Browser-interne Seiten nicht.
pub fn adresse_pruefen(adresse: &str) -> Result<String, String> {
    let roh = adresse.trim();
    if roh == "about:blank" {
        return Ok(roh.to_string());
    }
    // „example.com“ ohne Schema meint https.
    let mit_schema = if roh.contains("://") {
        roh.to_string()
    } else {
        format!("https://{roh}")
    };
    let url = url::Url::parse(&mit_schema).map_err(|_| format!("„{roh}“ ist keine Adresse."))?;
    match url.scheme() {
        "http" | "https" | "file" => Ok(url.to_string()),
        schema => Err(format!(
            "Adressen mit „{schema}:“ öffnet quiver nicht – nur http, https und file."
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn die_sperrliste_wird_aufgeraeumt() {
        assert_eq!(
            sperrliste_lesen(" Bank.de, https://admin.example.com/x;*.intern.de\n\n"),
            vec!["bank.de", "admin.example.com", "intern.de"]
        );
        assert!(sperrliste_lesen("").is_empty());
    }

    #[test]
    fn gesperrt_sind_die_domain_und_ihre_unterdomains() {
        let liste = sperrliste_lesen("bank.de");
        assert!(gesperrt("https://bank.de/konto", &liste));
        assert!(gesperrt("https://online.BANK.de", &liste));
        assert!(!gesperrt("https://meinebank.de", &liste), "kein Teilwort");
        assert!(!gesperrt("about:blank", &liste));
    }

    #[test]
    fn nur_gewoehnliche_adressen() {
        assert_eq!(
            adresse_pruefen("example.com").unwrap(),
            "https://example.com/"
        );
        assert!(adresse_pruefen("http://localhost:5173/x").is_ok());
        assert!(adresse_pruefen("about:blank").is_ok());
        assert!(adresse_pruefen("javascript:alert(1)").is_err());
        assert!(adresse_pruefen("chrome://settings").is_err());
        assert!(adresse_pruefen("data:text/html,hi").is_err());
    }
}
