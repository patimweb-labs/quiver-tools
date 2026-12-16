// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Der Zugang eines Werkzeugs aus der Umgebung (SPEC §2).
//!
//! quiver legt die Werte der Felder aus dem Bibliothekseintrag als Umgebung ab:
//! `<NAME>_<FELD>` in Großbuchstaben, z. B. `OUTLINE_URL` und `OUTLINE_API_KEY`.
//! Der Kern liest sie, prüft die Pflichtfelder und bildet daraus das eine Profil
//! `standard`. Ein leerer Wert zählt als nicht gesetzt.
//!
//! Seit der Umstellung auf englische Namen sind die Feldnamen und damit die
//! Variablennamen englisch (`ZEP_USER` statt `ZEP_BENUTZER`). Die alten Namen
//! gelten weiter: [`env_with_legacy`] liest den neuen Namen zuerst und fällt
//! sonst auf den alten zurück. So laufen eine bestehende Installation und ein
//! älterer quiver-Client ohne Zutun weiter.
//!
//! Im **Bibliothekseintrag** stehen dagegen weiter die alten Namen
//! ([`eintrag_name`]): sie sind der Schlüssel, unter dem der Client die Werte
//! und Geheimnisse des Users ablegt. Erst wenn der Client sie mitnimmt, dürfen
//! sie sich ändern.

use std::collections::BTreeMap;

use crate::profil::{Profil, ProfilFehler};
use crate::{Feld, FeldArt, Werkzeug};

/// Name des einen Zugangs (SPEC §2).
pub const PROFIL: &str = "standard";

/// Der Name der Umgebungsvariablen eines Feldes: `outline` + `url` → `OUTLINE_URL`.
pub fn schluessel(werkzeug: &str, feld: &str) -> String {
    format!("{}_{}", werkzeug.to_uppercase(), feld.to_uppercase())
}

/// Alte (deutsche) und neue (englische) Namen der Umgebungsvariablen.
///
/// Die Liste ist die eine Wahrheit für den Rückfall; `docs/environment.md`
/// nennt dieselben Paare. Ein Eintrag fehlt hier bewusst: Namen, die schon
/// englisch waren, und der Vertrag mit dem Client (`QUIVER_KEY`,
/// `QUIVER_TOOL_DATA`) bleiben unverändert.
pub const ALT_NACH_NEU: &[(&str, &str)] = &[
    // Felder eines Zugangs (`<NAME>_<FELD>`) – der Einfachheit halber je
    // Werkzeug ausgeschrieben, damit die Liste ohne Code lesbar ist.
    ("ABAP_BENUTZER", "ABAP_USER"),
    ("ABAP_MANDANT", "ABAP_CLIENT"),
    ("ABAP_SPRACHE", "ABAP_LANGUAGE"),
    ("ABAP_PASSWORT", "ABAP_PASSWORD"),
    ("ABAP_ZERTIFIKAT_PRUEFEN", "ABAP_VERIFY_CERTIFICATE"),
    ("ABAP_CA_ZERTIFIKAT", "ABAP_CA_CERTIFICATE"),
    ("ABAP_UNVERSCHLUESSELT_ERLAUBEN", "ABAP_ALLOW_INSECURE"),
    ("ABAP_SCHREIBEN", "ABAP_WRITE"),
    ("BROWSER_SCHREIBEN", "BROWSER_WRITE"),
    ("CONFLUENCE_NUR", "CONFLUENCE_ONLY"),
    ("CONFLUENCE_CA_ZERTIFIKAT", "CONFLUENCE_CA_CERTIFICATE"),
    (
        "CONFLUENCE_UNVERSCHLUESSELT_ERLAUBEN",
        "CONFLUENCE_ALLOW_INSECURE",
    ),
    ("CONFLUENCE_SCHREIBEN", "CONFLUENCE_WRITE"),
    ("DEVOPS_PROJEKT", "DEVOPS_PROJECT"),
    ("DEVOPS_CA_ZERTIFIKAT", "DEVOPS_CA_CERTIFICATE"),
    ("DEVOPS_UNVERSCHLUESSELT_ERLAUBEN", "DEVOPS_ALLOW_INSECURE"),
    ("DEVOPS_SCHREIBEN", "DEVOPS_WRITE"),
    ("DRAWIO_ORDNER", "DRAWIO_FOLDER"),
    ("DRAWIO_SCHREIBEN", "DRAWIO_WRITE"),
    ("EMAIL_ADRESSE", "EMAIL_ADDRESS"),
    ("EMAIL_IMAP_SICHERHEIT", "EMAIL_IMAP_SECURITY"),
    ("EMAIL_SMTP_SICHERHEIT", "EMAIL_SMTP_SECURITY"),
    ("EMAIL_BENUTZER", "EMAIL_USER"),
    ("EMAIL_PASSWORT", "EMAIL_PASSWORD"),
    ("EMAIL_ZERTIFIKAT_PRUEFEN", "EMAIL_VERIFY_CERTIFICATE"),
    ("EMAIL_SCHREIBEN", "EMAIL_WRITE"),
    ("EXCALIDRAW_ORDNER", "EXCALIDRAW_FOLDER"),
    ("EXCALIDRAW_SCHREIBEN", "EXCALIDRAW_WRITE"),
    ("JIRA_NUR", "JIRA_ONLY"),
    ("JIRA_CA_ZERTIFIKAT", "JIRA_CA_CERTIFICATE"),
    ("JIRA_UNVERSCHLUESSELT_ERLAUBEN", "JIRA_ALLOW_INSECURE"),
    ("JIRA_SCHREIBEN", "JIRA_WRITE"),
    ("OUTLINE_ORDNER", "OUTLINE_FOLDER"),
    ("OUTLINE_CA_ZERTIFIKAT", "OUTLINE_CA_CERTIFICATE"),
    (
        "OUTLINE_UNVERSCHLUESSELT_ERLAUBEN",
        "OUTLINE_ALLOW_INSECURE",
    ),
    ("OUTLINE_SCHREIBEN", "OUTLINE_WRITE"),
    ("POWERBI_SCHREIBEN", "POWERBI_WRITE"),
    ("ZEP_BENUTZER", "ZEP_USER"),
    ("ZEP_PASSWORT", "ZEP_PASSWORD"),
    ("ZEP_UNVERSCHLUESSELT_ERLAUBEN", "ZEP_ALLOW_INSECURE"),
    ("ZEP_SCHREIBEN", "ZEP_WRITE"),
    ("ZEPHYR_BASIS_URL", "ZEPHYR_BASE_URL"),
    ("ZEPHYR_PROJEKT", "ZEPHYR_PROJECT"),
    ("ZEPHYR_NUR", "ZEPHYR_ONLY"),
    ("ZEPHYR_CA_ZERTIFIKAT", "ZEPHYR_CA_CERTIFICATE"),
    ("ZEPHYR_UNVERSCHLUESSELT_ERLAUBEN", "ZEPHYR_ALLOW_INSECURE"),
    ("ZEPHYR_SCHREIBEN", "ZEPHYR_WRITE"),
    // Eigene Variablen der Werkzeuge.
    ("M365_SCHREIBEN", "M365_WRITE"),
    ("M365_SCHREIBEN_MAIL", "M365_WRITE_MAIL"),
    ("M365_SCHREIBEN_KALENDER", "M365_WRITE_CALENDAR"),
    ("M365_SCHREIBEN_DATEIEN", "M365_WRITE_FILES"),
    ("M365_SCHREIBEN_TEAMS", "M365_WRITE_TEAMS"),
    ("M365_SCHREIBEN_PLANNER", "M365_WRITE_PLANNER"),
    ("M365_SCHREIBEN_KONTAKTE", "M365_WRITE_CONTACTS"),
    ("M365_SCHREIBEN_ONENOTE", "M365_WRITE_ONENOTE"),
    ("M365_TRESOR", "M365_VAULT"),
    ("M365_ZEITZONE", "M365_TIMEZONE"),
    ("ZEP_TRESOR", "ZEP_VAULT"),
    ("ZEP_ZUSTAND", "ZEP_STATE"),
    ("QUIVER_SSH_DATEN", "QUIVER_SSH_DATA"),
    ("QUIVER_ZUGAENGE", "QUIVER_ACCESS"),
];

/// Der alte Name zu einem neuen, falls es einen gibt.
pub fn alter_name(neu: &str) -> Option<&'static str> {
    ALT_NACH_NEU
        .iter()
        .find(|(_, neu_name)| *neu_name == neu)
        .map(|(alt, _)| *alt)
}

/// Alte (deutsche) und neue (englische) Namen der **Felder** selbst.
///
/// Die Tabelle hat zwei Aufgaben:
///
/// - **Lesen**: die Felder eines Zugangs stehen bei Werkzeugen mit mehreren
///   Zugängen (`Werkzeug::mehrfach`) als JSON-Schlüssel in
///   [`crate::zugaenge::UMGEBUNG`]. Ein älterer quiver-Client schreibt dort noch
///   die deutschen Namen; sie gelten weiter, solange es den neuen Schlüssel
///   nicht gibt.
/// - **Bibliothekseintrag**: [`eintrag_name`] gibt den deutschen Namen zurück,
///   damit `quiver-<tool> eintrag` die stabilen Feldnamen behält (siehe dort).
pub const FELD_ALT_NACH_NEU: &[(&str, &str)] = &[
    ("adresse", "address"),
    ("austauschordner", "exchange_folder"),
    ("basis_url", "base_url"),
    ("benutzer", "user"),
    ("ca_zertifikat", "ca_certificate"),
    ("imap_sicherheit", "imap_security"),
    ("mandant", "client"),
    ("nur", "only"),
    ("ordner", "folder"),
    ("passwort", "password"),
    ("projekt", "project"),
    ("schreiben", "write"),
    ("schreiben_dateien", "write_files"),
    ("schreiben_kalender", "write_calendar"),
    ("schreiben_kontakte", "write_contacts"),
    ("schreiben_mail", "write_mail"),
    ("schreiben_onenote", "write_onenote"),
    ("schreiben_planner", "write_planner"),
    ("schreiben_teams", "write_teams"),
    ("smtp_sicherheit", "smtp_security"),
    ("sprache", "language"),
    ("unverschluesselt_erlauben", "allow_insecure"),
    ("zertifikat_pruefen", "verify_certificate"),
];

/// Der alte Feldname zu einem neuen, falls es einen gibt.
pub fn feld_alter_name(neu: &str) -> Option<&'static str> {
    FELD_ALT_NACH_NEU
        .iter()
        .find(|(_, neu_name)| *neu_name == neu)
        .map(|(alt, _)| *alt)
}

/// Der Name, unter dem ein Feld **im Bibliothekseintrag** steht.
///
/// Dieser Name gehört dem Client, nicht dem Werkzeug: quiver legt die Werte und
/// Geheimnisse des Users unter genau diesem Schlüssel ab (im Tresor z. B. unter
/// `…/passwort`) und bildet daraus `<NAME>_<FELD>`. Ein neuer Name hier ließe
/// alle eingetragenen Werte und Passwörter fallen und stellte die Schalter auf
/// ihren Standard zurück. Darum gibt [`eintrag_name`] den Namen aus
/// [`FELD_ALT_NACH_NEU`] zurück – **ändern nur mit Client-Migration**
/// (`docs/environment.md`). Gelesen wird trotzdem beides: erst der neue Name,
/// dann der alte ([`crate::env_with_legacy`]).
pub fn eintrag_name(neu: &str) -> &str {
    feld_alter_name(neu).unwrap_or(neu)
}

/// Ein Wert aus der Umgebung: der neue Name gewinnt, sonst der alte.
///
/// Ein leerer Wert (auch nur Leerraum) zählt als nicht gesetzt – damit gilt
/// derselbe Grundsatz wie überall im Kern, und ein leerer neuer Name fällt auf
/// den alten zurück statt den Zugang zu verlieren.
pub fn env_with_legacy(neu: &str, alt: &str) -> Option<String> {
    mit_rueckfall(|name| std::env::var(name).ok(), neu, alt)
}

/// Die reine Regel hinter [`env_with_legacy`] (Tests, Sonderfälle).
pub fn mit_rueckfall(
    lesen: impl Fn(&str) -> Option<String>,
    neu: &str,
    alt: &str,
) -> Option<String> {
    let gesetzt = |name: &str| {
        if name.is_empty() {
            return None;
        }
        lesen(name).filter(|roh| !roh.trim().is_empty())
    };
    gesetzt(neu).or_else(|| gesetzt(alt))
}

/// Wie [`env_with_legacy`], aber der alte Name kommt aus [`alter_name`].
///
/// Das ist der Weg für Felder eines Zugangs: der Name entsteht aus
/// `Werkzeug` und Feld, der alte Name steht in [`ALT_NACH_NEU`].
pub fn wert_mit_alt(lesen: impl Fn(&str) -> Option<String>, neu: &str) -> Option<String> {
    mit_rueckfall(lesen, neu, alter_name(neu).unwrap_or(""))
}

/// Der Zugang eines Werkzeugs, gelesen aus seiner Umgebung.
#[derive(Clone)]
pub struct Zugang {
    werkzeug: &'static str,
    titel: &'static str,
    felder: Vec<Feld>,
    /// Was die Umgebung gesetzt hat (Feldname → Wert); leere Werte fehlen hier.
    werte: BTreeMap<String, String>,
}

impl std::fmt::Debug for Zugang {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Die Werte können Geheimnisse enthalten; nur die Namen sind harmlos.
        f.debug_struct("Zugang")
            .field("werkzeug", &self.werkzeug)
            .field("titel", &self.titel)
            .field("gesetzt", &self.werte.keys().collect::<Vec<_>>())
            .finish()
    }
}

impl Zugang {
    /// Der Zugang aus der echten Umgebung des Prozesses.
    pub fn neu<W: Werkzeug>(werkzeug: &W) -> Self {
        Self::mit_umgebung(werkzeug, |name| std::env::var(name).ok())
    }

    /// Der Zugang aus einer beliebigen Quelle (Tests, Sonderfälle).
    ///
    /// `lesen` bekommt den Namen der Umgebungsvariablen (`OUTLINE_URL`) und
    /// liefert ihren Wert, falls gesetzt.
    pub fn mit_umgebung<W, F>(werkzeug: &W, lesen: F) -> Self
    where
        W: Werkzeug,
        F: Fn(&str) -> Option<String>,
    {
        let felder = werkzeug.felder();
        let mut werte = BTreeMap::new();
        for feld in &felder {
            let name = schluessel(werkzeug.name(), feld.name);
            if let Some(wert) = wert_mit_alt(&lesen, &name) {
                werte.insert(feld.name.to_string(), wert);
            }
        }
        Zugang {
            werkzeug: werkzeug.name(),
            titel: werkzeug.titel(),
            felder,
            werte,
        }
    }

    /// Kurzname des Werkzeugs, z. B. `outline`.
    pub fn werkzeug(&self) -> &'static str {
        self.werkzeug
    }

    /// Anzeigename, z. B. „Outline-Wiki“.
    pub fn titel(&self) -> &'static str {
        self.titel
    }

    /// Die Felder des Zugangs.
    pub fn felder(&self) -> &[Feld] {
        &self.felder
    }

    /// Der rohe Wert eines Feldes, falls gesetzt (auch Schalter und Auswahlen).
    ///
    /// Ein älterer Client kann das Feld noch unter seinem deutschen Namen
    /// schicken; [`feld_alter_name`] nennt ihn.
    pub fn wert(&self, feld: &str) -> Option<&str> {
        self.werte
            .get(feld)
            .or_else(|| feld_alter_name(feld).and_then(|alt| self.werte.get(alt)))
            .map(String::as_str)
    }

    /// Pflichtfelder ohne Wert – in der Reihenfolge der Felder.
    pub fn fehlende(&self) -> Vec<&Feld> {
        self.felder
            .iter()
            .filter(|feld| feld.pflicht && !self.werte.contains_key(feld.name))
            .collect()
    }

    /// Das eine Profil `standard` mit Geheimnissen, oder [`ProfilFehler::Keins`].
    pub fn profil(&self) -> Result<Profil, ProfilFehler> {
        if self
            .felder
            .iter()
            .any(|feld| feld.pflicht && !self.werte.contains_key(feld.name))
        {
            return Err(ProfilFehler::Keins);
        }

        let mut profil = Profil::leer();
        for feld in &self.felder {
            let Some(wert) = self.werte.get(feld.name) else {
                continue;
            };
            let ziel = if feld.art == FeldArt::Passwort {
                &mut profil.geheim
            } else {
                &mut profil.werte
            };
            ziel.insert(feld.name.to_string(), wert.clone());
        }
        Ok(profil)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Attrappe;

    impl Werkzeug for Attrappe {
        fn name(&self) -> &'static str {
            "attrappe"
        }

        fn titel(&self) -> &'static str {
            "Attrappen-Tool"
        }

        fn beschreibung(&self) -> &'static str {
            "Nur für Tests."
        }

        fn felder(&self) -> Vec<Feld> {
            vec![
                Feld {
                    name: "url",
                    titel: "Adresse",
                    art: FeldArt::Url,
                    pflicht: true,
                    standard: None,
                    hilfe: "Mit https://.",
                    link: None,
                },
                Feld {
                    name: "token",
                    titel: "Token",
                    art: FeldArt::Passwort,
                    pflicht: true,
                    standard: None,
                    hilfe: "Steht in den Einstellungen.",
                    link: None,
                },
                Feld {
                    name: "umgebung",
                    titel: "Umgebung",
                    art: FeldArt::Auswahl(vec![("test".to_string(), "Test".to_string())]),
                    pflicht: false,
                    standard: Some("test"),
                    hilfe: "Nur eine Bezeichnung.",
                    link: None,
                },
            ]
        }

        async fn testen(&self, _profil: &Profil) -> anyhow::Result<String> {
            Ok("erreichbar".to_string())
        }
    }

    /// Eine Umgebung als Paare, ohne den Prozess zu verändern.
    fn zugang(werte: &[(&str, &str)]) -> Zugang {
        Zugang::mit_umgebung(&Attrappe, |name| {
            werte
                .iter()
                .find(|(schluessel, _)| *schluessel == name)
                .map(|(_, wert)| (*wert).to_string())
        })
    }

    /// [`env_with_legacy`] über eine Attrappe statt der Prozessumgebung.
    fn env_with_legacy_mit(
        lesen: impl Fn(&str) -> Option<String>,
        neu: &str,
        alt: &str,
    ) -> Option<String> {
        mit_rueckfall(lesen, neu, alt)
    }

    #[test]
    fn schluessel_sind_gross_und_mit_unterstrich() {
        assert_eq!(schluessel("outline", "url"), "OUTLINE_URL");
        assert_eq!(schluessel("outline", "api_key"), "OUTLINE_API_KEY");
    }

    #[test]
    fn alle_pflichtfelder_gesetzt_ergeben_genau_ein_profil() {
        let zugang = zugang(&[
            ("ATTRAPPE_URL", "https://example.test"),
            ("ATTRAPPE_TOKEN", "geheim-4711"),
            ("ATTRAPPE_UMGEBUNG", "test"),
        ]);
        let profil = zugang.profil().unwrap();
        assert_eq!(profil.name, PROFIL);
        assert_eq!(
            profil.werte.get("url").map(String::as_str),
            Some("https://example.test")
        );
        assert_eq!(
            profil.werte.get("umgebung").map(String::as_str),
            Some("test")
        );
        assert_eq!(
            profil.geheim.get("token").map(String::as_str),
            Some("geheim-4711")
        );
        // Das Geheimnis steht nicht in den offenen Werten.
        assert!(!profil.werte.contains_key("token"));
        // Und `Debug` nennt es nirgends.
        assert!(!format!("{zugang:?}").contains("geheim-4711"));
        assert!(!format!("{profil:?}").contains("geheim-4711"));
    }

    #[test]
    fn ein_leerer_wert_gilt_als_fehlend() {
        let zugang = zugang(&[("ATTRAPPE_URL", "   "), ("ATTRAPPE_TOKEN", "x")]);
        assert_eq!(zugang.profil(), Err(ProfilFehler::Keins));
        let fehlende: Vec<&str> = zugang.fehlende().iter().map(|feld| feld.name).collect();
        assert_eq!(fehlende, vec!["url"]);
    }

    #[test]
    fn ohne_umgebung_fehlt_der_zugang() {
        let zugang = zugang(&[]);
        assert_eq!(zugang.profil(), Err(ProfilFehler::Keins));
        assert_eq!(zugang.fehlende().len(), 2);
        assert_eq!(zugang.titel(), "Attrappen-Tool");
        assert_eq!(zugang.werkzeug(), "attrappe");
        assert_eq!(zugang.felder().len(), 3);
        assert_eq!(zugang.wert("umgebung"), None);
    }

    #[test]
    fn ein_roher_wert_ist_lesbar() {
        let zugang = zugang(&[("ATTRAPPE_UMGEBUNG", "test")]);
        assert_eq!(zugang.wert("umgebung"), Some("test"));
    }

    // ------------------------------------------- englische Namen, alte gelten

    fn lies<'a>(werte: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |name| {
            werte
                .iter()
                .find(|(schluessel, _)| *schluessel == name)
                .map(|(_, wert)| (*wert).to_string())
        }
    }

    #[test]
    fn nur_der_neue_name_gilt() {
        let werte = [("ZEP_USER", "neu")];
        assert_eq!(
            env_with_legacy_mit(lies(&werte), "ZEP_USER", "ZEP_BENUTZER").as_deref(),
            Some("neu")
        );
    }

    #[test]
    fn nur_der_alte_name_gilt_weiter() {
        let werte = [("ZEP_BENUTZER", "alt")];
        assert_eq!(
            env_with_legacy_mit(lies(&werte), "ZEP_USER", "ZEP_BENUTZER").as_deref(),
            Some("alt")
        );
    }

    #[test]
    fn bei_beiden_gewinnt_der_neue_name() {
        let werte = [("ZEP_USER", "neu"), ("ZEP_BENUTZER", "alt")];
        assert_eq!(
            env_with_legacy_mit(lies(&werte), "ZEP_USER", "ZEP_BENUTZER").as_deref(),
            Some("neu")
        );
    }

    #[test]
    fn ein_leerer_neuer_name_faellt_auf_den_alten_zurueck() {
        let werte = [("ZEP_USER", "  "), ("ZEP_BENUTZER", "alt")];
        assert_eq!(
            env_with_legacy_mit(lies(&werte), "ZEP_USER", "ZEP_BENUTZER").as_deref(),
            Some("alt")
        );
        assert_eq!(
            env_with_legacy_mit(lies(&[]), "ZEP_USER", "ZEP_BENUTZER"),
            None
        );
    }

    /// Die Tabelle deckt jeden im Kern bekannten alten Namen ab; kein neuer
    /// Name steht doppelt darin (sonst hinge der Rückfall von der Reihenfolge ab).
    #[test]
    fn die_tabelle_ist_eindeutig_und_vollstaendig_englisch() {
        let mut gesehen = std::collections::BTreeSet::new();
        for (alt, neu) in ALT_NACH_NEU {
            assert!(gesehen.insert(*neu), "{neu} steht doppelt in ALT_NACH_NEU");
            assert_ne!(alt, neu, "{alt} ist kein alter Name");
            assert!(
                neu.chars().all(|zeichen| zeichen.is_ascii_uppercase()
                    || zeichen.is_ascii_digit()
                    || zeichen == '_'),
                "{neu} ist nicht GROSS_UND_UNTERSTRICH"
            );
        }
        // Die Beispiele aus der Aufgabe sind dabei.
        for neu in [
            "M365_WRITE_FILES",
            "M365_VAULT",
            "ZEP_USER",
            "QUIVER_SSH_DATA",
        ] {
            assert!(alter_name(neu).is_some(), "{neu} fehlt in ALT_NACH_NEU");
        }
        assert_eq!(alter_name("OUTLINE_URL"), None, "war schon englisch");
    }

    /// Die Feldnamen im Bibliothekseintrag bleiben die alten: der Client
    /// speichert Werte und Geheimnisse unter ihnen.
    #[test]
    fn der_eintrag_behaelt_den_alten_namen() {
        assert_eq!(eintrag_name("password"), "passwort");
        assert_eq!(eintrag_name("allow_insecure"), "unverschluesselt_erlauben");
        assert_eq!(eintrag_name("exchange_folder"), "austauschordner");
        assert_eq!(eintrag_name("write_calendar"), "schreiben_kalender");
        // War schon englisch: bleibt, wie es ist.
        assert_eq!(eintrag_name("url"), "url");
        assert_eq!(eintrag_name("api_key"), "api_key");
        // Zweimal anwenden ändert nichts (der Name ist stabil).
        for (_, neu) in FELD_ALT_NACH_NEU {
            let einmal = eintrag_name(neu);
            assert_eq!(eintrag_name(einmal), einmal);
        }
    }

    /// Ein Feld eines Zugangs: der neue Name entsteht aus Werkzeug und Feld,
    /// der alte kommt aus der Tabelle.
    #[test]
    fn ein_feld_liest_den_neuen_namen_und_sonst_den_alten() {
        assert_eq!(
            wert_mit_alt(lies(&[("ZEP_USER", "neu")]), "ZEP_USER").as_deref(),
            Some("neu")
        );
        assert_eq!(
            wert_mit_alt(lies(&[("ZEP_BENUTZER", "alt")]), "ZEP_USER").as_deref(),
            Some("alt")
        );
        // Ein Name ohne alten Namensvetter liest nur sich selbst.
        assert_eq!(
            wert_mit_alt(lies(&[("ZEP_URL", "u")]), "ZEP_URL").as_deref(),
            Some("u")
        );
    }
}
