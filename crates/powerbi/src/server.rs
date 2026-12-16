// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Der eigene MCP-Server über stdio: zwei Werkzeuglisten, eine Anmeldung, ein
//! Schreibschalter.
//!
//! - **Schalter aus:** nur die Werkzeuge von Fabric IQ. Durch geht, was in der
//!   **festen** Liste [`LESEND`] steht – nicht, was die Gegenseite als lesend
//!   kennzeichnet (Härtung Paket 4, wie bei ZEP). Der Authoring-Server wird gar
//!   nicht angesprochen.
//! - **Schalter an:** zusätzlich alle Werkzeuge des Authoring-Servers.
//!
//! Die beiden Listen sind unabhängig: fällt das Bauen aus (z. B. weil die
//! Mandanteneinstellung fehlt), geht das Lesen weiter; `powerbi_profile` nennt
//! den Grund.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use quiver_tools_kern::mcp::{profile_antwort_mit, profile_tool, profile_tool_name};
use quiver_tools_kern::{antwort, hinweis_zugang, schalter_aus, schutz, Zugang, TITEL_SCHREIBEN};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, JsonObject, ListToolsResult,
    PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool, ToolAnnotations,
};
use rmcp::service::{NotificationContext, Peer, RequestContext};
use rmcp::{ErrorData as McpError, RoleServer, ServerHandler};
use tokio::sync::Notify;

use crate::anmeldung::{self, Anmeldung, BrowserWahl, TresorWahl, Ziel};
use crate::vermittler::{Quelle, Vermittler, VermittlerFehler};
use crate::werkzeug::{FELD_SCHREIBEN, TITEL};

/// Die Werkzeuge von Fabric IQ (Fassung V2), die nur lesen. Ein neuer Name
/// bleibt ohne Schreibschalter gesperrt, bis er hier geprüft aufgenommen ist.
pub const LESEND: &[&str] = &[
    "DiscoverArtifacts",
    "ResolveFabricItem",
    "GetReportMetadata",
    "GetSemanticModelSchema",
    "ValueSearch",
    "ExecuteQuery",
];

/// Vorsatz für ein Bau-Werkzeug, das so heißt wie ein lesendes.
const VORSATZ: &str = "authoring_";
/// Erster und längster Abstand, in dem eine fehlende Liste neu geholt wird.
const ABSTAND: Duration = Duration::from_secs(10);
const ABSTAND_HOECHSTENS: Duration = Duration::from_secs(300);

/// Was ein Server gerade anbietet.
#[derive(Debug, Clone)]
enum Stand {
    /// Noch nicht geholt.
    Offen,
    /// Geholt, wie der Server sie meldet.
    Da(Vec<Tool>),
    /// Nicht zu bekommen.
    Fehler(VermittlerFehler),
}

/// Ein Microsoft-Server samt seiner Werkzeugliste.
struct Anschluss {
    quelle: Quelle,
    vermittler: Vermittler,
    stand: Mutex<Stand>,
}

impl Anschluss {
    fn stand(&self) -> MutexGuard<'_, Stand> {
        self.stand
            .lock()
            .unwrap_or_else(|vergiftet| vergiftet.into_inner())
    }

    fn da(&self) -> bool {
        matches!(*self.stand(), Stand::Da(_))
    }

    /// Die Liste holen. Eine schon geholte bleibt bei einem Fehler stehen.
    async fn holen(&self) {
        let ergebnis = self.vermittler.werkzeuge().await;
        let mut stand = self.stand();
        match ergebnis {
            Ok(liste) => *stand = Stand::Da(liste),
            Err(fehler) => {
                tracing::warn!(%fehler, "Werkzeugliste nicht geholt");
                if !matches!(*stand, Stand::Da(_)) {
                    *stand = Stand::Fehler(fehler);
                }
            }
        }
    }
}

/// Ein Werkzeug in der eigenen Liste und wohin sein Aufruf geht.
struct Angebot {
    werkzeug: Tool,
    quelle: Quelle,
    /// Der Name beim Microsoft-Server.
    dort: String,
}

/// Die beiden Listen zusammenführen. Namen bleiben; nur ein Bau-Werkzeug, das
/// einen lesenden Namen trägt, bekommt den Vorsatz – sonst verdeckte eines das
/// andere.
fn zusammenfuehren(listen: Vec<(Quelle, Vec<Tool>)>) -> Vec<Angebot> {
    let mut angebote: Vec<Angebot> = Vec::new();
    for (quelle, liste) in listen {
        for mut werkzeug in liste {
            let dort = werkzeug.name.to_string();
            let vergeben = LESEND.contains(&dort.as_str())
                || angebote.iter().any(|angebot| angebot.werkzeug.name == dort);
            if quelle == Quelle::Bauen {
                if vergeben {
                    werkzeug.name = format!("{VORSATZ}{dort}").into();
                }
                kennzeichnen(&mut werkzeug);
            }
            angebote.push(Angebot {
                werkzeug,
                quelle,
                dort,
            });
        }
    }
    angebote
}

/// Sagt der Authoring-Server nichts zu einem Werkzeug, gilt es als verändernd.
fn kennzeichnen(werkzeug: &mut Tool) {
    let hinweise = werkzeug
        .annotations
        .get_or_insert_with(ToolAnnotations::default);
    let lesend = *hinweise.read_only_hint.get_or_insert(false);
    hinweise.destructive_hint.get_or_insert(!lesend);
}

struct Geteilt {
    zugang: Zugang,
    schreiben: bool,
    /// Leer, solange der Zugang fehlt.
    anschluesse: Vec<Anschluss>,
    aenderung: Arc<Notify>,
}

impl Geteilt {
    fn angebote(&self) -> Vec<Angebot> {
        zusammenfuehren(
            self.anschluesse
                .iter()
                .filter_map(|anschluss| match &*anschluss.stand() {
                    Stand::Da(liste) => Some((anschluss.quelle, liste.clone())),
                    Stand::Offen | Stand::Fehler(_) => None,
                })
                .collect(),
        )
    }

    /// Alle fehlenden Listen holen; `true`, wenn eine dazukam.
    async fn fehlende_holen(&self) -> bool {
        let mut neu = false;
        for anschluss in &self.anschluesse {
            if !anschluss.da() {
                anschluss.holen().await;
                neu |= anschluss.da();
            }
        }
        neu
    }

    fn vollstaendig(&self) -> bool {
        self.anschluesse.iter().all(Anschluss::da)
    }

    /// Der erste Grund, warum eine Liste fehlt.
    fn grund(&self) -> Option<VermittlerFehler> {
        self.anschluesse
            .iter()
            .find_map(|anschluss| match &*anschluss.stand() {
                Stand::Fehler(fehler) => Some(fehler.clone()),
                Stand::Offen | Stand::Da(_) => None,
            })
    }
}

/// Der Power-BI-Server.
pub struct PowerBiServer {
    geteilt: Arc<Geteilt>,
}

impl PowerBiServer {
    /// Ein Server über dem Zugang aus der Umgebung.
    pub fn neu(zugang: Zugang) -> PowerBiServer {
        let gebaut = zugang.profil().ok().and_then(|profil| {
            let ziel = Ziel::aus_profil(&profil)
                .inspect_err(|fehler| tracing::warn!(%fehler, "Kein Ziel für Power BI"))
                .ok()?;
            let anmeldung = anmeldung::bauen(
                &ziel,
                TresorWahl::aus_umgebung(),
                BrowserWahl::aus(),
                anmeldung::AUFRUF_WARTEN,
            )
            .inspect_err(|fehler| tracing::warn!(%fehler, "Anmeldung baut nicht"))
            .ok()?;
            Some((ziel, anmeldung))
        });
        PowerBiServer::mit_anmeldung(zugang, gebaut)
    }

    /// Wie [`PowerBiServer::neu`], mit fertiger Anmeldung (Tests).
    pub fn mit_anmeldung(zugang: Zugang, gebaut: Option<(Ziel, Anmeldung)>) -> PowerBiServer {
        let schreiben = schalter_aus(zugang.wert(FELD_SCHREIBEN));
        let aenderung = Arc::new(Notify::new());
        let quellen: &[Quelle] = match schreiben {
            true => &[Quelle::Lesen, Quelle::Bauen],
            false => &[Quelle::Lesen],
        };
        let anschluesse = match gebaut {
            None => Vec::new(),
            Some((ziel, anmeldung)) => quellen
                .iter()
                .map(|&quelle| Anschluss {
                    quelle,
                    vermittler: Vermittler::neu(
                        quelle,
                        &ziel,
                        anmeldung.clone(),
                        Arc::clone(&aenderung),
                    ),
                    stand: Mutex::new(Stand::Offen),
                })
                .collect(),
        };
        PowerBiServer {
            geteilt: Arc::new(Geteilt {
                zugang,
                schreiben,
                anschluesse,
                aenderung,
            }),
        }
    }

    /// Die Werkzeugliste, `powerbi_profile` zuletzt.
    pub fn werkzeuge(&self) -> Vec<Tool> {
        let mut liste: Vec<Tool> = self
            .geteilt
            .angebote()
            .into_iter()
            .map(|angebot| angebot.werkzeug)
            .collect();
        liste.push(profile_tool(&self.geteilt.zugang));
        liste
    }

    /// Fehlende Listen holen (Start, `tools/list`, vor einem Aufruf).
    pub async fn listen_holen(&self) {
        self.geteilt.fehlende_holen().await;
    }

    /// Ein Werkzeug aufrufen. Auch der Weg, den die Tests nehmen.
    pub async fn aufrufen(
        &self,
        name: &str,
        argumente: Option<JsonObject>,
    ) -> Result<CallToolResult, McpError> {
        let geteilt = &self.geteilt;
        if name == profile_tool_name(&geteilt.zugang) {
            return profile_antwort_mit(&geteilt.zugang, Some(&self.zustand()));
        }
        if geteilt.anschluesse.is_empty() {
            return Ok(antwort(hinweis_zugang(TITEL)));
        }
        // Ohne Schalter geht nur durch, was sicher liest – vor jeder Anfrage.
        if !geteilt.schreiben && !LESEND.contains(&name) {
            return Ok(antwort(schutz::hinweis_gesperrt(
                name,
                TITEL,
                TITEL_SCHREIBEN,
            )));
        }

        let finden = || {
            geteilt
                .angebote()
                .into_iter()
                .find(|angebot| angebot.werkzeug.name == name)
        };
        let mut angebot = finden();
        if angebot.is_none() && !geteilt.vollstaendig() {
            geteilt.fehlende_holen().await;
            angebot = finden();
        }
        let Some(angebot) = angebot else {
            return match geteilt.grund() {
                Some(fehler) => fehler_antwort(fehler),
                None => Err(McpError::invalid_params(
                    format!("Unbekanntes Werkzeug „{name}“."),
                    None,
                )),
            };
        };
        let Some(anschluss) = geteilt
            .anschluesse
            .iter()
            .find(|anschluss| anschluss.quelle == angebot.quelle)
        else {
            return Err(McpError::internal_error("Anschluss fehlt.", None));
        };
        let params =
            CallToolRequestParams::new(angebot.dort).with_arguments(argumente.unwrap_or_default());
        match anschluss.vermittler.aufrufen(params).await {
            Ok(ergebnis) => Ok(ergebnis),
            Err(fehler) => fehler_antwort(fehler),
        }
    }

    /// Der Zusatz unter `powerbi_profile`: was geht, was nicht, warum.
    fn zustand(&self) -> String {
        let mut zeilen: Vec<String> = self
            .geteilt
            .anschluesse
            .iter()
            .map(|anschluss| {
                let stand = match &*anschluss.stand() {
                    Stand::Offen => "noch nicht verbunden".to_string(),
                    Stand::Da(liste) => format!("bereit, {} Werkzeuge", liste.len()),
                    Stand::Fehler(fehler) => {
                        let text = fehler.to_string();
                        let vorne = format!("{}: ", anschluss.quelle.titel());
                        format!("nicht bereit – {}", text.trim_start_matches(&vorne))
                    }
                };
                format!("{}: {stand}", anschluss.quelle.titel())
            })
            .collect();
        if !self.geteilt.schreiben {
            zeilen.push(format!(
                "{}: aus – im quiver-Fenster unter Tools → {TITEL} das Feld „{TITEL_SCHREIBEN}“ \
                 einschalten",
                Quelle::Bauen.titel()
            ));
        }
        zeilen.join("\n")
    }

    /// Listen im Hintergrund nachführen: nach der Anmeldung im quiver-Fenster
    /// (ein anderer Prozess) und wenn ein Server `list_changed` meldet.
    fn nachfuehren(&self, peer: Peer<RoleServer>) {
        let geteilt = Arc::clone(&self.geteilt);
        tokio::spawn(async move {
            let mut abstand = ABSTAND;
            while !peer.is_transport_closed() {
                let vollstaendig = geteilt.vollstaendig();
                let gemeldet = tokio::select! {
                    _ = geteilt.aenderung.notified() => true,
                    _ = tokio::time::sleep(abstand), if !vollstaendig => false,
                };
                let neu = if gemeldet {
                    for anschluss in &geteilt.anschluesse {
                        anschluss.holen().await;
                    }
                    true
                } else {
                    geteilt.fehlende_holen().await
                };
                if neu {
                    abstand = ABSTAND;
                    if let Err(fehler) = peer.notify_tool_list_changed().await {
                        tracing::warn!(%fehler, "list_changed ließ sich nicht senden");
                    }
                } else if !matches!(geteilt.grund(), Some(VermittlerFehler::NichtAngemeldet)) {
                    // „Nicht angemeldet“ kostet kein Netz und soll schnell
                    // bemerken, dass der User geklickt hat; alles andere wartet.
                    abstand = (abstand * 2).min(ABSTAND_HOECHSTENS);
                }
            }
        });
    }
}

/// Fehlt die Anmeldung, ist das ein Text für den Agenten, kein MCP-Fehler.
fn fehler_antwort(fehler: VermittlerFehler) -> Result<CallToolResult, McpError> {
    match fehler {
        fehler if fehler.braucht_anmeldung() => Ok(antwort(fehler.to_string())),
        VermittlerFehler::Mcp(fehler) => Err(fehler),
        fehler => Err(McpError::internal_error(fehler.to_string(), None)),
    }
}

impl ServerHandler for PowerBiServer {
    fn get_info(&self) -> ServerConfig {
        let bauen = match self.geteilt.schreiben {
            true => {
                "Modelle bauen ist eingeschaltet: zuerst mit dem Semantikmodell in seinem \
                 Arbeitsbereich verbinden, dann lesen, dann ändern. Änderungen wirken sofort und \
                 lassen sich nicht immer zurücknehmen – vor größeren Umbauten den User nach einer \
                 Sicherung fragen. Berichtsseiten lassen sich nicht ändern."
            }
            false => {
                "Modelle bauen ist aus; der User schaltet es im quiver-Fenster unter Tools → \
                 Power BI mit „Schreiben erlauben“ ein."
            }
        };
        ServerConfig::new(
            ServerCapabilities::builder()
                .enable_tools()
                .enable_tool_list_changed()
                .build(),
        )
        .with_server_info(quiver_tools_kern::mcp::server_info(&self.geteilt.zugang))
        .with_instructions(format!(
            "Power BI über die offiziellen Microsoft-Server. Lesen: Bericht oder Semantikmodell \
             mit DiscoverArtifacts suchen oder eine Adresse mit ResolveFabricItem auflösen, das \
             Schema holen, dann mit ExecuteQuery in DAX abfragen (ohne maxRows höchstens 250 \
             Zeilen). {bauen} Fehlt die Anmeldung, sagt das jedes Werkzeug als Text."
        ))
    }

    async fn on_initialized(&self, context: NotificationContext<RoleServer>) {
        if !self.geteilt.anschluesse.is_empty() {
            self.nachfuehren(context.peer);
        }
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, McpError> {
        self.listen_holen().await;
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

    fn werkzeug(name: &str, hinweise: Option<ToolAnnotations>) -> Tool {
        let mut werkzeug = Tool::new(name.to_string(), "", JsonObject::new());
        werkzeug.annotations = hinweise;
        werkzeug
    }

    #[test]
    fn gleiche_namen_verdecken_sich_nicht() {
        let angebote = zusammenfuehren(vec![
            (Quelle::Lesen, vec![werkzeug("ExecuteQuery", None)]),
            (
                Quelle::Bauen,
                vec![werkzeug("ExecuteQuery", None), werkzeug("measures", None)],
            ),
        ]);
        let namen: Vec<_> = angebote
            .iter()
            .map(|angebot| (angebot.werkzeug.name.to_string(), angebot.dort.as_str()))
            .collect();
        assert_eq!(
            namen,
            [
                ("ExecuteQuery".to_string(), "ExecuteQuery"),
                ("authoring_ExecuteQuery".to_string(), "ExecuteQuery"),
                ("measures".to_string(), "measures"),
            ]
        );
    }

    #[test]
    fn ein_bauwerkzeug_ohne_kennzeichnung_gilt_als_veraendernd() {
        let mut stumm = werkzeug("measures", None);
        kennzeichnen(&mut stumm);
        let hinweise = stumm.annotations.unwrap();
        assert_eq!(hinweise.read_only_hint, Some(false));
        assert_eq!(hinweise.destructive_hint, Some(true));

        // Was der Server sagt, bleibt stehen.
        let mut lesend = werkzeug(
            "list",
            Some(ToolAnnotations::from_raw(
                None,
                Some(true),
                None,
                None,
                None,
            )),
        );
        kennzeichnen(&mut lesend);
        let hinweise = lesend.annotations.unwrap();
        assert_eq!(hinweise.read_only_hint, Some(true));
        assert_eq!(hinweise.destructive_hint, Some(false));
    }

    #[tokio::test]
    async fn ohne_zugang_kommt_der_hinweis() {
        let zugang = Zugang::mit_umgebung(&crate::PowerBi, |_| None);
        let server = PowerBiServer::neu(zugang);
        assert_eq!(server.werkzeuge().len(), 1);
        for name in ["powerbi_profile", "ExecuteQuery"] {
            let ergebnis = server.aufrufen(name, None).await.unwrap();
            let text = &ergebnis.content[0].as_text().unwrap().text;
            assert!(text.contains("Zugang fehlt"), "{name}: {text}");
        }
    }
}
