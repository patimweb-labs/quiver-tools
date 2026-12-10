// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Der MCP-Server über stdio.
//!
//! `tools/list` ist, was Tonfeder meldet, dazu `tonfeder_profile` aus dem
//! Kern. Läuft Tonfeder beim Abruf der Liste nicht, kommt die mitgelieferte
//! Liste ([`ERSATZLISTE`]) – sonst stünde ein Agent, dessen Client die Liste
//! nur einmal holt, ohne Werkzeuge da, auch wenn Tonfeder eine Minute später
//! läuft. Ein Aufruf geht unverändert an Tonfeder; jedes Problem auf dem Weg
//! (Tonfeder zu, Token falsch) kommt als **Text** zurück, nicht als MCP-Fehler.

use quiver_tools_kern::mcp::{profile_antwort, profile_tool, profile_tool_name};
use quiver_tools_kern::{antwort, hinweis_zugang, Zugang};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, JsonObject, ListToolsResult,
    PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData as McpError, RoleServer, ServerHandler};

use crate::verbindung::Verbindung;

/// Die Werkzeuge von Tonfeder, wie Tonfeder 0.4 sie meldet – nur für den Fall,
/// dass Tonfeder beim Abruf der Liste nicht läuft.
pub const ERSATZLISTE: &str = include_str!("werkzeuge.json");

/// Der Tonfeder-Server: Zugang und – wenn er vollständig ist – die Verbindung.
pub struct TonfederServer {
    zugang: Zugang,
    verbindung: Result<Verbindung, String>,
}

impl TonfederServer {
    /// Ein Server über dem Zugang aus der Umgebung.
    pub fn neu(zugang: Zugang) -> TonfederServer {
        let verbindung = match zugang.profil() {
            Ok(profil) => {
                crate::werkzeug::verbindung_aus(&profil).map_err(|fehler| fehler.to_string())
            }
            Err(_) => Err(hinweis_zugang(zugang.titel())),
        };
        TonfederServer { zugang, verbindung }
    }

    /// Die Werkzeugliste: von Tonfeder oder die Ersatzliste, `tonfeder_profile` zuletzt.
    pub async fn werkzeuge(&self) -> Vec<Tool> {
        let mut liste = match &self.verbindung {
            Ok(verbindung) => match verbindung.werkzeuge().await {
                Ok(liste) => liste,
                Err(fehler) => {
                    tracing::info!(%fehler, "Werkzeuge von Tonfeder nicht geholt – Ersatzliste");
                    ersatzliste()
                }
            },
            Err(_) => ersatzliste(),
        };
        let profil = profile_tool(&self.zugang);
        liste.retain(|werkzeug| werkzeug.name != profil.name);
        liste.push(profil);
        liste
    }

    /// Ein Werkzeug aufrufen. Auch der Weg, den die Tests nehmen.
    pub async fn aufrufen(&self, name: &str, argumente: Option<JsonObject>) -> CallToolResult {
        if name == profile_tool_name(&self.zugang) {
            return profile_antwort(&self.zugang)
                .unwrap_or_else(|fehler| antwort(fehler.message.to_string()));
        }
        let verbindung = match &self.verbindung {
            Ok(verbindung) => verbindung,
            Err(hinweis) => return antwort(hinweis.clone()),
        };
        match verbindung.aufrufen(name, argumente).await {
            Ok(ergebnis) => ergebnis,
            Err(fehler) => antwort(fehler.to_string()),
        }
    }
}

/// Die mitgelieferte Liste als Werkzeuge.
pub fn ersatzliste() -> Vec<Tool> {
    serde_json::from_str(ERSATZLISTE).unwrap_or_default()
}

impl ServerHandler for TonfederServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(quiver_tools_kern::mcp::server_info(&self.zugang))
            .with_instructions(
                "Tonfeder schreibt Gespräche (z. B. Teams-Calls) lokal mit. Mit gespraeche_liste \
                 oder gespraeche_suchen findest du ein Gespräch, mit gespraech_lesen bekommst du \
                 den Verlauf mit Sprechern und Zeitmarken. „Ich“ ist der Nutzer selbst. Tonfeder \
                 muss auf diesem Gerät laufen; wenn nicht, sagt das jedes Werkzeug als Text."
                    .to_string(),
            )
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, McpError> {
        Ok(ListToolsResult::with_all_items(self.werkzeuge().await))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, McpError> {
        Ok(CallToolResponse::from(
            self.aufrufen(request.name.as_ref(), request.arguments)
                .await,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn die_ersatzliste_ist_gueltig_und_nur_lesend() {
        let liste = ersatzliste();
        assert_eq!(
            liste.iter().map(|w| w.name.as_ref()).collect::<Vec<_>>(),
            vec!["gespraeche_liste", "gespraech_lesen", "gespraeche_suchen"]
        );
        for werkzeug in &liste {
            assert_eq!(
                werkzeug.input_schema.get("type"),
                Some(&serde_json::json!("object"))
            );
            let hinweise = werkzeug.annotations.as_ref().expect("Annotationen");
            assert_eq!(hinweise.read_only_hint, Some(true), "{}", werkzeug.name);
        }
    }
}
