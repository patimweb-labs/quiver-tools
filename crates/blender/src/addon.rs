// SPDX-License-Identifier: GPL-3.0-or-later
//
// Portierung von Blender Lab `blender_mcp` (Blender Authors), GPL-3.0-or-later.

//! Das Protokoll zum Blender-Add-on, wie in der Vorlage
//! (`tools_helpers/connection.py`).
//!
//! Eine Verbindung, **eine** Anfrage, eine Antwort:
//!
//! ```text
//! → {"type": "execute", "code": "<python>", "strict_json": true}<NUL>
//! ← {"status": "ok", "result": {...}}<NUL>
//! ```
//!
//! Das Null-Byte ist die Grenze, nicht die Länge im Kopf: das Add-on schreibt
//! die Antwort in Stücken, und ein Screenshot als Base64 sprengt jeden
//! Sendepuffer. Gelesen wird bis zum ersten Null-Byte, aber nie mehr als
//! [`MAX_ANTWORT_BYTES`] – die Vorlage hatte keine Grenze, hier ist eine.
//!
//! Die Meldungen sind englisch und lauten wie im Original: ein Agent, der
//! vorher mit `blender-mcp` gearbeitet hat, bekommt denselben Satz.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use serde_json::{Map, Value};

use crate::fehler::{AddonFehler, FormFehler};
use quiver_tools_kern::Profil;

/// Adresse aus der Vorlage.
pub const STANDARD_HOST: &str = "localhost";
/// Port aus der Vorlage.
pub const STANDARD_PORT: u16 = 9876;
/// Frist für Verbindung und Antwort (Vorlage: `_TIMEOUT = 300.0`).
pub const FRIST: Duration = Duration::from_secs(300);
/// Frist für eine Frage, die schnell beantwortet sein muss (`blender_status`,
/// `testen`). Ein fremder, nicht erreichbarer Host darf die Statusabfrage nicht
/// fünf Minuten aufhalten.
pub const KURZE_FRIST: Duration = Duration::from_secs(3);
/// Empfangspuffer (Vorlage: `_RECV_BUFFER_SIZE = 65536`).
const EMPFANGSPUFFER: usize = 65536;
/// Obergrenze einer Antwort.
///
/// Ein Screenshot in voller Auflösung liegt als Base64 bei rund 1–2 MB; 64 MiB
/// sind zwei Größenordnungen darüber und fangen einen entlaufenen Strom.
pub const MAX_ANTWORT_BYTES: usize = 64 * 1024 * 1024;

/// Wohin gesprochen wird.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ziel {
    pub host: String,
    pub port: u16,
}

impl Default for Ziel {
    fn default() -> Self {
        Ziel {
            host: STANDARD_HOST.to_string(),
            port: STANDARD_PORT,
        }
    }
}

impl Ziel {
    /// Aus dem Zugang: `mcp_host` und `mcp_port`, sonst die Standardwerte.
    pub fn aus_profil(profil: &Profil) -> Self {
        let host = profil
            .werte
            .get("mcp_host")
            .map(|wert| wert.trim())
            .filter(|wert| !wert.is_empty())
            .unwrap_or(STANDARD_HOST)
            .to_string();
        let port = profil
            .werte
            .get("mcp_port")
            .and_then(|wert| wert.trim().parse::<u16>().ok())
            .unwrap_or(STANDARD_PORT);
        Ziel { host, port }
    }

    /// „localhost:9876“
    pub fn als_text(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }

    /// Ist das der eigene Rechner? Nur dann ist die fehlende Anmeldung des
    /// Add-ons unbedenklich (ADR 0015).
    pub fn ist_loopback(&self) -> bool {
        let host = self.host.trim();
        if host.eq_ignore_ascii_case("localhost")
            || host.eq_ignore_ascii_case("localhost.localdomain")
        {
            return true;
        }
        match host.parse::<std::net::IpAddr>() {
            Ok(std::net::IpAddr::V4(ip)) => ip.is_loopback(),
            Ok(std::net::IpAddr::V6(ip)) => ip.is_loopback(),
            Err(_) => host.to_ascii_lowercase().ends_with(".localhost"),
        }
    }
}

/// Eine Antwort des Add-ons.
#[derive(Debug, Clone, PartialEq)]
pub struct Antwort(pub Map<String, Value>);

impl Antwort {
    /// `status` aus der Antwort.
    pub fn status(&self) -> Option<&str> {
        self.0.get("status").and_then(Value::as_str)
    }

    /// Steht `"ok"` darin?
    pub fn ist_ok(&self) -> bool {
        self.status() == Some("ok")
    }

    /// Die Meldung eines Fehlers, wie das Add-on sie geschickt hat.
    pub fn meldung(&self) -> Option<&str> {
        self.0.get("message").and_then(Value::as_str)
    }

    /// Meldung oder ein neutraler Ersatz (Vorlage: „Unknown error“).
    pub fn meldung_oder_standard(&self) -> String {
        self.meldung()
            .map(str::to_string)
            .unwrap_or_else(|| "Unknown error".to_string())
    }

    /// `result` als Objekt.
    pub fn ergebnis(&self) -> Result<&Map<String, Value>, FormFehler> {
        match self.0.get("result") {
            Some(Value::Object(objekt)) => Ok(objekt),
            Some(anderes) => Err(FormFehler::KeinObjekt(anderes.to_string())),
            None => Err(FormFehler::Feld("result")),
        }
    }

    /// Die ganze Antwort als JSON-Wert.
    pub fn als_wert(&self) -> Value {
        Value::Object(self.0.clone())
    }

    /// Fehler des Add-ons als [`crate::fehler::Fehler::Blender`].
    pub fn pruefe_ok(&self) -> Result<(), crate::fehler::Fehler> {
        if self.ist_ok() {
            Ok(())
        } else {
            Err(crate::fehler::Fehler::Blender(self.meldung_oder_standard()))
        }
    }
}

/// Python-Code im verbundenen Blender ausführen.
///
/// `strict_json` ist `true` für Code, den dieses Programm selbst schreibt, und
/// `false` nur für `execute_blender_code`: dort darf ein Agent ein
/// Blender-Objekt in `result` legen, und das Add-on schreibt es dann mit
/// `repr` hin, statt die Anfrage scheitern zu lassen.
pub fn senden(ziel: &Ziel, code: &str, strict_json: bool) -> Result<Antwort, AddonFehler> {
    senden_mit(ziel, code, strict_json, FRIST)
}

/// Wie [`senden`], aber mit eigener Frist (Tests und Sonderfälle).
pub fn senden_mit(
    ziel: &Ziel,
    code: &str,
    strict_json: bool,
    frist: Duration,
) -> Result<Antwort, AddonFehler> {
    let anfrage = serde_json::json!({
        "type": "execute",
        "code": code,
        "strict_json": strict_json,
    });

    let mut strom = verbinden(ziel, frist)?;
    let _ = strom.set_write_timeout(Some(frist));
    let mut bytes = anfrage.to_string().into_bytes();
    bytes.push(0);
    strom
        .write_all(&bytes)
        .map_err(|fehler| AddonFehler::socket(&ziel.host, ziel.port, fehler.to_string()))?;

    let roh = lesen(&mut strom, ziel, MAX_ANTWORT_BYTES)?;
    if roh.is_empty() {
        return Err(AddonFehler::Leer);
    }

    match serde_json::from_slice::<Value>(&roh) {
        Ok(Value::Object(objekt)) => Ok(Antwort(objekt)),
        Ok(anderes) => Err(AddonFehler::kaputt(
            &ziel.host,
            ziel.port,
            format!("expected a JSON object, got {anderes}"),
        )),
        Err(fehler) => Err(AddonFehler::kaputt(
            &ziel.host,
            ziel.port,
            fehler.to_string(),
        )),
    }
}

/// Verbinden mit Frist; die Fehlerarten werden zu den Meldungen der Vorlage.
fn verbinden(ziel: &Ziel, frist: Duration) -> Result<TcpStream, AddonFehler> {
    let adressen: Vec<std::net::SocketAddr> = (ziel.host.as_str(), ziel.port)
        .to_socket_addrs()
        .map_err(|fehler| AddonFehler::socket(&ziel.host, ziel.port, fehler.to_string()))?
        .collect();
    let mut letzter: Option<std::io::Error> = None;
    for adresse in adressen {
        match TcpStream::connect_timeout(&adresse, frist) {
            Ok(strom) => {
                let _ = strom.set_read_timeout(Some(frist));
                let _ = strom.set_write_timeout(Some(frist));
                let _ = strom.set_nodelay(true);
                return Ok(strom);
            }
            Err(fehler) => letzter = Some(fehler),
        }
    }
    Err(match letzter {
        Some(fehler) => einordnen(&fehler, ziel),
        None => AddonFehler::nicht_erreichbar(&ziel.host, ziel.port),
    })
}

/// Ein Verbindungsfehler als Meldung der Vorlage.
fn einordnen(fehler: &std::io::Error, ziel: &Ziel) -> AddonFehler {
    match fehler.kind() {
        std::io::ErrorKind::ConnectionRefused
        | std::io::ErrorKind::AddrNotAvailable
        | std::io::ErrorKind::NotFound => AddonFehler::nicht_erreichbar(&ziel.host, ziel.port),
        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => {
            AddonFehler::zeitlimit(&ziel.host, ziel.port)
        }
        _ => AddonFehler::socket(&ziel.host, ziel.port, fehler.to_string()),
    }
}

/// Lesen bis zum Null-Byte, höchstens *max* Bytes.
fn lesen(strom: &mut TcpStream, ziel: &Ziel, max: usize) -> Result<Vec<u8>, AddonFehler> {
    let mut puffer = vec![0u8; EMPFANGSPUFFER];
    let mut gesampt: Vec<u8> = Vec::new();
    loop {
        let gelesen = match strom.read(&mut puffer) {
            Ok(0) => break,
            Ok(gelesen) => gelesen,
            Err(fehler)
                if fehler.kind() == std::io::ErrorKind::TimedOut
                    || fehler.kind() == std::io::ErrorKind::WouldBlock =>
            {
                return Err(AddonFehler::zeitlimit(&ziel.host, ziel.port))
            }
            Err(fehler)
                if fehler.kind() == std::io::ErrorKind::ConnectionReset
                    || fehler.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                break
            }
            Err(fehler) => {
                return Err(AddonFehler::socket(
                    &ziel.host,
                    ziel.port,
                    fehler.to_string(),
                ))
            }
        };
        gesampt.extend_from_slice(&puffer[..gelesen]);
        if gesampt.contains(&0) {
            break;
        }
        if gesampt.len() > max {
            return Err(AddonFehler::ZuGross { max });
        }
    }
    // Alles nach dem ersten Null-Byte gehört nicht mehr zur Antwort.
    let ende = gesampt
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(gesampt.len());
    gesampt.truncate(ende);
    Ok(gesampt)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn die_standardwerte_sind_die_der_vorlage() {
        assert_eq!(STANDARD_HOST, "localhost");
        assert_eq!(STANDARD_PORT, 9876);
        assert_eq!(FRIST, Duration::from_secs(300));
        assert_eq!(Ziel::default(), Ziel::aus_profil(&Profil::leer()));
    }

    #[test]
    fn host_und_port_kommen_aus_dem_profil() {
        let mut profil = Profil::leer();
        profil.werte.insert("mcp_host".into(), " 127.0.0.1 ".into());
        profil.werte.insert("mcp_port".into(), "1234".into());
        assert_eq!(
            Ziel::aus_profil(&profil),
            Ziel {
                host: "127.0.0.1".into(),
                port: 1234
            }
        );
    }

    #[test]
    fn ein_kaputter_port_faellt_auf_den_standard_zurueck() {
        let mut profil = Profil::leer();
        profil.werte.insert("mcp_port".into(), "kein-port".into());
        assert_eq!(Ziel::aus_profil(&profil).port, STANDARD_PORT);
        profil.werte.insert("mcp_port".into(), "70000".into());
        assert_eq!(Ziel::aus_profil(&profil).port, STANDARD_PORT);
    }

    /// Nur der eigene Rechner gilt als unbedenklich: das Add-on hat keine
    /// Anmeldung (ADR 0015).
    #[test]
    fn loopback_wird_erkannt() {
        for host in [
            "localhost",
            "LOCALHOST",
            "127.0.0.1",
            "127.5.6.7",
            "::1",
            "rechner.localhost",
        ] {
            let ziel = Ziel {
                host: host.to_string(),
                port: 9876,
            };
            assert!(ziel.ist_loopback(), "{host} sollte loopback sein");
        }
        for host in ["10.0.0.5", "192.168.1.2", "blender.example.test", "0.0.0.0"] {
            let ziel = Ziel {
                host: host.to_string(),
                port: 9876,
            };
            assert!(!ziel.ist_loopback(), "{host} darf nicht loopback sein");
        }
    }

    #[test]
    fn die_antwort_wird_an_ihren_feldern_gelesen() {
        let antwort = Antwort(
            serde_json::from_value::<Map<String, Value>>(serde_json::json!({
                "status": "error",
                "message": "boom",
            }))
            .unwrap(),
        );
        assert!(!antwort.ist_ok());
        assert_eq!(antwort.meldung(), Some("boom"));
        assert_eq!(antwort.meldung_oder_standard(), "boom");
        assert_eq!(antwort.ergebnis(), Err(FormFehler::Feld("result")));

        let ohne = Antwort(Map::new());
        assert_eq!(ohne.meldung_oder_standard(), "Unknown error");
        assert_eq!(ohne.status(), None);
    }
}
