// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Die Brücke zwischen dem MCP-Prozess und dem Native Host (ADR 0021 §3).
//!
//! Der Browser startet `quiver-browser` als Native Host; der lauscht an einem
//! lokalen Socket (Unix-Socket unter Linux/macOS, Named Pipe unter Windows)
//! und legt daneben `bruecke.json` mit Socket-Namen und einem Zufalls-Token
//! ab – Ordner 0700, Datei 0600 bzw. eine DACL nur für den Benutzer. Der
//! MCP-Prozess liest die Datei, verbindet sich und meldet sich mit dem Token.
//!
//! Auf dem Socket stehen JSON-Zeilen:
//!
//! ```text
//! → {"hallo":"<token>"}                 ← {"ok":{"version":"0.13.0"}}
//! → {"id":1,"befehl":"lesen","args":{}} ← {"id":1,"ok":{…}} | {"id":1,"fehler":{"code","text"}}
//! ```

use std::path::Path;
use std::time::Duration;

use interprocess::local_socket::tokio::{prelude::*, Stream};
use interprocess::local_socket::{GenericFilePath, GenericNamespaced, Name, ToFsName, ToNsName};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::io::{ReadHalf, WriteHalf};
use tokio::sync::Mutex;

use crate::orte::{Socket, Treffpunkt};

/// So lange wartet ein Aufruf höchstens auf den Browser. Kürzer als die 60 s,
/// nach denen quiver einen Aufruf abbricht: sonst sieht der Agent nur „abgebrochen“,
/// und der verlassene Aufruf hält die Verbindung weiter besetzt.
pub const FRIST: Duration = Duration::from_secs(50);

/// Was in `bruecke.json` steht.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Info {
    #[serde(flatten)]
    pub socket: SocketName,
    pub token: String,
    pub version: String,
    pub pid: u32,
}

/// Der Socket, wie er in der Datei steht.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SocketName {
    #[serde(rename = "datei")]
    Datei(std::path::PathBuf),
    #[serde(rename = "pipe")]
    Pipe(String),
}

impl From<&Socket> for SocketName {
    fn from(socket: &Socket) -> Self {
        match socket {
            Socket::Datei(pfad) => SocketName::Datei(pfad.clone()),
            Socket::Pipe(name) => SocketName::Pipe(name.clone()),
        }
    }
}

impl SocketName {
    /// Der Name für `interprocess`.
    pub fn name(&self) -> std::io::Result<Name<'_>> {
        match self {
            SocketName::Datei(pfad) => pfad.as_path().to_fs_name::<GenericFilePath>(),
            SocketName::Pipe(name) => name.as_str().to_ns_name::<GenericNamespaced>(),
        }
    }
}

/// Ein Fehler aus dem Browser oder auf dem Weg dorthin – mit festem Code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[error("{text}")]
pub struct Fehler {
    pub code: String,
    pub text: String,
}

impl Fehler {
    pub fn neu(code: &str, text: impl Into<String>) -> Fehler {
        Fehler {
            code: code.to_string(),
            text: text.into(),
        }
    }

    /// Browser zu oder Erweiterung nicht geladen.
    pub fn erweiterung_fehlt() -> Fehler {
        Fehler::neu(
            "erweiterung_fehlt",
            "Der Browser ist nicht mit quiver verbunden: Browser öffnen und prüfen, ob die \
             Erweiterung „quiver“ geladen ist (im quiver-Fenster unter Tools → Browser \
             „Einrichten“).",
        )
    }
}

/// Info-Datei lesen.
pub fn info_lesen(pfad: &Path) -> Option<Info> {
    let text = std::fs::read_to_string(pfad).ok()?;
    serde_json::from_str(&text).ok()
}

/// Was der Host über sich sagt.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Hallo {
    pub version: String,
    #[serde(default)]
    pub browser: String,
}

/// Eine Verbindung zum Host. Aufrufe laufen nacheinander: der Browser soll
/// nicht zwei Dinge gleichzeitig im selben Tab tun.
pub struct Verbindung {
    teile: Mutex<(BufReader<ReadHalf<Stream>>, WriteHalf<Stream>)>,
    naechste: std::sync::atomic::AtomicU64,
}

impl Verbindung {
    /// Verbinden und mit dem Token melden.
    pub async fn verbinden(treffpunkt: &Treffpunkt) -> Result<Verbindung, Fehler> {
        let info = info_lesen(&treffpunkt.info).ok_or_else(Fehler::erweiterung_fehlt)?;
        let name = info
            .socket
            .name()
            .map_err(|_| Fehler::erweiterung_fehlt())?;
        let strom = tokio::time::timeout(Duration::from_secs(3), Stream::connect(name))
            .await
            .map_err(|_| Fehler::erweiterung_fehlt())?
            .map_err(|_| Fehler::erweiterung_fehlt())?;
        let (lesen, schreiben) = tokio::io::split(strom);
        let verbindung = Verbindung {
            teile: Mutex::new((BufReader::new(lesen), schreiben)),
            naechste: std::sync::atomic::AtomicU64::new(1),
        };
        let antwort = verbindung
            .zeile(
                serde_json::json!({ "hallo": info.token }),
                Duration::from_secs(5),
            )
            .await?;
        if let Some(fehler) = antwort.get("fehler") {
            return Err(serde_json::from_value(fehler.clone())
                .unwrap_or_else(|_| Fehler::erweiterung_fehlt()));
        }
        Ok(verbindung)
    }

    /// Steht die Verbindung noch? Ohne Aufruf schickt der Host nichts; ist
    /// etwas zu lesen, dann das Ende (Host weg) oder ein Rest, der zu keinem
    /// Aufruf gehört – beides heißt: neu verbinden. Läuft gerade ein Aufruf,
    /// gilt sie als lebendig.
    pub async fn lebt(&self) -> bool {
        let Ok(mut teile) = self.teile.try_lock() else {
            return true;
        };
        tokio::time::timeout(Duration::from_millis(5), teile.0.fill_buf())
            .await
            .is_err()
    }

    /// Eine Zeile senden, die Antwort mit derselben `id` lesen.
    async fn zeile(
        &self,
        nachricht: serde_json::Value,
        frist: Duration,
    ) -> Result<serde_json::Value, Fehler> {
        let mut teile = self.teile.lock().await;
        let (lesen, schreiben) = &mut *teile;
        let mut daten =
            serde_json::to_vec(&nachricht).map_err(|e| Fehler::neu("intern", e.to_string()))?;
        daten.push(b'\n');
        let getrennt = |_| Fehler::neu("verbindung", "Die Verbindung zum Browser ist abgerissen.");
        schreiben.write_all(&daten).await.map_err(getrennt)?;
        let ende = tokio::time::Instant::now() + frist;
        loop {
            let mut zeile = String::new();
            let gelesen = tokio::time::timeout_at(ende, lesen.read_line(&mut zeile))
                .await
                .map_err(|_| {
                    Fehler::neu(
                        "zeitueberschreitung",
                        "Der Browser hat nicht rechtzeitig geantwortet.",
                    )
                })?
                .map_err(getrennt)?;
            if gelesen == 0 {
                return Err(Fehler::neu(
                    "verbindung",
                    "Die Verbindung zum Browser ist abgerissen.",
                ));
            }
            let antwort: serde_json::Value =
                serde_json::from_str(&zeile).map_err(|e| Fehler::neu("intern", e.to_string()))?;
            // Die späte Antwort eines abgebrochenen Aufrufs überspringen.
            if antwort.get("id") == nachricht.get("id") {
                return Ok(antwort);
            }
        }
    }

    /// Einen Befehl an die Erweiterung schicken.
    pub async fn rufen(
        &self,
        befehl: &str,
        args: serde_json::Value,
    ) -> Result<serde_json::Value, Fehler> {
        let id = self
            .naechste
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let antwort = self
            .zeile(
                serde_json::json!({ "id": id, "befehl": befehl, "args": args }),
                FRIST,
            )
            .await?;
        if let Some(fehler) = antwort.get("fehler") {
            return Err(serde_json::from_value(fehler.clone())
                .unwrap_or_else(|_| Fehler::neu("browser", fehler.to_string())));
        }
        Ok(antwort
            .get("ok")
            .cloned()
            .unwrap_or(serde_json::Value::Null))
    }

    /// Wer ist am anderen Ende?
    pub async fn hallo(&self) -> Result<Hallo, Fehler> {
        let wert = self.rufen("hallo", serde_json::json!({})).await?;
        serde_json::from_value(wert).map_err(|e| Fehler::neu("intern", e.to_string()))
    }
}

/// Ein Zufalls-Token (32 Byte, hex).
pub fn token() -> String {
    use rand::RngCore;
    let mut bytes = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn die_info_datei_hat_ein_festes_format() {
        let info = Info {
            socket: SocketName::Pipe("quiver-browser-kim-42".into()),
            token: "ab".into(),
            version: "0.13.0".into(),
            pid: 42,
        };
        let text = serde_json::to_string(&info).unwrap();
        assert_eq!(
            text,
            r#"{"pipe":"quiver-browser-kim-42","token":"ab","version":"0.13.0","pid":42}"#
        );
        assert_eq!(serde_json::from_str::<Info>(&text).unwrap(), info);
    }

    /// quiver bricht einen Aufruf nach 60 s ab; unsere Meldung muss vorher da
    /// sein, und das längste `browser_warten` (30 s) muss hineinpassen.
    #[test]
    fn die_frist_liegt_zwischen_warten_und_abbruch() {
        assert!(FRIST > Duration::from_secs(35) && FRIST < Duration::from_secs(60));
    }

    #[test]
    fn tokens_sind_lang_und_verschieden() {
        let a = token();
        assert_eq!(a.len(), 64);
        assert_ne!(a, token());
    }
}
