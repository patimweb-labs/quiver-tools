// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Der eigene MCP-Server über stdio: der offizielle Personio-MCP, durchgereicht
//! hinter dem Schreibschutz.
//!
//! Er bietet an, was der Personio-MCP anbietet – dieselben Namen, Schemas und
//! Annotationen – und dazu das lesende `personio_profile` des Kerns. Ein Aufruf
//! geht unverändert an Personio; die Antwort kommt unverändert zurück.
//!
//! Zwei Dinge tut der Server selbst:
//!
//! - **Schreibschutz** über den Kern ([`quiver_tools_kern::schutz`]): was
//!   Personio nicht als `read_only_hint = true` kennzeichnet, ist ohne den
//!   Schalter „Schreiben erlauben“ gesperrt – und es geht **keine** Anfrage
//!   hinaus. Personio kennzeichnet seine eine verändernde Aktion selbst
//!   (`Create absence request`); die Namen der Werkzeuge stehen bewusst nicht
//!   im Code, weil Personio sie ändern darf.
//! - **Liste aktuell halten**: meldet Personio `tools/list_changed`, holt der
//!   Server die Liste neu und schickt selbst `list_changed` an seinen Client.
//!
//! Ist keine Anmeldung möglich, antwortet jedes Werkzeug mit einem Text, **kein**
//! MCP-Fehler.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use m365_anmeldung::{Browser, KeinBrowser, Tresor};
use quiver_tools_kern::mcp::{profile_antwort_mit, profile_tool, profile_tool_name};
use quiver_tools_kern::{
    antwort, hinweis_zugang, schalter_aus, schreibschutz, Zugang, TITEL_SCHREIBEN,
};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, JsonObject, ListToolsResult,
    PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
};
use rmcp::service::{NotificationContext, Peer, RequestContext};
use rmcp::{ErrorData as McpError, RoleServer, ServerHandler};

use crate::anmeldung::{Anmeldung, HINWEIS_ANMELDUNG};
use crate::vermittler::{Vermittler, VermittlerFehler};
use crate::werkzeug::{FELD_SCHREIBEN, TITEL};

/// Was ein Werkzeug zurückgibt.
type Ergebnis = Result<CallToolResult, McpError>;

/// Der Personio-Server: Zugang, Anmeldung, Vermittler und die gemerkte
/// Werkzeugliste.
pub struct PersonioServer {
    geteilt: Arc<Geteilt>,
}

struct Geteilt {
    zugang: Zugang,
    anmeldung: Option<Arc<Anmeldung>>,
    vermittler: Option<Arc<Vermittler>>,
    /// Die zuletzt von Personio geholte Liste (ohne `personio_profile`).
    werkzeuge: Mutex<Vec<Tool>>,
    /// Wurde die Liste schon einmal geholt?
    geladen: AtomicBool,
    /// Der Client auf der anderen Seite von stdio (für `list_changed`).
    peer: Mutex<Option<Peer<RoleServer>>>,
    /// Läuft die Hintergrundarbeit schon?
    gestartet: AtomicBool,
}

impl PersonioServer {
    /// Ein Server über dem Zugang aus der Umgebung. Der Browser ist zu.
    pub fn neu(zugang: Zugang) -> PersonioServer {
        PersonioServer::mit_diensten(
            zugang,
            crate::tresor::aus_umgebung(),
            Arc::new(KeinBrowser::neu()),
        )
    }

    /// Wie [`PersonioServer::neu`], aber mit eigenem Tresor und Browser (Tests).
    pub fn mit_diensten(
        zugang: Zugang,
        tresor: Arc<dyn Tresor>,
        browser: Arc<dyn Browser>,
    ) -> PersonioServer {
        let anmeldung =
            crate::werkzeug::anmeldung_aus_zugang(&zugang, tresor, browser).map(Arc::new);
        let vermittler = anmeldung
            .clone()
            .map(|anmeldung| Arc::new(Vermittler::neu((*anmeldung).clone(), Arc::default())));
        PersonioServer {
            geteilt: Arc::new(Geteilt {
                zugang,
                anmeldung,
                vermittler,
                werkzeuge: Mutex::new(Vec::new()),
                geladen: AtomicBool::new(false),
                peer: Mutex::new(None),
                gestartet: AtomicBool::new(false),
            }),
        }
    }

    /// Die Anmeldung, falls der Zugang vollständig ist.
    pub fn anmeldung(&self) -> Option<Arc<Anmeldung>> {
        self.geteilt.anmeldung.clone()
    }

    /// Die zuletzt geholte Liste (ohne `personio_profile`).
    fn gemerkte_werkzeuge(&self) -> Vec<Tool> {
        self.geteilt
            .werkzeuge
            .lock()
            .unwrap_or_else(|vergiftet| vergiftet.into_inner())
            .clone()
    }

    /// Die Werkzeugliste, wie `tools/list` sie meldet – `personio_profile` zuletzt.
    pub fn werkzeuge(&self) -> Vec<Tool> {
        let mut liste = self.gemerkte_werkzeuge();
        let profil = profile_tool(&self.geteilt.zugang);
        if !liste.iter().any(|werkzeug| werkzeug.name == profil.name) {
            liste.push(profil);
        }
        liste
    }

    /// Die Liste bei Personio holen, wenn sie noch fehlt.
    async fn liste(&self) -> Result<Vec<Tool>, VermittlerFehler> {
        let Some(vermittler) = &self.geteilt.vermittler else {
            return Err(VermittlerFehler::NichtAngemeldet);
        };
        if self.geteilt.geladen.load(Ordering::SeqCst) {
            return Ok(self.gemerkte_werkzeuge());
        }
        let liste = vermittler.werkzeuge().await?;
        *self
            .geteilt
            .werkzeuge
            .lock()
            .unwrap_or_else(|vergiftet| vergiftet.into_inner()) = liste.clone();
        self.geteilt.geladen.store(true, Ordering::SeqCst);
        Ok(liste)
    }

    /// Die Liste holen; `true`, wenn das geklappt hat.
    pub async fn liste_holen(&self) -> bool {
        self.liste().await.is_ok()
    }

    /// Ein Werkzeug aufrufen. Auch der Weg, den die Tests nehmen.
    pub async fn aufrufen(&self, name: &str, argumente: Option<JsonObject>) -> Ergebnis {
        let geteilt = &self.geteilt;
        if name == profile_tool_name(&geteilt.zugang) {
            return profile_antwort_mit(&geteilt.zugang, Some(&self.zustand()));
        }

        // Fehlt der Zugang, sagt das der Kern – ein Text, kein Fehler.
        if geteilt.anmeldung.is_none() {
            return Ok(antwort(hinweis_zugang(TITEL)));
        }
        let Some(vermittler) = &geteilt.vermittler else {
            return Ok(antwort(HINWEIS_ANMELDUNG));
        };

        // Die Liste entscheidet, was lesend ist – vor jeder Anfrage.
        let liste = match self.liste().await {
            Ok(liste) => liste,
            Err(fehler) if fehler.braucht_anmeldung() => {
                return Ok(antwort(anmeldehinweis(&fehler)))
            }
            Err(fehler) => return fehler_antwort(fehler),
        };

        // Schreibschutz zentral im Kern (SPEC §2b): ohne Schalter geht nur
        // durch, was Personio als lesend kennzeichnet.
        let schreiben = schalter_aus(geteilt.zugang.wert(FELD_SCHREIBEN));
        if let Err(gesperrt) = schreibschutz(&liste, name, true, schreiben, TITEL, TITEL_SCHREIBEN)
        {
            return Ok(gesperrt);
        }
        // Unbekannte Namen beantwortet der Verteiler selbst – ohne Anfrage.
        if !liste.iter().any(|werkzeug| werkzeug.name == name) {
            return Err(McpError::invalid_params(
                format!("Unbekanntes Werkzeug „{name}“."),
                None,
            ));
        }

        let params = CallToolRequestParams::new(name.to_string())
            .with_arguments(argumente.unwrap_or_default());
        match vermittler.aufrufen(params).await {
            Ok(ergebnis) => Ok(ergebnis),
            Err(fehler) if fehler.braucht_anmeldung() => Ok(antwort(anmeldehinweis(&fehler))),
            Err(VermittlerFehler::Mcp(fehler)) => Err(fehler),
            Err(fehler) => Err(McpError::internal_error(fehler.to_string(), None)),
        }
    }

    /// Der Zusatz unter `personio_profile`: Verbindung und Schreibschalter.
    fn zustand(&self) -> String {
        let liste = self.gemerkte_werkzeuge();
        let schreiben = schalter_aus(self.geteilt.zugang.wert(FELD_SCHREIBEN));
        let mut zeilen = vec![match &self.geteilt.anmeldung {
            None => "Verbindung: nicht eingerichtet".to_string(),
            Some(_) if liste.is_empty() => "Verbindung: noch nicht abgefragt".to_string(),
            Some(_) => format!("Verbindung: bereit, {} Werkzeuge", liste.len()),
        }];
        zeilen.push(if schreiben {
            "Schreiben: an".to_string()
        } else {
            format!(
                "Schreiben: aus – im quiver-Fenster unter Tools → {TITEL} das Feld \
                 „{TITEL_SCHREIBEN}“ einschalten"
            )
        });
        zeilen.join("\n")
    }

    /// Listen im Hintergrund nachführen, wenn Personio `list_changed` meldet.
    fn nachfuehren(&self, peer: Peer<RoleServer>) {
        *self
            .geteilt
            .peer
            .lock()
            .unwrap_or_else(|vergiftet| vergiftet.into_inner()) = Some(peer);
        let Some(vermittler) = &self.geteilt.vermittler else {
            return;
        };
        let aenderung = vermittler.aenderungen();
        let geteilt = Arc::clone(&self.geteilt);
        tokio::spawn(async move {
            loop {
                aenderung.notified().await;
                let Some(vermittler) = &geteilt.vermittler else {
                    return;
                };
                let Ok(werkzeuge) = vermittler.werkzeuge().await else {
                    continue;
                };
                *geteilt
                    .werkzeuge
                    .lock()
                    .unwrap_or_else(|vergiftet| vergiftet.into_inner()) = werkzeuge;
                geteilt.geladen.store(true, Ordering::SeqCst);
                let peer = geteilt
                    .peer
                    .lock()
                    .unwrap_or_else(|vergiftet| vergiftet.into_inner())
                    .clone();
                if let Some(peer) = peer {
                    if let Err(fehler) = peer.notify_tool_list_changed().await {
                        tracing::warn!(%fehler, "list_changed ließ sich nicht senden");
                    }
                }
            }
        });
    }

    /// Hintergrundarbeit starten: Token erneuern, Liste nachführen.
    fn starte_hintergrund(&self, peer: Peer<RoleServer>) {
        if self.geteilt.gestartet.swap(true, Ordering::SeqCst) {
            return;
        }
        if let Some(anmeldung) = &self.geteilt.anmeldung {
            anmeldung.starte_hintergrund();
        }
        self.nachfuehren(peer);
    }
}

/// Fehlt die Anmeldung, ist das ein Text für den Agenten, kein MCP-Fehler.
fn anmeldehinweis(_fehler: &VermittlerFehler) -> String {
    HINWEIS_ANMELDUNG.to_string()
}

/// Ein Serverfehler wird zum MCP-Fehler; Anmeldefehler bleiben Text.
fn fehler_antwort(fehler: VermittlerFehler) -> Ergebnis {
    match fehler {
        fehler if fehler.braucht_anmeldung() => Ok(antwort(anmeldehinweis(&fehler))),
        VermittlerFehler::Mcp(fehler) => Err(fehler),
        fehler => Err(McpError::internal_error(fehler.to_string(), None)),
    }
}

impl ServerHandler for PersonioServer {
    fn get_info(&self) -> ServerConfig {
        let schreiben = schalter_aus(self.geteilt.zugang.wert(FELD_SCHREIBEN));
        let bauen = if schreiben {
            "Schreiben ist eingeschaltet: ein Abwesenheitsantrag (Create absence request) geht an \
             Personio, mit denselben Genehmigungsregeln wie in Personio. Vorher die Daten prüfen \
             und den User fragen."
        } else {
            "Schreiben ist aus; der User schaltet es im quiver-Fenster unter Tools → Personio mit \
             „Schreiben erlauben“ ein."
        };
        ServerConfig::new(
            ServerCapabilities::builder()
                .enable_tools()
                .enable_tool_list_changed()
                .build(),
        )
        .with_server_info(quiver_tools_kern::mcp::server_info(&self.geteilt.zugang))
        .with_instructions(format!(
            "Personio über den offiziellen Personio-MCP: Mitarbeitende, Beschäftigungen, \
             Abwesenheiten, Abteilungen, Teams, Gehälter, Leistungsbeurteilungen und Bewerbungen. \
             Die Werkzeuge sind die von Personio, unverändert durchgereicht; jeder sieht nur, was \
             das angemeldete Konto in Personio sehen darf. {bauen} Fehlt die Anmeldung, sagt das \
             jedes Werkzeug als Text – dann im quiver-Fenster unter Tools → Personio auf \
             „Anmelden“ klicken; dort wird die Organisation (z. B. der erste Teil der \
             Personio-Adresse) abgefragt."
        ))
    }

    async fn on_initialized(&self, context: NotificationContext<RoleServer>) {
        self.starte_hintergrund(context.peer.clone());
        // Die Werkzeugliste beim Start holen (die Anmeldung kommt aus dem Tresor).
        self.liste_holen().await;
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, McpError> {
        self.liste_holen().await;
        Ok(ListToolsResult::with_all_items(self.werkzeuge()))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, McpError> {
        self.aufrufen(request.name.as_ref(), request.arguments)
            .await
            .map(CallToolResponse::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use quiver_tools_kern::Zugang;

    fn ohne_zugang() -> Zugang {
        Zugang::mit_umgebung(&crate::werkzeug::Personio, |_| None)
    }

    #[test]
    fn das_profil_tool_hat_ein_objekt_schema() {
        // Ohne `"type": "object"` lehnt z. B. Hermes die ganze Tool-Liste ab.
        let server = PersonioServer::neu(ohne_zugang());
        for werkzeug in server.werkzeuge() {
            assert_eq!(
                werkzeug.input_schema.get("type"),
                Some(&serde_json::json!("object")),
                "{}",
                werkzeug.name
            );
        }
    }

    #[tokio::test]
    async fn ohne_zugang_gibt_es_nur_das_profil_und_den_hinweis() {
        let server = PersonioServer::neu(ohne_zugang());
        let werkzeuge = server.werkzeuge();
        assert_eq!(werkzeuge.len(), 1);
        assert_eq!(werkzeuge[0].name, "personio_profile");
        assert!(server.anmeldung().is_none());
        for name in ["personio_profile", "irgendein_werkzeug"] {
            let ergebnis = server.aufrufen(name, None).await.unwrap();
            let text = ergebnis.content[0].as_text().unwrap().text.clone();
            assert!(text.contains("Zugang fehlt"), "{name}: {text}");
        }
    }

    #[test]
    fn die_faehigkeiten_melden_tools_und_list_changed() {
        let zugang = Zugang::mit_umgebung(&crate::werkzeug::Personio, |name| {
            (name == "PERSONIO_CLIENT_ID").then(|| "client-1".to_string())
        });
        let server = PersonioServer::neu(zugang);
        let config = server.get_info();
        let tools = config.capabilities.tools.expect("keine Werkzeug-Fähigkeit");
        assert_eq!(tools.list_changed, Some(true));
        assert_eq!(config.server_info.name, "quiver-personio");
        assert_eq!(config.server_info.title.as_deref(), Some("Personio"));
        assert!(config
            .instructions
            .as_deref()
            .unwrap_or_default()
            .contains("quiver-Fenster"));
    }
}
