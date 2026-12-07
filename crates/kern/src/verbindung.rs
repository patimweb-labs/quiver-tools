// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Der Verbindungstest, wie ihn das quiver-Fenster zeigt.
//!
//! quiver bietet je Zugang einen Knopf „Verbindung testen“ an, wenn der
//! Bibliothekseintrag `connectionTest` trägt ([`crate::eintrag::Eintrag`]). Der
//! Client startet dann dasselbe Programm mit `testen` und genau **einem** Zugang
//! in der Umgebung – wie beim Start des Eintrags. Er zeigt die **ersten drei
//! Zeilen** der Ausgabe: grün bei Exit 0, sonst rot.
//!
//! Daraus folgen drei Regeln für jede Ausgabe von `quiver-<tool> testen`:
//!
//! 1. Die **erste Zeile ist die Zusammenfassung** und passt in eine Zeile im
//!    Fenster ([`Bericht`]): `OK · A4H Mandant 100 · DEVELOPER · 230 ms`.
//! 2. Ein Fehler nennt in der ersten Zeile die Ursache und die Abhilfe
//!    ([`fehlerzeile`]) – nie ein Passwort, ein Token oder eine Kopfzeile.
//! 3. Die Frist im Programm ([`FRIST`]) ist kürzer als die des Clients (30 s),
//!    damit eine Zeitüberschreitung als Meldung ankommt und nicht als Abbruch
//!    durch den Client ([`zeitueberschreitung`]).

use std::time::{Duration, Instant};

/// Wie lange ein Verbindungstest im Programm höchstens dauern darf.
///
/// Der Client bricht nach 30 s ab; 20 s lassen ihm Zeit, den Abbruch noch als
/// Zeitüberschreitung zu zeigen ([`crate::start::testen`]).
pub const FRIST: Duration = Duration::from_secs(20);

/// Wie lang ein Text in einer Zeile höchstens wird (das Fenster kürzt ohnehin).
const MAX_ZEICHEN: usize = 200;

/// Ein bestandener Verbindungstest: die Zahlen für die erste Zeile und je
/// geprüftem Zugang eine Zeile.
///
/// ```ignore
/// let mut bericht = Bericht::neu();
/// bericht.ok("A4H Mandant 100", "DEVELOPER");
/// println!("{}", bericht.text());   // OK · A4H Mandant 100 · DEVELOPER · 230 ms
/// ```
#[derive(Debug)]
pub struct Bericht {
    start: Instant,
    geprueft: Vec<Zeile>,
}

/// Ein Zugang, der geantwortet hat: was geprüft wurde und mit welchem Konto.
#[derive(Debug)]
struct Zeile {
    was: String,
    wer: String,
}

impl Default for Bericht {
    fn default() -> Self {
        Bericht::neu()
    }
}

impl Bericht {
    /// Ein Bericht; die Uhr läuft ab jetzt (für die Dauer in der ersten Zeile).
    pub fn neu() -> Self {
        Bericht {
            start: Instant::now(),
            geprueft: Vec::new(),
        }
    }

    /// Ein Zugang hat geantwortet.
    ///
    /// `was` ist die Site, das System oder die Verbindung (z. B. `A4H Mandant
    /// 100`), `wer` das Konto (z. B. `DEVELOPER`) – **kein Geheimnis**. `wer`
    /// darf leer sein, dann fällt das Feld aus der Zeile.
    pub fn ok(&mut self, was: impl Into<String>, wer: impl Into<String>) {
        self.geprueft.push(Zeile {
            was: eine_zeile(was.into()),
            wer: eine_zeile(wer.into()),
        });
    }

    /// Wie viele Zugänge geantwortet haben.
    pub fn anzahl(&self) -> usize {
        self.geprueft.len()
    }

    /// Die Dauer seit [`Bericht::neu`].
    pub fn dauer(&self) -> Duration {
        self.start.elapsed()
    }

    /// Der Text für stdout.
    ///
    /// Bei **einem** Zugang ist die erste Zeile die Zusammenfassung
    /// (`OK · <was> · <wer> · <ms> ms`), bei mehreren nennt sie die Anzahl
    /// (`OK · 2 Zugänge · <ms> ms`) und darunter steht je Zugang eine Zeile.
    pub fn text(&self) -> String {
        let ms = self.dauer().as_millis();
        match self.geprueft.as_slice() {
            [] => format!("OK · {ms} ms"),
            [zeile] => format!("OK · {} · {ms} ms", zeile.inhalt()),
            viele => {
                let mut text = format!("OK · {} Zugänge · {ms} ms", viele.len());
                for zeile in viele {
                    text.push_str("\n- ");
                    text.push_str(&zeile.inhalt());
                }
                text
            }
        }
    }
}

impl Zeile {
    /// `was · wer`, ohne das leere `wer`.
    fn inhalt(&self) -> String {
        match self.wer.is_empty() {
            true => self.was.clone(),
            false => format!("{} · {}", self.was, self.wer),
        }
    }
}

/// Eine Zeile, die im quiver-Fenster rot erscheint: Ursache und Abhilfe.
///
/// Die Reihenfolge der Prüfungen ist die Reihenfolge der Wahrscheinlichkeit:
/// erst das Zertifikat (eigene CA fehlt), dann die Anmeldung, dann Adresse,
/// Netz und Frist. Erkennt keine Prüfung den Fehler, bleibt der Text des
/// Werkzeugs stehen und bekommt einen allgemeinen Hinweis.
///
/// Hat das Werkzeug die Abhilfe selbst schon genannt („… bitte …“), bleibt sein
/// Text unverändert: ein zweiter Hinweis machte die Zeile nur länger, und die
/// erste Zeile ist die, die der User liest.
pub fn fehlerzeile(fehler: &anyhow::Error) -> String {
    let roh = erste_zeile(&format!("{fehler:#}"));
    let klein = roh.to_lowercase();
    if klein.contains("bitte") {
        return roh;
    }

    if enthaelt(
        &klein,
        &[
            "certificate",
            "unknownissuer",
            "self-signed",
            "selfsigned",
            "handshake",
        ],
    ) || klein.contains("zertifikat")
    {
        return format!(
            "Zertifikat nicht anerkannt – bitte im Feld „{}“ die PEM-Datei der Firma eintragen \
             (oder das Feld „Serverzertifikat prüfen“ bewusst abschalten).",
            crate::net::TITEL_CA_ZERTIFIKAT
        );
    }
    if status(&klein, "401")
        || enthaelt(
            &klein,
            &[
                "unauthenticated",
                "unauthorized",
                "anmeldung abgelehnt",
                "anmeldung fehlgeschlagen",
                "authentication failed",
            ],
        )
    {
        return "Anmeldung abgelehnt – bitte Benutzer und Passwort bzw. Token im quiver-Fenster \
                prüfen."
            .to_string();
    }
    if status(&klein, "403") || enthaelt(&klein, &["forbidden", "zugriff verweigert"]) {
        return "Zugriff verweigert – das Konto darf diesen Aufruf nicht; bitte seine Rechte im \
                Dienst prüfen."
            .to_string();
    }
    if status(&klein, "404") || enthaelt(&klein, &["not found", "nicht gefunden"]) {
        return "Adresse nicht gefunden – bitte Adresse, Port und Pfad im quiver-Fenster prüfen."
            .to_string();
    }
    if enthaelt(
        &klein,
        &[
            "dns error",
            "failed to lookup",
            "name or service not known",
            "nodename nor servname",
            "getaddrinfo",
        ],
    ) {
        return format!(
            "Name nicht auflösbar – bitte die Adresse im quiver-Fenster auf Tippfehler prüfen und \
             das VPN einschalten (Frist {s} s).",
            s = FRIST.as_secs()
        );
    }
    if enthaelt(&klein, &["timed out", "timeout", "deadline exceeded"]) {
        return zeitueberschreitung();
    }
    if enthaelt(
        &klein,
        &[
            "connection refused",
            "tcp connect",
            "no route to host",
            "network is unreachable",
            // Was ein Werkzeug von einem Netzfehler übrig lässt, wenn es ihn
            // in einen eigenen Fehler packt (z. B. „Keine Verbindung: …").
            "keine verbindung",
            "error sending request",
            "failed to connect",
            // Windows: WSAECONNREFUSED, WSAENETUNREACH, WSAEHOSTUNREACH –
            // englisch („actively refused it“) und deutsch („verweigerte“).
            "actively refused",
            "verweigerte",
            "os error 10061",
            "os error 10051",
            "os error 10065",
            "nicht erreichbar",
        ],
    ) {
        return "Verbindung nicht möglich – bitte Adresse und Port im quiver-Fenster prüfen, das \
                VPN einschalten und ob der Dienst läuft."
            .to_string();
    }
    format!("{roh} – bitte die Angaben im quiver-Fenster prüfen.")
}

/// Die Meldung, wenn das Werkzeug selbst zu lange gebraucht hat.
pub fn zeitueberschreitung() -> String {
    format!(
        "Zeitüberschreitung nach {} s – die Adresse antwortet nicht. Bitte Adresse und VPN \
         prüfen; eine Firewall oder ein Proxy kann die Verbindung blockieren.",
        FRIST.as_secs()
    )
}

/// Enthält der (klein geschriebene) Text eine dieser Wendungen?
fn enthaelt(text: &str, nadeln: &[&str]) -> bool {
    nadeln.iter().any(|nadel| text.contains(nadel))
}

/// Steht die Zahl als eigene Angabe im Text (`HTTP 401`, `(401)`, `: 401`)?
///
/// Ein reiner `contains` fände `401` auch in `…:4011` und in einer Adresse.
fn status(text: &str, nummer: &str) -> bool {
    text.split(|zeichen: char| !zeichen.is_ascii_digit())
        .any(|teil| teil == nummer)
}

/// Die erste nicht-leere Zeile eines Fehlertextes, auf eine Zeile gebracht.
fn erste_zeile(text: &str) -> String {
    let zeile = text
        .lines()
        .map(str::trim)
        .find(|zeile| !zeile.is_empty())
        .unwrap_or("Unbekannter Fehler");
    let kurz = eine_zeile(zeile);
    if kurz.chars().count() <= MAX_ZEICHEN {
        return kurz;
    }
    let gekuerzt: String = kurz.chars().take(MAX_ZEICHEN).collect();
    format!("{gekuerzt} …")
}

/// Keine Umbrüche, kein doppelter Leerraum: eine Zeile bleibt eine Zeile.
fn eine_zeile(text: impl Into<String>) -> String {
    text.into().split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ein_zugang_steht_in_einer_zeile() {
        let mut bericht = Bericht::neu();
        bericht.ok("A4H Mandant 100", "DEVELOPER");
        let text = bericht.text();
        assert_eq!(text.lines().count(), 1, "{text}");
        assert!(
            text.starts_with("OK · A4H Mandant 100 · DEVELOPER · "),
            "{text}"
        );
        assert!(text.ends_with(" ms"), "{text}");
        assert_eq!(bericht.anzahl(), 1);
    }

    #[test]
    fn mehrere_zugaenge_zaehlen_in_der_ersten_zeile() {
        let mut bericht = Bericht::neu();
        bericht.ok("Firma", "anna");
        bericht.ok("Kunde", "bert");
        let text = bericht.text();
        let zeilen: Vec<&str> = text.lines().collect();
        assert_eq!(zeilen.len(), 3, "{text}");
        assert!(zeilen[0].starts_with("OK · 2 Zugänge · "), "{text}");
        assert_eq!(zeilen[1], "- Firma · anna");
        assert_eq!(zeilen[2], "- Kunde · bert");
    }

    #[test]
    fn ohne_konto_faellt_das_feld_aus_der_zeile() {
        let mut bericht = Bericht::neu();
        bericht.ok("Arbeitsordner /tmp/x", "");
        let text = bericht.text();
        assert!(text.starts_with("OK · Arbeitsordner /tmp/x · "), "{text}");
        assert!(!text.contains("·  ·"), "{text}");
    }

    #[test]
    fn ohne_zugang_bleibt_die_dauer() {
        let text = Bericht::neu().text();
        assert!(text.starts_with("OK · "), "{text}");
        assert!(text.ends_with(" ms"), "{text}");
    }

    #[test]
    fn umbrueche_und_doppelter_leerraum_verschwinden() {
        let mut bericht = Bericht::neu();
        bericht.ok("Firma\n  mit   Luft", "anna\tberger");
        let text = bericht.text();
        assert_eq!(text.lines().count(), 1, "{text}");
        assert!(text.contains("Firma mit Luft · anna berger"), "{text}");
    }

    #[test]
    fn die_frist_ist_kuerzer_als_die_des_clients() {
        // Der Client bricht nach 30 s ab; die Meldung des Werkzeugs muss vorher da sein.
        assert!(FRIST < Duration::from_secs(30), "{FRIST:?}");
        assert!(FRIST.as_secs() >= 10, "{FRIST:?}");
    }

    #[test]
    fn ein_zertifikatsfehler_nennt_das_feld() {
        let fehler = anyhow::anyhow!(
            "error sending request for url (https://sap.example.test:44300/): invalid peer \
             certificate: UnknownIssuer"
        );
        let text = fehlerzeile(&fehler);
        assert_eq!(text.lines().count(), 1, "{text}");
        assert!(text.starts_with("Zertifikat nicht anerkannt"), "{text}");
        assert!(text.contains(crate::net::TITEL_CA_ZERTIFIKAT), "{text}");
    }

    #[test]
    fn ein_401_nennt_benutzer_und_passwort() {
        let fehler = anyhow::anyhow!("Azure DevOps antwortete mit HTTP 401");
        let text = fehlerzeile(&fehler);
        assert!(text.contains("Anmeldung abgelehnt"), "{text}");
        assert!(text.contains("Passwort"), "{text}");
        assert!(text.contains("quiver-Fenster"), "{text}");
    }

    #[test]
    fn ein_status_in_einer_adresse_ist_kein_401() {
        let fehler = anyhow::anyhow!("error sending request for url (http://127.0.0.1:4011/v1)");
        let text = fehlerzeile(&fehler);
        assert!(!text.contains("Anmeldung abgelehnt"), "{text}");
    }

    #[test]
    fn ein_dns_fehler_nennt_die_adresse_und_das_vpn() {
        let fehler =
            anyhow::anyhow!("error trying to connect: dns error: failed to lookup address");
        let text = fehlerzeile(&fehler);
        assert!(text.contains("nicht auflösbar"), "{text}");
        assert!(text.contains("VPN"), "{text}");
    }

    #[test]
    fn eine_zeitueberschreitung_nennt_die_frist() {
        let fehler = anyhow::anyhow!("operation timed out");
        let text = fehlerzeile(&fehler);
        assert_eq!(text, zeitueberschreitung());
        assert!(text.contains("20 s"), "{text}");
    }

    #[test]
    fn eine_abgelehnte_verbindung_nennt_adresse_und_vpn() {
        let fehler = anyhow::anyhow!("tcp connect error: Connection refused (os error 111)");
        let text = fehlerzeile(&fehler);
        assert!(text.starts_with("Verbindung nicht möglich"), "{text}");
        assert!(text.contains("Adresse"), "{text}");
        assert!(text.contains("VPN"), "{text}");
    }

    #[test]
    fn ein_gepackter_netzfehler_wird_erkannt() {
        // So kommt der Fehler aus einem Werkzeug, das ihn in einen eigenen
        // Fehler packt: der Grund (DNS, TLS …) ist weg.
        let fehler = anyhow::anyhow!(
            "Keine Verbindung: error sending request for url (http://127.0.0.1:60451/x)"
        );
        let text = fehlerzeile(&fehler);
        assert!(text.starts_with("Verbindung nicht möglich"), "{text}");
        assert!(!text.contains("quiver-Fenster prüfen."), "{text}");
    }

    #[test]
    fn ein_eigener_hinweis_des_werkzeugs_bleibt_stehen() {
        let fehler = anyhow::anyhow!(
            "Der API-Schlüssel ist ungültig oder abgelaufen – bitte im quiver-Fenster unter Tools \
             → Outline-Wiki einen neuen eintragen."
        );
        assert_eq!(fehlerzeile(&fehler), format!("{fehler}"));
    }

    #[test]
    fn ein_unbekannter_fehler_bekommt_einen_hinweis() {
        let fehler = anyhow::anyhow!("irgendetwas stimmt nicht");
        let text = fehlerzeile(&fehler);
        assert!(text.starts_with("irgendetwas stimmt nicht – "), "{text}");
        assert!(text.contains("quiver-Fenster"), "{text}");
    }

    #[test]
    fn ein_langer_fehler_wird_gekuerzt() {
        let fehler = anyhow::anyhow!("{}", "x".repeat(500));
        let text = fehlerzeile(&fehler);
        assert!(text.chars().count() < 300, "{}", text.chars().count());
        assert!(text.contains('…'), "{text}");
    }

    #[test]
    fn ein_mehrzeiliger_fehler_bleibt_eine_zeile() {
        // Die erste Zeile ist die, die im Fenster steht; Zeile 2 und 3 gehören
        // nicht mehr dazu.
        let fehler = anyhow::anyhow!("erste Zeile\nzweite Zeile\n\ndritte");
        assert_eq!(
            fehlerzeile(&fehler),
            "erste Zeile – bitte die Angaben im quiver-Fenster prüfen."
        );
    }

    #[test]
    fn kein_geheimnis_in_der_zeile() {
        // Die Zeile entsteht aus dem Fehlertext; ein Passwort steht dort nicht,
        // weil die Werkzeuge es nie in einen Fehler schreiben. Geprüft wird,
        // dass der Klassifikator selbst keines erfindet.
        for fehler in [
            anyhow::anyhow!("HTTP 401"),
            anyhow::anyhow!("invalid peer certificate: UnknownIssuer"),
            anyhow::anyhow!("tcp connect error: Connection refused"),
        ] {
            let text = fehlerzeile(&fehler);
            assert!(!text.contains("Authorization"), "{text}");
            assert!(!text.contains("Bearer"), "{text}");
        }
    }

    #[test]
    fn windows_verweigert_ist_ein_verbindungsfehler() {
        for roh in [
            "127.0.0.1:1 war nicht erreichbar: No connection could be made because the target \
             machine actively refused it. (os error 10061)",
            "Es konnte keine Verbindung hergestellt werden, da der Zielcomputer die Verbindung \
             verweigerte. (os error 10061)",
        ] {
            let text = fehlerzeile(&anyhow::anyhow!(roh.to_string()));
            assert!(text.starts_with("Verbindung nicht möglich"), "{text}");
        }
    }
}
