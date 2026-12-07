// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Das Werkzeug „E-Mail“ (SPEC §2, §4, Aufgabe 04).
//!
//! [`Email`] sagt dem Kern, welche Felder der Zugang hat und wie man die
//! Verbindung prüft. Die Felder selbst kommen aus der Umgebung
//! (`EMAIL_ADRESSE`, `EMAIL_PASSWORT`, …), die quiver aus dem
//! Bibliothekseintrag setzt. Das Passwort liegt in der Tresor-Datei und steht in
//! keiner Antwort.

use quiver_tools_kern::{Bericht, Feld, FeldArt, Profil, Werkzeug};

use crate::domain::{schalter, zahl, ImapKonfiguration, Konto, Sicherheit, SmtpKonfiguration};
use crate::fehler::MailFehler;
use crate::postfach::{ImapPostfach, Postfach};
use crate::versand::{LettreVersand, Versand};

/// Kurzname: Teil der Umgebungsvariablen (`EMAIL_…`) und der Werkzeugnamen.
pub const NAME: &str = "email";
/// Anzeigename im quiver-Fenster und in MCP.
pub const TITEL: &str = "E-Mail";
/// Absenderadresse, Pflicht (`EMAIL_ADRESSE`).
pub const ADRESSE: &str = "address";
/// Anzeigename des Absenders (`EMAIL_NAME`).
pub const ANZEIGENAME: &str = "name";
/// IMAP-Server, Pflicht (`EMAIL_IMAP_HOST`).
pub const IMAP_HOST: &str = "imap_host";
/// IMAP-Port (`EMAIL_IMAP_PORT`).
pub const IMAP_PORT: &str = "imap_port";
/// IMAP-Verschlüsselung: `tls`, `starttls` oder `keine`.
pub const IMAP_SICHERHEIT: &str = "imap_security";
/// SMTP-Server, Pflicht (`EMAIL_SMTP_HOST`).
pub const SMTP_HOST: &str = "smtp_host";
/// SMTP-Port (`EMAIL_SMTP_PORT`).
pub const SMTP_PORT: &str = "smtp_port";
/// SMTP-Verschlüsselung.
pub const SMTP_SICHERHEIT: &str = "smtp_security";
/// Anmeldename für IMAP und SMTP; leer heißt: die Adresse (`EMAIL_BENUTZER`).
pub const BENUTZER: &str = "user";
/// Passwort, geheim (`EMAIL_PASSWORT`).
pub const PASSWORT: &str = "password";
/// Zertifikat prüfen (`EMAIL_ZERTIFIKAT_PRUEFEN`, Standard `an`).
pub const ZERTIFIKAT: &str = "verify_certificate";
/// Schreiben erlauben (`EMAIL_SCHREIBEN`, Standard **aus**).
pub const SCHREIBEN: &str = quiver_tools_kern::FELD_SCHREIBEN;

/// Das E-Mail-Werkzeug.
#[derive(Debug, Clone, Copy, Default)]
pub struct Email;

impl Werkzeug for Email {
    fn name(&self) -> &'static str {
        NAME
    }

    fn titel(&self) -> &'static str {
        TITEL
    }

    fn beschreibung(&self) -> &'static str {
        "E-Mail über IMAP und SMTP: lesen, suchen, senden, antworten und sortieren."
    }

    fn felder(&self) -> Vec<Feld> {
        vec![
            Feld {
                name: ADRESSE,
                titel: "Adresse",
                art: FeldArt::Text,
                pflicht: true,
                standard: None,
                hilfe: "Absenderadresse, z. B. name@example.test",
                link: None,
            },
            Feld {
                name: ANZEIGENAME,
                titel: "Name",
                art: FeldArt::Text,
                pflicht: false,
                standard: None,
                hilfe: "Anzeigename des Absenders",
                link: None,
            },
            Feld {
                name: IMAP_HOST,
                titel: "IMAP-Server",
                art: FeldArt::Text,
                pflicht: true,
                standard: None,
                hilfe: "z. B. imap.example.test; eine lokale Brücke auf diesem Gerät: 127.0.0.1",
                link: None,
            },
            Feld {
                name: IMAP_PORT,
                titel: "IMAP-Port",
                art: FeldArt::Zahl,
                pflicht: false,
                standard: Some("993"),
                hilfe: "Meist 993 (TLS) oder 143 (STARTTLS); lokale Brücke: 1143",
                link: None,
            },
            Feld {
                name: IMAP_SICHERHEIT,
                titel: "IMAP-Verschlüsselung",
                art: FeldArt::Auswahl(vec![
                    ("tls".to_string(), "TLS".to_string()),
                    ("starttls".to_string(), "STARTTLS".to_string()),
                    ("keine".to_string(), "Keine".to_string()),
                ]),
                pflicht: false,
                standard: Some("tls"),
                hilfe: "TLS ab dem ersten Byte; STARTTLS für Port 143",
                link: None,
            },
            Feld {
                name: SMTP_HOST,
                titel: "SMTP-Server",
                art: FeldArt::Text,
                pflicht: true,
                standard: None,
                hilfe: "z. B. smtp.example.test; eine lokale Brücke auf diesem Gerät: 127.0.0.1",
                link: None,
            },
            Feld {
                name: SMTP_PORT,
                titel: "SMTP-Port",
                art: FeldArt::Zahl,
                pflicht: false,
                standard: Some("587"),
                hilfe: "Meist 587 (STARTTLS) oder 465 (TLS); lokale Brücke: 1025",
                link: None,
            },
            Feld {
                name: SMTP_SICHERHEIT,
                titel: "SMTP-Verschlüsselung",
                art: FeldArt::Auswahl(vec![
                    ("tls".to_string(), "TLS".to_string()),
                    ("starttls".to_string(), "STARTTLS".to_string()),
                    ("keine".to_string(), "Keine".to_string()),
                ]),
                pflicht: false,
                standard: Some("starttls"),
                hilfe: "STARTTLS für Port 587, TLS für Port 465",
                link: None,
            },
            Feld {
                name: BENUTZER,
                titel: "Benutzername",
                art: FeldArt::Text,
                pflicht: false,
                standard: None,
                hilfe: "Anmeldename für IMAP und SMTP; leer = Adresse",
                link: None,
            },
            Feld {
                name: PASSWORT,
                titel: "Passwort",
                art: FeldArt::Passwort,
                pflicht: true,
                standard: None,
                hilfe:
                    "Bei Konten mit Zwei-Faktor-Anmeldung oft ein eigenes App-Passwort statt des \
                        Kontopassworts",
                link: None,
            },
            Feld {
                name: ZERTIFIKAT,
                titel: "Zertifikat prüfen",
                art: FeldArt::Schalter,
                pflicht: false,
                standard: Some("an"),
                hilfe: "Serverzertifikat prüfen. Aus nur, wenn der Mailserver ein eigenes oder \
                        abgelaufenes Zertifikat hat (z. B. eine lokale Brücke auf diesem Gerät) – \
                        dann ist die Verbindung nicht gegen Abhören geschützt, Passwörter und \
                        Daten können mitgelesen werden.",
                link: None,
            },
            Feld {
                name: SCHREIBEN,
                titel: quiver_tools_kern::TITEL_SCHREIBEN,
                art: FeldArt::Schalter,
                pflicht: false,
                standard: Some("aus"),
                hilfe: "Erlaubt die verändernden Werkzeuge (senden, antworten, weiterleiten, \
                        entwerfen, flaggen, verschieben, löschen). Standard: aus.",
                link: None,
            },
        ]
    }

    /// `quiver-email testen`: IMAP und SMTP wirklich anmelden.
    ///
    /// Die erste Zeile ist die Zusammenfassung für das quiver-Fenster, z. B.
    /// `OK · IMAP imap.example.test und SMTP smtp.example.test · name@example.test · 230 ms`.
    async fn testen(&self, profil: &Profil) -> anyhow::Result<String> {
        let konto = konto(profil)?;
        ImapPostfach::neu(konto.imap.clone()).pruefen().await?;
        LettreVersand::neu(&konto)?.pruefen().await?;
        let mut bericht = Bericht::neu();
        bericht.ok(
            format!("IMAP {} und SMTP {}", konto.imap.host, konto.smtp.host),
            konto.adresse.clone(),
        );
        let mut text = bericht.text();
        if let Some(warnung) = konto.zertifikat_warnung.as_deref() {
            text.push_str(&format!("\nAchtung: {warnung}"));
        }
        Ok(text)
    }
}

impl Konto {
    /// Der Anmeldename, wie ihn beide Protokolle benutzen.
    pub fn benutzer(&self) -> &str {
        if self.imap.benutzer.is_empty() {
            &self.adresse
        } else {
            &self.imap.benutzer
        }
    }
}

/// Der eine Zugang aus dem Profil, mit allen Vorgaben der Aufgabe.
pub fn konto(profil: &Profil) -> Result<Konto, MailFehler> {
    let werte = &profil.werte;

    let adresse = pflicht(werte.get(ADRESSE), ADRESSE)?.to_string();
    let passwort = match profil.geheim.get(PASSWORT) {
        Some(passwort) if !passwort.trim().is_empty() => passwort.clone(),
        _ => {
            return Err(MailFehler::Konfiguration(format!(
                "{PASSWORT} fehlt im Zugang"
            )));
        }
    };
    let name = werte
        .get(ANZEIGENAME)
        .map(|wert| wert.trim())
        .filter(|wert| !wert.is_empty())
        .map(str::to_string);
    let benutzer = werte
        .get(BENUTZER)
        .map(|wert| wert.trim())
        .filter(|wert| !wert.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| adresse.clone());

    let imap_sicherheit = sicherheit(werte.get(IMAP_SICHERHEIT), Sicherheit::Tls, IMAP_SICHERHEIT)?;
    let smtp_sicherheit = sicherheit(
        werte.get(SMTP_SICHERHEIT),
        Sicherheit::Starttls,
        SMTP_SICHERHEIT,
    )?;
    let zertifikat = schalter(werte.get(ZERTIFIKAT).map(String::as_str), true);

    let imap_host = pflicht(werte.get(IMAP_HOST), IMAP_HOST)?.to_string();
    let smtp_host = pflicht(werte.get(SMTP_HOST), SMTP_HOST)?.to_string();

    let (imap_pruefen, imap_warnung) = Konto::zertifikat_regel(zertifikat, &imap_host);
    let (smtp_pruefen, smtp_warnung) = Konto::zertifikat_regel(zertifikat, &smtp_host);
    // Beide Verbindungen nennen, was abgeschaltet ist – ohne Doppelung.
    let mut warnungen: Vec<String> = Vec::new();
    for warnung in [imap_warnung, smtp_warnung].into_iter().flatten() {
        if !warnungen.contains(&warnung) {
            warnungen.push(warnung);
        }
    }

    Ok(Konto {
        adresse,
        name,
        imap: ImapKonfiguration {
            port: zahl(werte.get(IMAP_PORT).map(String::as_str), 993, IMAP_PORT)?,
            sicherheit: imap_sicherheit,
            zertifikat_pruefen: imap_pruefen,
            host: imap_host,
            benutzer: benutzer.clone(),
            passwort: passwort.clone(),
        },
        smtp: SmtpKonfiguration {
            port: zahl(werte.get(SMTP_PORT).map(String::as_str), 587, SMTP_PORT)?,
            sicherheit: smtp_sicherheit,
            zertifikat_pruefen: smtp_pruefen,
            host: smtp_host,
            benutzer,
            passwort,
        },
        zertifikat_warnung: (!warnungen.is_empty()).then(|| warnungen.join(" ")),
    })
}

/// Der Zertifikatsteil für `email_profile`: dieselbe Zeile wie in jedem Status,
/// dazu der Warntext, wenn die Prüfung abgeschaltet ist.
///
/// Er braucht kein Passwort: `email_profile` soll auch dann antworten, wenn
/// der Zugang noch nicht vollständig ist.
pub fn zertifikat_teil(profil: &Profil) -> String {
    let werte = &profil.werte;
    let gewuenscht = schalter(werte.get(ZERTIFIKAT).map(String::as_str), true);
    let mut pruefen = true;
    let mut warnungen: Vec<String> = Vec::new();
    for feld in [IMAP_HOST, SMTP_HOST] {
        let Some(host) = werte
            .get(feld)
            .map(|host| host.trim())
            .filter(|host| !host.is_empty())
        else {
            continue;
        };
        let (verbindung_pruefen, warnung) = Konto::zertifikat_regel(gewuenscht, host);
        pruefen &= verbindung_pruefen;
        if let Some(warnung) = warnung {
            if !warnungen.contains(&warnung) {
                warnungen.push(warnung);
            }
        }
    }
    let mut text = quiver_tools_kern::net::zertifikat_zeile(pruefen);
    for warnung in warnungen {
        text.push_str(&format!("\nAchtung: {warnung}"));
    }
    text
}

/// Ein Pflichtwert aus dem Profil; der Fehler nennt nur den Feldnamen.
fn pflicht<'a>(wert: Option<&'a String>, feld: &str) -> Result<&'a str, MailFehler> {
    match wert.map(|wert| wert.trim()).filter(|wert| !wert.is_empty()) {
        Some(wert) => Ok(wert),
        None => Err(MailFehler::Konfiguration(format!("{feld} fehlt im Zugang"))),
    }
}

/// Die Verschlüsselung aus einem Feld; ein unbekannter Wert wird gemeldet.
fn sicherheit(
    wert: Option<&String>,
    standard: Sicherheit,
    feld: &str,
) -> Result<Sicherheit, MailFehler> {
    let Some(wert) = wert.map(|wert| wert.trim()).filter(|wert| !wert.is_empty()) else {
        return Ok(standard);
    };
    Sicherheit::aus_text(wert).ok_or_else(|| {
        MailFehler::Konfiguration(format!(
            "{feld} „{wert}“ ist unbekannt – erlaubt sind tls, starttls und keine"
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::ist_lokaler_host;

    /// Ein vollständiger Zugang als Paare; das Passwort liegt in `geheim`.
    fn profil(werte: &[(&str, &str)]) -> Profil {
        let mut profil = Profil::leer();
        for (feld, wert) in werte {
            if *feld == PASSWORT {
                profil.geheim.insert(feld.to_string(), (*wert).to_string());
            } else {
                profil.werte.insert(feld.to_string(), (*wert).to_string());
            }
        }
        profil
    }

    fn vollstaendig() -> Profil {
        profil(&[
            (ADRESSE, "ich@example.test"),
            (ANZEIGENAME, "Ich"),
            (IMAP_HOST, "imap.example.test"),
            (SMTP_HOST, "smtp.example.test"),
            (PASSWORT, "nur-im-test-4711"),
        ])
    }

    #[test]
    fn werkzeug_nennt_name_titel_und_zwoelf_felder() {
        let werkzeug = Email;
        assert_eq!(werkzeug.name(), "email");
        assert_eq!(werkzeug.titel(), "E-Mail");
        assert!(werkzeug.beschreibung().contains("IMAP"));

        let felder = werkzeug.felder();
        assert_eq!(felder.len(), 12, "{felder:?}");
        let namen: Vec<&str> = felder.iter().map(|feld| feld.name).collect();
        assert_eq!(
            namen,
            vec![
                "address",
                "name",
                "imap_host",
                "imap_port",
                "imap_security",
                "smtp_host",
                "smtp_port",
                "smtp_security",
                "user",
                "password",
                "verify_certificate",
                "write",
            ]
        );

        let passwort = felder.iter().find(|feld| feld.name == PASSWORT).unwrap();
        assert_eq!(passwort.art, FeldArt::Passwort);
        assert!(passwort.pflicht);
        assert_eq!(passwort.standard, None);

        let port = felder.iter().find(|feld| feld.name == IMAP_PORT).unwrap();
        assert_eq!(port.art, FeldArt::Zahl);
        assert_eq!(port.standard, Some("993"));
        assert!(!port.pflicht);

        let sicherheit = felder
            .iter()
            .find(|feld| feld.name == SMTP_SICHERHEIT)
            .unwrap();
        assert_eq!(
            sicherheit.art,
            FeldArt::Auswahl(vec![
                ("tls".to_string(), "TLS".to_string()),
                ("starttls".to_string(), "STARTTLS".to_string()),
                ("keine".to_string(), "Keine".to_string()),
            ])
        );
        assert_eq!(sicherheit.standard, Some("starttls"));

        let schalter = felder.iter().find(|feld| feld.name == ZERTIFIKAT).unwrap();
        assert_eq!(schalter.art, FeldArt::Schalter);
        assert_eq!(schalter.standard, Some("an"));
    }

    #[test]
    fn die_vorgaben_der_aufgabe_werden_gesetzt() {
        let gelesen = konto(&vollstaendig()).unwrap();
        assert_eq!(gelesen.adresse, "ich@example.test");
        assert_eq!(gelesen.name.as_deref(), Some("Ich"));
        assert_eq!(gelesen.benutzer(), "ich@example.test");
        assert_eq!(gelesen.imap.port, 993);
        assert_eq!(gelesen.imap.sicherheit, Sicherheit::Tls);
        assert_eq!(gelesen.smtp.port, 587);
        assert_eq!(gelesen.smtp.sicherheit, Sicherheit::Starttls);
        assert!(gelesen.imap.zertifikat_pruefen);
        assert!(gelesen.smtp.zertifikat_pruefen);
        assert_eq!(gelesen.smtp.passwort, "nur-im-test-4711");
    }

    #[test]
    fn benutzer_ohne_angabe_ist_die_adresse() {
        let gelesen = konto(&vollstaendig()).unwrap();
        assert_eq!(gelesen.imap.benutzer, "ich@example.test");
        assert_eq!(gelesen.smtp.benutzer, "ich@example.test");

        let mit_benutzer = konto(&profil(&[
            (ADRESSE, "ich@example.test"),
            (IMAP_HOST, "imap.example.test"),
            (SMTP_HOST, "smtp.example.test"),
            (BENUTZER, "anmeldung@example.test"),
            (PASSWORT, "nur-im-test-4711"),
        ]))
        .unwrap();
        assert_eq!(mit_benutzer.benutzer(), "anmeldung@example.test");
    }

    #[test]
    fn verschluesselung_und_ports_kommen_aus_der_umgebung() {
        let gelesen = konto(&profil(&[
            (ADRESSE, "ich@example.test"),
            (IMAP_HOST, "127.0.0.1"),
            (IMAP_PORT, "1143"),
            (IMAP_SICHERHEIT, "starttls"),
            (SMTP_HOST, "127.0.0.1"),
            (SMTP_PORT, "1025"),
            (SMTP_SICHERHEIT, "keine"),
            (ZERTIFIKAT, "aus"),
            (PASSWORT, "nur-im-test-4711"),
        ]))
        .unwrap();
        assert_eq!(gelesen.imap.port, 1143);
        assert_eq!(gelesen.imap.sicherheit, Sicherheit::Starttls);
        assert_eq!(gelesen.smtp.port, 1025);
        assert_eq!(gelesen.smtp.sicherheit, Sicherheit::Keine);
        assert!(!gelesen.imap.zertifikat_pruefen);
        assert!(!gelesen.smtp.zertifikat_pruefen);
    }

    #[test]
    fn der_zertifikatsschalter_gilt_auch_fuer_einen_echten_host() {
        // Entscheidung 2026-12-02: „aus“ wirkt für jeden Host – der Benutzer
        // entscheidet bewusst, der Preis steht in der Warnung.
        let gelesen = konto(&profil(&[
            (ADRESSE, "ich@example.test"),
            (IMAP_HOST, "imap.example.test"),
            (SMTP_HOST, "smtp.example.test"),
            (ZERTIFIKAT, "aus"),
            (PASSWORT, "nur-im-test-4711"),
        ]))
        .unwrap();
        assert!(!gelesen.imap.zertifikat_pruefen);
        assert!(!gelesen.smtp.zertifikat_pruefen);
        let warnung = gelesen.zertifikat_warnung.as_deref().expect("Warnung");
        assert!(warnung.contains("imap.example.test"), "{warnung}");
        assert!(warnung.contains("smtp.example.test"), "{warnung}");
        assert!(warnung.contains("Abhören"), "{warnung}");

        // Auf dem Loopback bleibt es still: lokale Brücke, keine Warnung.
        let lokal = konto(&profil(&[
            (ADRESSE, "ich@example.test"),
            (IMAP_HOST, "127.0.0.1"),
            (SMTP_HOST, "127.0.0.1"),
            (ZERTIFIKAT, "aus"),
            (PASSWORT, "nur-im-test-4711"),
        ]))
        .unwrap();
        assert!(!lokal.imap.zertifikat_pruefen);
        assert!(!lokal.smtp.zertifikat_pruefen);
        assert_eq!(lokal.zertifikat_warnung, None);
    }

    #[test]
    fn das_profil_zeigt_die_zertifikatsregel_ohne_passwort() {
        let mit = |zertifikat: Option<&str>| {
            let mut werte = vec![
                (ADRESSE, "ich@example.test"),
                (IMAP_HOST, "imap.example.test"),
                (SMTP_HOST, "smtp.example.test"),
            ];
            if let Some(zertifikat) = zertifikat {
                werte.push((ZERTIFIKAT, zertifikat));
            }
            zertifikat_teil(&profil(&werte))
        };

        assert_eq!(mit(None), "verifyCertificate: true");
        let aus = mit(Some("aus"));
        assert!(aus.starts_with("verifyCertificate: false"), "{aus}");
        assert!(aus.contains("Achtung:"), "{aus}");
        assert!(aus.contains("Abhören"), "{aus}");
        assert!(!aus.contains("4711"), "{aus}");
    }

    #[test]
    fn ohne_adresse_oder_passwort_kein_konto() {
        let ohne_adresse = konto(&profil(&[
            (IMAP_HOST, "imap.example.test"),
            (SMTP_HOST, "smtp.example.test"),
            (PASSWORT, "nur-im-test-4711"),
        ]))
        .unwrap_err()
        .to_string();
        assert!(ohne_adresse.contains("address"), "{ohne_adresse}");

        let ohne_passwort = konto(&profil(&[
            (ADRESSE, "ich@example.test"),
            (IMAP_HOST, "imap.example.test"),
            (SMTP_HOST, "smtp.example.test"),
        ]))
        .unwrap_err()
        .to_string();
        assert!(ohne_passwort.contains("password"), "{ohne_passwort}");
    }

    #[test]
    fn ein_unbekannter_wert_wird_gemeldet_ohne_geheimnis() {
        let fehler = konto(&profil(&[
            (ADRESSE, "ich@example.test"),
            (IMAP_HOST, "imap.example.test"),
            (IMAP_SICHERHEIT, "quatsch"),
            (SMTP_HOST, "smtp.example.test"),
            (PASSWORT, "nur-im-test-4711"),
        ]))
        .unwrap_err()
        .to_string();
        assert!(fehler.contains("imap_security"), "{fehler}");
        assert!(!fehler.contains("nur-im-test-4711"), "{fehler}");
    }

    #[test]
    fn ein_lokaler_host_kommt_mit_dem_schalter_aus() {
        assert!(ist_lokaler_host("127.0.0.1"));
        assert!(ist_lokaler_host("localhost"));
    }
}
