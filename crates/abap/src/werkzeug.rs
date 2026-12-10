// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Das Werkzeug „ABAP“ (SPEC §2, Aufgabe 07).
//!
//! Wie `quiver-ssh` hat ABAP **mehrere** Zugänge: der User legt im
//! quiver-Fenster Systeme an (`Eintrag.mehrfach`), quiver übergibt sie als JSON
//! in `QUIVER_ACCESS`. Die Felder eines Systems stehen darum unter `mehrfach`
//! und nicht am Eintrag selbst.

use quiver_tools_kern::zugaenge::UMGEBUNG;
use quiver_tools_kern::{hinweis_zugang, Bericht, Feld, FeldArt, Profil, Werkzeug};

use crate::adt::client::{Anfrage, Client};
use crate::systeme::{
    Sammlung, AUSFUEHREN, BENUTZER, CA_ZERTIFIKAT, MANDANT, PASSWORT, QUELLORDNER, SCHREIBEN,
    SPRACHE, UNVERSCHLUESSELT, URL, ZERTIFIKAT_PRUEFEN,
};

/// Kurzname: Teil der Werkzeugnamen (`abap_search`) und des Programms.
pub const NAME: &str = "abap";
/// Anzeigename im quiver-Fenster und in MCP.
pub const TITEL: &str = "ABAP";
/// Überschrift der Systemliste im quiver-Fenster.
pub const MEHRFACH_TITEL: &str = "Systeme";
/// Bezeichnung eines Elements der Liste.
pub const MEHRFACH_EINZAHL: &str = "System";

/// Das ABAP-Werkzeug.
#[derive(Debug, Clone, Copy, Default)]
pub struct Abap;

impl Werkzeug for Abap {
    fn name(&self) -> &'static str {
        NAME
    }

    fn titel(&self) -> &'static str {
        TITEL
    }

    fn beschreibung(&self) -> &'static str {
        "ABAP über SAP ADT: Objekte suchen und lesen, Tabellen abfragen, Syntax, Unit-Tests, ATC, \
         Dumps, Traces und Transporte ansehen. Schreibende Werkzeuge (Sperren, Quelltext \
         schreiben, Aktivieren, Anlegen, Löschen, Textelemente) nur, wenn der Schalter „Schreiben \
         erlauben“ im quiver-Fenster für das System an ist. abap_classrun führt eigenen ABAP-Code \
         aus und braucht dafür den eigenen Schalter „Ausführen erlauben“."
    }

    fn felder(&self) -> Vec<Feld> {
        vec![
            Feld {
                name: BENUTZER,
                titel: "SAP-Benutzer",
                art: FeldArt::Text,
                pflicht: true,
                standard: None,
                hilfe: "Anmeldename im SAP-System",
                link: None,
            },
            Feld {
                name: URL,
                titel: "ADT-Adresse",
                art: FeldArt::Url,
                pflicht: true,
                standard: None,
                hilfe: "Adresse des ADT-Dienstes, z. B. https://sap-dev.example.test:44300. \
                       http:// geht auch; dann „Unverschlüsselt erlauben“ einschalten.",
                link: None,
            },
            Feld {
                name: MANDANT,
                titel: "Mandant",
                art: FeldArt::Text,
                pflicht: true,
                standard: None,
                hilfe: "Nummer des Mandanten im SAP-System, z. B. 100. Ein SAP-System kann \
                        mehrere Mandanten haben; der Mandant bestimmt, welche Daten du siehst.",
                link: None,
            },
            Feld {
                name: SPRACHE,
                titel: "Sprache",
                art: FeldArt::Text,
                pflicht: false,
                standard: Some("DE"),
                hilfe: "Anmeldesprache als zweistelliger Schlüssel (DE, EN)",
                link: None,
            },
            Feld {
                name: PASSWORT,
                titel: "SAP-Passwort",
                art: FeldArt::Passwort,
                pflicht: true,
                standard: None,
                hilfe: "Passwort des SAP-Benutzers",
                link: None,
            },
            Feld {
                name: ZERTIFIKAT_PRUEFEN,
                titel: "Serverzertifikat prüfen",
                art: FeldArt::Schalter,
                pflicht: false,
                standard: Some("an"),
                hilfe:
                    "Serverzertifikat prüfen. Zertifikate der eigenen Firma erkennt der Rechner \
                        oft schon über seinen Zertifikatsspeicher. Aus nur, wenn das System ein \
                        eigenes oder abgelaufenes Zertifikat hat und kein CA-Zertifikat vorliegt – \
                        dann ist die Verbindung nicht gegen Abhören geschützt (Passwörter und \
                        Daten können mitgelesen werden).",
                link: None,
            },
            Feld {
                name: CA_ZERTIFIKAT,
                titel: quiver_tools_kern::net::TITEL_CA_ZERTIFIKAT,
                art: FeldArt::Text,
                pflicht: false,
                standard: None,
                hilfe: "Pfad einer PEM-Datei für ein eigenes CA-Zertifikat; leer heißt: Prüfung \
                        gegen den Zertifikatsspeicher des Systems.",
                link: None,
            },
            Feld {
                name: UNVERSCHLUESSELT,
                titel: quiver_tools_kern::net::TITEL_UNVERSCHLUESSELT,
                art: FeldArt::Schalter,
                pflicht: false,
                standard: Some("aus"),
                hilfe: "Nur nötig, wenn das System über http:// erreichbar ist. Ohne diesen Schalter \
                        sind nur 127.0.0.1, localhost und [::1] per http erlaubt.",
                link: None,
            },
            Feld {
                name: SCHREIBEN,
                titel: "Schreiben erlauben",
                art: FeldArt::Schalter,
                pflicht: false,
                standard: Some("aus"),
                hilfe:
                    "Erlaubt abap_write, abap_activate, abap_create_object, abap_delete, \
                        abap_set_text_elements, abap_package_create, abap_change_package und Locks auf \
                        diesem System. Für Produktivsysteme aus lassen.",
                link: None,
            },
            Feld {
                name: AUSFUEHREN,
                titel: "Ausführen erlauben",
                art: FeldArt::Schalter,
                pflicht: false,
                standard: Some("aus"),
                hilfe:
                    "Erlaubt abap_classrun: führt eigenen ABAP-Code mit den Rechten des Benutzers \
                        aus und kann Daten ändern. Unabhängig von ‚Schreiben erlauben‘.",
                link: None,
            },
            Feld {
                name: QUELLORDNER,
                titel: "Arbeitsordner für Quelltextdateien",
                art: FeldArt::Ordner,
                pflicht: false,
                standard: None,
                hilfe:
                    "Ordner auf diesem Gerät, aus dem abap_write und abap_syntax_check eine \
                        Quelldatei lesen dürfen (Parameter `sourceFile`). Nur Dateien innerhalb \
                        dieses Ordners; Pfade nach außen und Symlinks dorthin sind gesperrt. Leer \
                        heißt: `sourceFile` ist nicht verfügbar, der Quelltext geht über `source`.",
                link: None,
            },
        ]
    }

    fn mehrfach(&self) -> Option<(&'static str, &'static str)> {
        Some((MEHRFACH_TITEL, MEHRFACH_EINZAHL))
    }

    /// `quiver-abap testen`: jedes eingetragene System wirklich anmelden.
    ///
    /// Die erste Zeile ist die Zusammenfassung für das quiver-Fenster, z. B.
    /// `OK · A4H Mandant 100 · DEVELOPER · 230 ms`: Systemname mit Mandant,
    /// SAP-Benutzer und Dauer. Bei mehreren Systemen nennt sie deren Anzahl.
    async fn testen(&self, _profil: &Profil) -> anyhow::Result<String> {
        let sammlung = Sammlung::aus_umgebung()?;
        if sammlung.ist_leer() {
            anyhow::bail!("{} ({UMGEBUNG} ist leer.)", hinweis_zugang(TITEL));
        }

        let mut bericht = Bericht::neu();
        for system in sammlung.alle() {
            let client = Client::neu(system)?;
            // Der Aufruf holt Token und Cookies und meldet sich dabei an.
            client
                .anfrage(&Anfrage::holen("/sap/bc/adt/core/discovery"))
                .await?;
            bericht.ok(
                format!("{} Mandant {}", system.name, system.mandant),
                system.benutzer.clone(),
            );
        }
        Ok(bericht.text())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn das_werkzeug_beschreibt_eine_liste_von_systemen() {
        let werkzeug = Abap;
        assert_eq!(werkzeug.name(), "abap");
        assert_eq!(werkzeug.titel(), "ABAP");
        assert!(werkzeug.beschreibung().contains("ADT"));
        assert_eq!(werkzeug.mehrfach(), Some(("Systeme", "System")));

        let felder = werkzeug.felder();
        assert_eq!(
            felder.iter().map(|feld| feld.name).collect::<Vec<_>>(),
            vec![
                "user",
                "url",
                "client",
                "language",
                "password",
                "verify_certificate",
                "ca_certificate",
                "allow_insecure",
                "write",
                "execute",
                "source_folder"
            ]
        );
        // Reihenfolge und Art wie in der Aufgabe vorgegeben.
        assert_eq!(felder[0].art, FeldArt::Text);
        assert!(felder[0].pflicht);
        assert_eq!(felder[1].art, FeldArt::Url);
        assert!(felder[1].pflicht);
        assert_eq!(felder[2].art, FeldArt::Text);
        assert!(felder[2].pflicht);
        // „Mandant“ wird erklärt, nicht nur genannt; das Beispiel ist neutral.
        assert!(felder[2].hilfe.contains("SAP-System"));
        assert!(felder[2].hilfe.contains("welche Daten"));
        assert!(felder[1].hilfe.contains("example.test"));
        assert_eq!(felder[3].art, FeldArt::Text);
        assert!(!felder[3].pflicht);
        assert_eq!(felder[3].standard, Some("DE"));
        assert_eq!(felder[4].art, FeldArt::Passwort);
        assert!(felder[4].pflicht);
        assert_eq!(felder[5].art, FeldArt::Schalter);
        assert!(!felder[5].pflicht);
        assert_eq!(felder[5].standard, Some("an"));
        assert!(felder[5].hilfe.contains("Zertifikatsspeicher"));
        // Härtung: eigenes CA-Zertifikat, http nur mit Schalter.
        assert_eq!(felder[6].art, FeldArt::Text);
        assert_eq!(felder[7].art, FeldArt::Schalter);
        assert_eq!(felder[7].standard, Some("aus"));
        // Der Schalter „schreiben“ kommt ans Ende und ist im Zweifel aus.
        assert_eq!(felder[8].art, FeldArt::Schalter);
        assert!(!felder[8].pflicht);
        assert_eq!(felder[8].standard, Some("aus"));
        assert!(felder[8].hilfe.contains("abap_write"));
        assert!(felder[8].hilfe.contains("abap_delete"));
        assert!(felder[8].hilfe.contains("Produktivsysteme"));
        // Der Schalter „Ausführen“ ist ein eigener, ebenfalls im Zweifel aus,
        // und hängt ausdrücklich nicht an „Schreiben“.
        assert_eq!(felder[9].name, AUSFUEHREN);
        assert_eq!(felder[9].art, FeldArt::Schalter);
        assert!(!felder[9].pflicht);
        assert_eq!(felder[9].standard, Some("aus"));
        assert_eq!(felder[9].titel, "Ausführen erlauben");
        assert!(felder[9].hilfe.contains("abap_classrun"));
        assert!(felder[9].hilfe.contains("Rechten des Benutzers"));
        assert!(felder[9].hilfe.contains("Unabhängig"));
        // Der Arbeitsordner für Quelltextdateien (Paket C, B4): Art „Ordner“,
        // optional, und die Hilfe nennt beide Werkzeuge und die Sperre.
        let ordner = &felder[10];
        assert_eq!(ordner.name, QUELLORDNER);
        assert_eq!(ordner.art, FeldArt::Ordner);
        assert!(!ordner.pflicht);
        assert_eq!(ordner.standard, None);
        assert!(ordner.hilfe.contains("sourceFile"));
        assert!(ordner.hilfe.contains("abap_write"));
        assert!(ordner.hilfe.contains("Symlinks"));
        // Alle Hilfe-Texte erklären das Feld, keiner ist leer.
        assert!(felder.iter().all(|feld| !feld.hilfe.is_empty()));
    }
}
