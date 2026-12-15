// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Wohin `quiver-web` darf (ADR 0022 §3).
//!
//! Ein Agent nennt die Adresse, nicht der User. Deshalb gilt für **jedes**
//! Ziel und für **jeden** Sprung einer Weiterleitung:
//!
//! - nur `http` und `https`, kein Benutzerteil in der Adresse;
//! - der Name wird aufgelöst, und **jede** Adresse muss öffentlich sein –
//!   sonst käme ein Agent über das Gerät ins Firmennetz (`10.x`, `localhost`,
//!   der Router). Der Schalter „Interne Adressen erlauben“ hebt das auf;
//! - die aufgelöste Adresse wird für den Abruf festgehalten
//!   ([`Ziel::adressen`]), damit ein zweites Auflösen (DNS-Rebinding) nicht
//!   doch noch intern landet;
//! - Domains auf der Sperrliste (samt Unterdomains) sind tabu.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use url::{Host, Url};

use crate::fehler::Fehler;

/// Die Regeln aus dem Zugang.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Regeln {
    /// Private, lokale und Loopback-Adressen erlauben (Intranet).
    pub intern_erlauben: bool,
    /// Gesperrte Domains, klein geschrieben, ohne Punkt am Anfang.
    pub sperrliste: Vec<String>,
}

/// Ein geprüftes Ziel: die Adresse und wohin die Verbindung gehen darf.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ziel {
    pub url: Url,
    /// Leer bei einer IP in der Adresse; sonst die geprüften Adressen des Namens.
    pub adressen: Vec<SocketAddr>,
}

impl Regeln {
    /// Regeln aus den Feldwerten: Schalter und Sperrliste (Komma, Leerzeichen
    /// oder Zeilen; `*.` und ein führender Punkt werden ignoriert).
    pub fn neu(intern_erlauben: bool, sperrliste: &str) -> Regeln {
        let sperrliste = sperrliste
            .split(|zeichen: char| zeichen == ',' || zeichen == ';' || zeichen.is_whitespace())
            .map(|eintrag| {
                eintrag
                    .trim()
                    .trim_start_matches("*.")
                    .trim_start_matches('.')
                    .trim_end_matches('.')
                    .to_ascii_lowercase()
            })
            .filter(|eintrag| !eintrag.is_empty())
            .collect();
        Regeln {
            intern_erlauben,
            sperrliste,
        }
    }

    /// Die Adresse lesen und ohne Netz prüfen: Schema, Benutzerteil, Host,
    /// Sperrliste. Ein Fragment fällt weg, es geht nie an den Server.
    pub fn adresse(&self, roh: &str) -> Result<Url, Fehler> {
        let roh = roh.trim();
        let mut url = Url::parse(roh)
            .or_else(|fehler| match fehler {
                // „example.com/seite“ ohne Schema: wie ein Browser https annehmen.
                url::ParseError::RelativeUrlWithoutBase => Url::parse(&format!("https://{roh}")),
                sonst => Err(sonst),
            })
            .map_err(|_| Fehler::Adresse(format!("„{roh}“ is not a valid URL.")))?;
        if !matches!(url.scheme(), "http" | "https") {
            return Err(Fehler::Adresse(format!(
                "Only http and https are allowed, not „{}:“.",
                url.scheme()
            )));
        }
        if !url.username().is_empty() || url.password().is_some() {
            return Err(Fehler::Adresse(
                "Addresses with a user name or password are not allowed.".into(),
            ));
        }
        if url.host().is_none() {
            return Err(Fehler::Adresse(format!("„{roh}“ has no host.")));
        }
        url.set_fragment(None);
        if let Some(domain) = self.gesperrt(&url) {
            return Err(Fehler::Gesperrt(domain));
        }
        Ok(url)
    }

    /// Steht der Host (oder eine Oberdomain) auf der Sperrliste?
    pub fn gesperrt(&self, url: &Url) -> Option<String> {
        let host = url.host_str()?.trim_end_matches('.').to_ascii_lowercase();
        let host = host.trim_start_matches('[').trim_end_matches(']');
        self.sperrliste
            .iter()
            .find(|domain| host == domain.as_str() || host.ends_with(&format!(".{domain}")))
            .cloned()
    }

    /// Prüfen und auflösen: das Ziel, das [`crate::abruf`] verbinden darf.
    pub async fn ziel(&self, url: &Url) -> Result<Ziel, Fehler> {
        let url = self.adresse(url.as_str())?;
        let port = url.port_or_known_default().unwrap_or(443);
        let host = url.host().map(|host| host.to_owned());
        let adressen: Vec<SocketAddr> = match host {
            Some(Host::Ipv4(ip)) => {
                self.erlaubt(IpAddr::V4(ip), &url)?;
                return Ok(Ziel {
                    url,
                    adressen: Vec::new(),
                });
            }
            Some(Host::Ipv6(ip)) => {
                self.erlaubt(IpAddr::V6(ip), &url)?;
                return Ok(Ziel {
                    url,
                    adressen: Vec::new(),
                });
            }
            Some(Host::Domain(name)) => tokio::net::lookup_host((name.as_str(), port))
                .await
                .map_err(|_| Fehler::Aufloesen(name.clone()))?
                .collect(),
            None => return Err(Fehler::Adresse(format!("„{url}“ has no host."))),
        };
        if adressen.is_empty() {
            return Err(Fehler::Aufloesen(url.host_str().unwrap_or_default().into()));
        }
        for adresse in &adressen {
            self.erlaubt(adresse.ip(), &url)?;
        }
        Ok(Ziel { url, adressen })
    }

    fn erlaubt(&self, ip: IpAddr, url: &Url) -> Result<(), Fehler> {
        if self.intern_erlauben || oeffentlich(ip) {
            Ok(())
        } else {
            Err(Fehler::Intern {
                host: url.host_str().unwrap_or_default().to_string(),
                ip,
            })
        }
    }
}

/// Ist das eine Adresse im öffentlichen Internet?
///
/// Nein für Loopback, private Netze, Link-Local, CGNAT (`100.64/10`),
/// Dokumentations- und Testnetze, Multicast, Broadcast und „unspezifiziert“ –
/// auch dann, wenn eine IPv4-Adresse in IPv6 verpackt kommt.
pub fn oeffentlich(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4_oeffentlich(v4),
        IpAddr::V6(v6) => v6_oeffentlich(v6),
    }
}

fn v4_oeffentlich(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    !(ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_documentation()
        || ip.is_unspecified()
        || ip.is_multicast()
        || a == 0
        // CGNAT, auch NetBird und Tailscale
        || (a == 100 && (64..=127).contains(&b))
        // IETF-Protokollzuweisungen
        || (a == 192 && b == 0 && c == 0)
        // Benchmark-Netz
        || (a == 198 && (b == 18 || b == 19))
        // reserviert
        || a >= 240)
}

fn v6_oeffentlich(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return v4_oeffentlich(v4);
    }
    let teile = ip.segments();
    // NAT64 (64:ff9b::/96) trägt eine IPv4-Adresse in den letzten 32 Bit.
    if teile[0] == 0x64 && teile[1] == 0xff9b && teile[2..6] == [0, 0, 0, 0] {
        let [_, _, _, _, _, _, hoch, tief] = teile;
        let v4 = Ipv4Addr::new((hoch >> 8) as u8, hoch as u8, (tief >> 8) as u8, tief as u8);
        return v4_oeffentlich(v4);
    }
    !(ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        // Unique Local fc00::/7
        || (teile[0] & 0xfe00) == 0xfc00
        // Link-Local fe80::/10
        || (teile[0] & 0xffc0) == 0xfe80
        // Site-Local (veraltet) fec0::/10
        || (teile[0] & 0xffc0) == 0xfec0
        // Dokumentation 2001:db8::/32
        || (teile[0] == 0x2001 && teile[1] == 0x0db8)
        // IPv4-kompatibel (::a.b.c.d, veraltet)
        || teile[0..6] == [0, 0, 0, 0, 0, 0])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    #[test]
    fn interne_adressen_sind_nicht_oeffentlich() {
        for intern in [
            "127.0.0.1",
            "10.10.4.2",
            "172.16.0.1",
            "192.168.178.1",
            "169.254.169.254",
            "100.64.0.1",
            "100.127.255.255",
            "0.0.0.0",
            "0.1.2.3",
            "255.255.255.255",
            "224.0.0.1",
            "192.0.0.8",
            "198.18.0.1",
            "203.0.113.5",
            "240.0.0.1",
            "::1",
            "::",
            "fc00::1",
            "fd12:3456::1",
            "fe80::1",
            "fec0::1",
            "ff02::1",
            "2001:db8::1",
            "::ffff:127.0.0.1",
            "::ffff:10.0.0.1",
            "64:ff9b::a00:1",
            "::7f00:1",
        ] {
            assert!(!oeffentlich(ip(intern)), "{intern} gilt als öffentlich");
        }
    }

    #[test]
    fn oeffentliche_adressen_sind_erlaubt() {
        for aussen in [
            "1.1.1.1",
            "8.8.8.8",
            "100.63.255.255",
            "100.128.0.1",
            "172.32.0.1",
            "2606:4700:4700::1111",
            "::ffff:1.1.1.1",
            "64:ff9b::808:808",
        ] {
            assert!(oeffentlich(ip(aussen)), "{aussen} gilt als intern");
        }
    }

    #[test]
    fn adresse_nimmt_nur_http_und_https_ohne_benutzer() {
        let regeln = Regeln::default();
        assert!(regeln.adresse("https://example.com/a#teil").is_ok());
        assert_eq!(
            regeln
                .adresse("https://example.com/a#teil")
                .unwrap()
                .as_str(),
            "https://example.com/a"
        );
        assert_eq!(
            regeln.adresse("example.com/seite").unwrap().as_str(),
            "https://example.com/seite"
        );
        for falsch in [
            "file:///etc/passwd",
            "ftp://example.com",
            "javascript:alert(1)",
            "https://nutzer:geheim@example.com/",
            "https://",
            "",
        ] {
            assert!(regeln.adresse(falsch).is_err(), "{falsch} wurde angenommen");
        }
    }

    #[test]
    fn sperrliste_trifft_domain_und_unterdomains() {
        let regeln = Regeln::neu(false, " Bank.de, *.admin.example.com;.intern.de\nnichts ");
        assert_eq!(
            regeln.sperrliste,
            vec!["bank.de", "admin.example.com", "intern.de", "nichts"]
        );
        assert!(matches!(
            regeln.adresse("https://bank.de/konto"),
            Err(Fehler::Gesperrt(_))
        ));
        assert!(matches!(
            regeln.adresse("https://online.BANK.de./"),
            Err(Fehler::Gesperrt(_))
        ));
        assert!(regeln.adresse("https://meinebank.de/").is_ok());
        assert!(regeln.adresse("https://example.com/").is_ok());
    }

    #[tokio::test]
    async fn loopback_nur_mit_schalter() {
        let url = Url::parse("http://127.0.0.1:9/").unwrap();
        assert!(matches!(
            Regeln::default().ziel(&url).await,
            Err(Fehler::Intern { .. })
        ));
        assert!(Regeln::neu(true, "").ziel(&url).await.is_ok());

        let name = Url::parse("http://localhost:9/").unwrap();
        assert!(matches!(
            Regeln::default().ziel(&name).await,
            Err(Fehler::Intern { .. })
        ));
        let ziel = Regeln::neu(true, "").ziel(&name).await.unwrap();
        assert!(!ziel.adressen.is_empty());
    }
}
