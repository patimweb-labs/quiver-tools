// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Der Weg zum Personio-MCP: Werkzeuge, Schemas und Antworten gehen unverändert
//! durch.
//!
//! Die Verbindung wird beim ersten Bedarf gebaut und bleibt bestehen. Ein
//! abgelaufenes Token wechselt der HTTP-Client ([`crate::transport`]), ohne die
//! Sitzung neu aufzubauen.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use http::{HeaderName, HeaderValue};
use m365_anmeldung::{AnmeldeFehler, Anmeldung as _, Token};
use quiver_tools_kern::mcp::{durchgereicht, fremdes_werkzeug};
use rmcp::model::{
    CallToolRequestParams, CallToolResult, ClientCapabilities, ClientConfig, ErrorData,
    Implementation, ProtocolVersion, Tool,
};
use rmcp::service::{NotificationContext, Peer, RoleClient, RunningService};
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::{ClientHandler, ServiceError, ServiceExt};
use tokio::sync::{Mutex, Notify};

use crate::anmeldung::{Anmeldung, HINWEIS_ANMELDUNG};
use crate::transport::MitAnmeldung;

/// Wie lange Verbinden und Liste holen zusammen höchstens dauern.
const FRIST: Duration = Duration::from_secs(25);

/// Was beim Vermitteln schiefgehen kann – nie mit Token.
#[derive(Debug, Clone, thiserror::Error)]
pub enum VermittlerFehler {
    /// Kein gültiges Token: der User meldet sich im quiver-Fenster an.
    #[error("Nicht angemeldet. {HINWEIS_ANMELDUNG}")]
    NichtAngemeldet,
    /// Die Anmeldung ist an etwas anderem gescheitert (Netz, Anmeldedienst).
    #[error("Anmeldung für Personio nicht möglich: {0}")]
    Anmeldung(String),
    /// Der Server antwortet nicht wie erwartet oder lehnt ab.
    #[error("Der Personio-MCP antwortet nicht wie erwartet: {0}")]
    Server(String),
    /// Der Server hat den Aufruf mit einem MCP-Fehler beantwortet.
    #[error("{}", .0.message)]
    Mcp(ErrorData),
}

impl VermittlerFehler {
    /// Muss der User im quiver-Fenster neu anmelden?
    pub fn braucht_anmeldung(&self) -> bool {
        matches!(self, VermittlerFehler::NichtAngemeldet)
    }
}

impl From<AnmeldeFehler> for VermittlerFehler {
    fn from(fehler: AnmeldeFehler) -> Self {
        match fehler {
            AnmeldeFehler::NichtAngemeldet => VermittlerFehler::NichtAngemeldet,
            sonst => VermittlerFehler::Anmeldung(sonst.to_string()),
        }
    }
}

/// Die Ursache ohne die Typnamen, die rmcp davorsetzt.
fn ursache(text: &str) -> String {
    let kurz = text.rsplit("] error: ").next().unwrap_or(text).trim();
    format!("{}.", kurz.trim_end_matches('.'))
}

/// Meldet nur weiter, dass der Server seine Werkzeugliste geändert hat.
#[derive(Clone)]
struct Melder(Arc<Notify>);

impl ClientHandler for Melder {
    fn get_info(&self) -> ClientConfig {
        ClientConfig::new(
            ClientCapabilities::builder().build(),
            Implementation::new("quiver-personio", env!("CARGO_PKG_VERSION")),
        )
        // Der Handschlag mit der Fassung, die jeder Server kennt: rmcp böte
        // sonst eine neuere an, die Fremdserver beim `initialize` ablehnen.
        .with_protocol_version(ProtocolVersion::LATEST_WITH_INITIALIZE)
    }

    async fn on_tool_list_changed(&self, _context: NotificationContext<RoleClient>) {
        self.0.notify_one();
    }
}

/// Die Verbindung zum Personio-MCP.
pub struct Vermittler {
    adresse: String,
    anmeldung: Anmeldung,
    aenderung: Arc<Notify>,
    dienst: Mutex<Option<RunningService<RoleClient, Melder>>>,
}

impl Vermittler {
    /// Ein Vermittler; verbunden wird erst beim ersten Bedarf.
    pub fn neu(anmeldung: Anmeldung, aenderung: Arc<Notify>) -> Self {
        let adresse = anmeldung
            .mcp_url()
            .map(|url| url.to_string())
            .unwrap_or_default();
        Vermittler {
            adresse,
            anmeldung,
            aenderung,
            dienst: Mutex::new(None),
        }
    }

    /// Das Signal „Personio hat die Werkzeugliste geändert“.
    pub fn aenderungen(&self) -> Arc<Notify> {
        Arc::clone(&self.aenderung)
    }

    /// Die Werkzeugliste, wie der Server sie meldet.
    pub async fn werkzeuge(&self) -> Result<Vec<Tool>, VermittlerFehler> {
        let holen = async {
            let peer = self.peer().await?;
            let liste = peer
                .list_all_tools()
                .await
                .map_err(|fehler| self.uebersetzen(fehler))?;
            Ok(liste.into_iter().map(fremdes_werkzeug).collect())
        };
        tokio::time::timeout(FRIST, holen)
            .await
            .unwrap_or_else(|_| Err(self.server_fehler("keine Antwort in der Frist.")))
    }

    /// Ein Werkzeug aufrufen – Argumente und Antwort unverändert.
    pub async fn aufrufen(
        &self,
        params: CallToolRequestParams,
    ) -> Result<CallToolResult, VermittlerFehler> {
        let peer = tokio::time::timeout(FRIST, self.peer())
            .await
            .unwrap_or_else(|_| Err(self.server_fehler("keine Antwort in der Frist.")))?;
        peer.call_tool(params)
            .await
            .map(durchgereicht)
            .map_err(|fehler| self.uebersetzen(fehler))
    }

    /// Die laufende Verbindung oder eine neue. Bauen und Merken liegen unter
    /// einer Sperre, sonst bauten zwei Aufrufe zwei Sitzungen.
    async fn peer(&self) -> Result<Peer<RoleClient>, VermittlerFehler> {
        // Zuerst das Token: so bleibt der genaue Anmeldefehler erhalten.
        match self.anmeldung.access_token().await? {
            Token::Bereit(_) => {}
            Token::WartetAufBrowser => return Err(VermittlerFehler::NichtAngemeldet),
        }
        let mut fach = self.dienst.lock().await;
        if let Some(dienst) = fach.as_ref() {
            if !dienst.is_closed() && !dienst.peer().is_transport_closed() {
                return Ok(dienst.peer().clone());
            }
        }
        let http = MitAnmeldung::neu(self.anmeldung.clone())
            .map_err(|fehler| self.server_fehler(fehler))?;
        let config = StreamableHttpClientTransportConfig::with_uri(self.adresse.clone())
            .custom_headers(HashMap::<HeaderName, HeaderValue>::new());
        let dienst = Melder(Arc::clone(&self.aenderung))
            .serve(StreamableHttpClientTransport::with_client(http, config))
            .await
            .map_err(|fehler| self.server_fehler(fehler.to_string()))?;
        let peer = dienst.peer().clone();
        *fach = Some(dienst);
        Ok(peer)
    }

    fn server_fehler(&self, text: impl Into<String>) -> VermittlerFehler {
        VermittlerFehler::Server(ursache(&text.into()))
    }

    fn uebersetzen(&self, fehler: ServiceError) -> VermittlerFehler {
        match fehler {
            ServiceError::McpError(fehler) => VermittlerFehler::Mcp(fehler),
            sonst => self.server_fehler(sonst.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn die_ursache_nennt_keine_typnamen() {
        assert_eq!(
            ursache("Transport [rmcp::a<b>] error: Auth required"),
            "Auth required."
        );
        assert_eq!(
            ursache("keine Antwort in der Frist."),
            "keine Antwort in der Frist."
        );
    }

    #[test]
    fn die_anmeldefehler_bleiben_erkennbar() {
        assert!(VermittlerFehler::from(AnmeldeFehler::NichtAngemeldet).braucht_anmeldung());
        assert!(!VermittlerFehler::from(AnmeldeFehler::Abgelaufen).braucht_anmeldung());
        assert!(!VermittlerFehler::Server("weg".to_string()).braucht_anmeldung());
    }

    /// „Verbindung testen“ zeigt den Text, wie er ist (nicht „Zertifikat“).
    #[test]
    fn verbindung_testen_zeigt_den_echten_grund() {
        let fehler = VermittlerFehler::Server("Die Antwort war leer.".to_string());
        let zeile = quiver_tools_kern::verbindung::fehlerzeile(&anyhow::Error::new(fehler));
        assert!(zeile.contains("Die Antwort war leer"), "{zeile}");
        assert!(!zeile.contains("Zertifikat"), "{zeile}");
    }
}
