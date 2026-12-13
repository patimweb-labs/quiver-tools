// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Das Werkzeug „Browser“: Felder, Knopf „Einrichten“ und der Selbsttest.
//!
//! | Feld | Bedeutung |
//! |---|---|
//! | `browser` | welcher Browser eingerichtet und geöffnet wird |
//! | `schreiben` | klicken, tippen, Formulare (Standard aus) |
//! | `blocklist` | Domains, auf denen das Tool nichts tut (vom Admin im Satz) |
//! | `javascript` | `browser_js` erlauben (Standard aus) |
//! | `record` | Schritte im Speicher mitschreiben (Standard an) |
//! | `script_folder` | wohin `browser_als_skript` schreibt |
//! | `flatpak` | Flatpak-Browser einrichten (ADR 0021 §3a, Standard aus) |

use quiver_tools_kern::{
    Bericht, Feld, FeldArt, Profil, Werkzeug, FELD_SCHREIBEN, TITEL_SCHREIBEN,
};

use crate::orte::Browser;

/// Kurzname: Programm `quiver-browser`, Umgebung `BROWSER_*`.
pub const NAME: &str = "browser";
/// Anzeigename.
pub const TITEL: &str = "Browser";

pub const FELD_BROWSER: &str = "browser";
/// Wert des Feldes `browser`, wenn quiver-browser selbst wählt.
pub const AUTOMATISCH: &str = "automatisch";
pub const FELD_SPERRLISTE: &str = "blocklist";
pub const FELD_JAVASCRIPT: &str = "javascript";
pub const FELD_AUFZEICHNEN: &str = "record";
pub const FELD_SKRIPT_ORDNER: &str = "script_folder";
pub const FELD_FLATPAK: &str = "flatpak";

/// Das Browser-Werkzeug.
#[derive(Debug, Clone, Copy, Default)]
pub struct BrowserWerkzeug;

/// Die Einstellungen aus dem Zugang, schon gelesen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Einstellungen {
    /// `None` = automatisch: der erste installierte Chromium-Browser.
    pub browser: Option<Browser>,
    pub schreiben: bool,
    pub sperrliste: Vec<String>,
    pub javascript: bool,
    pub aufzeichnen: bool,
    pub skript_ordner: Option<std::path::PathBuf>,
    pub flatpak: bool,
}

impl Default for Einstellungen {
    fn default() -> Self {
        Einstellungen {
            browser: None,
            schreiben: false,
            sperrliste: Vec::new(),
            javascript: false,
            aufzeichnen: true,
            skript_ordner: None,
            flatpak: false,
        }
    }
}

impl Einstellungen {
    /// Aus einem Zugang. Fehlende Werte nehmen den Standard.
    pub fn aus_profil(profil: &Profil) -> Einstellungen {
        let wert = |name: &str| profil.werte.get(name).map(String::as_str);
        let standard = Einstellungen::default();
        Einstellungen {
            browser: wert(FELD_BROWSER)
                .and_then(Browser::aus_kennung)
                .or(standard.browser),
            schreiben: quiver_tools_kern::schalter_aus(wert(FELD_SCHREIBEN)),
            sperrliste: crate::regeln::sperrliste_lesen(wert(FELD_SPERRLISTE).unwrap_or("")),
            javascript: quiver_tools_kern::schalter_aus(wert(FELD_JAVASCRIPT)),
            // Standard an: nur ein ausdrückliches „aus“ schaltet ab.
            aufzeichnen: !matches!(
                wert(FELD_AUFZEICHNEN).map(|w| w.trim().to_ascii_lowercase()),
                Some(w) if matches!(w.as_str(), "aus" | "nein" | "0" | "false" | "off")
            ),
            skript_ordner: wert(FELD_SKRIPT_ORDNER)
                .map(str::trim)
                .filter(|w| !w.is_empty())
                .map(std::path::PathBuf::from),
            flatpak: quiver_tools_kern::schalter_aus(wert(FELD_FLATPAK)),
        }
    }

    /// Aus der Umgebung des Prozesses (Unterbefehle `einrichten` usw.).
    pub fn aus_umgebung() -> Einstellungen {
        match quiver_tools_kern::Zugang::neu(&BrowserWerkzeug).profil() {
            Ok(profil) => Einstellungen::aus_profil(&profil),
            Err(_) => Einstellungen::default(),
        }
    }
}

impl Werkzeug for BrowserWerkzeug {
    fn name(&self) -> &'static str {
        NAME
    }

    fn titel(&self) -> &'static str {
        TITEL
    }

    fn beschreibung(&self) -> &'static str {
        "Den eigenen Chromium-Browser (Chrome, Edge, Brave, Chromium, Vivaldi) sichtbar \
         steuern: Seiten lesen, klicken, tippen, Screenshots – nur in der Tab-Gruppe „quiver“, \
         mit Zeiger, Leuchtrahmen und Stopp. Abläufe lassen sich als Playwright- oder \
         Selenium-Code ausgeben. Einmal „Einrichten“ und die Erweiterung im Browser laden."
    }

    fn felder(&self) -> Vec<Feld> {
        vec![
            Feld {
                name: FELD_BROWSER,
                titel: "Browser",
                art: FeldArt::Auswahl(
                    std::iter::once((AUTOMATISCH.to_string(), "Automatisch".to_string()))
                        .chain(
                            Browser::ALLE
                                .iter()
                                .map(|b| (b.kennung().to_string(), b.anzeige().to_string())),
                        )
                        .collect(),
                ),
                pflicht: true,
                standard: Some(AUTOMATISCH),
                hilfe: "„Einrichten“ trägt quiver in jeden installierten Chromium-Browser ein und \
                        öffnet diesen. „Automatisch“ nimmt den ersten, den es findet; ein Browser, \
                        der nicht installiert ist, wird gemeldet.",
                link: None,
            },
            Feld {
                name: FELD_SCHREIBEN,
                titel: TITEL_SCHREIBEN,
                art: FeldArt::Schalter,
                pflicht: false,
                standard: Some("aus"),
                hilfe: "Klicken, tippen und Formulare ausfüllen. Ohne diesen Schalter kann ein \
                        Agent nur lesen, navigieren und Screenshots machen.",
                link: None,
            },
            Feld {
                name: FELD_SPERRLISTE,
                titel: "Gesperrte Seiten",
                art: FeldArt::Text,
                pflicht: false,
                standard: None,
                hilfe: "Domains, durch Komma getrennt (z. B. bank.de, admin.example.com). Dort \
                        liest und bedient das Tool nichts, auch nicht Unterdomains.",
                link: None,
            },
            Feld {
                name: FELD_JAVASCRIPT,
                titel: "JavaScript ausführen",
                art: FeldArt::Schalter,
                pflicht: false,
                standard: Some("aus"),
                hilfe: "Erlaubt browser_js: beliebigen Code im Tab auswerten.",
                link: None,
            },
            Feld {
                name: FELD_AUFZEICHNEN,
                titel: "Schritte mitschreiben",
                art: FeldArt::Schalter,
                pflicht: false,
                standard: Some("an"),
                hilfe: "Die Schritte einer Sitzung bleiben im Speicher (nie in einer Datei), \
                        damit ein Agent sie als Playwright- oder Selenium-Code ausgeben kann. \
                        Passwörter werden nie gemerkt.",
                link: None,
            },
            Feld {
                name: FELD_SKRIPT_ORDNER,
                titel: "Ordner für Skripte",
                art: FeldArt::Ordner,
                pflicht: false,
                standard: None,
                hilfe: "Hierhin schreibt browser_als_skript. Leer: der Code kommt nur als Antwort.",
                link: None,
            },
            Feld {
                name: FELD_FLATPAK,
                titel: "Flatpak-Browser freigeben",
                art: FeldArt::Schalter,
                pflicht: false,
                standard: Some("aus"),
                hilfe: "Nur Linux: richtet einen Flatpak-Browser ein (flatpak-spawn --host). Der \
                        Browser darf dann Programme außerhalb seiner Sandbox starten.",
                link: None,
            },
        ]
    }

    fn felder_vom_server(&self) -> &'static [&'static str] {
        &[FELD_SPERRLISTE]
    }

    fn verbindungstest(&self) -> bool {
        false
    }

    fn anmeldung(&self) -> Option<quiver_tools_kern::Anmeldung> {
        Some(quiver_tools_kern::Anmeldung {
            anmelden: vec![crate::befehle::EINRICHTEN.to_string()],
            status: vec![crate::befehle::STATUS.to_string()],
            abmelden: vec![crate::befehle::ENTFERNEN.to_string()],
        })
    }

    /// `quiver-browser testen`: ist die Erweiterung verbunden?
    async fn testen(&self, profil: &Profil) -> anyhow::Result<String> {
        let einstellungen = Einstellungen::aus_profil(profil);
        let info = crate::bruecke::Verbindung::verbinden(&crate::orte::Treffpunkt::aus_umgebung()?)
            .await?
            .hallo()
            .await?;
        let mut bericht = Bericht::neu();
        bericht.ok(
            format!("Erweiterung {}", info.version),
            format!(
                "{} · {}",
                crate::orte::anzeige_von(einstellungen.browser),
                info.browser
            ),
        );
        Ok(bericht.text())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profil(paare: &[(&str, &str)]) -> Profil {
        let mut profil = Profil::leer();
        for (k, v) in paare {
            profil.werte.insert((*k).into(), (*v).into());
        }
        profil
    }

    #[test]
    fn ohne_angaben_gelten_sichere_standards() {
        let e = Einstellungen::aus_profil(&profil(&[]));
        assert_eq!(e, Einstellungen::default());
        assert!(!e.schreiben && !e.javascript && !e.flatpak);
        assert!(e.aufzeichnen, "mitschreiben ist Standard");
    }

    #[test]
    fn die_werte_werden_gelesen() {
        let e = Einstellungen::aus_profil(&profil(&[
            (FELD_BROWSER, "brave"),
            (FELD_SCHREIBEN, "an"),
            (FELD_SPERRLISTE, "Bank.de, ,admin.example.com"),
            (FELD_AUFZEICHNEN, "aus"),
            (FELD_SKRIPT_ORDNER, " /tmp/skripte "),
        ]));
        assert_eq!(e.browser, Some(Browser::Brave));
        assert!(e.schreiben);
        assert_eq!(e.sperrliste, vec!["bank.de", "admin.example.com"]);
        assert!(!e.aufzeichnen);
        assert_eq!(e.skript_ordner, Some("/tmp/skripte".into()));
    }

    #[test]
    fn felder_und_knopf() {
        let felder = BrowserWerkzeug.felder();
        assert!(
            felder.iter().all(|f| f.art != FeldArt::Passwort),
            "kein Geheimnis"
        );
        assert!(!BrowserWerkzeug.verbindungstest());
        let anmeldung = BrowserWerkzeug.anmeldung().expect("Knopf");
        assert_eq!(anmeldung.anmelden, vec!["einrichten"]);
    }
}
