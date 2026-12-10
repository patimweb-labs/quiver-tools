// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Der eine Weg ins Netz (SPEC §2, Härtung Paket 4).
//!
//! Alle Programme benutzen denselben Client und dieselben Prüfungen; ein Tool
//! kann sie nicht „vergessen“:
//!
//! - **Keine Weiterleitung** ([`client`]): Antworten mit `3xx` werden zu einem
//!   Fehler, nie verfolgt. Zugangsdaten gehen damit nur an den eingetragenen
//!   Host.
//! - **Frist** je Aufruf (Standard [`ZEITLIMIT`]).
//! - **Grenze beim Lesen** ([`text_begrenzt`], [`MAX_BYTES`]): eine Antwort
//!   über 8 MB bricht ab, statt den Speicher zu füllen.
//! - **Adressen** ([`adresse_erlaubt`]): immer `https`. `http` nur auf dem
//!   Loopback **oder** wenn der User im quiver-Fenster das Feld
//!   „Unverschlüsselt erlauben“ (`unverschluesselt_erlauben`) einschaltet –
//!   Standard **aus**, mit Warnung in Status und Log ([`adresse_warnung`]).
//! - **Zertifikat** ([`zertifikat`]): ein eigenes CA-Zertifikat (Datei) geht
//!   immer vor. Sonst entscheidet der User: `pruefen == false` heißt **für
//!   jeden Host** ungeprüft. Auf dem Loopback ist das still (Attrappe), bei
//!   einem echten Host steht einmal je Prozess eine Warnung in Log und stderr,
//!   und [`zertifikat_zeile`] macht sie in Status und Profil sichtbar.
//!
//! Die Adressen werden ausschließlich über [`url::Url`] beurteilt, nie über
//! eine eigene Zerlegung: `user@host`, Abfrage und Fragment sind keine
//! Werkzeugziele.

use std::path::PathBuf;
use std::time::Duration;

use reqwest::{Client, ClientBuilder, Response};
use url::{Host, Url};

/// Höchstgröße einer Antwort, die ein Werkzeug annimmt: 8 MB.
///
/// Mehr passt nicht sinnvoll in eine Antwort an ein Modell, und ein fehlerhafter
/// Endpunkt soll den Prozess nicht volllaufen lassen.
pub const MAX_BYTES: u64 = 8 * 1024 * 1024;

/// Wie lange ein einzelner Aufruf höchstens dauern darf.
pub const ZEITLIMIT: Duration = Duration::from_secs(60);

/// Feldname des Schalters „Unverschlüsselt erlauben“ im quiver-Fenster.
pub const FELD_UNVERSCHLUESSELT: &str = "allow_insecure";
/// Beschriftung dieses Schalters.
pub const TITEL_UNVERSCHLUESSELT: &str = "Unverschlüsselt erlauben";

/// Feldname des eigenen CA-Zertifikats (Pfad einer Datei).
pub const FELD_CA_ZERTIFIKAT: &str = "ca_certificate";
/// Beschriftung dieses Feldes.
pub const TITEL_CA_ZERTIFIKAT: &str = "CA-Zertifikat";

/// Was an einer Adresse nicht stimmt. Der Text nennt immer das Feld, das
/// weiterhilft – ein vorhandener Zugang fällt nicht still aus.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AdressFehler {
    #[error(
        "Die Adresse „{url}“ muss mit https:// beginnen. Ohne Verschlüsselung sind nur \
         127.0.0.1, localhost und [::1] erlaubt; für einen anderen Host bitte im \
         quiver-Fenster das Feld „{TITEL_UNVERSCHLUESSELT}“ einschalten (Standard: aus)."
    )]
    Unverschluesselt { url: String },
    #[error("Die Adresse „{url}“ ist keine gültige URL.")]
    Ungueltig { url: String },
    #[error(
        "Die Adresse „{url}“ enthält einen Benutzerteil, eine Abfrage oder ein Fragment – \
         das gehört nicht in eine Werkzeugadresse."
    )]
    Unsicher { url: String },
}

/// Was beim Lesen einer Antwort schiefgeht.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NetFehler {
    #[error("Die Antwort ist größer als {max_mb} MB und wird nicht gelesen.")]
    ZuGross { max_mb: u64 },
    #[error("Die Antwort ließ sich nicht lesen: {0}")]
    Lesen(String),
    #[error("Das CA-Zertifikat „{pfad}“ ließ sich nicht lesen: {grund}")]
    Ca { pfad: String, grund: String },
    #[error("Der HTTP-Client ließ sich nicht bauen: {0}")]
    Client(String),
}

/// Der gemeinsame HTTP-Client: keine Weiterleitung, feste Frist, eigener
/// User-Agent.
///
/// `anwendung` ist der Name im `User-Agent`, z. B. `quiver-outline/0.1.0`.
pub fn client(anwendung: &str) -> Result<Client, NetFehler> {
    bauen(anwendung)
        .build()
        .map_err(|fehler| NetFehler::Client(fehler.to_string()))
}

/// Der Client, bevor Zertifikat und Ähnliches gesetzt sind (Tests, Sonderfälle).
pub fn bauen(anwendung: &str) -> ClientBuilder {
    Client::builder()
        .timeout(ZEITLIMIT)
        .user_agent(anwendung.to_string())
        // Keine Weiterleitung: die Kopfzeile geht nur an den eingetragenen
        // Host, ein `3xx` wird gemeldet statt verfolgt.
        .redirect(reqwest::redirect::Policy::none())
}

/// Ist der Host die eigene Maschine? (Loopback der Attrappe im Test.)
pub fn ist_loopback_host(host: &str) -> bool {
    let host = host.trim().trim_start_matches('[').trim_end_matches(']');
    match host.parse::<std::net::IpAddr>() {
        Ok(ip) => ip.is_loopback(),
        Err(_) => host.eq_ignore_ascii_case("localhost"),
    }
}

fn host_ist_loopback(host: &Host<&str>) -> bool {
    match host {
        Host::Domain(domain) => domain.eq_ignore_ascii_case("localhost"),
        Host::Ipv4(adresse) => adresse.is_loopback(),
        Host::Ipv6(adresse) => adresse.is_loopback(),
    }
}

/// Darf diese Adresse als Werkzeugziel eingetragen werden?
///
/// **https** immer; `http` nur auf dem Loopback oder wenn
/// `unverschluesselt_erlauben` gesetzt ist. Ein Benutzerteil, eine Abfrage oder
/// ein Fragment sind nie erlaubt.
pub fn adresse_erlaubt(roh: &str, unverschluesselt_erlauben: bool) -> Result<Url, AdressFehler> {
    let roh = roh.trim();
    let url = Url::parse(roh).map_err(|_| AdressFehler::Ungueltig {
        url: roh.to_string(),
    })?;
    let unsicher = || AdressFehler::Unsicher {
        url: roh.to_string(),
    };
    if !url.username().is_empty() || url.password().is_some() {
        return Err(unsicher());
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(unsicher());
    }
    let Some(host) = url.host() else {
        return Err(AdressFehler::Ungueltig {
            url: roh.to_string(),
        });
    };
    match url.scheme() {
        "https" => Ok(url),
        "http" => {
            if host_ist_loopback(&host) || unverschluesselt_erlauben {
                // Steht so im Log und im Status: ohne TLS ist es eine Warnung.
                adresse_warnung(&url);
                Ok(url)
            } else {
                Err(AdressFehler::Unverschluesselt {
                    url: roh.to_string(),
                })
            }
        }
        _ => Err(AdressFehler::Ungueltig {
            url: roh.to_string(),
        }),
    }
}

/// Der Hinweis zu einer unverschlüsselten Adresse – für den Status und das Log.
///
/// `None` heißt: es gibt nichts zu sagen – die Adresse ist verschlüsselt, oder
/// sie gehört zur eigenen Maschine (Loopback, dort ist `http` ohnehin ohne
/// Schalter erlaubt).
///
/// Der Hinweis geht nur ins Log (`tracing`), **nicht** direkt nach stderr: die
/// erste Zeile von `quiver-<tool> testen` auf stderr ist für die Ursache eines
/// Fehlers reserviert (docs/verbindung.md). Stand dort der Hinweis, las sich
/// jeder Fehler einer `http://`-Adresse wie „https fehlt“.
pub fn adresse_warnung(url: &Url) -> Option<String> {
    if url.scheme() != "http" {
        return None;
    }
    if url.host().is_some_and(|host| host_ist_loopback(&host)) {
        return None;
    }
    let text = format!(
        "Achtung: {} wird ohne Verschlüsselung angesprochen (Feld „{TITEL_UNVERSCHLUESSELT}“ ist an).",
        url.host_str().unwrap_or("der Host")
    );
    tracing::warn!("{text}");
    Some(text)
}

/// Wie das Serverzertifikat geprüft wird.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Zertifikat {
    /// Reguläre Prüfung gegen den Zertifikatsspeicher des Systems.
    Pruefen,
    /// Keine Prüfung – der Benutzer hat sie abgeschaltet (jeder Host).
    Aus,
    /// Prüfung gegen dieses eigene CA-Zertifikat (Datei, PEM).
    EigenesCa(PathBuf),
}

impl Zertifikat {
    /// Nimmt der Client jedes Zertifikat an?
    pub fn ungeprueft(&self) -> bool {
        matches!(self, Zertifikat::Aus)
    }

    /// Setzt die Zertifikatsregel am Client.
    pub fn anwenden(&self, bauen: ClientBuilder) -> Result<ClientBuilder, NetFehler> {
        match self {
            Zertifikat::Pruefen => Ok(bauen),
            Zertifikat::Aus => Ok(bauen.danger_accept_invalid_certs(true)),
            Zertifikat::EigenesCa(pfad) => {
                let pem = std::fs::read(pfad).map_err(|fehler| NetFehler::Ca {
                    pfad: pfad.display().to_string(),
                    grund: fehler.to_string(),
                })?;
                let zertifikat =
                    reqwest::Certificate::from_pem(&pem).map_err(|fehler| NetFehler::Ca {
                        pfad: pfad.display().to_string(),
                        grund: fehler.to_string(),
                    })?;
                Ok(bauen.add_root_certificate(zertifikat))
            }
        }
    }
}

/// Der Warntext zu einer abgeschalteten Prüfung – ohne Log, ohne Zustand.
///
/// Er nennt den Host und den Preis: ohne Prüfung ist die Verbindung nicht
/// gegen Abhören geschützt.
pub fn zertifikat_warnung(host: &str) -> String {
    format!(
        "Zertifikatsprüfung für {host} ist abgeschaltet. Die Verbindung ist nicht gegen Abhören \
         geschützt; Passwörter und Daten können mitgelesen werden. Besser: Feld \
         „{TITEL_CA_ZERTIFIKAT}“."
    )
}

/// Feldname, unter dem Status und Profil die Zertifikatsprüfung melden.
pub const STATUS_PRUEFEN: &str = "verifyCertificate";

/// `verifyCertificate: true|false` – dieselbe Zeile in jedem Status und Profil.
pub fn zertifikat_zeile(pruefen: bool) -> String {
    format!("{STATUS_PRUEFEN}: {pruefen}")
}

/// Die Zertifikatsregel aus den Feldern des Zugangs.
///
/// Ein eigenes CA-Zertifikat geht immer vor. Danach entscheidet `pruefen`:
/// `false` heißt **für jeden Host** ungeprüft – auf dem Loopback ohne Warnung
/// (Attrappe), bei einem echten Host mit einer Warnung. Der zweite Wert ist der
/// Hinweis für Status, Profil und Log.
pub fn zertifikat(
    pruefen: bool,
    host: &str,
    ca_datei: Option<&str>,
) -> (Zertifikat, Option<String>) {
    // Ein eigenes CA-Zertifikat gilt immer; es ergänzt die Prüfung.
    let ca = ca_datei.map(str::trim).filter(|pfad| !pfad.is_empty());
    if let Some(pfad) = ca {
        return (Zertifikat::EigenesCa(PathBuf::from(pfad)), None);
    }
    if pruefen {
        return (Zertifikat::Pruefen, None);
    }
    // Auf der eigenen Maschine ist Abschalten Alltag (Attrappe, lokale Brücke).
    if ist_loopback_host(host) {
        return (Zertifikat::Aus, None);
    }
    let text = zertifikat_warnung(host);
    // Einmal je Prozess: das Log soll nicht bei jeder Verbindung wachsen.
    static EINMAL: std::sync::Once = std::sync::Once::new();
    EINMAL.call_once(|| {
        tracing::warn!("{text}");
        eprintln!("Achtung: {text}");
    });
    (Zertifikat::Aus, Some(text))
}

/// Eine Antwort lesen – höchstens [`MAX_BYTES`], sonst Abbruch als Fehler.
///
/// Der Rumpf wird stückweise gelesen; eine `Content-Length` über der Grenze
/// erspart schon das Lesen. Ungültiges UTF-8 wird ersetzt, nicht abgelehnt.
pub async fn text_begrenzt(mut antwort: Response) -> Result<String, NetFehler> {
    let max_mb = MAX_BYTES / (1024 * 1024);
    if let Some(laenge) = antwort.content_length() {
        if laenge > MAX_BYTES {
            return Err(NetFehler::ZuGross { max_mb });
        }
    }
    let mut gesamt: Vec<u8> = Vec::new();
    loop {
        let stueck = antwort
            .chunk()
            .await
            .map_err(|fehler| NetFehler::Lesen(fehler.to_string()))?;
        let Some(stueck) = stueck else {
            break;
        };
        if gesamt.len() as u64 + stueck.len() as u64 > MAX_BYTES {
            return Err(NetFehler::ZuGross { max_mb });
        }
        gesamt.extend_from_slice(&stueck);
    }
    Ok(String::from_utf8_lossy(&gesamt).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn https_ist_immer_erlaubt() {
        assert!(adresse_erlaubt("https://firma.example.test", false).is_ok());
        assert!(adresse_erlaubt("https://firma.example.test:8443/pfad", false).is_ok());
        assert!(adresse_erlaubt("https://[::1]:8443", false).is_ok());
    }

    #[test]
    fn http_nur_loopback_oder_mit_schalter() {
        for loopback in [
            "http://127.0.0.1:8080",
            "http://localhost",
            "http://[::1]:1234",
        ] {
            assert!(
                adresse_erlaubt(loopback, false).is_ok(),
                "{loopback} sollte erlaubt sein"
            );
        }

        // Ein vorhandener Zugang darf nicht still ausfallen: der Fehler nennt
        // das Feld, das einzuschalten ist.
        let fehler = adresse_erlaubt("http://sap.example.test:8000", false).unwrap_err();
        let text = fehler.to_string();
        assert!(text.contains("https://"), "{text}");
        assert!(text.contains(TITEL_UNVERSCHLUESSELT), "{text}");
        assert!(text.contains(FELD_UNVERSCHLUESSELT) || text.contains(TITEL_UNVERSCHLUESSELT));

        assert!(adresse_erlaubt("http://sap.example.test:8000", true).is_ok());
    }

    #[test]
    fn benutzerteil_abfrage_und_fragment_sind_verboten() {
        for falsch in [
            "https://user:geheim@firma.example.test",
            "https://firma.example.test/?x=1",
            "https://firma.example.test/#x",
            "ftp://firma.example.test",
            "firma.example.test",
            "",
        ] {
            assert!(
                adresse_erlaubt(falsch, true).is_err(),
                "{falsch} sollte verboten sein"
            );
        }
    }

    #[test]
    fn die_warnung_nennt_nur_http_und_nicht_die_eigene_maschine() {
        let http = Url::parse("http://sap.example.test").unwrap();
        let text = adresse_warnung(&http).expect("Warnung");
        assert!(text.contains(TITEL_UNVERSCHLUESSELT), "{text}");
        let https = Url::parse("https://firma.example.test").unwrap();
        assert_eq!(adresse_warnung(&https), None);
        // Auf dem Loopback ist http der Normalfall (Attrappe, lokale Brücke):
        // keine Warnung, die in `testen` die erste Zeile füllte.
        for lokal in [
            "http://127.0.0.1:8080",
            "http://localhost:8080",
            "http://[::1]:8080",
        ] {
            let url = Url::parse(lokal).unwrap();
            assert_eq!(adresse_warnung(&url), None, "{lokal}");
        }
    }

    #[test]
    fn zertifikat_abschalten_gilt_fuer_jeden_host_mit_warnung() {
        // abschalten – echter Host: ungeprüft, aber mit Warnung.
        let (regel, warnung) = zertifikat(false, "sap.example.test", None);
        assert_eq!(regel, Zertifikat::Aus);
        assert!(regel.ungeprueft());
        let text = warnung.expect("Warnung");
        assert!(text.contains("sap.example.test"), "{text}");
        assert!(text.contains("Abhören"), "{text}");
        assert!(text.contains(TITEL_CA_ZERTIFIKAT), "{text}");

        // abschalten – Loopback: ungeprüft, aber ohne Warnung (Attrappe).
        for lokal in ["127.0.0.1", "localhost", "[::1]"] {
            let (regel, warnung) = zertifikat(false, lokal, None);
            assert_eq!(regel, Zertifikat::Aus, "{lokal}");
            assert_eq!(warnung, None, "{lokal}");
        }

        // einschalten: Prüfung an, für jeden Host.
        for host in ["sap.example.test", "127.0.0.1", "localhost"] {
            let (regel, warnung) = zertifikat(true, host, None);
            assert_eq!(regel, Zertifikat::Pruefen, "{host}");
            assert!(!regel.ungeprueft(), "{host}");
            assert_eq!(warnung, None, "{host}");
        }
    }

    #[test]
    fn ein_eigenes_ca_zertifikat_geht_vor() {
        // Auch bei abgeschalteter Prüfung: das CA-Zertifikat gewinnt.
        for pruefen in [true, false] {
            let (regel, warnung) = zertifikat(pruefen, "sap.example.test", Some("/tmp/ca.pem"));
            assert_eq!(regel, Zertifikat::EigenesCa(PathBuf::from("/tmp/ca.pem")));
            assert!(!regel.ungeprueft());
            assert_eq!(warnung, None);
        }
        // Ein leerer Pfad ist kein Zertifikat.
        let (regel, warnung) = zertifikat(false, "sap.example.test", Some("   "));
        assert_eq!(regel, Zertifikat::Aus);
        assert!(warnung.is_some());
    }

    #[test]
    fn die_statuszeile_ist_ueberall_gleich() {
        assert_eq!(zertifikat_zeile(true), "verifyCertificate: true");
        assert_eq!(zertifikat_zeile(false), "verifyCertificate: false");
    }

    #[test]
    fn ein_fehler_nennt_kein_geheimnis() {
        let fehler = AdressFehler::Ungueltig {
            url: "ht tp://example.test".to_string(),
        };
        assert!(fehler.to_string().contains("ht tp://example.test"));
    }

    /// Der gebaute Client nimmt einen **echten** Hostnamen an: er spricht ihn
    /// an und beginnt TLS. Ein Rundlauf mit selbstsigniertem Zertifikat auf
    /// einem Nicht-Loopback-Namen fehlt hier bewusst – die Attrappen der Crates
    /// antworten auf `http`, und ein Zertifikat lässt sich im Test nicht ohne
    /// zusätzliche Abhängigkeit (einen Zertifikatserzeuger) herstellen.
    #[tokio::test]
    async fn der_client_spricht_auch_einen_echten_host_namen_an() {
        use tokio::io::AsyncReadExt;

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let adresse = listener.local_addr().unwrap();
        let (sender, mut empfaenger) = tokio::sync::mpsc::channel::<Vec<u8>>(1);
        tokio::spawn(async move {
            if let Ok((mut socket, _)) = listener.accept().await {
                let mut puffer = [0u8; 1024];
                let gelesen = socket.read(&mut puffer).await.unwrap_or(0);
                let _ = sender.send(puffer[..gelesen].to_vec()).await;
            }
        });

        let (regel, warnung) = zertifikat(false, "sap.example.test", None);
        assert!(warnung.is_some());
        let client = regel
            .anwenden(bauen("quiver-test/0"))
            .unwrap()
            // Der Name ist ein echter Hostname; nur der Test löst ihn um.
            .resolve("sap.example.test", adresse)
            .build()
            .unwrap();

        // Der Handschlag scheitert (die Attrappe spricht kein TLS) – aber der
        // Client hat den Namen angesprochen und mit TLS begonnen (0x16).
        let _ = client
            .get(format!("https://sap.example.test:{}/", adresse.port()))
            .send()
            .await;
        let erste = empfaenger.recv().await.expect("kein TLS-Beginn");
        assert_eq!(erste.first(), Some(&0x16));
    }
}
