// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Ein SAP-System, wie der User es im quiver-Fenster pflegt (Aufgabe 07).
//!
//! quiver übergibt **alle** Systeme als JSON in `QUIVER_ACCESS`
//! (`quiver_domain::Mehrfach`): Name plus Werte der Felder `benutzer`, `url`,
//! `mandant`, `sprache`, `passwort`, `zertifikat_pruefen`, `schreiben`,
//! `execute`. Dieses Modul macht daraus geprüfte [`System`]e und wählt das
//! richtige aus. Das Passwort bleibt im Speicher und erscheint in keiner
//! Antwort – `Debug` zeigt nur, *ob* eines gesetzt ist.

use std::collections::BTreeMap;

use quiver_tools_kern::zugaenge::{self, ZugaengeFehler};

/// Feldname des SAP-Benutzers (Pflicht).
pub const BENUTZER: &str = "user";
/// Feldname der ADT-Adresse (Pflicht), z. B. `https://sap-dev.firma.de:44300`.
pub const URL: &str = "url";
/// Feldname des Mandanten (Pflicht), z. B. `100`.
pub const MANDANT: &str = "client";
/// Feldname der Anmeldesprache (Standard `DE`).
pub const SPRACHE: &str = "language";
/// Feldname des SAP-Passworts (geheim, Pflicht).
pub const PASSWORT: &str = "password";
/// Feldname des Schalters „Serverzertifikat prüfen“ (Standard an).
pub const ZERTIFIKAT_PRUEFEN: &str = "verify_certificate";
/// Feldname des Schalters „Schreiben erlauben“ (Standard **aus**, Aufgabe 08).
pub const SCHREIBEN: &str = "write";
/// Feldname des Schalters „Ausführen erlauben“ (Standard **aus**, Paket A2).
///
/// Er hängt **nicht** an [`SCHREIBEN`]: `abap_classrun` führt fremden Code aus,
/// auch wenn niemand Quelltext schreiben darf.
pub const AUSFUEHREN: &str = "execute";
/// Feldname des Schalters „Unverschlüsselt erlauben“ (Standard **aus**).
pub const UNVERSCHLUESSELT: &str = quiver_tools_kern::net::FELD_UNVERSCHLUESSELT;
/// Feldname des eigenen CA-Zertifikats (Pfad einer Datei).
pub const CA_ZERTIFIKAT: &str = quiver_tools_kern::net::FELD_CA_ZERTIFIKAT;
/// Feldname des Arbeitsordners für Quelltextdateien (Art „Ordner“, optional).
///
/// Nur Dateien darin liest `sourceFile`; ohne eingetragenen Ordner wird nichts
/// gelesen (Paket C, Punkt B4).
pub const QUELLORDNER: &str = "source_folder";

/// Anmeldesprache, wenn keine eingetragen ist.
pub const STANDARD_SPRACHE: &str = "DE";

/// Ein SAP-System mit allen Werten. `Debug` zeigt das Passwort nie.
#[derive(Clone, PartialEq, Eq)]
pub struct System {
    /// Name aus dem quiver-Fenster, z. B. `dev-100`.
    pub name: String,
    pub benutzer: String,
    /// Basisadresse ohne Schrägstrich am Ende.
    pub url: String,
    pub mandant: String,
    /// Zweistelliger Sprachschlüssel, Großbuchstaben (`DE`, `EN`).
    pub sprache: String,
    pub passwort: String,
    /// Serverzertifikat gegen den System-Zertifikatsspeicher prüfen.
    pub zertifikat_pruefen: bool,
    /// Warntext, wenn die Prüfung für dieses System abgeschaltet ist.
    pub zertifikat_warnung: Option<String>,
    /// Erlaubt die schreibenden Werkzeuge. Standard **aus**.
    pub schreiben: bool,
    /// Erlaubt `abap_classrun` (eigenen ABAP-Code ausführen). Standard **aus**.
    pub ausfuehren: bool,
    /// Eigenes CA-Zertifikat (Pfad einer PEM-Datei), falls eingetragen.
    pub ca_zertifikat: Option<String>,
    /// Arbeitsordner für Quelltextdateien (`sourceFile`), falls eingetragen.
    pub quellordner: Option<String>,
    /// Warum dieses System **nicht** benutzt werden kann (Grund und Abhilfe),
    /// sonst `None`.
    ///
    /// Ein solches System bleibt in der Liste (`abap_status` zeigt es mit dem
    /// Grund), aber keine Anfrage geht hinaus: der Schutz vor unerlaubtem
    /// `http://` gilt unverändert.
    pub hindernis: Option<String>,
}

impl std::fmt::Debug for System {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("System")
            .field("name", &self.name)
            .field("benutzer", &self.benutzer)
            .field("url", &self.url)
            .field("mandant", &self.mandant)
            .field("sprache", &self.sprache)
            .field("passwort", &(!self.passwort.is_empty()))
            .field("zertifikat_pruefen", &self.zertifikat_pruefen)
            .field("zertifikat_warnung", &self.zertifikat_warnung.is_some())
            .field("schreiben", &self.schreiben)
            .field("ausfuehren", &self.ausfuehren)
            .field("ca_zertifikat", &self.ca_zertifikat.is_some())
            .field("quellordner", &self.quellordner.is_some())
            .field("hindernis", &self.hindernis.is_some())
            .finish()
    }
}

impl System {
    /// Ein System aus einem Eintrag der Liste.
    pub fn aus_zugang(zugang: &zugaenge::Zugang) -> Result<System, SystemFehler> {
        let name = zugang.name.trim().to_string();
        if name.is_empty() {
            return Err(SystemFehler::Name);
        }

        let feld = |feld: &'static str| -> Result<String, SystemFehler> {
            zugang
                .wert(feld)
                .map(str::to_string)
                .ok_or_else(|| SystemFehler::Feld {
                    name: name.clone(),
                    feld,
                })
        };

        let benutzer = feld(BENUTZER)?;
        let url = feld(URL)?;
        let passwort = feld(PASSWORT)?;
        let mandant = feld(MANDANT)?;

        let url = url.trim_end_matches('/').to_string();
        // Eine Regel für alle Tools (kern::net): https immer, http nur auf dem
        // Loopback oder mit eingeschaltetem Feld „Unverschlüsselt erlauben“.
        //
        // Fehlt die Freigabe, ist **dieses** System gesperrt – es bleibt aber in
        // der Liste, damit `abap_status` es mit Grund und Abhilfe zeigt. Eine
        // unbrauchbare Adresse (kein http/https, Benutzerteil, Abfrage) ist
        // dagegen ein Fehler des Eintrags.
        let hindernis = match quiver_tools_kern::net::adresse_erlaubt(
            &url,
            quiver_tools_kern::schalter_aus(zugang.wert(UNVERSCHLUESSELT)),
        ) {
            Ok(_) => None,
            // Der Text des Kerns nennt Grund und das Feld, das weiterhilft.
            Err(fehler) => Some(fehler.to_string()),
        };

        let sprache = zugang
            .wert(SPRACHE)
            .map(|sprache| sprache.trim().to_uppercase())
            .filter(|sprache| !sprache.is_empty())
            .unwrap_or_else(|| STANDARD_SPRACHE.to_string());

        // Eine Regel für alle Tools (kern::net): ein eigenes CA-Zertifikat geht
        // vor; abschalten heißt für **jeden** Host ungeprüft, mit Warnung.
        let (zertifikat_pruefen, zertifikat_warnung) = {
            let gewuenscht = schalter(zugang.wert(ZERTIFIKAT_PRUEFEN));
            let host = host_aus(&url).to_string();
            let (regel, warnung) =
                quiver_tools_kern::net::zertifikat(gewuenscht, &host, zugang.wert(CA_ZERTIFIKAT));
            (!regel.ungeprueft(), warnung)
        };

        Ok(System {
            name,
            benutzer,
            url,
            mandant,
            sprache,
            passwort,
            zertifikat_pruefen,
            zertifikat_warnung,
            schreiben: schalter_aus(zugang.wert(SCHREIBEN)),
            ausfuehren: schalter_aus(zugang.wert(AUSFUEHREN)),
            ca_zertifikat: zugang.wert(CA_ZERTIFIKAT).map(str::to_string),
            quellordner: zugang.wert(QUELLORDNER).map(str::to_string),
            hindernis,
        })
    }

    /// `Schreiben` – ob die schreibenden Werkzeuge auf diesem System dürfen.
    pub fn schreiben_erlaubt(&self) -> bool {
        self.schreiben
    }

    /// `Ausführen` – ob `abap_classrun` auf diesem System darf.
    pub fn ausfuehren_erlaubt(&self) -> bool {
        self.ausfuehren
    }

    /// Warum dieses System nicht benutzt werden kann – mit der Abhilfe.
    pub fn hindernis(&self) -> Option<&str> {
        self.hindernis.as_deref()
    }

    /// Lässt sich dieses System überhaupt ansprechen?
    pub fn nutzbar(&self) -> bool {
        self.hindernis.is_none()
    }

    /// `name · benutzer@host:port · Mandant 100 · DE · Schreiben aus · Ausführen
    /// aus` – ohne Passwort.
    pub fn beschreibung(&self) -> String {
        format!(
            "{} · {}@{} · Mandant {} · {} · Schreiben {} · Ausführen {} · {}",
            self.name,
            self.benutzer,
            self.host(),
            self.mandant,
            self.sprache,
            if self.schreiben { "an" } else { "aus" },
            if self.ausfuehren { "an" } else { "aus" },
            quiver_tools_kern::net::zertifikat_zeile(self.zertifikat_pruefen)
        ) + if self.url.starts_with("http://") {
            " · ohne Verschlüsselung (http)"
        } else {
            ""
        }
    }

    /// `benutzer@host` – der Name, mit dem sich das Werkzeug anmeldet.
    pub fn anmeldung(&self) -> String {
        format!("{}@{}", self.benutzer, self.host())
    }

    /// Der Host (mit Port), wie er in der Adresse steht.
    pub fn host(&self) -> &str {
        let ohne_schema = self
            .url
            .strip_prefix("https://")
            .or_else(|| self.url.strip_prefix("http://"))
            .unwrap_or(&self.url);
        ohne_schema.split('/').next().unwrap_or(ohne_schema)
    }

    /// Prüft das Serverzertifikat nicht (nur wenn der User es abschaltet).
    pub fn zertifikat_ungeprueft(&self) -> bool {
        !self.zertifikat_pruefen
    }

    /// Der Warntext zu einer abgeschalteten Prüfung (sonst `None`).
    pub fn zertifikat_warnung(&self) -> Option<&str> {
        self.zertifikat_warnung.as_deref()
    }
}

/// Der Host einer Adresse, wie er im Zertifikat steht.
fn host_aus(url: &str) -> &str {
    url.trim_start_matches("https://")
        .trim_start_matches("http://")
        .split(['/', ':'])
        .next()
        .unwrap_or(url)
}

/// Ein Schalter aus dem quiver-Fenster: fehlt er, gilt „an“.
///
/// Nur ausdrückliche Abschaltungen (`aus`, `nein`, `0`, `false`, `off`) sind
/// falsch; alles andere ist wahr. So bleibt der sichere Zustand der Standard.
pub fn schalter(wert: Option<&str>) -> bool {
    match wert.map(str::trim) {
        None | Some("") => true,
        Some(wert) => !matches!(
            wert.to_ascii_lowercase().as_str(),
            "aus" | "nein" | "0" | "false" | "off"
        ),
    }
}

/// Ein Schalter, der im Zweifel **aus** ist (Feld `schreiben`, Aufgabe 08).
///
/// Nur ein ausdrückliches Einschalten (`an`, `ja`, `1`, `true`, `ein`, `on`)
/// gilt; ein fehlendes Feld und jede andere Schreibweise bleiben aus. Für ein
/// Produktivsystem ist „nichts gesagt“ die sichere Antwort.
pub fn schalter_aus(wert: Option<&str>) -> bool {
    match wert.map(str::trim) {
        None | Some("") => false,
        Some(wert) => matches!(
            wert.to_ascii_lowercase().as_str(),
            "an" | "ja" | "1" | "true" | "ein" | "on"
        ),
    }
}

/// Alle Systeme, in der Reihenfolge der Liste.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sammlung {
    systeme: Vec<System>,
}

impl Sammlung {
    /// Aus der echten Umgebung (`QUIVER_ACCESS`).
    pub fn aus_umgebung() -> Result<Sammlung, SammelFehler> {
        Sammlung::aus_zugaengen(zugaenge::zugaenge()?)
    }

    /// Aus einer beliebigen Quelle (Tests).
    pub fn mit_umgebung<F>(lesen: F) -> Result<Sammlung, SammelFehler>
    where
        F: Fn(&str) -> Option<String>,
    {
        Sammlung::aus_zugaengen(zugaenge::mit_umgebung(lesen)?)
    }

    /// Aus der Liste, wie quiver sie übergibt.
    pub fn aus_zugaengen(liste: Vec<zugaenge::Zugang>) -> Result<Sammlung, SammelFehler> {
        let mut systeme = Vec::with_capacity(liste.len());
        let mut namen = BTreeMap::new();
        for zugang in &liste {
            let system = System::aus_zugang(zugang)?;
            if namen.insert(system.name.clone(), ()).is_some() {
                return Err(SammelFehler::Doppelt(system.name));
            }
            systeme.push(system);
        }
        Ok(Sammlung { systeme })
    }

    pub fn alle(&self) -> &[System] {
        &self.systeme
    }

    pub fn ist_leer(&self) -> bool {
        self.systeme.is_empty()
    }

    pub fn namen(&self) -> Vec<&str> {
        self.systeme
            .iter()
            .map(|system| system.name.as_str())
            .collect()
    }

    /// Das gewünschte System.
    ///
    /// Ohne Namen gilt das einzige; bei mehreren muss der Agent wählen.
    pub fn waehlen(&self, name: Option<&str>) -> Result<&System, AuswahlFehler> {
        match name.map(str::trim).filter(|name| !name.is_empty()) {
            Some(name) => self
                .systeme
                .iter()
                .find(|system| system.name.eq_ignore_ascii_case(name))
                .ok_or_else(|| AuswahlFehler::Unbekannt {
                    name: name.to_string(),
                    bekannt: self.namen().iter().map(|n| n.to_string()).collect(),
                }),
            None => match self.systeme.as_slice() {
                [] => Err(AuswahlFehler::Keine),
                [einzige] => Ok(einzige),
                mehrere => Err(AuswahlFehler::Mehrdeutig(
                    mehrere.iter().map(|s| s.name.clone()).collect(),
                )),
            },
        }
    }
}

/// Was an den Werten eines Systems nicht stimmt.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SystemFehler {
    #[error("Ein System im quiver-Fenster hat keinen Namen – bitte einen Namen vergeben.")]
    Name,
    #[error(
        "Bei dem System „{name}“ fehlt das Feld „{feld}“ – bitte im quiver-Fenster eintragen."
    )]
    Feld { name: String, feld: &'static str },
}

/// Warum die Liste nicht gelesen werden konnte.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SammelFehler {
    #[error(transparent)]
    Zugaenge(#[from] ZugaengeFehler),
    #[error(transparent)]
    System(#[from] SystemFehler),
    #[error("Das System „{0}“ gibt es mehrfach – bitte im quiver-Fenster einen Namen ändern.")]
    Doppelt(String),
}

/// Warum kein System gewählt werden konnte.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AuswahlFehler {
    #[error("Es ist kein SAP-System eingerichtet.")]
    Keine,
    #[error(
        "Es gibt mehrere Systeme ({}) – bitte `system` angeben.",
        .0.join(", ")
    )]
    Mehrdeutig(Vec<String>),
    #[error(
        "Das System „{}“ gibt es nicht. Bekannt sind: {}.",
        .name,
        .bekannt.join(", ")
    )]
    Unbekannt { name: String, bekannt: Vec<String> },
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zugang(name: &str, werte: &[(&str, &str)]) -> zugaenge::Zugang {
        zugaenge::Zugang {
            name: name.to_string(),
            werte: werte
                .iter()
                .map(|(feld, wert)| (feld.to_string(), wert.to_string()))
                .collect(),
        }
    }

    fn vollstaendig(name: &str) -> zugaenge::Zugang {
        zugang(
            name,
            &[
                ("benutzer", "DEVELOPER"),
                ("url", "https://sap-dev.example.test:44300"),
                ("mandant", "100"),
                ("passwort", "geheim-4711"),
            ],
        )
    }

    #[test]
    fn ein_system_wird_geprueft_und_hat_vorgaben() {
        let system = System::aus_zugang(&vollstaendig("dev-100")).unwrap();
        assert_eq!(system.name, "dev-100");
        assert_eq!(system.benutzer, "DEVELOPER");
        assert_eq!(system.url, "https://sap-dev.example.test:44300");
        assert_eq!(system.mandant, "100");
        assert_eq!(system.sprache, "DE");
        assert!(system.zertifikat_pruefen);
        assert_eq!(system.zertifikat_warnung(), None);
        // Ohne Feld ist das Schreiben aus – der sichere Zustand.
        assert!(!system.schreiben);
        assert!(!system.schreiben_erlaubt());
        // Und das Ausführen ebenfalls.
        assert!(!system.ausfuehren);
        assert!(!system.ausfuehren_erlaubt());
        assert_eq!(system.host(), "sap-dev.example.test:44300");
        assert_eq!(
            system.beschreibung(),
            "dev-100 · DEVELOPER@sap-dev.example.test:44300 · Mandant 100 · DE · Schreiben aus · \
             Ausführen aus · verifyCertificate: true"
        );
        assert_eq!(system.anmeldung(), "DEVELOPER@sap-dev.example.test:44300");
    }

    #[test]
    fn schreiben_ist_nur_ausdruecklich_an() {
        let mit = |wert: &str| {
            let alle = vec![
                ("benutzer", "DEVELOPER"),
                ("url", "https://sap.example.test"),
                ("mandant", "100"),
                ("passwort", "x"),
                ("schreiben", wert),
            ];
            System::aus_zugang(&zugang("dev", &alle)).unwrap().schreiben
        };

        for an in ["an", "AN", "ja", "1", "true", "ein", "on"] {
            assert!(mit(an), "{an} sollte an sein");
        }
        for aus in ["aus", "nein", "0", "false", "off", "quatsch", "  "] {
            assert!(!mit(aus), "{aus} sollte aus sein");
        }
        // Ohne Feld und mit leerem Wert bleibt es aus.
        assert!(!schalter_aus(None));
        assert!(!schalter_aus(Some("")));
    }

    /// „Ausführen“ hängt nicht an „Schreiben“ und ist im Zweifel aus.
    #[test]
    fn ausfuehren_ist_nur_ausdruecklich_an() {
        let mit = |schreiben: Option<&str>, ausfuehren: Option<&str>| {
            let mut werte = vec![
                ("benutzer", "DEVELOPER"),
                ("url", "https://sap.example.test"),
                ("mandant", "100"),
                ("passwort", "x"),
            ];
            werte.extend(schreiben.map(|wert| (SCHREIBEN, wert)));
            werte.extend(ausfuehren.map(|wert| (AUSFUEHREN, wert)));
            System::aus_zugang(&zugang("dev", &werte)).unwrap()
        };

        for an in ["an", "AN", "ja", "1", "true", "ein", "on"] {
            let system = mit(None, Some(an));
            assert!(system.ausfuehren, "{an} sollte an sein");
        }
        for aus in ["aus", "nein", "0", "false", "off", "quatsch", "  "] {
            let system = mit(None, Some(aus));
            assert!(!system.ausfuehren, "{aus} sollte aus sein");
        }
        // Ohne Feld: aus.
        assert!(!mit(None, None).ausfuehren);
        // Schreiben an heißt nicht Ausführen an – und umgekehrt.
        let nur_schreiben = mit(Some("an"), None);
        assert!(nur_schreiben.schreiben_erlaubt());
        assert!(!nur_schreiben.ausfuehren_erlaubt());
        let nur_ausfuehren = mit(Some("aus"), Some("an"));
        assert!(!nur_ausfuehren.schreiben_erlaubt());
        assert!(nur_ausfuehren.ausfuehren_erlaubt());
        // Und die Statuszeile nennt beides.
        let zeile = nur_ausfuehren.beschreibung();
        assert!(zeile.contains("Schreiben aus"), "{zeile}");
        assert!(zeile.contains("Ausführen an"), "{zeile}");
    }

    #[test]
    fn sprache_und_abschluesse_werden_gelesen() {
        let mit = |werte: &[(&str, &str)]| {
            let mut alle = vec![
                ("benutzer", "DEVELOPER"),
                ("url", "https://sap.example.test/"),
                ("mandant", "100"),
                ("passwort", "x"),
            ];
            alle.extend_from_slice(werte);
            System::aus_zugang(&zugang("dev", &alle)).unwrap()
        };

        // Abschalten gilt für **jeden** Host (Entscheidung 2026-12-02): bei
        // einem echten Host ist die Prüfung aus, dafür steht eine Warnung.
        let system = mit(&[("sprache", "en"), ("zertifikat_pruefen", "aus")]);
        assert_eq!(system.sprache, "EN");
        assert!(!system.zertifikat_pruefen);
        assert!(system.zertifikat_ungeprueft());
        let warnung = system.zertifikat_warnung().expect("Warnung");
        assert!(warnung.contains("sap.example.test"), "{warnung}");
        assert!(warnung.contains("Abhören"), "{warnung}");
        assert!(
            system.beschreibung().contains("verifyCertificate: false"),
            "{}",
            system.beschreibung()
        );

        // Auf dem Loopback ist es abschaltbar – ohne Warnung (Attrappe im Test).
        let lokal = System::aus_zugang(&zugang(
            "dev",
            &[
                ("benutzer", "DEVELOPER"),
                ("url", "https://127.0.0.1:44300"),
                ("mandant", "100"),
                ("passwort", "x"),
                ("zertifikat_pruefen", "aus"),
            ],
        ))
        .unwrap();
        assert!(lokal.zertifikat_ungeprueft());
        assert_eq!(lokal.zertifikat_warnung(), None);

        // Mit eigenem CA-Zertifikat bleibt die Prüfung an, nur die Wurzel ist anders.
        let mit_ca = System::aus_zugang(&zugang(
            "dev",
            &[
                ("benutzer", "DEVELOPER"),
                ("url", "https://sap.example.test"),
                ("mandant", "100"),
                ("passwort", "x"),
                ("zertifikat_pruefen", "aus"),
                ("ca_zertifikat", "/tmp/ca.pem"),
            ],
        ))
        .unwrap();
        assert!(mit_ca.zertifikat_pruefen);
        assert_eq!(mit_ca.zertifikat_warnung(), None);
        assert_eq!(mit_ca.ca_zertifikat.as_deref(), Some("/tmp/ca.pem"));
        // Der Schrägstrich am Ende fliegt raus.
        assert_eq!(system.url, "https://sap.example.test");

        // „an“ und fehlende Angabe sind beide wahr.
        assert!(mit(&[("zertifikat_pruefen", "an")]).zertifikat_pruefen);
        assert!(mit(&[]).zertifikat_pruefen);
        assert!(!schalter(Some("nein")));
        assert!(!schalter(Some("false")));
        assert!(!schalter(Some("0")));
        assert!(!schalter(Some("off")));
        assert!(schalter(Some("  ")));
        assert!(schalter(Some("1")));
    }

    #[test]
    fn der_systemname_ist_ohne_gross_und_kleinschreibung() {
        // Der User nennt das System „S4D_900“, der Agent schreibt „s4d_900“.
        let sammlung =
            Sammlung::aus_zugaengen(vec![vollstaendig("S4D_900"), vollstaendig("dev-100")])
                .unwrap();
        assert_eq!(sammlung.waehlen(Some("s4d_900")).unwrap().name, "S4D_900");
        assert_eq!(sammlung.waehlen(Some("DEV-100")).unwrap().name, "dev-100");
        assert!(sammlung.waehlen(Some("s4d_901")).is_err());
    }

    #[test]
    fn debug_zeigt_kein_passwort() {
        let system = System::aus_zugang(&vollstaendig("dev-100")).unwrap();
        let text = format!("{system:?}");
        assert!(!text.contains("geheim-4711"), "{text}");
        assert!(text.contains("passwort: true"), "{text}");
    }

    #[test]
    fn pflichtfelder_und_adresse_werden_geprueft() {
        assert_eq!(
            System::aus_zugang(&zugang("dev", &[("url", "https://x"), ("mandant", "100")])),
            Err(SystemFehler::Feld {
                name: "dev".into(),
                feld: BENUTZER
            })
        );
        assert_eq!(
            System::aus_zugang(&zugang(
                "dev",
                &[("benutzer", "u"), ("mandant", "100"), ("passwort", "p")]
            )),
            Err(SystemFehler::Feld {
                name: "dev".into(),
                feld: URL
            })
        );
        // Eine unbrauchbare Adresse sperrt **dieses** System, wirft es aber
        // nicht aus der Liste: `abap_status` zeigt es mit Grund und Abhilfe.
        let gesperrt = |adresse: &str| {
            let system = System::aus_zugang(&zugang(
                "dev",
                &[
                    ("benutzer", "u"),
                    ("url", adresse),
                    ("mandant", "100"),
                    ("passwort", "p"),
                ],
            ))
            .unwrap();
            assert!(!system.nutzbar(), "{adresse}");
            system.hindernis().expect("kein Grund").to_string()
        };
        // http ohne Freigabe: der Text nennt das Feld, das weiterhilft.
        let grund = gesperrt("http://10.0.0.5:8000");
        assert!(grund.contains("10.0.0.5"), "{grund}");
        assert!(grund.contains("Unverschlüsselt erlauben"), "{grund}");
        // Eine Adresse ohne Schema bleibt ein Grund, kein stiller Ausfall.
        let grund = gesperrt("sap.example.test");
        assert!(grund.contains("sap.example.test"), "{grund}");
        assert!(grund.contains("keine gültige URL"), "{grund}");
        assert_eq!(
            System::aus_zugang(&zugang("  ", &[("benutzer", "u"), ("url", "https://x")])),
            Err(SystemFehler::Name)
        );
    }

    #[test]
    fn ein_system_ohne_freigabe_fuer_http_bleibt_in_der_liste() {
        let ohne = Sammlung::aus_zugaengen(vec![
            vollstaendig("dev-100"),
            zugang(
                "alt-100",
                &[
                    ("benutzer", "DEVELOPER"),
                    ("url", "http://10.0.0.5:8000"),
                    ("mandant", "100"),
                    ("passwort", "geheim-4713"),
                ],
            ),
        ])
        .unwrap();
        // Beide sind da, das eine ist gesperrt.
        assert_eq!(ohne.namen(), vec!["dev-100", "alt-100"]);
        assert!(ohne.waehlen(Some("dev-100")).unwrap().nutzbar());
        let gesperrt = ohne.waehlen(Some("alt-100")).unwrap();
        assert!(!gesperrt.nutzbar());
        let grund = gesperrt.hindernis().unwrap();
        assert!(grund.contains("https://"), "{grund}");
        assert!(grund.contains("Unverschlüsselt erlauben"), "{grund}");

        // Mit eingeschaltetem Feld ist dieselbe Adresse erlaubt.
        let mit = Sammlung::aus_zugaengen(vec![zugang(
            "alt-100",
            &[
                ("benutzer", "DEVELOPER"),
                ("url", "http://10.0.0.5:8000"),
                ("mandant", "100"),
                ("passwort", "geheim-4713"),
                (UNVERSCHLUESSELT, "an"),
            ],
        )])
        .unwrap();
        assert!(mit.waehlen(None).unwrap().nutzbar());
    }

    #[test]
    fn die_auswahl_ist_ohne_namen_eindeutig() {
        let eins = Sammlung::aus_zugaengen(vec![vollstaendig("dev-100")]).unwrap();
        assert_eq!(eins.waehlen(None).unwrap().name, "dev-100");
        assert_eq!(eins.waehlen(Some("dev-100")).unwrap().name, "dev-100");
        assert!(matches!(
            eins.waehlen(Some("gibtsnicht")),
            Err(AuswahlFehler::Unbekannt { .. })
        ));

        let zwei = zwei_systeme();
        assert_eq!(zwei.alle().len(), 2);
        assert_eq!(zwei.namen(), vec!["dev-100", "qas-200"]);
        assert!(matches!(
            zwei.waehlen(None),
            Err(AuswahlFehler::Mehrdeutig(_))
        ));
        assert_eq!(zwei.waehlen(Some("qas-200")).unwrap().mandant, "200");

        let keine = Sammlung::default();
        assert!(keine.ist_leer());
        assert_eq!(keine.waehlen(None), Err(AuswahlFehler::Keine));
    }

    /// Zwei Systeme für die Auswahl-Tests.
    fn zwei_systeme() -> Sammlung {
        Sammlung::aus_zugaengen(vec![
            vollstaendig("dev-100"),
            zugang(
                "qas-200",
                &[
                    ("benutzer", "DEVELOPER"),
                    ("url", "https://sap-qas.example.test:44300"),
                    ("mandant", "200"),
                    ("passwort", "geheim-4712"),
                ],
            ),
        ])
        .unwrap()
    }

    #[test]
    fn doppelte_namen_und_kaputtes_json_werden_gemeldet() {
        let doppelt = Sammlung::aus_zugaengen(vec![vollstaendig("dev"), vollstaendig("dev")]);
        assert_eq!(doppelt, Err(SammelFehler::Doppelt("dev".into())));

        let kaputt = Sammlung::mit_umgebung(|_| Some("[{\"name\":".to_string()));
        assert!(matches!(kaputt, Err(SammelFehler::Zugaenge(_))));

        let ohne_feld = Sammlung::aus_zugaengen(vec![zugang("dev", &[])]);
        assert!(matches!(ohne_feld, Err(SammelFehler::System(_))));
    }

    #[test]
    fn ohne_umgebung_ist_die_sammlung_leer() {
        let leer = Sammlung::mit_umgebung(|_| None).unwrap();
        assert!(leer.ist_leer());
    }
}
