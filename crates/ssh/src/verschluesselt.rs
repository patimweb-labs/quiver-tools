// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Private Schlüssel verschlüsselt ablegen.
//!
//! Mit dem Vertrag „Schlüssel vom Client“ liegt der private Schlüssel nicht im
//! Klartext auf der Platte, sondern als Hülle
//! `{"version":1,"nonce":…,"daten":…}` – die OpenSSH-Zeile, verschlüsselt mit
//! XChaCha20-Poly1305 und dem Schlüssel, den der Client für dieses Tool
//! ableitet. Der öffentliche Teil (`.pub`) und `known_hosts` bleiben offen: sie
//! sind keine Geheimnisse, und `known_hosts` muss auch ohne Schlüssel lesbar
//! bleiben.
//!
//! Ohne Vertrag (Tool allein gestartet) bleibt alles wie bisher: der Schlüssel
//! liegt im Klartext im Datenordner, geschützt nur durch die Dateirechte.

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{Key, XChaCha20Poly1305, XNonce};
use quiver_tools_kern::schluessel::{Schluessel, Vertrag};
use rand::RngExt as _;

/// So beginnt eine verschlüsselte Hülle (zum Erkennen ohne Schlüssel).
pub const KENNUNG: &str = "{\"version\":1,\"nonce\":";

/// Was beim Ver- oder Entschlüsseln schiefgeht. Enthält nie Schlüsselmaterial.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum KryptoFehler {
    #[error(
        "Der private Schlüssel liegt verschlüsselt und lässt sich ohne den Schlüssel vom \
         quiver-Client nicht lesen – bitte das Werkzeug über das quiver-Fenster starten."
    )]
    OhneSchluessel,
    #[error("Der Schlüssel vom quiver-Client ist nicht nutzbar: {0}")]
    Schluessel(String),
    #[error(
        "Der private Schlüssel lässt sich mit dem Schlüssel vom quiver-Client nicht \
         entschlüsseln (falscher Schlüssel oder beschädigte Datei)."
    )]
    FalscherSchluessel,
    #[error("Der private Schlüssel lässt sich nicht verschlüsseln: {0}")]
    Verpacken(String),
}

/// Wie private Schlüssel in diesem Datenordner liegen.
#[derive(Debug, Clone)]
pub enum Schutz {
    /// Wie bisher: Klartext, nur durch die Dateirechte geschützt.
    Offen,
    /// Verschlüsselt mit dem Schlüssel vom Client.
    Verschluesselt(Schluessel),
    /// Der Client hat einen Schlüssel angekündigt, er war aber nicht lesbar.
    Unlesbar(String),
}

impl Schutz {
    /// Der Schutz aus dem Vertrag (Umgebung).
    pub fn aus_auftrag() -> Schutz {
        match quiver_tools_kern::schluessel::auftrag() {
            Vertrag::Gesetzt { schluessel, .. } => Schutz::Verschluesselt(schluessel),
            Vertrag::Ungueltig { grund, .. } => Schutz::Unlesbar(grund.start_text()),
            Vertrag::NichtGesetzt => Schutz::Offen,
        }
    }

    /// Liegt der private Schlüssel verschlüsselt?
    pub fn ist_verschluesselt(&self) -> bool {
        matches!(self, Schutz::Verschluesselt(_))
    }

    /// Die Dateiendung des privaten Schlüssels (`""` oder `".enc"`).
    pub fn endung(&self) -> &'static str {
        if self.ist_verschluesselt() {
            ".enc"
        } else {
            ""
        }
    }

    /// Ablegen: Klartext (ohne Vertrag) oder verschlüsselte Hülle.
    pub fn verpacken(&self, klar: &str) -> Result<String, KryptoFehler> {
        match self {
            Schutz::Offen => Ok(klar.to_string()),
            Schutz::Unlesbar(grund) => Err(KryptoFehler::Schluessel(grund.clone())),
            Schutz::Verschluesselt(schluessel) => {
                let mut nonce = [0u8; 24];
                rand::rng().fill(&mut nonce);
                let daten = XChaCha20Poly1305::new(Key::from_slice(schluessel.bytes()))
                    .encrypt(XNonce::from_slice(&nonce), klar.as_bytes())
                    .map_err(|_| {
                        KryptoFehler::Verpacken("Verschlüsseln fehlgeschlagen".to_string())
                    })?;
                let huelle = Huelle {
                    version: 1,
                    nonce: B64.encode(nonce),
                    daten: B64.encode(daten),
                };
                serde_json::to_string(&huelle)
                    .map_err(|fehler| KryptoFehler::Verpacken(fehler.to_string()))
            }
        }
    }

    /// Lesen: Klartext bleibt Klartext, eine Hülle wird entschlüsselt.
    ///
    /// Das Erkennen geschieht an der Datei, nicht am Modus: ein alter
    /// Klartext-Schlüssel lässt sich auch dann noch lesen, wenn der Vertrag
    /// inzwischen gilt (und wird beim nächsten Schreiben verschlüsselt).
    pub fn auspacken(&self, roh: &str) -> Result<String, KryptoFehler> {
        if !ist_verpackt(roh) {
            return Ok(roh.to_string());
        }
        match self {
            Schutz::Verschluesselt(schluessel) => {
                let huelle: Huelle =
                    serde_json::from_str(roh).map_err(|_| KryptoFehler::FalscherSchluessel)?;
                let nonce = B64
                    .decode(&huelle.nonce)
                    .ok()
                    .filter(|nonce| nonce.len() == 24)
                    .ok_or(KryptoFehler::FalscherSchluessel)?;
                let daten = B64
                    .decode(&huelle.daten)
                    .map_err(|_| KryptoFehler::FalscherSchluessel)?;
                let klar = XChaCha20Poly1305::new(Key::from_slice(schluessel.bytes()))
                    .decrypt(XNonce::from_slice(&nonce), daten.as_ref())
                    .map_err(|_| KryptoFehler::FalscherSchluessel)?;
                String::from_utf8(klar).map_err(|_| KryptoFehler::FalscherSchluessel)
            }
            Schutz::Unlesbar(grund) => Err(KryptoFehler::Schluessel(grund.clone())),
            Schutz::Offen => Err(KryptoFehler::OhneSchluessel),
        }
    }
}

/// Ist der Text eine verschlüsselte Hülle?
pub fn ist_verpackt(text: &str) -> bool {
    text.trim_start().starts_with(KENNUNG)
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Huelle {
    version: u32,
    nonce: String,
    daten: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    const KLAR: &str =
        "-----BEGIN OPENSSH PRIVATE KEY-----\nabc\n-----END OPENSSH PRIVATE KEY-----\n";

    fn schluessel() -> Schluessel {
        Schluessel::aus_hex(&"11".repeat(32)).unwrap()
    }

    #[test]
    fn ohne_vertrag_bleibt_der_schluessel_klartext() {
        let schutz = Schutz::Offen;
        assert!(!schutz.ist_verschluesselt());
        assert_eq!(schutz.endung(), "");
        assert_eq!(schutz.verpacken(KLAR).unwrap(), KLAR);
        assert_eq!(schutz.auspacken(KLAR).unwrap(), KLAR);
    }

    #[test]
    fn mit_vertrag_ist_der_schluessel_verschluesselt_und_wieder_lesbar() {
        let schutz = Schutz::Verschluesselt(schluessel());
        assert!(schutz.ist_verschluesselt());
        assert_eq!(schutz.endung(), ".enc");
        let huelle = schutz.verpacken(KLAR).unwrap();
        assert!(ist_verpackt(&huelle));
        assert!(!huelle.contains("PRIVATE KEY"), "Klartext in der Hülle");
        assert!(!huelle.contains("BEGIN"), "Klartext in der Hülle");
        assert_eq!(schutz.auspacken(&huelle).unwrap(), KLAR);
    }

    #[test]
    fn ein_fremder_schluessel_kommt_nicht_durch() {
        let huelle = Schutz::Verschluesselt(schluessel())
            .verpacken(KLAR)
            .unwrap();
        let fremd = Schutz::Verschluesselt(Schluessel::aus_hex(&"22".repeat(32)).unwrap());
        assert_eq!(
            fremd.auspacken(&huelle).unwrap_err(),
            KryptoFehler::FalscherSchluessel
        );
    }

    #[test]
    fn eine_verschluesselte_datei_ohne_schluessel_meldet_sich() {
        let huelle = Schutz::Verschluesselt(schluessel())
            .verpacken(KLAR)
            .unwrap();
        assert_eq!(
            Schutz::Offen.auspacken(&huelle).unwrap_err(),
            KryptoFehler::OhneSchluessel
        );
        let unlesbar = Schutz::Unlesbar("Der Schlüssel fehlt.".to_string());
        assert!(matches!(
            unlesbar.auspacken(&huelle),
            Err(KryptoFehler::Schluessel(_))
        ));
        assert!(unlesbar.verpacken(KLAR).is_err());
    }
}
