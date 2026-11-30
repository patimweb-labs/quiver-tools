// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Eine SSH-Verbindung, wie der User sie im quiver-Fenster pflegt.
//!
//! quiver übergibt **alle** Verbindungen als JSON in `QUIVER_ACCESS`
//! (`quiver_domain::Mehrfach`): Name plus Werte der Felder `host`, `port`,
//! `benutzer`, `anmelde_passwort`. Dieses Modul macht daraus geprüfte [`Verbindung`]en
//! und wählt die richtige aus.
//!
//! Frühere Versionen hatten zwei Felder (`anmelde_passwort`, `sudo_passwort`).
//! Heute gilt `anmelde_passwort` (Anzeige: „Passwort“) für die Anmeldung **und**
//! für `sudo`; ein noch übergebenes `sudo_passwort` hat Vorrang.

use std::collections::BTreeMap;

use quiver_tools_kern::zugaenge::{self, ZugaengeFehler};

/// Feldname des Hosts (Pflicht).
pub const HOST: &str = "host";
/// Feldname des Ports (Standard 22).
pub const PORT: &str = "port";
/// Feldname des Anmeldenamens (Pflicht).
pub const BENUTZER: &str = "user";
/// Feldname des Passworts (geheim): Anmeldung und `sudo`.
///
/// Der Name stammt aus früheren Versionen und bleibt: quiver übergibt nur
/// Felder, die der Eintrag noch kennt – ein neuer Name verlöre das gespeicherte
/// Passwort.
pub const PASSWORT: &str = "anmelde_passwort";
/// Feldname des früheren sudo-Passworts – wird nur noch gelesen und, wenn
/// gesetzt, weiter benutzt.
pub const SUDO_PASSWORT: &str = "sudo_passwort";
/// Feldname des Schalters „Schreiben erlauben“ (Standard **aus**).
pub const SCHREIBEN: &str = quiver_tools_kern::FELD_SCHREIBEN;
/// Feldname des Austauschordners für Hoch- und Herunterladen.
pub const AUSTAUSCHORDNER: &str = "exchange_folder";

/// Port, wenn keiner eingetragen ist.
pub const STANDARD_PORT: u16 = 22;

/// Eine Verbindung mit allen Werten. `Debug` zeigt Geheimnisse nie.
#[derive(Clone, PartialEq, Eq)]
pub struct Verbindung {
    /// Name aus dem quiver-Fenster, z. B. `web-01`; auch der Schlüsseldateiname.
    pub name: String,
    pub host: String,
    pub port: u16,
    pub benutzer: String,
    /// Ein Passwort für beides: die erste Anmeldung und Befehle mit `sudo`.
    pub passwort: Option<String>,
    /// Aus früheren Versionen: ein eigenes sudo-Passwort. Wird weiter benutzt,
    /// wenn es gesetzt ist.
    pub sudo_alt: Option<String>,
    /// Erlaubt Befehle und Dateitransfer. Standard **aus**.
    pub schreiben: bool,
    /// Ordner für Hoch- und Herunterladen; nur darin werden Dateien angefasst.
    pub austauschordner: Option<String>,
}

impl std::fmt::Debug for Verbindung {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Verbindung")
            .field("name", &self.name)
            .field("host", &self.host)
            .field("port", &self.port)
            .field("benutzer", &self.benutzer)
            .field("passwort", &self.passwort.is_some())
            .field("sudo_alt", &self.sudo_alt.is_some())
            .field("schreiben", &self.schreiben)
            .field("austauschordner", &self.austauschordner.is_some())
            .finish()
    }
}

impl Verbindung {
    /// Eine Verbindung aus einem Eintrag der Liste.
    pub fn aus_zugang(zugang: &zugaenge::Zugang) -> Result<Verbindung, VerbindungsFehler> {
        let name = zugang.name.trim().to_string();
        if !name_gueltig(&name) {
            return Err(VerbindungsFehler::Name(name));
        }

        let host = zugang
            .wert(HOST)
            .ok_or_else(|| VerbindungsFehler::Feld {
                name: name.clone(),
                feld: HOST,
            })?
            .to_string();
        let benutzer = zugang
            .wert(BENUTZER)
            .ok_or_else(|| VerbindungsFehler::Feld {
                name: name.clone(),
                feld: BENUTZER,
            })?
            .to_string();

        let port = match zugang.wert(PORT) {
            None => STANDARD_PORT,
            Some(roh) => roh
                .parse::<u16>()
                .ok()
                .filter(|port| *port > 0)
                .ok_or_else(|| VerbindungsFehler::Port {
                    name: name.clone(),
                    wert: roh.to_string(),
                })?,
        };

        let wert = |feld: &str| zugang.wert(feld).map(str::to_string);
        Ok(Verbindung {
            name,
            host,
            port,
            benutzer,
            passwort: wert(PASSWORT),
            sudo_alt: wert(SUDO_PASSWORT),
            schreiben: quiver_tools_kern::schalter_aus(zugang.wert(SCHREIBEN)),
            austauschordner: wert(AUSTAUSCHORDNER),
        })
    }

    /// Das Passwort für die erste Anmeldung.
    ///
    /// Aus dem Feld „Passwort“; bei einem alten Eintrag aus dem früheren Feld
    /// `anmelde_passwort`.
    pub fn anmelde_passwort(&self) -> Option<&str> {
        self.passwort.as_deref()
    }

    /// Das Passwort für `sudo`.
    ///
    /// Ein früheres eigenes sudo-Passwort hat Vorrang; sonst gilt dasselbe
    /// Passwort wie für die Anmeldung.
    pub fn sudo_passwort(&self) -> Option<&str> {
        self.sudo_alt.as_deref().or(self.passwort.as_deref())
    }

    /// Erlaubt diese Verbindung Befehle und Dateitransfer?
    pub fn schreiben_erlaubt(&self) -> bool {
        self.schreiben
    }

    /// Der Austauschordner als [`Ablage`] – nur darin werden Dateien angefasst.
    pub fn ablage(&self) -> Result<quiver_tools_kern::Ablage, VerbindungsFehler> {
        let ordner = self
            .austauschordner
            .as_deref()
            .map(str::trim)
            .filter(|ordner| !ordner.is_empty())
            .ok_or_else(|| VerbindungsFehler::Austauschordner {
                name: self.name.clone(),
            })?;
        quiver_tools_kern::Ablage::neu(ordner).map_err(|fehler| VerbindungsFehler::Ordner {
            name: self.name.clone(),
            grund: fehler.to_string(),
        })
    }

    /// `benutzer@host` bzw. `benutzer@host:port` (der Standardport fehlt).
    pub fn ziel(&self) -> String {
        if self.port == STANDARD_PORT {
            format!("{}@{}", self.benutzer, self.host)
        } else {
            format!("{}@{}:{}", self.benutzer, self.host, self.port)
        }
    }

    /// `host:port`, wie known_hosts es schreibt.
    pub fn adresse(&self) -> String {
        if self.port == STANDARD_PORT {
            self.host.clone()
        } else {
            format!("[{}]:{}", self.host, self.port)
        }
    }
}

/// Namen aus dem quiver-Fenster: `a-z0-9-_`, 1–40 Zeichen, eindeutig.
///
/// Der Name wird Teil eines Dateinamens (`<name>_ed25519`) und darf darum
/// nichts anderes enthalten.
pub fn name_gueltig(name: &str) -> bool {
    (1..=40).contains(&name.len())
        && name
            .chars()
            .all(|zeichen| zeichen.is_ascii_alphanumeric() || zeichen == '-' || zeichen == '_')
}

/// Alle Verbindungen, in der Reihenfolge der Liste.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sammlung {
    verbindungen: Vec<Verbindung>,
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
        let mut verbindungen = Vec::with_capacity(liste.len());
        let mut namen = BTreeMap::new();
        for zugang in &liste {
            let verbindung = Verbindung::aus_zugang(zugang)?;
            // Ohne Groß-/Kleinschreibung: so wird gewählt, und so unterscheiden
            // macOS und Windows auch die Schlüsseldateien.
            let schluessel = verbindung.name.to_ascii_lowercase();
            if namen.insert(schluessel, ()).is_some() {
                return Err(SammelFehler::Doppelt(verbindung.name));
            }
            verbindungen.push(verbindung);
        }
        Ok(Sammlung { verbindungen })
    }

    pub fn alle(&self) -> &[Verbindung] {
        &self.verbindungen
    }

    pub fn ist_leer(&self) -> bool {
        self.verbindungen.is_empty()
    }

    pub fn namen(&self) -> Vec<&str> {
        self.verbindungen
            .iter()
            .map(|verbindung| verbindung.name.as_str())
            .collect()
    }

    /// Die gewünschte Verbindung.
    ///
    /// Ohne Namen gilt die einzige; bei mehreren muss der Agent wählen.
    pub fn waehlen(&self, name: Option<&str>) -> Result<&Verbindung, AuswahlFehler> {
        match name.map(str::trim).filter(|name| !name.is_empty()) {
            Some(name) => self
                .verbindungen
                .iter()
                .find(|verbindung| verbindung.name.eq_ignore_ascii_case(name))
                .ok_or_else(|| AuswahlFehler::Unbekannt {
                    name: name.to_string(),
                    bekannt: self.namen().iter().map(|n| n.to_string()).collect(),
                }),
            None => match self.verbindungen.as_slice() {
                [] => Err(AuswahlFehler::Keine),
                [einzige] => Ok(einzige),
                mehrere => Err(AuswahlFehler::Mehrdeutig(
                    mehrere.iter().map(|v| v.name.clone()).collect(),
                )),
            },
        }
    }
}

/// Was an den Werten einer Verbindung nicht stimmt.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum VerbindungsFehler {
    #[error(
        "Der Name „{0}“ ist nicht zulässig: erlaubt sind A–Z, a–z, 0–9, - und _ (1–40 Zeichen)."
    )]
    Name(String),
    #[error(
        "Bei der Verbindung „{name}“ fehlt das Feld „{feld}“ – bitte im quiver-Fenster eintragen."
    )]
    Feld { name: String, feld: &'static str },
    #[error("Bei der Verbindung „{name}“ ist der Port „{wert}“ keine Zahl zwischen 1 und 65535.")]
    Port { name: String, wert: String },
    #[error(
        "Für die Verbindung „{name}“ fehlt der Austauschordner – bitte im quiver-Fenster unter \
         Tools → SSH beim Eintrag „{name}“ das Feld „Austauschordner“ auswählen. Dateien werden \
         nur darin hoch- und heruntergeladen."
    )]
    Austauschordner { name: String },
    #[error("Der Austauschordner von „{name}“ taugt nicht: {grund}")]
    Ordner { name: String, grund: String },
}

/// Warum die Liste nicht gelesen werden konnte.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SammelFehler {
    #[error(transparent)]
    Zugaenge(#[from] ZugaengeFehler),
    #[error(transparent)]
    Verbindung(#[from] VerbindungsFehler),
    #[error("Die Verbindung „{0}“ gibt es mehrfach – bitte im quiver-Fenster einen Namen ändern.")]
    Doppelt(String),
}

/// Warum keine Verbindung gewählt werden konnte.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AuswahlFehler {
    #[error("Es ist keine SSH-Verbindung eingerichtet.")]
    Keine,
    #[error(
        "Es gibt mehrere Verbindungen ({}) – bitte `verbindung` angeben.",
        .0.join(", ")
    )]
    Mehrdeutig(Vec<String>),
    #[error(
        "Die Verbindung „{}“ gibt es nicht. Bekannt sind: {}.",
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

    #[test]
    fn schreiben_ist_im_zweifel_aus_und_der_austauschordner_optional() {
        let ohne =
            Verbindung::aus_zugang(&zugang("web-01", &[("host", "h"), ("user", "u")])).unwrap();
        assert!(!ohne.schreiben_erlaubt());
        assert!(ohne.ablage().is_err());

        let mit = Verbindung::aus_zugang(&zugang(
            "web-01",
            &[
                ("host", "h"),
                ("user", "u"),
                ("write", "an"),
                ("exchange_folder", "/tmp/austausch"),
            ],
        ))
        .unwrap();
        assert!(mit.schreiben_erlaubt());
        assert!(mit.ablage().is_ok());
    }

    #[test]
    fn eine_verbindung_wird_geprueft_und_standardport_gesetzt() {
        let verbindung = Verbindung::aus_zugang(&zugang(
            "web-01",
            &[("host", "web.example.test"), ("user", "admin")],
        ))
        .unwrap();
        assert_eq!(verbindung.name, "web-01");
        assert_eq!(verbindung.host, "web.example.test");
        assert_eq!(verbindung.port, 22);
        assert_eq!(verbindung.benutzer, "admin");
        assert_eq!(verbindung.ziel(), "admin@web.example.test");
        assert_eq!(verbindung.adresse(), "web.example.test");
        assert!(verbindung.anmelde_passwort().is_none());
        assert!(verbindung.sudo_passwort().is_none());

        let mit_port = Verbindung::aus_zugang(&zugang(
            "db-02",
            &[
                ("host", "db.example.test"),
                ("port", "2222"),
                ("user", "root"),
                ("anmelde_passwort", "geheim-4711"),
            ],
        ))
        .unwrap();
        assert_eq!(mit_port.ziel(), "root@db.example.test:2222");
        assert_eq!(mit_port.adresse(), "[db.example.test]:2222");
        assert_eq!(mit_port.anmelde_passwort(), Some("geheim-4711"));
        // Ein Passwort gilt für die Anmeldung und für sudo.
        assert_eq!(mit_port.sudo_passwort(), Some("geheim-4711"));
    }

    #[test]
    fn ein_alter_eintrag_bleibt_gueltig_und_behaelt_sein_sudo_passwort() {
        // Altbestand: getrennte Felder, kein „passwort“.
        let alt = Verbindung::aus_zugang(&zugang(
            "web-01",
            &[
                ("host", "web.example.test"),
                ("user", "admin"),
                ("anmelde_passwort", "anmelde-4711"),
                ("sudo_passwort", "sudo-4712"),
            ],
        ))
        .unwrap();
        assert_eq!(alt.anmelde_passwort(), Some("anmelde-4711"));
        // Das gespeicherte sudo-Passwort gilt weiter.
        assert_eq!(alt.sudo_passwort(), Some("sudo-4712"));

        // Altbestand ohne eigenes sudo-Passwort: das Anmelde-Passwort gilt auch für sudo.
        let nur_anmeldung = Verbindung::aus_zugang(&zugang(
            "web-01",
            &[
                ("host", "web.example.test"),
                ("user", "admin"),
                ("anmelde_passwort", "anmelde-4711"),
            ],
        ))
        .unwrap();
        assert_eq!(nur_anmeldung.anmelde_passwort(), Some("anmelde-4711"));
        assert_eq!(nur_anmeldung.sudo_passwort(), Some("anmelde-4711"));
    }

    /// Ein älterer Client schickt die Felder noch unter ihren deutschen
    /// Namen; sie gelten weiter – der neue Name hat Vorrang.
    #[test]
    fn deutsche_feldnamen_gelten_weiter() {
        let alt = Verbindung::aus_zugang(&zugang(
            "web-01",
            &[
                ("host", "web.example.test"),
                ("benutzer", "admin"),
                ("schreiben", "an"),
                ("austauschordner", "/tmp/austausch"),
            ],
        ))
        .unwrap();
        assert_eq!(alt.benutzer, "admin");
        assert!(alt.schreiben_erlaubt());
        assert!(alt.ablage().is_ok());

        let beide = Verbindung::aus_zugang(&zugang(
            "web-01",
            &[
                ("host", "web.example.test"),
                ("user", "neu"),
                ("benutzer", "alt"),
                ("write", "aus"),
                ("schreiben", "an"),
            ],
        ))
        .unwrap();
        assert_eq!(beide.benutzer, "neu", "der neue Name gewinnt");
        assert!(!beide.schreiben_erlaubt(), "der neue Name gewinnt");
    }

    #[test]
    fn debug_zeigt_keine_passwoerter() {
        let verbindung = Verbindung::aus_zugang(&zugang(
            "web-01",
            &[
                ("host", "web.example.test"),
                ("user", "admin"),
                ("anmelde_passwort", "anmelde-4711"),
                ("sudo_passwort", "sudo-4712"),
            ],
        ))
        .unwrap();
        let text = format!("{verbindung:?}");
        assert!(!text.contains("anmelde-4711"), "{text}");
        assert!(!text.contains("sudo-4712"), "{text}");
        assert!(text.contains("passwort: true"), "{text}");
        assert!(text.contains("sudo_alt: true"), "{text}");
    }

    #[test]
    fn pflichtfelder_und_port_werden_geprueft() {
        assert_eq!(
            Verbindung::aus_zugang(&zugang("web-01", &[("benutzer", "admin")])),
            Err(VerbindungsFehler::Feld {
                name: "web-01".into(),
                feld: HOST
            })
        );
        assert_eq!(
            Verbindung::aus_zugang(&zugang("web-01", &[("host", "h")])),
            Err(VerbindungsFehler::Feld {
                name: "web-01".into(),
                feld: BENUTZER
            })
        );
        assert!(matches!(
            Verbindung::aus_zugang(&zugang(
                "web-01",
                &[("host", "h"), ("user", "u"), ("port", "ssh")]
            )),
            Err(VerbindungsFehler::Port { .. })
        ));
        assert!(matches!(
            Verbindung::aus_zugang(&zugang("Böser Name", &[("host", "h"), ("user", "u")])),
            Err(VerbindungsFehler::Name(_))
        ));
    }

    #[test]
    fn die_auswahl_ist_ohne_namen_eindeutig() {
        let eine = Sammlung::aus_zugaengen(vec![zugang("web-01", &[("host", "h"), ("user", "u")])])
            .unwrap();
        assert_eq!(eine.waehlen(None).unwrap().name, "web-01");
        assert_eq!(eine.waehlen(Some("web-01")).unwrap().name, "web-01");
        assert!(matches!(
            eine.waehlen(Some("gibtsnicht")),
            Err(AuswahlFehler::Unbekannt { .. })
        ));

        let zwei = Sammlung::aus_zugaengen(vec![
            zugang("a", &[("host", "h1"), ("benutzer", "u")]),
            zugang("b", &[("host", "h2"), ("benutzer", "u")]),
        ])
        .unwrap();
        assert_eq!(zwei.alle().len(), 2);
        assert_eq!(zwei.namen(), vec!["a", "b"]);
        assert!(matches!(
            zwei.waehlen(None),
            Err(AuswahlFehler::Mehrdeutig(_))
        ));
        assert_eq!(zwei.waehlen(Some("b")).unwrap().host, "h2");

        let keine = Sammlung::default();
        assert!(keine.ist_leer());
        assert_eq!(keine.waehlen(None), Err(AuswahlFehler::Keine));
    }

    #[test]
    fn doppelte_namen_und_kaputtes_json_werden_gemeldet() {
        let doppelt = Sammlung::aus_zugaengen(vec![
            zugang("a", &[("host", "h1"), ("benutzer", "u")]),
            zugang("a", &[("host", "h2"), ("benutzer", "u")]),
        ]);
        assert_eq!(doppelt, Err(SammelFehler::Doppelt("a".into())));

        let nur_schreibweise = Sammlung::aus_zugaengen(vec![
            zugang("Hera", &[("host", "h1"), ("benutzer", "u")]),
            zugang("hera", &[("host", "h2"), ("benutzer", "u")]),
        ]);
        assert_eq!(nur_schreibweise, Err(SammelFehler::Doppelt("hera".into())));
        assert!(name_gueltig("Artemis"));
        for schlecht in ["", "../a", "a/b", "a b", "ä", "a.b"] {
            assert!(!name_gueltig(schlecht), "{schlecht}");
        }

        let kaputt = Sammlung::mit_umgebung(|_| Some("[{\"name\":".to_string()));
        assert!(matches!(kaputt, Err(SammelFehler::Zugaenge(_))));
    }

    #[test]
    fn ohne_umgebung_ist_die_sammlung_leer() {
        let leer = Sammlung::mit_umgebung(|_| None).unwrap();
        assert!(leer.ist_leer());
    }
}
