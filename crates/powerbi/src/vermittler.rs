// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Der Weg zu **einem** der beiden Microsoft-Server.
//!
//! Werkzeuge, Schemas und Antworten gehen unverändert durch. Die Verbindung wird
//! beim ersten Bedarf gebaut und bleibt bestehen: der Authoring-Server merkt sich
//! in ihr das verbundene Modell (siehe [`crate::transport`]).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use http::{HeaderName, HeaderValue};
use m365_anmeldung::{AnmeldeFehler, Anmeldung as _, Token};
use quiver_tools_kern::mcp::{durchgereicht, fremdes_werkzeug};
use rmcp::model::{
    CallToolRequestParams, CallToolResult, ClientCapabilities, ClientConfig, Implementation,
    ProtocolVersion, Tool,
};
use rmcp::service::{NotificationContext, Peer, RoleClient, RunningService};
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::{ClientHandler, ErrorData, ServiceError, ServiceExt};
use tokio::sync::{Mutex, Notify};

use crate::anmeldung::{Anmeldung, Ziel};
use crate::transport::MitAnmeldung;

/// Wie lange Verbinden und Liste holen zusammen höchstens dauern.
const FRIST: Duration = Duration::from_secs(25);

/// Welcher der beiden Server?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quelle {
    /// Fabric IQ: Berichte und Modelle lesen.
    Lesen,
    /// Power BI Authoring: Modelle bauen.
    Bauen,
}

impl Quelle {
    /// Wie der Server in Meldungen heißt.
    pub fn titel(self) -> &'static str {
        match self {
            Quelle::Lesen => "Power BI (Berichte und Modelle lesen)",
            Quelle::Bauen => "Power BI (Modelle bauen)",
        }
    }

    /// Was zu prüfen ist, wenn der Server nicht antwortet wie erwartet.
    fn abhilfe(self) -> &'static str {
        match self {
            Quelle::Lesen => {
                "Bitte prüfen: hat die App-Registrierung die Rechte Item.Read.All und \
                 Item.Execute.All (Power BI Service), und unterstützt die Heimatregion des \
                 Mandanten Fabric?"
            }
            Quelle::Bauen => {
                "Bitte prüfen: Mandanteneinstellung „Users can use the Power BI Model Context \
                 Protocol server endpoint“ im Fabric-Verwaltungsportal an? App-Registrierung mit \
                 SemanticModel.ReadWrite.All und Workspace.Read.All (Power BI Service)?"
            }
        }
    }

    fn adresse(self, ziel: &Ziel) -> String {
        match self {
            Quelle::Lesen => ziel.lesen.clone(),
            Quelle::Bauen => ziel.bauen.clone(),
        }
    }

    fn koepfe(self) -> HashMap<HeaderName, HeaderValue> {
        match self {
            // Die Fassung der Werkzeuge festhalten, gegen die der Schreibschutz
            // in `server` geschrieben ist.
            Quelle::Lesen => HashMap::from([(
                HeaderName::from_static("x-variants"),
                HeaderValue::from_static("Fabric.Routing.FabricIQ.V2"),
            )]),
            Quelle::Bauen => HashMap::new(),
        }
    }
}

/// Was beim Vermitteln schiefgehen kann – nie mit Token.
#[derive(Debug, Clone, thiserror::Error)]
pub enum VermittlerFehler {
    /// Kein gültiges Token: der User meldet sich im quiver-Fenster an.
    #[error(
        "Nicht angemeldet. Bitte im quiver-Fenster unter Tools → Power BI auf „Anmelden“ \
         klicken – ein Werkzeugaufruf öffnet keinen Browser."
    )]
    NichtAngemeldet,
    /// Der Mandant muss zustimmen.
    #[error(
        "Die Zustimmung für Power BI fehlt in diesem Mandanten. Ein Administrator gibt sie einmal \
         frei; danach im quiver-Fenster erneut auf „Anmelden“ klicken."
    )]
    ZustimmungFehlt,
    /// Die Anmeldung ist an etwas anderem gescheitert (Netz, Anmeldedienst).
    #[error("Anmeldung für Power BI nicht möglich: {0}")]
    Anmeldung(String),
    /// Der Server ist nicht erreichbar oder lehnt ab.
    #[error("{}: {text} {}", quelle.titel(), quelle.abhilfe())]
    Server {
        /// Welcher Server.
        quelle: Quelle,
        /// Die Ursache.
        text: String,
    },
    /// Der Server hat den Aufruf mit einem MCP-Fehler beantwortet.
    #[error("{}", .0.message)]
    Mcp(ErrorData),
}

impl VermittlerFehler {
    /// Muss der User im quiver-Fenster etwas tun?
    pub fn braucht_anmeldung(&self) -> bool {
        matches!(
            self,
            VermittlerFehler::NichtAngemeldet | VermittlerFehler::ZustimmungFehlt
        )
    }
}

impl From<AnmeldeFehler> for VermittlerFehler {
    fn from(fehler: AnmeldeFehler) -> Self {
        match fehler {
            AnmeldeFehler::NichtAngemeldet => VermittlerFehler::NichtAngemeldet,
            AnmeldeFehler::ZustimmungFehlt => VermittlerFehler::ZustimmungFehlt,
            sonst => VermittlerFehler::Anmeldung(sonst.to_string()),
        }
    }
}

/// Die Ursache ohne die Typnamen, die rmcp davorsetzt.
fn ursache(text: &str) -> String {
    if text.contains("FeatureNotAvailable") {
        return "Microsoft meldet, dass die Funktion in diesem Mandanten nicht verfügbar ist \
                (FeatureNotAvailable)."
            .to_string();
    }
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
            Implementation::new("quiver-powerbi", env!("CARGO_PKG_VERSION")),
        )
        // Der Standard von rmcp ist neuer als der Handschlag: Fabric IQ lehnt
        // ihn mit „not available through the initialize handshake“ ab.
        .with_protocol_version(ProtocolVersion::LATEST_WITH_INITIALIZE)
    }

    async fn on_tool_list_changed(&self, _context: NotificationContext<RoleClient>) {
        self.0.notify_one();
    }
}

/// Die Verbindung zu einem Server.
pub struct Vermittler {
    quelle: Quelle,
    adresse: String,
    anmeldung: Anmeldung,
    aenderung: Arc<Notify>,
    dienst: Mutex<Option<RunningService<RoleClient, Melder>>>,
}

impl Vermittler {
    /// Ein Vermittler; verbunden wird erst beim ersten Bedarf.
    pub fn neu(quelle: Quelle, ziel: &Ziel, anmeldung: Anmeldung, aenderung: Arc<Notify>) -> Self {
        Vermittler {
            quelle,
            adresse: quelle.adresse(ziel),
            anmeldung,
            aenderung,
            dienst: Mutex::new(None),
        }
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
            .custom_headers(self.quelle.koepfe());
        let dienst = Melder(Arc::clone(&self.aenderung))
            .serve(StreamableHttpClientTransport::with_client(http, config))
            .await
            .map_err(|fehler| self.server_fehler(fehler.to_string()))?;
        let peer = dienst.peer().clone();
        *fach = Some(dienst);
        Ok(peer)
    }

    fn server_fehler(&self, text: impl Into<String>) -> VermittlerFehler {
        VermittlerFehler::Server {
            quelle: self.quelle,
            text: ursache(&text.into()),
        }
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
        let text = ursache("x] error: HTTP 403: {\"errorCode\":\"FeatureNotAvailable\"}");
        assert!(text.contains("nicht verfügbar"), "{text}");
    }

    /// „Verbindung testen“ zeigt den Text, wie er ist (nicht „Zertifikat“).
    #[test]
    fn verbindung_testen_zeigt_den_echten_grund() {
        for quelle in [Quelle::Lesen, Quelle::Bauen] {
            let fehler = VermittlerFehler::Server {
                quelle,
                text: "HTTP 403.".to_string(),
            };
            let zeile = quiver_tools_kern::verbindung::fehlerzeile(&anyhow::Error::new(fehler));
            assert!(zeile.contains("HTTP 403"), "{zeile}");
            assert!(!zeile.contains("Zertifikat"), "{zeile}");
        }
    }
}
