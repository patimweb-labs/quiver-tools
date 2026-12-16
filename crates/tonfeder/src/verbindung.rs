// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Der Weg zu Tonfeder: JSON-RPC 2.0 per `POST` an den lokalen MCP-Server.
//!
//! Tonfeders Server ist zustandslos (keine Sitzung, Antworten als JSON, kein
//! SSE). Darum reicht hier ein schlichter HTTP-Client statt eines
//! rmcp-Transports: jede Anfrage steht für sich, und wenn Tonfeder zwischen
//! zwei Aufrufen neu startet, merkt der Vermittler davon nichts.

use std::time::Duration;

use quiver_tools_kern::mcp::{durchgereicht, fremdes_werkzeug};
use rmcp::model::{CallToolResult, JsonObject, Tool};
use serde_json::{json, Value};
use url::Url;

/// Wie lange Tonfeder für eine Antwort höchstens braucht. Alles liegt lokal;
/// ein großes Gespräch ist in Millisekunden gelesen.
const FRIST: Duration = Duration::from_secs(15);

/// Die Protokollfassung, die der Vermittler bei `initialize` anbietet.
const FASSUNG: &str = "2025-06-18";

/// Was beim Weg zu Tonfeder schiefgehen kann. Kein Text enthält das Token.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TonfederFehler {
    /// Niemand lauscht auf der Adresse: Tonfeder ist zu oder der Server aus.
    #[error(
        "Tonfeder läuft nicht oder sein MCP-Server ist aus (keine Antwort auf {0}). Bitte \
         Tonfeder starten und dort unter Einstellungen → Daten → MCP-Server „Für \
         KI-Assistenten freigeben“ einschalten."
    )]
    LaeuftNicht(String),
    /// 401: das Token passt nicht (neu erzeugt oder falsch kopiert).
    #[error(
        "Tonfeder lehnt das Token ab. Bitte in Tonfeder unter Einstellungen → Daten → \
         MCP-Server „Token kopieren“ und im quiver-Fenster unter Tools → Tonfeder eintragen."
    )]
    Token,
    /// Eine andere HTTP-Antwort als 200.
    #[error("Tonfeder antwortet mit HTTP {0}.")]
    Status(u16),
    /// Die Antwort ist kein gültiges JSON-RPC oder meldet einen Fehler.
    #[error("Tonfeder meldet: {0}")]
    Protokoll(String),
}

/// Ein Zugang zu Tonfeder: Adresse und Token.
#[derive(Clone)]
pub struct Verbindung {
    client: reqwest::Client,
    url: Url,
    token: String,
}

impl std::fmt::Debug for Verbindung {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Verbindung")
            .field("url", &self.url.as_str())
            .finish_non_exhaustive()
    }
}

impl Verbindung {
    /// Eine Verbindung zu `url` mit dem Token aus Tonfeder.
    pub fn neu(url: Url, token: String) -> Result<Verbindung, quiver_tools_kern::net::NetFehler> {
        let client =
            quiver_tools_kern::net::bauen(concat!("quiver-tonfeder/", env!("CARGO_PKG_VERSION")))
                .timeout(FRIST)
                .build()
                .map_err(|fehler| quiver_tools_kern::net::NetFehler::Client(fehler.to_string()))?;
        Ok(Verbindung { client, url, token })
    }

    /// Die Adresse (ohne Token) – für Profil und Testbericht.
    pub fn url(&self) -> &Url {
        &self.url
    }

    /// `initialize`: Name und Version von Tonfeder.
    pub async fn begruessen(&self) -> Result<(String, String), TonfederFehler> {
        let ergebnis = self
            .anfrage(
                "initialize",
                json!({
                    "protocolVersion": FASSUNG,
                    "capabilities": {},
                    "clientInfo": { "name": "quiver-tonfeder", "version": env!("CARGO_PKG_VERSION") }
                }),
            )
            .await?;
        let info = &ergebnis["serverInfo"];
        let titel = info["title"]
            .as_str()
            .or(info["name"].as_str())
            .unwrap_or("Tonfeder");
        let version = info["version"].as_str().unwrap_or("?");
        Ok((titel.to_string(), version.to_string()))
    }

    /// `tools/list`: die Werkzeuge von Tonfeder, wie Tonfeder sie meldet.
    pub async fn werkzeuge(&self) -> Result<Vec<Tool>, TonfederFehler> {
        let mut ergebnis = self.anfrage("tools/list", json!({})).await?;
        serde_json::from_value::<Vec<Tool>>(ergebnis["tools"].take())
            .map(|liste| liste.into_iter().map(fremdes_werkzeug).collect())
            .map_err(|fehler| TonfederFehler::Protokoll(format!("Werkzeugliste: {fehler}")))
    }

    /// `tools/call`: Name und Argumente unverändert hin, Antwort unverändert zurück.
    pub async fn aufrufen(
        &self,
        name: &str,
        argumente: Option<JsonObject>,
    ) -> Result<CallToolResult, TonfederFehler> {
        let ergebnis = self
            .anfrage(
                "tools/call",
                json!({ "name": name, "arguments": argumente.unwrap_or_default() }),
            )
            .await?;
        serde_json::from_value(ergebnis)
            .map(durchgereicht)
            .map_err(|fehler| TonfederFehler::Protokoll(format!("Antwort: {fehler}")))
    }

    /// Eine JSON-RPC-Anfrage; liefert `result` oder den passenden Fehler.
    async fn anfrage(&self, methode: &str, params: Value) -> Result<Value, TonfederFehler> {
        let antwort = self
            .client
            .post(self.url.clone())
            .bearer_auth(&self.token)
            .header(
                reqwest::header::ACCEPT,
                "application/json, text/event-stream",
            )
            .header("MCP-Protocol-Version", FASSUNG)
            .json(&json!({ "jsonrpc": "2.0", "id": 1, "method": methode, "params": params }))
            .send()
            .await
            .map_err(|fehler| {
                if fehler.is_connect() || fehler.is_timeout() {
                    TonfederFehler::LaeuftNicht(self.url.to_string())
                } else {
                    // `without_url`: die Adresse steht schon woanders, und
                    // reqwest-Texte sollen nichts Fremdes mitbringen.
                    TonfederFehler::Protokoll(fehler.without_url().to_string())
                }
            })?;
        match antwort.status().as_u16() {
            200 => {}
            401 => return Err(TonfederFehler::Token),
            code => return Err(TonfederFehler::Status(code)),
        }
        let text = antwort
            .text()
            .await
            .map_err(|fehler| TonfederFehler::Protokoll(fehler.without_url().to_string()))?;
        if text.len() as u64 > quiver_tools_kern::net::MAX_BYTES {
            return Err(TonfederFehler::Protokoll("Antwort zu groß".to_string()));
        }
        ergebnis_aus(&text)
    }
}

/// `result` aus einer JSON-RPC-Antwort, oder `error.message` als Fehler.
fn ergebnis_aus(text: &str) -> Result<Value, TonfederFehler> {
    let mut wert: Value = serde_json::from_str(text)
        .map_err(|_| TonfederFehler::Protokoll("keine JSON-Antwort".to_string()))?;
    if let Some(fehler) = wert.get("error") {
        let text = fehler["message"].as_str().unwrap_or("unbekannter Fehler");
        return Err(TonfederFehler::Protokoll(text.to_string()));
    }
    match wert.get_mut("result") {
        Some(ergebnis) => Ok(ergebnis.take()),
        None => Err(TonfederFehler::Protokoll("Antwort ohne result".to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ergebnis_oder_fehler_aus_json_rpc() {
        assert_eq!(
            ergebnis_aus(r#"{"jsonrpc":"2.0","id":1,"result":{"a":1}}"#).unwrap(),
            json!({"a":1})
        );
        assert_eq!(
            ergebnis_aus(r#"{"jsonrpc":"2.0","id":1,"error":{"code":-32601,"message":"weg"}}"#),
            Err(TonfederFehler::Protokoll("weg".into()))
        );
        assert!(ergebnis_aus("<html>").is_err());
        assert!(ergebnis_aus(r#"{"jsonrpc":"2.0","id":1}"#).is_err());
    }

    #[test]
    fn debug_zeigt_das_token_nicht() {
        let verbindung = Verbindung::neu(
            Url::parse("http://127.0.0.1:29813/mcp").unwrap(),
            "streng-geheim-4711".into(),
        )
        .unwrap();
        let text = format!("{verbindung:?}");
        assert!(text.contains("127.0.0.1:29813"), "{text}");
        assert!(!text.contains("streng-geheim"), "{text}");
    }

    #[test]
    fn fehlertexte_nennen_den_weg_aber_kein_geheimnis() {
        let laeuft_nicht = TonfederFehler::LaeuftNicht("http://127.0.0.1:29813/mcp".into());
        assert!(laeuft_nicht.to_string().contains("Tonfeder starten"));
        assert!(TonfederFehler::Token.to_string().contains("Token kopieren"));
    }
}
