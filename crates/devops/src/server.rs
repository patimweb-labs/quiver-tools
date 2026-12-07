// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Der MCP-Server: 27 Werkzeuge über stdio (Aufgabe 09).
//!
//! Achtzehn lesende Werkzeuge (`read_only_hint`) und neun verändernde
//! (`destructive_hint`, brauchen den Schalter `schreiben`) – dazu aus dem Kern
//! `devops_profile`. Die Organisationen kommen aus `QUIVER_ACCESS` (mehrere je
//! Werkzeug). Fehlt die Liste, antwortet jedes Werkzeug mit dem Hinweis auf das
//! quiver-Fenster – **kein** MCP-Fehler. Jedes Werkzeug nimmt `verbindung`; bei
//! genau einer Organisation darf der Name fehlen.
//!
//! Drei Regeln stehen **vor** jeder Anfrage (Aufgabe 09):
//!
//! | Regel | Wirkung |
//! |---|---|
//! | `schreiben` je Organisation (Standard aus) | verändernde Werkzeuge antworten ohne Anfrage |
//! | Projekt aus dem Zugang oder je Aufruf | fehlt beides, kommt ein Hinweis ohne Anfrage |
//! | PAT nur in der Kopfzeile | keine Antwort, kein Fehler und kein Log nennt ihn |

use std::any::Any;
use std::time::{Duration, Instant};

use quiver_tools_kern::mcp::profile_tool;
use quiver_tools_kern::{antwort, hinweis_zugang, OhneProfil, Zugang};
use rmcp::handler::server::tool::schema_for_type;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, JsonObject, ListToolsResult,
    PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool, ToolAnnotations,
};
use rmcp::schemars::JsonSchema;
use rmcp::service::RequestContext;
use rmcp::{ErrorData as McpError, RoleServer, ServerHandler};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::client::{self, verbindungsdaten, Anfrage, Client, Methode, API_KOMMENTARE};
use crate::daten;
use crate::fehler::DevopsFehler;
use crate::format;
use crate::organisationen::{AuswahlFehler, Organisation, SammelFehler, Sammlung};
use crate::werkzeug::{MEHRFACH_EINZAHL, MEHRFACH_TITEL, TITEL};
use crate::wiql;

/// `GET _apis/projects`.
const PROJEKTE: &str = "_apis/projects";

/// Artikel-Link einer Pull-Request-Verknüpfung am Arbeitsitem.
const ARTEFAKT_LINK: &str = "ArtifactLink";

/// So lange wartet `devops_pull_request_abschliessen` höchstens auf `completed`.
const ABSCHLUSS_FRIST: Duration = Duration::from_secs(20);

/// Der Abstand zwischen zwei Blicken auf den Pull Request.
const ABSCHLUSS_TAKT: Duration = Duration::from_secs(1);

/// Was ein Werkzeug zurückgibt.
type Ergebnis = Result<CallToolResult, McpError>;

/// Der DevOps-Server: die Organisationen und die Werkzeugliste.
pub struct DevopsServer {
    /// Der Zugang des Kerns; bei `mehrfach` ohne Felder, aber mit Titel.
    zugang: Zugang,
    organisationen: Result<Sammlung, SammelFehler>,
}

impl DevopsServer {
    /// Der Normalfall: alles aus der Umgebung (`QUIVER_ACCESS`).
    pub fn neu(zugang: Zugang) -> Self {
        DevopsServer {
            zugang,
            organisationen: Sammlung::aus_umgebung(),
        }
    }

    /// Feste Teile (Tests und Sonderfälle), ohne Prozessumgebung.
    pub fn mit(zugang: Zugang, organisationen: Result<Sammlung, SammelFehler>) -> Self {
        DevopsServer {
            zugang,
            organisationen,
        }
    }

    /// Alle Werkzeuge, wie `tools/list` sie meldet.
    pub fn werkzeuge(&self) -> Vec<Tool> {
        let mut alle = self.lesende_werkzeuge();
        alle.extend(self.schreibende_werkzeuge());
        // `devops_profile` kommt aus dem Kern: bei jedem Tool dasselbe lesende
        // Werkzeug.
        alle.push(profile_tool(&self.zugang));
        alle
    }

    /// Die achtzehn lesenden Werkzeuge.
    fn lesende_werkzeuge(&self) -> Vec<Tool> {
        vec![
            lesend::<StatusParam>(
                "devops_status",
                "Organisations",
                "Lists the Azure DevOps organisations configured in the quiver window: name, \
                 address, default project and whether `write` is on. Opens no connection and shows \
                 no PAT.",
            ),
            lesend::<VerbindungParam>(
                "devops_testen",
                "Check sign-in",
                "Signs in with the PAT and returns who is signed in. Without `connection` it checks \
                 every organisation. A rejected PAT is not retried.",
            ),
            lesend::<VerbindungParam>(
                "devops_projekte",
                "Projects",
                "Lists the projects of the organisation: name, state, visibility.",
            ),
            lesend::<SucheParam>(
                "devops_workitems_suchen",
                "Search work items",
                "Searches work items. Either with a ready-made `wiql` or conveniently via `text`, \
                 `status`, `type` and `assigned_to_me`; the WIQL is built from those. `top` \
                 defaults to 50 and is at most 200. Returns id, type, state, title and assignment.",
            ),
            lesend::<ItemParam>(
                "devops_workitem",
                "Work item",
                "One work item with its fields, description, acceptance criteria and links. Long \
                 texts are shortened via `max_chars` (default 4000).",
            ),
            lesend::<ItemParam>(
                "devops_workitem_kommentare",
                "Comments",
                "All comments of a work item with author, date and text (shortened via `max_chars`, \
                 default 4000).",
            ),
            lesend::<ProjektParam>(
                "devops_workitem_typen",
                "Work item types",
                "The work item types of the project with their short name and allowed states. Ask \
                 which types exist before creating one.",
            ),
            lesend::<IterationenParam>(
                "devops_iterationen",
                "Iterations",
                "The iterations (sprints) of a team with path, date range and time frame. With \
                 `current` only the running one. `team` is required.",
            ),
            lesend::<IterationsitemsParam>(
                "devops_iteration_workitems",
                "Work items of an iteration",
                "The work items of an iteration with id, type, state, title and assignment.",
            ),
            lesend::<ProjektParam>(
                "devops_repos",
                "Repositories",
                "The Git repositories of the project with their default branch and size.",
            ),
            lesend::<BranchesParam>(
                "devops_branches",
                "Branches",
                "The branches of a repository with their short SHA and creator.",
            ),
            lesend::<PullRequestsParam>(
                "devops_pull_requests",
                "Pull Requests",
                "Pull Requests des Projekts (oder eines Repositories). `status` ist \
                 standardmäßig active; `ersteller` filtert nach dem Anzeigenamen.",
            ),
            lesend::<PullRequestParam>(
                "devops_pull_request",
                "Pull Request",
                "Ein Pull Request mit Beschreibung, Prüfern und Stimmen, verknüpften \
                 Arbeitsitems und höchstens 20 Commits.",
            ),
            lesend::<PullRequestParam>(
                "devops_pull_request_threads",
                "Pull request threads",
                "The comment threads of a pull request, without the system threads DevOps adds \
                 (votes, pushes).",
            ),
            lesend::<ProjektParam>(
                "devops_pipelines",
                "Pipelines",
                "The YAML pipelines of the project with their name and folder.",
            ),
            lesend::<LaeufeParam>(
                "devops_laeufe",
                "Runs",
                "The latest runs (builds) of a project, optionally per pipeline and branch. `top` \
                 defaults to 10.",
            ),
            lesend::<LaufParam>(
                "devops_lauf",
                "Run",
                "One run with state, times and the timeline; the failed steps are named together \
                 with their log number.",
            ),
            lesend::<LogParam>(
                "devops_lauf_log",
                "Run log",
                "The end of a step's log, by default the last 200 lines. The log number is shown by \
                 `devops_lauf`.",
            ),
        ]
    }

    /// Die neun verändernden Werkzeuge (brauchen `schreiben`).
    fn schreibende_werkzeuge(&self) -> Vec<Tool> {
        vec![
            schreibend::<AnlegenParam>(
                "devops_workitem_anlegen",
                "Create work item",
                "Creates a work item: type, title, optionally description, assignment, area, \
                 iteration and a parent work item. Needs the `write` switch.",
            ),
            schreibend::<AendernParam>(
                "devops_workitem_aendern",
                "Change work item",
                "Changes fields of a work item: any fields as a list of `{field, value}`, or \
                 conveniently `status`, `title`, `assigned_to`.",
            ),
            schreibend::<KommentarParam>(
                "devops_workitem_kommentieren",
                "Comment on work item",
                "Writes a comment on a work item.",
            ),
            schreibend::<VerknuepfenParam>(
                "devops_workitem_verknuepfen",
                "Link work items",
                "Links two work items (`kind` `parent`, `child` or `related`) or removes the link \
                 again (`remove`).",
            ),
            schreibend::<PrAnlegenParam>(
                "devops_pull_request_anlegen",
                "Create pull request",
                "Creates a pull request: source, target, title, description, draft flag and \
                 optionally work items to link.",
            ),
            schreibend::<PrKommentarParam>(
                "devops_pull_request_kommentieren",
                "Comment on pull request",
                "Starts a new comment thread on a pull request or answers inside an existing thread \
                 using `thread`.",
            ),
            schreibend::<AbstimmenParam>(
                "devops_pull_request_abstimmen",
                "Vote on pull request",
                "Votes on a pull request: `approve`, `approve-with-suggestions`, `wait`, `reject` \
                 or `reset`. The vote counts for the signed-in user.",
            ),
            schreibend::<AbschliessenParam>(
                "devops_pull_request_abschliessen",
                "Complete pull request",
                "Completes a pull request the way \"Complete\" in the portal does: merges into the \
                 target branch with the chosen `merge_strategy`, optionally deletes the source \
                 branch, and leaves work items alone unless `transition_work_items` is set. It \
                 reads the pull request first and refuses drafts, conflicts, unfinished policies \
                 and a stand that is no longer current; the answer names what DevOps said. It \
                 bypasses no policy. With `auto_complete` it only arms auto-complete, so DevOps \
                 merges once reviewers and builds are green.",
            ),
            schreibend::<PipelineParam>(
                "devops_pipeline_starten",
                "Start pipeline",
                "Starts a pipeline on a branch, with variables and template parameters.",
            ),
        ]
    }

    /// Ein Werkzeug aufrufen. Auch der Weg, den die Tests nehmen.
    pub async fn aufrufen(&self, name: &str, argumente: Option<JsonObject>) -> Ergebnis {
        match name {
            "devops_status" => self.status(argumente),
            "devops_testen" => self.testen(argumente).await,
            "devops_projekte" => self.projekte(argumente).await,
            "devops_workitems_suchen" => self.workitems_suchen(argumente).await,
            "devops_workitem" => self.workitem(argumente).await,
            "devops_workitem_kommentare" => self.workitem_kommentare(argumente).await,
            "devops_workitem_typen" => self.workitem_typen(argumente).await,
            "devops_iterationen" => self.iterationen(argumente).await,
            "devops_iteration_workitems" => self.iteration_workitems(argumente).await,
            "devops_repos" => self.repos(argumente).await,
            "devops_branches" => self.branches(argumente).await,
            "devops_pull_requests" => self.pull_requests(argumente).await,
            "devops_pull_request" => self.pull_request(argumente).await,
            "devops_pull_request_threads" => self.pull_request_threads(argumente).await,
            "devops_pipelines" => self.pipelines(argumente).await,
            "devops_laeufe" => self.laeufe(argumente).await,
            "devops_lauf" => self.lauf(argumente).await,
            "devops_lauf_log" => self.lauf_log(argumente).await,
            "devops_workitem_anlegen" => self.workitem_anlegen(argumente).await,
            "devops_workitem_aendern" => self.workitem_aendern(argumente).await,
            "devops_workitem_kommentieren" => self.workitem_kommentieren(argumente).await,
            "devops_workitem_verknuepfen" => self.workitem_verknuepfen(argumente).await,
            "devops_pull_request_anlegen" => self.pull_request_anlegen(argumente).await,
            "devops_pull_request_kommentieren" => self.pull_request_kommentieren(argumente).await,
            "devops_pull_request_abstimmen" => self.pull_request_abstimmen(argumente).await,
            "devops_pull_request_abschliessen" => self.pull_request_abschliessen(argumente).await,
            "devops_pipeline_starten" => self.pipeline_starten(argumente).await,
            "devops_profile" => self.profile(argumente),
            sonst => Err(McpError::invalid_params(
                format!("Unbekanntes Werkzeug „{sonst}“."),
                None,
            )),
        }
    }

    /// `devops_profile`: bei einer Organisationsliste sind „die Angaben“ die
    /// Organisationen.
    fn profile(&self, roh: Option<JsonObject>) -> Ergebnis {
        self.status(roh)
    }

    /// Die Liste der Organisationen oder ein Fehler ohne ihren Inhalt.
    fn sammlung(&self) -> Result<&Sammlung, McpError> {
        self.organisationen.as_ref().map_err(|fehler| {
            McpError::invalid_params(
                format!("{fehler} – bitte im quiver-Fenster unter Tools → {TITEL} prüfen."),
                None,
            )
        })
    }

    /// Die gewünschte Organisation; fehlt die Liste, kommt der Hinweis.
    fn waehlen(&self, name: Option<&str>) -> Result<Organisation, OhneProfil> {
        let sammlung = self.sammlung().map_err(OhneProfil::Fehler)?;
        if sammlung.ist_leer() {
            return Err(OhneProfil::Hinweis(antwort(hinweis_zugang(TITEL))));
        }
        sammlung
            .waehlen(name)
            .cloned()
            .map_err(|fehler: AuswahlFehler| {
                OhneProfil::Fehler(McpError::invalid_params(fehler.to_string(), None))
            })
    }

    /// Die Organisation – aber nur, wenn der Schalter „schreiben“ an ist.
    ///
    /// Ist er aus, kommt der Hinweis **ohne** Anfrage an Azure DevOps.
    fn schreiben_erlaubt(&self, name: Option<&str>) -> Result<Organisation, OhneProfil> {
        let organisation = self.waehlen(name)?;
        if !organisation.schreiben_erlaubt() {
            return Err(OhneProfil::Hinweis(antwort(format::schreiben_aus(
                &organisation.name,
            ))));
        }
        Ok(organisation)
    }

    /// Das Projekt: aus dem Aufruf, sonst aus dem Zugang, sonst ein Hinweis.
    fn projekt(
        &self,
        organisation: &Organisation,
        genannt: Option<&str>,
    ) -> Result<String, OhneProfil> {
        organisation
            .projekt(genannt)
            .ok_or_else(|| OhneProfil::Hinweis(antwort(format::projekt_fehlt(&organisation.name))))
    }

    /// Ein Client für diese Organisation, oder ein MCP-Fehler ohne PAT.
    fn client(organisation: &Organisation) -> Result<Client, McpError> {
        Client::neu(organisation).map_err(fehler_zu_mcp)
    }

    /// Die Felder mehrerer Arbeitsitems holen (`workitemsbatch`).
    async fn batch(
        &self,
        client: &Client,
        projekt: &str,
        ids: &[i64],
    ) -> Result<Value, DevopsFehler> {
        if ids.is_empty() {
            return Ok(json!({ "count": 0, "value": [] }));
        }
        let rumpf = json!({
            "ids": ids,
            "fields": wiql::FELDER,
            "errorPolicy": "omit",
        });
        client
            .json(&Anfrage::post(
                format!("{}/_apis/wit/workitemsbatch", client::kodieren(projekt)),
                rumpf.to_string(),
            ))
            .await
    }

    // ------------------------------------------------------------- lesend

    fn status(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: StatusParam = argumente(roh)?;
        let sammlung = self.sammlung()?;
        if sammlung.ist_leer() {
            return Ok(antwort(hinweis_zugang(TITEL)));
        }
        let gewaehlt: Vec<Organisation> = match p.verbindung.as_deref() {
            Some(name) => vec![sammlung
                .waehlen(Some(name))
                .map_err(|fehler| McpError::invalid_params(fehler.to_string(), None))?
                .clone()],
            None => sammlung.alle().to_vec(),
        };
        Ok(antwort(format::status(&gewaehlt)))
    }

    async fn testen(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: VerbindungParam = argumente(roh)?;
        let sammlung = self.sammlung()?;
        if sammlung.ist_leer() {
            return Ok(antwort(hinweis_zugang(TITEL)));
        }
        // Ohne Namen: alle Organisationen prüfen. Mit Namen: genau die eine.
        let organisationen: Vec<Organisation> = match p.verbindung.as_deref() {
            Some(name) => vec![sammlung
                .waehlen(Some(name))
                .map_err(|fehler| McpError::invalid_params(fehler.to_string(), None))?
                .clone()],
            None => sammlung.alle().to_vec(),
        };

        let mut zeilen = Vec::new();
        for organisation in &organisationen {
            let client = Self::client(organisation)?;
            // Der Endpunkt ist Vorschau: der Aufruf kommt aus dem Client, damit
            // die `api-version` nirgends vergessen werden kann.
            let geantwortet = client
                .json(&verbindungsdaten())
                .await
                .map_err(fehler_zu_mcp)?;
            zeilen.push(format::testen(organisation, &geantwortet));
        }
        Ok(antwort(zeilen.join("\n\n")))
    }

    async fn projekte(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: VerbindungParam = argumente(roh)?;
        let organisation = match self.waehlen(p.verbindung.as_deref()) {
            Ok(organisation) => organisation,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let client = Self::client(&organisation)?;
        let geantwortet = client
            .json(&Anfrage::holen(PROJEKTE))
            .await
            .map_err(fehler_zu_mcp)?;
        Ok(antwort(format::projekte(&organisation.name, &geantwortet)))
    }

    async fn workitems_suchen(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: SucheParam = argumente(roh)?;
        let organisation = match self.waehlen(p.verbindung.as_deref()) {
            Ok(organisation) => organisation,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let projekt = match self.projekt(&organisation, p.projekt.as_deref()) {
            Ok(projekt) => projekt,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let top = wiql::top(p.top);
        let abfrage = match p
            .wiql
            .as_deref()
            .map(str::trim)
            .filter(|wiql| !wiql.is_empty())
        {
            Some(wiql) => wiql.to_string(),
            None => wiql::bauen(
                &projekt,
                &wiql::Komfort {
                    text: p.text.as_deref(),
                    zugewiesen_an_mich: p.zugewiesen_an_mich.unwrap_or(false),
                    status: p.status.as_deref(),
                    typ: p.typ.as_deref(),
                },
            ),
        };

        let client = Self::client(&organisation)?;
        let treffer = client
            .json(
                &Anfrage::post(
                    format!("{}/_apis/wit/wiql", client::kodieren(&projekt)),
                    json!({ "query": abfrage }).to_string(),
                )
                .mit_abfrage("$top", top.to_string()),
            )
            .await
            .map_err(fehler_zu_mcp)?;

        let ids: Vec<i64> = daten::liste(&treffer, "workItems")
            .iter()
            .filter_map(|eintrag| daten::zahl(eintrag, "id"))
            .take(top)
            .collect();
        let items = self
            .batch(&client, &projekt, &ids)
            .await
            .map_err(fehler_zu_mcp)?;
        Ok(antwort(format::arbeitsitems(
            &format!("Arbeitsitems in {projekt}"),
            &items,
        )))
    }

    async fn workitem(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: ItemParam = argumente(roh)?;
        let organisation = match self.waehlen(p.verbindung.as_deref()) {
            Ok(organisation) => organisation,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let client = Self::client(&organisation)?;
        let geantwortet = client
            .json(
                &Anfrage::holen(format!("_apis/wit/workitems/{}", p.id))
                    .mit_abfrage("$expand", "relations"),
            )
            .await
            .map_err(fehler_zu_mcp)?;
        Ok(antwort(format::arbeitsitem(
            &geantwortet,
            zeichen(p.max_zeichen),
        )))
    }

    async fn workitem_kommentare(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: ItemParam = argumente(roh)?;
        let organisation = match self.waehlen(p.verbindung.as_deref()) {
            Ok(organisation) => organisation,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let projekt = match self.projekt(&organisation, p.projekt.as_deref()) {
            Ok(projekt) => projekt,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let client = Self::client(&organisation)?;
        let geantwortet = client
            .json(
                &Anfrage::holen(format!(
                    "{}/_apis/wit/workItems/{}/comments",
                    client::kodieren(&projekt),
                    p.id
                ))
                .mit_abfrage("api-version", API_KOMMENTARE)
                .mit_abfrage("$top", "200"),
            )
            .await
            .map_err(fehler_zu_mcp)?;
        Ok(antwort(format::kommentare(
            p.id,
            &geantwortet,
            zeichen(p.max_zeichen),
        )))
    }

    async fn workitem_typen(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: ProjektParam = argumente(roh)?;
        let organisation = match self.waehlen(p.verbindung.as_deref()) {
            Ok(organisation) => organisation,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let projekt = match self.projekt(&organisation, p.projekt.as_deref()) {
            Ok(projekt) => projekt,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let client = Self::client(&organisation)?;
        let geantwortet = client
            .json(&Anfrage::holen(format!(
                "{}/_apis/wit/workitemtypes",
                client::kodieren(&projekt)
            )))
            .await
            .map_err(fehler_zu_mcp)?;
        Ok(antwort(format::arbeitsitem_typen(&geantwortet)))
    }

    async fn iterationen(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: IterationenParam = argumente(roh)?;
        let organisation = match self.waehlen(p.verbindung.as_deref()) {
            Ok(organisation) => organisation,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let projekt = match self.projekt(&organisation, p.projekt.as_deref()) {
            Ok(projekt) => projekt,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let Some(team) = team(&p.team) else {
            return Ok(antwort(format::team_fehlt()));
        };

        let mut anfrage = Anfrage::holen(format!(
            "{}/{}/_apis/work/teamsettings/iterations",
            client::kodieren(&projekt),
            client::kodieren(&team)
        ));
        if p.aktuell.unwrap_or(false) {
            anfrage = anfrage.mit_abfrage("$timeframe", "current");
        }
        let client = Self::client(&organisation)?;
        let geantwortet = client.json(&anfrage).await.map_err(fehler_zu_mcp)?;
        Ok(antwort(format::iterationen(&geantwortet)))
    }

    async fn iteration_workitems(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: IterationsitemsParam = argumente(roh)?;
        let organisation = match self.waehlen(p.verbindung.as_deref()) {
            Ok(organisation) => organisation,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let projekt = match self.projekt(&organisation, p.projekt.as_deref()) {
            Ok(projekt) => projekt,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let Some(team) = team(&p.team) else {
            return Ok(antwort(format::team_fehlt()));
        };
        let iteration = pflicht(&p.iteration, "iteration")?;

        let client = Self::client(&organisation)?;
        let geantwortet = client
            .json(&Anfrage::holen(format!(
                "{}/{}/_apis/work/teamsettings/iterations/{}/workitems",
                client::kodieren(&projekt),
                client::kodieren(&team),
                client::kodieren(iteration)
            )))
            .await
            .map_err(fehler_zu_mcp)?;
        let ids: Vec<i64> = daten::liste(&geantwortet, "workItemRelations")
            .iter()
            .filter_map(|relation| daten::zahl(relation, "target.id"))
            .collect();
        let items = self
            .batch(&client, &projekt, &ids)
            .await
            .map_err(fehler_zu_mcp)?;
        Ok(antwort(format::arbeitsitems(
            &format!("Arbeitsitems der Iteration {iteration} ({team})"),
            &items,
        )))
    }

    async fn repos(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: ProjektParam = argumente(roh)?;
        let organisation = match self.waehlen(p.verbindung.as_deref()) {
            Ok(organisation) => organisation,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let projekt = match self.projekt(&organisation, p.projekt.as_deref()) {
            Ok(projekt) => projekt,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let client = Self::client(&organisation)?;
        let geantwortet = client
            .json(&Anfrage::holen(format!(
                "{}/_apis/git/repositories",
                client::kodieren(&projekt)
            )))
            .await
            .map_err(fehler_zu_mcp)?;
        Ok(antwort(format::repos(&geantwortet)))
    }

    async fn branches(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: BranchesParam = argumente(roh)?;
        let organisation = match self.waehlen(p.verbindung.as_deref()) {
            Ok(organisation) => organisation,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let projekt = match self.projekt(&organisation, p.projekt.as_deref()) {
            Ok(projekt) => projekt,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let repo = pflicht(&p.repo, "repo")?;
        let client = Self::client(&organisation)?;
        let geantwortet = client
            .json(
                &Anfrage::holen(format!(
                    "{}/_apis/git/repositories/{}/refs",
                    client::kodieren(&projekt),
                    client::kodieren(repo)
                ))
                .mit_abfrage("filter", "heads/"),
            )
            .await
            .map_err(fehler_zu_mcp)?;
        Ok(antwort(format::branches(repo, &geantwortet)))
    }

    async fn pull_requests(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: PullRequestsParam = argumente(roh)?;
        let organisation = match self.waehlen(p.verbindung.as_deref()) {
            Ok(organisation) => organisation,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let projekt = match self.projekt(&organisation, p.projekt.as_deref()) {
            Ok(projekt) => projekt,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let status = p
            .status
            .as_deref()
            .map(str::trim)
            .filter(|status| !status.is_empty())
            .unwrap_or("active");

        // `ersteller` filtert lokal: DevOps kennt in der Abfrage nur eine
        // Ersteller-ID, keinen Anzeigenamen.
        let anfrage = match p.repo.as_deref().map(str::trim).filter(|r| !r.is_empty()) {
            Some(repo) => Anfrage::holen(format!(
                "{}/_apis/git/repositories/{}/pullrequests",
                client::kodieren(&projekt),
                client::kodieren(repo)
            )),
            None => Anfrage::holen(format!(
                "{}/_apis/git/pullrequests",
                client::kodieren(&projekt)
            )),
        }
        .mit_abfrage("searchCriteria.status", status)
        .mit_abfrage("$top", p.top.unwrap_or(100).clamp(1, 500).to_string());

        let client = Self::client(&organisation)?;
        let mut geantwortet = client.json(&anfrage).await.map_err(fehler_zu_mcp)?;
        if let Some(ersteller) = p.ersteller.as_deref().map(str::trim) {
            if !ersteller.is_empty() {
                geantwortet = filtern_nach_ersteller(&geantwortet, ersteller);
            }
        }
        Ok(antwort(format::pull_requests(&geantwortet)))
    }

    async fn pull_request(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: PullRequestParam = argumente(roh)?;
        let organisation = match self.waehlen(p.verbindung.as_deref()) {
            Ok(organisation) => organisation,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let projekt = match self.projekt(&organisation, p.projekt.as_deref()) {
            Ok(projekt) => projekt,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let client = Self::client(&organisation)?;
        let pr = client
            .json(&Anfrage::holen(format!(
                "{}/_apis/git/pullrequests/{}",
                client::kodieren(&projekt),
                p.id
            )))
            .await
            .map_err(fehler_zu_mcp)?;

        // Das Repo steht im Pull Request; ohne Repo gibt es keine Commits.
        let repo = p
            .repo
            .as_deref()
            .map(str::trim)
            .filter(|repo| !repo.is_empty())
            .map(str::to_string)
            .or_else(|| daten::repo_von_pull_request(&pr));
        let (commits, items) = match repo {
            Some(repo) => {
                let basis = format!(
                    "{}/_apis/git/repositories/{}/pullRequests/{}",
                    client::kodieren(&projekt),
                    client::kodieren(&repo),
                    p.id
                );
                let commits = client
                    .json(&Anfrage::holen(format!("{basis}/commits")).mit_abfrage("$top", "20"))
                    .await
                    .map_err(fehler_zu_mcp)?;
                let items = client
                    .json(&Anfrage::holen(format!("{basis}/workitems")))
                    .await
                    .map_err(fehler_zu_mcp)?;
                (commits, items)
            }
            None => (json!({ "value": [] }), json!({ "value": [] })),
        };
        Ok(antwort(format::pull_request(
            &pr,
            &commits,
            &items,
            zeichen(p.max_zeichen),
        )))
    }

    async fn pull_request_threads(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: PullRequestParam = argumente(roh)?;
        let organisation = match self.waehlen(p.verbindung.as_deref()) {
            Ok(organisation) => organisation,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let projekt = match self.projekt(&organisation, p.projekt.as_deref()) {
            Ok(projekt) => projekt,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let client = Self::client(&organisation)?;
        let repo = match p.repo.as_deref().map(str::trim).filter(|r| !r.is_empty()) {
            Some(repo) => repo.to_string(),
            None => {
                // Ohne `repo`: aus dem Pull Request holen.
                let pr = client
                    .json(&Anfrage::holen(format!(
                        "{}/_apis/git/pullrequests/{}",
                        client::kodieren(&projekt),
                        p.id
                    )))
                    .await
                    .map_err(fehler_zu_mcp)?;
                match daten::repo_von_pull_request(&pr) {
                    Some(repo) => repo,
                    None => {
                        return Err(McpError::invalid_params(
                            "Das Repository des Pull Requests ist unbekannt – bitte `repo` \
                             angeben."
                                .to_string(),
                            None,
                        ))
                    }
                }
            }
        };
        let geantwortet = client
            .json(&Anfrage::holen(format!(
                "{}/_apis/git/repositories/{}/pullRequests/{}/threads",
                client::kodieren(&projekt),
                client::kodieren(&repo),
                p.id
            )))
            .await
            .map_err(fehler_zu_mcp)?;
        Ok(antwort(format::threads(
            p.id,
            &geantwortet,
            zeichen(p.max_zeichen),
        )))
    }

    async fn pipelines(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: ProjektParam = argumente(roh)?;
        let organisation = match self.waehlen(p.verbindung.as_deref()) {
            Ok(organisation) => organisation,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let projekt = match self.projekt(&organisation, p.projekt.as_deref()) {
            Ok(projekt) => projekt,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let client = Self::client(&organisation)?;
        let geantwortet = client
            .json(&Anfrage::holen(format!(
                "{}/_apis/pipelines",
                client::kodieren(&projekt)
            )))
            .await
            .map_err(fehler_zu_mcp)?;
        Ok(antwort(format::pipelines(&geantwortet)))
    }

    async fn laeufe(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: LaeufeParam = argumente(roh)?;
        let organisation = match self.waehlen(p.verbindung.as_deref()) {
            Ok(organisation) => organisation,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let projekt = match self.projekt(&organisation, p.projekt.as_deref()) {
            Ok(projekt) => projekt,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let mut anfrage =
            Anfrage::holen(format!("{}/_apis/build/builds", client::kodieren(&projekt)))
                .mit_abfrage("$top", p.top.unwrap_or(10).clamp(1, 200).to_string());
        if let Some(pipeline) = p.pipeline {
            anfrage = anfrage.mit_abfrage("definitions", pipeline.to_string());
        }
        if let Some(branch) = p.branch.as_deref().map(str::trim) {
            if !branch.is_empty() {
                anfrage = anfrage.mit_abfrage("branchName", ref_name(branch));
            }
        }
        let client = Self::client(&organisation)?;
        let geantwortet = client.json(&anfrage).await.map_err(fehler_zu_mcp)?;
        Ok(antwort(format::laeufe(&geantwortet)))
    }

    async fn lauf(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: LaufParam = argumente(roh)?;
        let organisation = match self.waehlen(p.verbindung.as_deref()) {
            Ok(organisation) => organisation,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let projekt = match self.projekt(&organisation, p.projekt.as_deref()) {
            Ok(projekt) => projekt,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let client = Self::client(&organisation)?;
        let basis = format!(
            "{}/_apis/build/builds/{}",
            client::kodieren(&projekt),
            p.lauf
        );
        let lauf = client
            .json(&Anfrage::holen(&basis))
            .await
            .map_err(fehler_zu_mcp)?;
        let zeitachse = client
            .json(&Anfrage::holen(format!("{basis}/timeline")))
            .await
            .map_err(fehler_zu_mcp)?;
        Ok(antwort(format::lauf(&lauf, Some(&zeitachse))))
    }

    async fn lauf_log(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: LogParam = argumente(roh)?;
        let organisation = match self.waehlen(p.verbindung.as_deref()) {
            Ok(organisation) => organisation,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let projekt = match self.projekt(&organisation, p.projekt.as_deref()) {
            Ok(projekt) => projekt,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let client = Self::client(&organisation)?;
        let geantwortet = client
            .anfrage(
                &Anfrage::holen(format!(
                    "{}/_apis/build/builds/{}/logs/{}",
                    client::kodieren(&projekt),
                    p.lauf,
                    p.log
                ))
                // Ein Log kommt als Text, nicht als JSON.
                .mit_annahme("text/plain, */*"),
            )
            .await
            .map_err(fehler_zu_mcp)?;
        Ok(antwort(format::lauf_log(
            p.lauf,
            p.log,
            &geantwortet.text,
            zeilen(p.zeilen),
        )))
    }

    // ---------------------------------------------------------- schreibend

    async fn workitem_anlegen(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: AnlegenParam = argumente(roh)?;
        let organisation = match self.schreiben_erlaubt(p.verbindung.as_deref()) {
            Ok(organisation) => organisation,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let projekt = match self.projekt(&organisation, p.projekt.as_deref()) {
            Ok(projekt) => projekt,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let typ = pflicht(&p.typ, "typ")?;
        let titel = pflicht(&p.titel, "titel")?;

        let mut felder = vec![("System.Title", titel.to_string())];
        if let Some(wert) = p.beschreibung.as_deref().map(str::trim) {
            if !wert.is_empty() {
                felder.push(("System.Description", wert.to_string()));
            }
        }
        if let Some(wert) = p.zugewiesen.as_deref().map(str::trim) {
            if !wert.is_empty() {
                felder.push(("System.AssignedTo", wert.to_string()));
            }
        }
        if let Some(wert) = p.bereich.as_deref().map(str::trim) {
            if !wert.is_empty() {
                felder.push(("System.AreaPath", wert.to_string()));
            }
        }
        if let Some(wert) = p.iteration.as_deref().map(str::trim) {
            if !wert.is_empty() {
                felder.push(("System.IterationPath", wert.to_string()));
            }
        }

        let mut rumpf: Vec<Value> = felder
            .into_iter()
            .map(|(feld, wert)| patch("add", &format!("/fields/{feld}"), json!(wert)))
            .collect();
        if let Some(eltern) = p.eltern {
            rumpf.push(patch(
                "add",
                "/relations/-",
                json!({
                    "rel": "System.LinkTypes.Hierarchy-Reverse",
                    "url": format!("{}/_apis/wit/workItems/{eltern}", organisation.url),
                    "attributes": { "comment": "Eltern" },
                }),
            ));
        }

        let client = Self::client(&organisation)?;
        let geantwortet = client
            .json(
                &Anfrage::neu(
                    Methode::Post,
                    format!(
                        "{}/_apis/wit/workitems/${}",
                        client::kodieren(&projekt),
                        client::kodieren(typ)
                    ),
                )
                .mit_inhalt(Value::Array(rumpf).to_string())
                .mit_kopf("Content-Type", client::JSON_PATCH),
            )
            .await
            .map_err(fehler_zu_mcp)?;
        Ok(antwort(format::item_angelegt(&geantwortet)))
    }

    async fn workitem_aendern(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: AendernParam = argumente(roh)?;
        let organisation = match self.schreiben_erlaubt(p.verbindung.as_deref()) {
            Ok(organisation) => organisation,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let projekt = match self.projekt(&organisation, p.projekt.as_deref()) {
            Ok(projekt) => projekt,
            Err(ohne) => return ohne.in_ergebnis(),
        };

        let mut felder: Vec<(String, String)> = Vec::new();
        for eintrag in &p.felder {
            let feld = pflicht(&eintrag.feld, "felder.feld")?.to_string();
            felder.push((feld, eintrag.wert.clone()));
        }
        for (feld, wert) in [
            ("System.Title", &p.titel),
            ("System.State", &p.status),
            ("System.AssignedTo", &p.zugewiesen),
        ] {
            if let Some(wert) = wert.as_deref().map(str::trim).filter(|w| !w.is_empty()) {
                felder.push((feld.to_string(), wert.to_string()));
            }
        }
        if felder.is_empty() {
            return Err(McpError::invalid_params(
                "Bitte `felder`, `status`, `titel` oder `zugewiesen` angeben.".to_string(),
                None,
            ));
        }

        let rumpf: Vec<Value> = felder
            .iter()
            .map(|(feld, wert)| patch("replace", &format!("/fields/{feld}"), json!(wert)))
            .collect();
        let client = Self::client(&organisation)?;
        client
            .anfrage(&Anfrage::patch(
                format!(
                    "{}/_apis/wit/workitems/{}",
                    client::kodieren(&projekt),
                    p.id
                ),
                Value::Array(rumpf).to_string(),
            ))
            .await
            .map_err(fehler_zu_mcp)?;

        let beschreibung: Vec<String> = felder
            .iter()
            .map(|(feld, wert)| format!("{feld} → {wert}"))
            .collect();
        Ok(antwort(format::item_geaendert(p.id, &beschreibung)))
    }

    async fn workitem_kommentieren(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: KommentarParam = argumente(roh)?;
        let organisation = match self.schreiben_erlaubt(p.verbindung.as_deref()) {
            Ok(organisation) => organisation,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let projekt = match self.projekt(&organisation, p.projekt.as_deref()) {
            Ok(projekt) => projekt,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let text = pflicht(&p.text, "text")?;
        let client = Self::client(&organisation)?;
        let geantwortet = client
            .json(
                &Anfrage::post(
                    format!(
                        "{}/_apis/wit/workItems/{}/comments",
                        client::kodieren(&projekt),
                        p.id
                    ),
                    json!({ "text": text }).to_string(),
                )
                .mit_abfrage("api-version", API_KOMMENTARE),
            )
            .await
            .map_err(fehler_zu_mcp)?;
        Ok(antwort(format::kommentar_angelegt(p.id, &geantwortet)))
    }

    async fn workitem_verknuepfen(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: VerknuepfenParam = argumente(roh)?;
        let organisation = match self.schreiben_erlaubt(p.verbindung.as_deref()) {
            Ok(organisation) => organisation,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let projekt = match self.projekt(&organisation, p.projekt.as_deref()) {
            Ok(projekt) => projekt,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let rel = link_typ(&p.art).ok_or_else(|| {
            McpError::invalid_params(
                format!(
                    "`art` muss eltern, kind oder verwandt sein, nicht „{}“.",
                    p.art
                ),
                None,
            )
        })?;
        let client = Self::client(&organisation)?;
        let url = format!(
            "{}/_apis/wit/workItems/{}",
            client::kodieren(&projekt),
            p.id
        );

        let entfernen = p.entfernen.unwrap_or(false);
        let rumpf = if entfernen {
            // Zum Entfernen muss der Index des Links bekannt sein.
            let item = client
                .json(&Anfrage::holen(&url).mit_abfrage("$expand", "relations"))
                .await
                .map_err(fehler_zu_mcp)?;
            let index = daten::liste(&item, "relations")
                .iter()
                .position(|relation| {
                    daten::text(relation, "rel").as_deref() == Some(rel)
                        && daten::text(relation, "url")
                            .map(|ziel| ziel.ends_with(&format!("/workItems/{}", p.ziel)))
                            .unwrap_or(false)
                })
                .ok_or_else(|| {
                    McpError::invalid_params(
                        format!(
                            "An #{0} hängt kein Link „{1}“ zu #{2}.",
                            p.id, p.art, p.ziel
                        ),
                        None,
                    )
                })?;
            vec![json!({ "op": "remove", "path": format!("/relations/{index}") })]
        } else {
            vec![patch(
                "add",
                "/relations/-",
                json!({
                    "rel": rel,
                    "url": format!("{}/_apis/wit/workItems/{}", organisation.url, p.ziel),
                }),
            )]
        };

        client
            .anfrage(&Anfrage::patch(url, Value::Array(rumpf).to_string()))
            .await
            .map_err(fehler_zu_mcp)?;
        Ok(antwort(format::verknuepft(p.id, &p.art, p.ziel, entfernen)))
    }

    async fn pull_request_anlegen(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: PrAnlegenParam = argumente(roh)?;
        let organisation = match self.schreiben_erlaubt(p.verbindung.as_deref()) {
            Ok(organisation) => organisation,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let projekt = match self.projekt(&organisation, p.projekt.as_deref()) {
            Ok(projekt) => projekt,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let repo = pflicht(&p.repo, "repo")?;
        let titel = pflicht(&p.titel, "titel")?;
        let quelle = pflicht(&p.quelle, "quelle")?;
        let ziel = pflicht(&p.ziel, "ziel")?;

        let mut rumpf = json!({
            "sourceRefName": ref_name(quelle),
            "targetRefName": ref_name(ziel),
            "title": titel,
        });
        if let Some(beschreibung) = p.beschreibung.as_deref().map(str::trim) {
            if !beschreibung.is_empty() {
                rumpf["description"] = json!(beschreibung);
            }
        }
        if p.entwurf.unwrap_or(false) {
            rumpf["isDraft"] = json!(true);
        }

        let client = Self::client(&organisation)?;
        let pr = client
            .json(&Anfrage::post(
                format!(
                    "{}/_apis/git/repositories/{}/pullrequests",
                    client::kodieren(&projekt),
                    client::kodieren(repo)
                ),
                rumpf.to_string(),
            ))
            .await
            .map_err(fehler_zu_mcp)?;

        let verknuepft = if p.arbeitsitems.is_empty() {
            0
        } else {
            self.arbeitsitems_verknuepfen(&client, &projekt, &pr, &p.arbeitsitems)
                .await?
        };

        let mut text = format::pull_request_angelegt(&pr);
        if verknuepft > 0 {
            text.push_str(&format!("\n{verknuepft} Arbeitsitem(s) verknüpft."));
        }
        Ok(antwort(text))
    }

    /// Arbeitsitems an einen Pull Request hängen (`ArtifactLink`).
    ///
    /// DevOps braucht dafür Projekt- und Repo-GUID im Artefakt-Pfad; beide
    /// stehen in der Antwort des Pull Requests.
    async fn arbeitsitems_verknuepfen(
        &self,
        client: &Client,
        projekt: &str,
        pr: &Value,
        items: &[i64],
    ) -> Result<usize, McpError> {
        let projekt_id = daten::text(pr, "repository.project.id").ok_or_else(|| {
            McpError::internal_error(
                "Die Projekt-ID des Pull Requests fehlt in der Antwort – Arbeitsitems wurden \
                 nicht verknüpft."
                    .to_string(),
                None,
            )
        })?;
        let repo_id = daten::text(pr, "repository.id").ok_or_else(|| {
            McpError::internal_error(
                "Die Repo-ID des Pull Requests fehlt in der Antwort – Arbeitsitems wurden nicht \
                 verknüpft."
                    .to_string(),
                None,
            )
        })?;
        let nummer = daten::text(pr, "pullRequestId").unwrap_or_default();
        let artefakt = format!("vstfs:///Git/PullRequestId/{projekt_id}%2F{repo_id}%2F{nummer}");

        let mut verknuepft = 0;
        for id in items {
            let rumpf = json!([{
                "op": "add",
                "path": "/relations/-",
                "value": {
                    "rel": ARTEFAKT_LINK,
                    "url": artefakt,
                    "attributes": { "name": "Pull Request" },
                },
            }]);
            client
                .anfrage(&Anfrage::patch(
                    format!("{}/_apis/wit/workitems/{}", client::kodieren(projekt), id),
                    rumpf.to_string(),
                ))
                .await
                .map_err(fehler_zu_mcp)?;
            verknuepft += 1;
        }
        Ok(verknuepft)
    }

    async fn pull_request_kommentieren(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: PrKommentarParam = argumente(roh)?;
        let organisation = match self.schreiben_erlaubt(p.verbindung.as_deref()) {
            Ok(organisation) => organisation,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let projekt = match self.projekt(&organisation, p.projekt.as_deref()) {
            Ok(projekt) => projekt,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let repo = pflicht(&p.repo, "repo")?;
        let text = pflicht(&p.text, "text")?;
        let basis = format!(
            "{}/_apis/git/repositories/{}/pullRequests/{}/threads",
            client::kodieren(&projekt),
            client::kodieren(repo),
            p.id
        );

        let client = Self::client(&organisation)?;
        let geantwortet = match p.thread {
            Some(thread) => {
                client
                    .json(&Anfrage::post(
                        format!("{basis}/{thread}/comments"),
                        json!({ "content": text, "commentType": 1, "parentCommentId": 0 })
                            .to_string(),
                    ))
                    .await
                    .map_err(fehler_zu_mcp)?;
                format::pr_kommentiert(p.id, Some(thread.to_string()), true)
            }
            None => {
                let thread = client
                    .json(&Anfrage::post(
                        basis,
                        json!({
                            "comments": [ { "content": text, "commentType": 1, "parentCommentId": 0 } ],
                            "status": 1,
                        })
                        .to_string(),
                    ))
                    .await
                    .map_err(fehler_zu_mcp)?;
                format::pr_kommentiert(p.id, daten::text(&thread, "id"), false)
            }
        };
        Ok(antwort(geantwortet))
    }

    async fn pull_request_abstimmen(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: AbstimmenParam = argumente(roh)?;
        let organisation = match self.schreiben_erlaubt(p.verbindung.as_deref()) {
            Ok(organisation) => organisation,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let projekt = match self.projekt(&organisation, p.projekt.as_deref()) {
            Ok(projekt) => projekt,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let repo = pflicht(&p.repo, "repo")?;
        let stimme = p
            .stimme
            .as_deref()
            .map(str::trim)
            .filter(|stimme| !stimme.is_empty())
            .unwrap_or("approve");
        let wert = stimme_wert(stimme).ok_or_else(|| {
            McpError::invalid_params(
                format!(
                    "`stimme` muss approve, approve-with-suggestions, wait, reject oder reset \
                     sein, nicht „{stimme}“."
                ),
                None,
            )
        })?;

        let client = Self::client(&organisation)?;
        // Die Stimme gilt für den angemeldeten Benutzer – seine ID kommt aus
        // `connectionData`. Antwortet der Dienst dort mit einem Fehler (400 bei
        // falscher `api-version`), bricht der Aufruf hier ab; der Fehler läuft
        // nie als Benutzer-ID in den Pfad des `PUT`.
        let benutzer = Self::benutzer_id(&client).await?;

        client
            .json(
                &Anfrage::neu(
                    Methode::Put,
                    format!(
                        "{}/_apis/git/repositories/{}/pullRequests/{}/reviewers/{}",
                        client::kodieren(&projekt),
                        client::kodieren(repo),
                        p.id,
                        client::kodieren(&benutzer)
                    ),
                )
                .mit_inhalt(json!({ "vote": wert }).to_string()),
            )
            .await
            .map_err(fehler_zu_mcp)?;
        Ok(antwort(format::abgestimmt(
            p.id,
            format::stimme_anzeige(wert),
        )))
    }

    /// Einen Pull Request abschließen – wie „Complete“ im Portal.
    ///
    /// Drei Blicke vor dem `PATCH` (Status, Entwurf, `mergeStatus`) sparen eine
    /// Anfrage, die DevOps ohnehin ablehnen würde; der mitgeschickte
    /// `lastMergeSourceCommit` verhindert, dass ein **veralteter** Stand
    /// abgeschlossen wird. Danach wird kurz gepollt, bis DevOps `completed`
    /// meldet. Eine Richtlinie wird nie umgangen: es gibt keinen
    /// `bypassPolicy`-Parameter, und was DevOps ablehnt, steht im Klartext in
    /// der Antwort.
    async fn pull_request_abschliessen(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: AbschliessenParam = argumente(roh)?;
        let organisation = match self.schreiben_erlaubt(p.verbindung.as_deref()) {
            Ok(organisation) => organisation,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let projekt = match self.projekt(&organisation, p.projekt.as_deref()) {
            Ok(projekt) => projekt,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        // Die Strategie wird geprüft, bevor eine Anfrage das Haus verlässt.
        let strategie = zusammenfuehrung(p.zusammenfuehrung.as_deref())?;
        let quellbranch_loeschen = p.quellbranch_loeschen.unwrap_or(true);

        let client = Self::client(&organisation)?;
        let pr = Self::pull_request_lesen(&client, &projekt, p.id).await?;
        pruefe_abschliessbar(p.id, &pr)?;

        // Das Repo steht im Pull Request; ohne Repo gibt es keinen `PATCH`.
        let repo = p
            .repo
            .as_deref()
            .map(str::trim)
            .filter(|repo| !repo.is_empty())
            .map(str::to_string)
            .or_else(|| daten::repo_von_pull_request(&pr))
            .ok_or_else(|| {
                McpError::internal_error(
                    format!(
                        "Das Repo von Pull Request #{} fehlt in der Antwort – bitte `repo` \
                         angeben.",
                        p.id
                    ),
                    None,
                )
            })?;
        let quelle = daten::text(&pr, "lastMergeSourceCommit.commitId").ok_or_else(|| {
            McpError::internal_error(
                format!(
                    "Der Quell-Commit von Pull Request #{} fehlt in der Antwort – ohne ihn \
                     ließe sich ein veralteter Stand abschließen.",
                    p.id
                ),
                None,
            )
        })?;

        let pfad = format!(
            "{}/_apis/git/repositories/{}/pullRequests/{}",
            client::kodieren(&projekt),
            client::kodieren(&repo),
            p.id
        );
        let nachricht = p
            .commit_nachricht
            .as_deref()
            .map(str::trim)
            .filter(|nachricht| !nachricht.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| {
                // Wie das Portal: „Merged PR 42: Login reparieren“.
                format!(
                    "Merged PR {}: {}",
                    p.id,
                    daten::text_oder(&pr, "title", "(ohne Titel)")
                )
            });

        let mut rumpf = json!({
            "completionOptions": {
                "mergeStrategy": strategie,
                "deleteSourceBranch": quellbranch_loeschen,
                "mergeCommitMessage": nachricht,
                "transitionWorkItems": p.arbeitsitems_uebernehmen.unwrap_or(false),
            }
        });

        // Auto-Complete: nicht selbst mergen, sondern den Auftrag hinterlegen.
        if p.auto_complete.unwrap_or(false) {
            let benutzer = Self::benutzer_id(&client).await?;
            rumpf["autoCompleteSetBy"] = json!({ "id": benutzer });
            let geantwortet = client
                .json(&Anfrage::patch(pfad, rumpf.to_string()))
                .await
                .map_err(|fehler| abschluss_fehler(p.id, fehler))?;
            return Ok(antwort(format::auto_complete_gesetzt(p.id, &geantwortet)));
        }

        rumpf["status"] = json!("completed");
        rumpf["lastMergeSourceCommit"] = json!({ "commitId": quelle });

        let mut geantwortet = client
            .json(&Anfrage::patch(pfad, rumpf.to_string()))
            .await
            .map_err(|fehler| abschluss_fehler(p.id, fehler))?;

        // Kurz pollen: DevOps antwortet auf den `PATCH` oft noch mit `active`.
        let start = Instant::now();
        while !abgeschlossen(&geantwortet) && start.elapsed() < ABSCHLUSS_FRIST {
            tokio::time::sleep(ABSCHLUSS_TAKT).await;
            geantwortet = Self::pull_request_lesen(&client, &projekt, p.id).await?;
        }
        if !abgeschlossen(&geantwortet) {
            return Err(McpError::invalid_params(
                format::abschluss_haengt(p.id, &geantwortet),
                None,
            ));
        }
        Ok(antwort(format::pr_abgeschlossen(
            &geantwortet,
            quellbranch_loeschen,
        )))
    }

    /// Ein Pull Request, wie DevOps ihn liefert (`GET …/pullRequests/{id}`).
    async fn pull_request_lesen(
        client: &Client,
        projekt: &str,
        id: u64,
    ) -> Result<Value, McpError> {
        client
            .json(&Anfrage::holen(format!(
                "{}/_apis/git/pullrequests/{id}",
                client::kodieren(projekt)
            )))
            .await
            .map_err(fehler_zu_mcp)
    }

    /// Die ID des angemeldeten Benutzers (für `autoCompleteSetBy`).
    async fn benutzer_id(client: &Client) -> Result<String, McpError> {
        let daten = client
            .json(&verbindungsdaten())
            .await
            .map_err(fehler_zu_mcp)?;
        daten::text(&daten, "authenticatedUser.id").ok_or_else(|| {
            McpError::internal_error(
                "Die Benutzer-ID fehlt in der Antwort von connectionData – bitte \
                 `devops_testen` prüfen."
                    .to_string(),
                None,
            )
        })
    }

    async fn pipeline_starten(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: PipelineParam = argumente(roh)?;
        let organisation = match self.schreiben_erlaubt(p.verbindung.as_deref()) {
            Ok(organisation) => organisation,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let projekt = match self.projekt(&organisation, p.projekt.as_deref()) {
            Ok(projekt) => projekt,
            Err(ohne) => return ohne.in_ergebnis(),
        };

        let mut rumpf = json!({});
        if let Some(branch) = p.branch.as_deref().map(str::trim).filter(|b| !b.is_empty()) {
            rumpf["resources"] = json!({
                "repositories": { "self": { "refName": ref_name(branch) } }
            });
        }
        if !p.variablen.is_empty() {
            let variablen: serde_json::Map<String, Value> = p
                .variablen
                .iter()
                .map(|(name, wert)| (name.clone(), json!({ "value": wert })))
                .collect();
            rumpf["variables"] = Value::Object(variablen);
        }
        if !p.parameter.is_empty() {
            let parameter: serde_json::Map<String, Value> = p
                .parameter
                .iter()
                .map(|(name, wert)| (name.clone(), json!(wert)))
                .collect();
            rumpf["templateParameters"] = Value::Object(parameter);
        }

        let client = Self::client(&organisation)?;
        let lauf = client
            .json(&Anfrage::post(
                format!(
                    "{}/_apis/pipelines/{}/runs",
                    client::kodieren(&projekt),
                    p.pipeline
                ),
                rumpf.to_string(),
            ))
            .await
            .map_err(fehler_zu_mcp)?;
        Ok(antwort(format::lauf_gestartet(&lauf)))
    }
}

// ---------------------------------------------------------------- Helfer

/// Ein Werkzeug, das nichts ändert (`read_only_hint`, AGENTS.md §8).
fn lesend<P: JsonSchema + Any>(
    name: &'static str,
    titel: &'static str,
    beschreibung: &'static str,
) -> Tool {
    Tool::new(name, beschreibung, schema_for_type::<P>())
        .with_title(titel)
        .with_annotations(ToolAnnotations::from_raw(
            Some(titel.to_string()),
            Some(true),
            Some(false),
            Some(true),
            Some(false),
        ))
}

/// Ein veränderndes Werkzeug (`destructive_hint`, Aufgabe 09).
fn schreibend<P: JsonSchema + Any>(
    name: &'static str,
    titel: &'static str,
    beschreibung: &'static str,
) -> Tool {
    Tool::new(name, beschreibung, schema_for_type::<P>())
        .with_title(titel)
        .with_annotations(ToolAnnotations::from_raw(
            Some(titel.to_string()),
            Some(false),
            Some(true),
            Some(false),
            Some(false),
        ))
}

/// Die Argumente eines Aufrufs als typisierte Parameter.
fn argumente<T: DeserializeOwned>(roh: Option<JsonObject>) -> Result<T, McpError> {
    let wert = Value::Object(roh.unwrap_or_default());
    serde_json::from_value(wert).map_err(|fehler| {
        McpError::invalid_params(format!("Die Parameter passen nicht: {fehler}"), None)
    })
}

/// Ein Pflichttext, der nicht nur aus Leerraum besteht.
fn pflicht<'a>(wert: &'a str, name: &str) -> Result<&'a str, McpError> {
    let wert = wert.trim();
    if wert.is_empty() {
        return Err(McpError::invalid_params(
            format!("`{name}` darf nicht leer sein."),
            None,
        ));
    }
    Ok(wert)
}

/// Eine Zahl aus einem optionalen Feld, mit Vorgabe und Grenzen.
fn zeichen(wert: Option<u32>) -> usize {
    wert.unwrap_or(format::MAX_ZEICHEN as u32)
        .clamp(100, 100_000) as usize
}

/// Zeilen für ein Log: Standard 200, höchstens 5000.
fn zeilen(wert: Option<u32>) -> usize {
    wert.unwrap_or(format::MAX_ZEILEN as u32).clamp(1, 5000) as usize
}

/// Ein optionales Team, das nicht nur aus Leerraum besteht.
fn team(wert: &Option<String>) -> Option<String> {
    wert.as_deref()
        .map(str::trim)
        .filter(|team| !team.is_empty())
        .map(str::to_string)
}

/// Ein Branch-Name mit `refs/heads/`, falls er noch keins hat.
fn ref_name(branch: &str) -> String {
    let branch = branch.trim();
    if branch.starts_with("refs/") {
        branch.to_string()
    } else {
        format!("refs/heads/{branch}")
    }
}

/// Eine JSON-Patch-Operation mit Wert.
fn patch(op: &str, pfad: &str, wert: Value) -> Value {
    json!({ "op": op, "path": pfad, "value": wert })
}

/// Die Relation zu einer Kurzform (`eltern`, `kind`, `verwandt`).
fn link_typ(art: &str) -> Option<&'static str> {
    match art.trim().to_ascii_lowercase().as_str() {
        "eltern" | "parent" => Some("System.LinkTypes.Hierarchy-Reverse"),
        "kind" | "child" => Some("System.LinkTypes.Hierarchy-Forward"),
        "verwandt" | "related" => Some("System.LinkTypes.Related"),
        _ => None,
    }
}

/// Ist der Pull Request fertig zusammengeführt?
///
/// DevOps meldet `completed` erst, wenn der Merge-Commit da ist; beides wird
/// geprüft, damit ein halbfertiger Stand nicht als Erfolg durchgeht.
fn abgeschlossen(baum: &Value) -> bool {
    daten::text(baum, "status").as_deref() == Some("completed")
        && daten::text(baum, "lastMergeCommit.commitId").is_some()
}

/// Darf dieser Pull Request abgeschlossen werden?
///
/// Drei Gründe sprechen dagegen: ein anderer Status, ein Entwurf und eine
/// Zusammenführung, die nicht steht (Konflikte, Richtlinien). Jeder Grund wird
/// benannt – abgeschlossen wird trotzdem nicht.
fn pruefe_abschliessbar(id: u64, pr: &Value) -> Result<(), McpError> {
    let status = daten::text(pr, "status").unwrap_or_default();
    if status != "active" {
        return Err(McpError::invalid_params(
            format::abschluss_status(id, &status),
            None,
        ));
    }
    if daten::wahr(pr, "isDraft") {
        return Err(McpError::invalid_params(
            format::abschluss_entwurf(id),
            None,
        ));
    }
    let merge = daten::text(pr, "mergeStatus").unwrap_or_default();
    if merge != "succeeded" {
        return Err(McpError::invalid_params(
            format::abschluss_nicht_bereit(id, &merge),
            None,
        ));
    }
    Ok(())
}

/// Die Zusammenführungsstrategie von Azure DevOps aus der Kurzform.
fn zusammenfuehrung(wahl: Option<&str>) -> Result<&'static str, McpError> {
    let wahl = wahl
        .map(str::trim)
        .filter(|wahl| !wahl.is_empty())
        .unwrap_or("noFastForward");
    // `no-ff` und `no fast forward` sind dasselbe; DevOps schreibt es in camelCase.
    let kurz: String = wahl
        .chars()
        .filter(|zeichen| zeichen.is_alphanumeric())
        .collect::<String>()
        .to_ascii_lowercase();
    match kurz.as_str() {
        "nofastforward" | "nff" | "noff" | "merge" => Ok("noFastForward"),
        "squash" => Ok("squash"),
        "rebase" => Ok("rebase"),
        "rebasemerge" => Ok("rebaseMerge"),
        _ => Err(McpError::invalid_params(
            format!(
                "`merge_strategy` muss noFastForward (Standard), squash, rebase oder rebaseMerge \
                 sein, nicht „{wahl}“."
            ),
            None,
        )),
    }
}

/// Eine Ablehnung beim Abschließen – mit dem Text von DevOps im Klartext.
fn abschluss_fehler(id: u64, fehler: DevopsFehler) -> McpError {
    match fehler {
        DevopsFehler::Http { status, text } => {
            McpError::invalid_params(format::abschluss_abgelehnt(id, status, &text), None)
        }
        sonst => fehler_zu_mcp(sonst),
    }
}

/// Der Zahlenwert einer Stimme.
fn stimme_wert(stimme: &str) -> Option<i64> {
    match stimme.trim().to_ascii_lowercase().as_str() {
        "approve" => Some(10),
        "approve-with-suggestions" => Some(5),
        "wait" | "waiting-for-author" => Some(-5),
        "reject" => Some(-10),
        "reset" => Some(0),
        _ => None,
    }
}

/// Eine Pull-Request-Liste auf einen Ersteller filtern (Anzeigename, Teiltreffer).
fn filtern_nach_ersteller(baum: &Value, ersteller: &str) -> Value {
    let gesucht = ersteller.trim().to_lowercase();
    let gefiltert: Vec<Value> = daten::liste(baum, "value")
        .iter()
        .filter(|pr| {
            daten::text(pr, "createdBy.displayName")
                .map(|name| name.to_lowercase().contains(&gesucht))
                .unwrap_or(false)
        })
        .cloned()
        .collect();
    json!({ "count": gefiltert.len(), "value": gefiltert })
}

/// Aus einem DevOps-Fehler wird ein MCP-Fehler – mit Verbindung, nie mit PAT.
fn fehler_zu_mcp(fehler: DevopsFehler) -> McpError {
    let text = fehler.to_string();
    match fehler {
        DevopsFehler::Anmeldung { .. } | DevopsFehler::Http { .. } => {
            McpError::invalid_params(text, None)
        }
        _ => McpError::internal_error(text, None),
    }
}

// ------------------------------------------------------------- Parameter

/// Parameters of `devops_status`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct StatusParam {
    /// Only this organisation; without it, all of them.
    #[serde(rename = "connection", alias = "verbindung", default)]
    pub verbindung: Option<String>,
}

/// Parameters of `devops_testen` and `devops_projekte`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct VerbindungParam {
    /// Organisation; with exactly one the name may be left out.
    #[serde(rename = "connection", alias = "verbindung", default)]
    pub verbindung: Option<String>,
}

/// Parameters of the tools that only need a project.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct ProjektParam {
    /// Organisation; with exactly one the name may be left out.
    #[serde(rename = "connection", alias = "verbindung", default)]
    pub verbindung: Option<String>,
    /// Project; without it the project of the access is used.
    #[serde(rename = "project", alias = "projekt", default)]
    pub projekt: Option<String>,
}

/// Parameters of `devops_workitems_suchen`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct SucheParam {
    /// Organisation; with exactly one the name may be left out.
    #[serde(rename = "connection", alias = "verbindung", default)]
    pub verbindung: Option<String>,
    /// Project; without it the project of the access is used.
    #[serde(rename = "project", alias = "projekt", default)]
    pub projekt: Option<String>,
    /// Ready-made WIQL query. Replaces `text`, `status`, `type` and `assigned_to_me`.
    #[serde(default)]
    pub wiql: Option<String>,
    /// Free text in the title (`CONTAINS`).
    #[serde(default)]
    pub text: Option<String>,
    /// Only work items assigned to me (`@Me`).
    #[serde(rename = "assigned_to_me", alias = "zugewiesen_an_mich", default)]
    pub zugewiesen_an_mich: Option<bool>,
    /// State, e.g. `Active` or `Closed`.
    #[serde(default)]
    pub status: Option<String>,
    /// Work item type, e.g. `Bug` or `User Story`.
    #[serde(rename = "type", alias = "typ", default)]
    pub typ: Option<String>,
    /// At most this many hits (default 50, at most 200).
    #[serde(default)]
    pub top: Option<u32>,
}

/// Parameters of `devops_workitem`, `devops_workitem_kommentare` and the
/// pull request tools that take an id.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct ItemParam {
    /// Organisation; with exactly one the name may be left out.
    #[serde(rename = "connection", alias = "verbindung", default)]
    pub verbindung: Option<String>,
    /// Project; without it the project of the access is used.
    #[serde(rename = "project", alias = "projekt", default)]
    pub projekt: Option<String>,
    /// Work item number.
    pub id: u64,
    /// At most this many characters per text (default 4000).
    #[serde(rename = "max_chars", alias = "max_zeichen", default)]
    pub max_zeichen: Option<u32>,
}

/// Parameters of `devops_iterationen`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct IterationenParam {
    /// Organisation; with exactly one the name may be left out.
    #[serde(rename = "connection", alias = "verbindung", default)]
    pub verbindung: Option<String>,
    /// Project; without it the project of the access is used.
    #[serde(rename = "project", alias = "projekt", default)]
    pub projekt: Option<String>,
    /// Team of the project (required).
    #[serde(default)]
    pub team: Option<String>,
    /// Only the current iteration.
    #[serde(rename = "current", alias = "aktuell", default)]
    pub aktuell: Option<bool>,
}

/// Parameters of `devops_iteration_workitems`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct IterationsitemsParam {
    /// Organisation; with exactly one the name may be left out.
    #[serde(rename = "connection", alias = "verbindung", default)]
    pub verbindung: Option<String>,
    /// Project; without it the project of the access is used.
    #[serde(rename = "project", alias = "projekt", default)]
    pub projekt: Option<String>,
    /// Team of the project (required).
    #[serde(default)]
    pub team: Option<String>,
    /// Iteration id from `devops_iterationen`.
    pub iteration: String,
}

/// Parameters of `devops_branches`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct BranchesParam {
    /// Organisation; with exactly one the name may be left out.
    #[serde(rename = "connection", alias = "verbindung", default)]
    pub verbindung: Option<String>,
    /// Project; without it the project of the access is used.
    #[serde(rename = "project", alias = "projekt", default)]
    pub projekt: Option<String>,
    /// Repository name or id.
    pub repo: String,
}

/// Parameters of `devops_pull_requests`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct PullRequestsParam {
    /// Organisation; with exactly one the name may be left out.
    #[serde(rename = "connection", alias = "verbindung", default)]
    pub verbindung: Option<String>,
    /// Project; without it the project of the access is used.
    #[serde(rename = "project", alias = "projekt", default)]
    pub projekt: Option<String>,
    /// Only this repository (name or id).
    #[serde(default)]
    pub repo: Option<String>,
    /// `active` (default), `abandoned`, `completed` or `all`.
    #[serde(default)]
    pub status: Option<String>,
    /// Only pull requests by this creator (display name, partial match).
    #[serde(rename = "creator", alias = "ersteller", default)]
    pub ersteller: Option<String>,
    /// At most this many hits (default 100).
    #[serde(default)]
    pub top: Option<u32>,
}

/// Parameters of `devops_pull_request` and `devops_pull_request_threads`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct PullRequestParam {
    /// Organisation; with exactly one the name may be left out.
    #[serde(rename = "connection", alias = "verbindung", default)]
    pub verbindung: Option<String>,
    /// Project; without it the project of the access is used.
    #[serde(rename = "project", alias = "projekt", default)]
    pub projekt: Option<String>,
    /// Repository; without it taken from the pull request.
    #[serde(default)]
    pub repo: Option<String>,
    /// Pull request number.
    pub id: u64,
    /// At most this many characters per text (default 4000).
    #[serde(rename = "max_chars", alias = "max_zeichen", default)]
    pub max_zeichen: Option<u32>,
}

/// Parameters of `devops_laeufe`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct LaeufeParam {
    /// Organisation; with exactly one the name may be left out.
    #[serde(rename = "connection", alias = "verbindung", default)]
    pub verbindung: Option<String>,
    /// Project; without it the project of the access is used.
    #[serde(rename = "project", alias = "projekt", default)]
    pub projekt: Option<String>,
    /// Only runs of this pipeline.
    #[serde(default)]
    pub pipeline: Option<u32>,
    /// Only runs of this branch (`main` or `refs/heads/main`).
    #[serde(default)]
    pub branch: Option<String>,
    /// At most this many runs (default 10).
    #[serde(default)]
    pub top: Option<u32>,
}

/// Parameters of `devops_lauf`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct LaufParam {
    /// Organisation; with exactly one the name may be left out.
    #[serde(rename = "connection", alias = "verbindung", default)]
    pub verbindung: Option<String>,
    /// Project; without it the project of the access is used.
    #[serde(rename = "project", alias = "projekt", default)]
    pub projekt: Option<String>,
    /// Run number (build id).
    #[serde(rename = "run", alias = "lauf")]
    pub lauf: u64,
}

/// Parameters of `devops_lauf_log`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct LogParam {
    /// Organisation; with exactly one the name may be left out.
    #[serde(rename = "connection", alias = "verbindung", default)]
    pub verbindung: Option<String>,
    /// Project; without it the project of the access is used.
    #[serde(rename = "project", alias = "projekt", default)]
    pub projekt: Option<String>,
    /// Run number (build id).
    #[serde(rename = "run", alias = "lauf")]
    pub lauf: u64,
    /// Log number from `devops_lauf`.
    pub log: u64,
    /// This many lines from the end (default 200).
    #[serde(rename = "lines", alias = "zeilen", default)]
    pub zeilen: Option<u32>,
}

/// A field and its new value.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct FeldWert {
    /// Field name, e.g. `System.Priority` or `Microsoft.VSTS.Common.Severity`.
    #[serde(rename = "field", alias = "feld")]
    pub feld: String,
    /// New value.
    #[serde(rename = "value", alias = "wert")]
    pub wert: String,
}

/// Parameters of `devops_workitem_anlegen`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct AnlegenParam {
    /// Organisation; with exactly one the name may be left out.
    #[serde(rename = "connection", alias = "verbindung", default)]
    pub verbindung: Option<String>,
    /// Project; without it the project of the access is used.
    #[serde(rename = "project", alias = "projekt", default)]
    pub projekt: Option<String>,
    /// Work item type, e.g. `Bug` or `User Story` (see `devops_workitem_typen`).
    #[serde(rename = "type", alias = "typ")]
    pub typ: String,
    /// Title (required).
    #[serde(rename = "title", alias = "titel")]
    pub titel: String,
    /// Description (HTML or plain text).
    #[serde(rename = "description", alias = "beschreibung", default)]
    pub beschreibung: Option<String>,
    /// Assigned user (email or display name).
    #[serde(rename = "assigned_to", alias = "zugewiesen", default)]
    pub zugewiesen: Option<String>,
    /// Area path, e.g. `PROJECT\Web`.
    #[serde(rename = "area", alias = "bereich", default)]
    pub bereich: Option<String>,
    /// Iteration path, e.g. `PROJECT\Sprint 1`.
    #[serde(default)]
    pub iteration: Option<String>,
    /// Parent work item, set as a link.
    #[serde(rename = "parent", alias = "eltern", default)]
    pub eltern: Option<i64>,
}

/// Parameters of `devops_workitem_aendern`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct AendernParam {
    /// Organisation; with exactly one the name may be left out.
    #[serde(rename = "connection", alias = "verbindung", default)]
    pub verbindung: Option<String>,
    /// Project; without it the project of the access is used.
    #[serde(rename = "project", alias = "projekt", default)]
    pub projekt: Option<String>,
    /// Work item number.
    pub id: u64,
    /// Fields as a list of `{field, value}`.
    #[serde(rename = "fields", alias = "felder", default)]
    pub felder: Vec<FeldWert>,
    /// Shortcut for `System.State`.
    #[serde(default)]
    pub status: Option<String>,
    /// Shortcut for `System.Title`.
    #[serde(rename = "title", alias = "titel", default)]
    pub titel: Option<String>,
    /// Shortcut for `System.AssignedTo`.
    #[serde(rename = "assigned_to", alias = "zugewiesen", default)]
    pub zugewiesen: Option<String>,
}

/// Parameters of `devops_workitem_kommentieren`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct KommentarParam {
    /// Organisation; with exactly one the name may be left out.
    #[serde(rename = "connection", alias = "verbindung", default)]
    pub verbindung: Option<String>,
    /// Project; without it the project of the access is used.
    #[serde(rename = "project", alias = "projekt", default)]
    pub projekt: Option<String>,
    /// Work item number.
    pub id: u64,
    /// Comment text.
    pub text: String,
}

/// Parameters of `devops_workitem_verknuepfen`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct VerknuepfenParam {
    /// Organisation; with exactly one the name may be left out.
    #[serde(rename = "connection", alias = "verbindung", default)]
    pub verbindung: Option<String>,
    /// Project; without it the project of the access is used.
    #[serde(rename = "project", alias = "projekt", default)]
    pub projekt: Option<String>,
    /// Work item number the link starts at.
    pub id: u64,
    /// Target work item.
    #[serde(rename = "target", alias = "ziel")]
    pub ziel: u64,
    /// Kind of link: `parent`, `child` or `related`.
    #[serde(rename = "kind", alias = "art", default)]
    pub art: String,
    /// `true` removes the link again.
    #[serde(rename = "remove", alias = "entfernen", default)]
    pub entfernen: Option<bool>,
}

/// Parameters of `devops_pull_request_anlegen`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct PrAnlegenParam {
    /// Organisation; with exactly one the name may be left out.
    #[serde(rename = "connection", alias = "verbindung", default)]
    pub verbindung: Option<String>,
    /// Project; without it the project of the access is used.
    #[serde(rename = "project", alias = "projekt", default)]
    pub projekt: Option<String>,
    /// Repository name or id.
    pub repo: String,
    /// Source branch (`feature/login` or `refs/heads/feature/login`).
    #[serde(rename = "source", alias = "quelle")]
    pub quelle: String,
    /// Target branch (`main` or `refs/heads/main`).
    #[serde(rename = "target", alias = "ziel")]
    pub ziel: String,
    /// Title (required).
    #[serde(rename = "title", alias = "titel")]
    pub titel: String,
    /// Description (Markdown).
    #[serde(rename = "description", alias = "beschreibung", default)]
    pub beschreibung: Option<String>,
    /// Work items to link.
    #[serde(rename = "work_items", alias = "arbeitsitems", default)]
    pub arbeitsitems: Vec<i64>,
    /// Create as a draft.
    #[serde(rename = "draft", alias = "entwurf", default)]
    pub entwurf: Option<bool>,
}

/// Parameters of `devops_pull_request_kommentieren`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct PrKommentarParam {
    /// Organisation; with exactly one the name may be left out.
    #[serde(rename = "connection", alias = "verbindung", default)]
    pub verbindung: Option<String>,
    /// Project; without it the project of the access is used.
    #[serde(rename = "project", alias = "projekt", default)]
    pub projekt: Option<String>,
    /// Repository name or id.
    pub repo: String,
    /// Pull request number.
    pub id: u64,
    /// Comment text.
    pub text: String,
    /// Thread to answer in. Without it: a new thread.
    #[serde(default)]
    pub thread: Option<u32>,
}

/// Parameters of `devops_pull_request_abstimmen`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct AbstimmenParam {
    /// Organisation; with exactly one the name may be left out.
    #[serde(rename = "connection", alias = "verbindung", default)]
    pub verbindung: Option<String>,
    /// Project; without it the project of the access is used.
    #[serde(rename = "project", alias = "projekt", default)]
    pub projekt: Option<String>,
    /// Repository name or id.
    pub repo: String,
    /// Pull request number.
    pub id: u64,
    /// `approve` (default), `approve-with-suggestions`, `wait`, `reject` or `reset`.
    #[serde(rename = "vote", alias = "stimme", default)]
    pub stimme: Option<String>,
}

/// Parameters of `devops_pull_request_abschliessen`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct AbschliessenParam {
    /// Organisation; with exactly one the name may be left out.
    #[serde(rename = "connection", alias = "verbindung", default)]
    pub verbindung: Option<String>,
    /// Project; without it the project of the access is used.
    #[serde(rename = "project", alias = "projekt", default)]
    pub projekt: Option<String>,
    /// Repository; without it taken from the pull request.
    #[serde(default)]
    pub repo: Option<String>,
    /// Pull request number.
    pub id: u64,
    /// `noFastForward` (default), `squash`, `rebase` or `rebaseMerge`.
    #[serde(rename = "merge_strategy", alias = "zusammenfuehrung", default)]
    pub zusammenfuehrung: Option<String>,
    /// Delete the source branch afterwards (default true).
    #[serde(
        rename = "delete_source_branch",
        alias = "quellbranch_loeschen",
        default
    )]
    pub quellbranch_loeschen: Option<bool>,
    /// Merge commit message; default `Merged PR <id>: <title>`, like the portal.
    #[serde(rename = "commit_message", alias = "commit_nachricht", default)]
    pub commit_nachricht: Option<String>,
    /// Move the linked work items to their next state (default false).
    #[serde(
        rename = "transition_work_items",
        alias = "arbeitsitems_uebernehmen",
        default
    )]
    pub arbeitsitems_uebernehmen: Option<bool>,
    /// Only arm auto-complete instead of completing now (default false).
    #[serde(rename = "auto_complete", default)]
    pub auto_complete: Option<bool>,
}

/// Parameters of `devops_pipeline_starten`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct PipelineParam {
    /// Organisation; with exactly one the name may be left out.
    #[serde(rename = "connection", alias = "verbindung", default)]
    pub verbindung: Option<String>,
    /// Project; without it the project of the access is used.
    #[serde(rename = "project", alias = "projekt", default)]
    pub projekt: Option<String>,
    /// Pipeline number (see `devops_pipelines`).
    pub pipeline: u32,
    /// Branch (`main` or `refs/heads/main`).
    #[serde(default)]
    pub branch: Option<String>,
    /// Build variables as pairs.
    #[serde(rename = "variables", alias = "variablen", default)]
    pub variablen: std::collections::BTreeMap<String, String>,
    /// Template parameters of the YAML pipeline as pairs.
    #[serde(rename = "parameters", alias = "parameter", default)]
    pub parameter: std::collections::BTreeMap<String, String>,
}

// -------------------------------------------------------------- MCP-Anker

impl ServerHandler for DevopsServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(quiver_tools_kern::mcp::server_info(&self.zugang))
            .with_instructions(format!(
                "Azure DevOps over REST API 7.1: search and read work items, comments, iterations, \
                 repos, branches, pull requests, pipelines and runs. Changing: create and change \
                 work items, comments, links, pull requests, votes and pipeline runs – but only \
                 when the `write` switch is on for the organisation (default: off). When it is off, \
                 the changing tools answer with the note and send no request to DevOps. The user \
                 creates the {MEHRFACH_TITEL} ({MEHRFACH_EINZAHL}en) in the quiver window under \
                 Tools → {TITEL}; every tool takes `connection`, and with exactly one the name may \
                 be left out. The project comes from the access or from `project`. If the list is \
                 missing, the tools say so as plain text."
            ))
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, McpError> {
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
    use crate::werkzeug::Devops;
    use quiver_tools_kern::zugaenge::Zugang as Eintrag;
    use serde_json::json;

    fn eintrag(name: &str, projekt: Option<&str>, schreiben: bool) -> Eintrag {
        let mut werte: std::collections::BTreeMap<String, String> = [
            ("url", "https://dev.azure.com/org"),
            ("pat", "pat-4711"),
            ("schreiben", if schreiben { "an" } else { "aus" }),
        ]
        .into_iter()
        .map(|(feld, wert)| (feld.to_string(), wert.to_string()))
        .collect();
        if let Some(projekt) = projekt {
            werte.insert("projekt".to_string(), projekt.to_string());
        }
        Eintrag {
            name: name.to_string(),
            werte,
        }
    }

    fn server_mit(eintraege: Vec<Eintrag>) -> DevopsServer {
        DevopsServer::mit(
            Zugang::mit_umgebung(&Devops, |_| None),
            Ok(Sammlung::aus_zugaengen(eintraege).unwrap()),
        )
    }

    fn ohne_organisationen() -> DevopsServer {
        DevopsServer::mit(
            Zugang::mit_umgebung(&Devops, |_| None),
            Ok(Sammlung::default()),
        )
    }

    fn text_von(ergebnis: Ergebnis) -> String {
        let ergebnis = ergebnis.expect("unerwarteter Fehler");
        ergebnis.content[0]
            .as_text()
            .expect("kein Text")
            .text
            .clone()
    }

    fn aufruf(server: &DevopsServer, name: &str, argumente: Value) -> Ergebnis {
        let laufzeit = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let objekt = argumente.as_object().cloned().unwrap_or_default();
        laufzeit.block_on(server.aufrufen(name, Some(objekt)))
    }

    #[test]
    fn alle_werkzeuge_tragen_den_richtigen_hinweis() {
        let server = ohne_organisationen();
        let werkzeuge = server.werkzeuge();
        assert_eq!(werkzeuge.len(), 28, "27 Werkzeuge plus devops_profile");

        let schreibend = [
            "devops_workitem_anlegen",
            "devops_workitem_aendern",
            "devops_workitem_kommentieren",
            "devops_workitem_verknuepfen",
            "devops_pull_request_anlegen",
            "devops_pull_request_kommentieren",
            "devops_pull_request_abstimmen",
            "devops_pull_request_abschliessen",
            "devops_pipeline_starten",
        ];

        for werkzeug in &werkzeuge {
            let hinweise = werkzeug.annotations.as_ref().expect("Hinweise fehlen");
            let name = werkzeug.name.as_ref();
            let destruktiv = schreibend.contains(&name);
            assert_eq!(hinweise.read_only_hint, Some(!destruktiv), "{name}");
            assert_eq!(hinweise.destructive_hint, Some(destruktiv), "{name}");
            if name == "devops_profile" {
                assert!(hinweise.title.is_some(), "{name} hat keinen Titel");
            } else {
                assert!(werkzeug.title.is_some(), "{name} hat keinen Titel");
            }
            // Jedes eigene Werkzeug kennt `connection`; `devops_status` und
            // `devops_profile` dürfen es als einziges Feld tragen.
            let eigenschaften = &werkzeug.input_schema["properties"];
            if name != "devops_profile" {
                assert!(
                    eigenschaften.get("connection").is_some(),
                    "{name} kennt kein `connection`: {eigenschaften:?}"
                );
            }
        }

        // Die Namen stehen in einer festen Reihenfolge: erst lesend, dann
        // verändernd, zuletzt das Profil.
        let namen: Vec<&str> = werkzeuge.iter().map(|w| w.name.as_ref()).collect();
        assert_eq!(namen[0], "devops_status");
        assert_eq!(namen[17], "devops_lauf_log");
        assert_eq!(namen[18], "devops_workitem_anlegen");
        assert_eq!(namen[25], "devops_pull_request_abschliessen");
        assert_eq!(namen[26], "devops_pipeline_starten");
        assert_eq!(namen[27], "devops_profile");
    }

    #[test]
    fn ohne_organisationen_kommt_der_hinweis_und_kein_fehler() {
        let server = ohne_organisationen();
        for (name, argumente) in [
            ("devops_status", json!({})),
            ("devops_testen", json!({})),
            ("devops_projekte", json!({})),
            ("devops_workitems_suchen", json!({ "text": "Login" })),
            ("devops_workitem", json!({ "id": 1 })),
            ("devops_repos", json!({})),
            (
                "devops_workitem_anlegen",
                json!({ "typ": "Bug", "titel": "x" }),
            ),
        ] {
            let text = text_von(aufruf(&server, name, argumente));
            assert!(text.contains("Zugang fehlt"), "{name}: {text}");
            assert!(text.contains("Tools → DevOps"), "{name}: {text}");
        }
    }

    #[test]
    fn ohne_projekt_kommt_ein_hinweis_ohne_anfrage() {
        let server = server_mit(vec![eintrag("kunde", None, true)]);
        let text = text_von(aufruf(&server, "devops_repos", json!({})));
        assert!(text.contains("Projekt fehlt"), "{text}");
        assert!(text.contains("`projekt` angeben"), "{text}");
    }

    #[test]
    fn ohne_team_kommt_ein_hinweis() {
        let server = server_mit(vec![eintrag("kunde", Some("PROJEKT"), true)]);
        let text = text_von(aufruf(&server, "devops_iterationen", json!({})));
        assert!(text.contains("Team fehlt"), "{text}");
    }

    #[test]
    fn das_profil_nennt_die_organisationen_ohne_pat() {
        let server = server_mit(vec![eintrag("beispiel", Some("PROJEKT"), false)]);
        let text = text_von(aufruf(&server, "devops_profile", json!({})));
        assert!(text.contains("beispiel"), "{text}");
        assert!(text.contains("Schreiben aus"), "{text}");
        assert!(!text.contains("pat-4711"), "{text}");
    }

    #[test]
    fn mehrere_organisationen_verlangen_einen_namen() {
        let server = server_mit(vec![
            eintrag("beispiel", Some("PROJEKT"), true),
            eintrag("kunde", None, false),
        ]);
        let text = text_von(aufruf(&server, "devops_status", json!({})));
        assert!(text.contains("beispiel"), "{text}");
        assert!(text.contains("kunde"), "{text}");
        assert!(!text.contains("pat-4711"), "{text}");

        let fehler = aufruf(&server, "devops_repos", json!({})).unwrap_err();
        assert!(
            fehler.message.contains("mehrere Organisationen"),
            "{}",
            fehler.message
        );

        let fehler = aufruf(
            &server,
            "devops_repos",
            json!({ "verbindung": "gibtsnicht" }),
        )
        .unwrap_err();
        assert!(fehler.message.contains("gibtsnicht"), "{}", fehler.message);
    }

    #[test]
    fn schreiben_aus_antwortet_ohne_anfrage() {
        let server = server_mit(vec![eintrag("kunde", Some("PROJEKT"), false)]);
        for (name, argumente) in [
            (
                "devops_workitem_anlegen",
                json!({ "typ": "Bug", "titel": "x" }),
            ),
            (
                "devops_workitem_aendern",
                json!({ "id": 1, "status": "Closed" }),
            ),
            (
                "devops_workitem_kommentieren",
                json!({ "id": 1, "text": "hallo" }),
            ),
            (
                "devops_workitem_verknuepfen",
                json!({ "id": 1, "ziel": 2, "art": "verwandt" }),
            ),
            (
                "devops_pull_request_anlegen",
                json!({ "repo": "r", "quelle": "a", "ziel": "b", "titel": "t" }),
            ),
            (
                "devops_pull_request_kommentieren",
                json!({ "repo": "r", "id": 1, "text": "t" }),
            ),
            (
                "devops_pull_request_abstimmen",
                json!({ "repo": "r", "id": 1, "stimme": "approve" }),
            ),
            ("devops_pull_request_abschliessen", json!({ "id": 1 })),
            ("devops_pipeline_starten", json!({ "pipeline": 7 })),
        ] {
            let text = text_von(aufruf(&server, name, argumente));
            assert!(
                text.contains("Schreiben ist für kunde aus"),
                "{name}: {text}"
            );
        }
    }

    #[test]
    fn leere_pflichtparameter_und_unbekannte_werkzeuge_sind_parameterfehler() {
        let server = server_mit(vec![eintrag("org", Some("PROJEKT"), true)]);
        let fehler = aufruf(
            &server,
            "devops_workitem_anlegen",
            json!({ "typ": "  ", "titel": "x" }),
        )
        .unwrap_err();
        assert!(fehler.message.contains("typ"), "{}", fehler.message);

        let fehler = aufruf(&server, "devops_gibtsnicht", json!({})).unwrap_err();
        assert!(
            fehler.message.contains("devops_gibtsnicht"),
            "{}",
            fehler.message
        );

        let fehler = aufruf(&server, "devops_workitem", json!({ "id": "abc" })).unwrap_err();
        assert!(fehler.message.contains("Parameter"), "{}", fehler.message);

        // Ein veränderndes Werkzeug ohne Felder sagt, was fehlt.
        let fehler = aufruf(&server, "devops_workitem_aendern", json!({ "id": 1 })).unwrap_err();
        assert!(fehler.message.contains("felder"), "{}", fehler.message);

        let fehler = aufruf(
            &server,
            "devops_workitem_verknuepfen",
            json!({ "id": 1, "ziel": 2, "art": "quatsch" }),
        )
        .unwrap_err();
        assert!(fehler.message.contains("eltern"), "{}", fehler.message);

        let fehler = aufruf(
            &server,
            "devops_pull_request_abstimmen",
            json!({ "repo": "r", "id": 1, "stimme": "vielleicht" }),
        )
        .unwrap_err();
        assert!(fehler.message.contains("approve"), "{}", fehler.message);
    }

    #[test]
    fn die_helfer_rechnen_richtig() {
        assert_eq!(zeichen(None), format::MAX_ZEICHEN);
        assert_eq!(zeichen(Some(5000)), 5000);
        assert_eq!(zeichen(Some(1)), 100);
        assert_eq!(zeilen(None), format::MAX_ZEILEN);
        assert_eq!(zeilen(Some(0)), 1);

        assert_eq!(ref_name("main"), "refs/heads/main");
        assert_eq!(ref_name("refs/heads/main"), "refs/heads/main");
        assert_eq!(ref_name(" feature/x "), "refs/heads/feature/x");

        assert_eq!(team(&None), None);
        assert_eq!(team(&Some("  ".into())), None);
        assert_eq!(team(&Some(" Team A ".into())).as_deref(), Some("Team A"));

        assert_eq!(
            link_typ("Eltern"),
            Some("System.LinkTypes.Hierarchy-Reverse")
        );
        assert_eq!(link_typ("kind"), Some("System.LinkTypes.Hierarchy-Forward"));
        assert_eq!(link_typ("verwandt"), Some("System.LinkTypes.Related"));
        assert_eq!(link_typ("quatsch"), None);

        assert_eq!(stimme_wert("approve"), Some(10));
        assert_eq!(stimme_wert("approve-with-suggestions"), Some(5));
        assert_eq!(stimme_wert("wait"), Some(-5));
        assert_eq!(stimme_wert("reject"), Some(-10));
        assert_eq!(stimme_wert("reset"), Some(0));
        assert_eq!(stimme_wert("vielleicht"), None);

        assert_eq!(zusammenfuehrung(None), Ok("noFastForward"));
        assert_eq!(zusammenfuehrung(Some("  ")), Ok("noFastForward"));
        assert_eq!(zusammenfuehrung(Some("squash")), Ok("squash"));
        assert_eq!(zusammenfuehrung(Some("Rebase")), Ok("rebase"));
        assert_eq!(zusammenfuehrung(Some("rebase-merge")), Ok("rebaseMerge"));
        assert_eq!(zusammenfuehrung(Some("no-ff")), Ok("noFastForward"));
        assert_eq!(zusammenfuehrung(Some("octopus")).unwrap_err().message, "`merge_strategy` muss noFastForward (Standard), squash, rebase oder rebaseMerge sein, nicht „octopus“.");

        assert_eq!(
            patch("add", "/fields/System.Title", json!("x")),
            json!({ "op": "add", "path": "/fields/System.Title", "value": "x" })
        );
    }

    #[test]
    fn nur_ein_fertiger_pull_request_darf_abgeschlossen_werden() {
        let fertig = json!({ "status": "active", "mergeStatus": "succeeded" });
        assert!(pruefe_abschliessbar(42, &fertig).is_ok());
        assert!(abgeschlossen(
            &json!({ "status": "completed", "lastMergeCommit": { "commitId": "abc" } })
        ));
        // `completed` ohne Merge-Commit ist kein Erfolg.
        assert!(!abgeschlossen(&json!({ "status": "completed" })));
        assert!(!abgeschlossen(&fertig));

        let zu = json!({ "status": "completed", "mergeStatus": "succeeded" });
        let fehler = pruefe_abschliessbar(42, &zu).unwrap_err();
        assert!(
            fehler.message.contains("bereits abgeschlossen"),
            "{fehler:?}"
        );

        let weg = json!({ "status": "abandoned" });
        let fehler = pruefe_abschliessbar(42, &weg).unwrap_err();
        assert!(fehler.message.contains("verworfen"), "{fehler:?}");

        let entwurf = json!({ "status": "active", "isDraft": true });
        let fehler = pruefe_abschliessbar(42, &entwurf).unwrap_err();
        assert!(fehler.message.contains("Entwurf"), "{fehler:?}");

        let konflikt = json!({ "status": "active", "mergeStatus": "conflicts" });
        let fehler = pruefe_abschliessbar(42, &konflikt).unwrap_err();
        assert!(fehler.message.contains("Konflikte"), "{fehler:?}");

        let richtlinie = json!({ "status": "active", "mergeStatus": "rejectedByPolicy" });
        let fehler = pruefe_abschliessbar(42, &richtlinie).unwrap_err();
        assert!(fehler.message.contains("Richtlinien"), "{fehler:?}");

        let rechnet = json!({ "status": "active", "mergeStatus": "queued" });
        let fehler = pruefe_abschliessbar(42, &rechnet).unwrap_err();
        assert!(fehler.message.contains("berechnet"), "{fehler:?}");
    }

    #[test]
    fn eine_ablehnung_nennt_den_text_von_devops() {
        let fehler = abschluss_fehler(
            42,
            DevopsFehler::Http {
                status: 400,
                text: "TF401185: A policy on the pull request is not satisfied.".into(),
            },
        );
        assert_eq!(
            fehler.message,
            format::abschluss_abgelehnt(
                42,
                400,
                "TF401185: A policy on the pull request is not satisfied."
            )
        );
        assert!(fehler.message.contains("TF401185"), "{fehler:?}");
        assert!(fehler.message.contains("Richtlinien"), "{fehler:?}");
        assert!(
            fehler.message.contains("Umgangen wird nichts"),
            "{fehler:?}"
        );

        // Ein Netzfehler bleibt ein Netzfehler und nennt keinen PAT.
        let fehler = abschluss_fehler(
            42,
            DevopsFehler::Anmeldung {
                verbindung: "beispiel".into(),
            },
        );
        assert!(fehler.message.contains("beispiel"), "{fehler:?}");
    }

    #[test]
    fn der_ersteller_filter_arbeitet_lokal() {
        let liste = json!({ "value": [
            { "pullRequestId": 1, "createdBy": { "displayName": "Alex Beispiel" } },
            { "pullRequestId": 2, "createdBy": { "displayName": "Anna" } }
        ] });
        let gefiltert = filtern_nach_ersteller(&liste, "beisp");
        assert_eq!(daten::liste(&gefiltert, "value").len(), 1);
        assert_eq!(
            daten::text(&gefiltert, "value.0.pullRequestId").as_deref(),
            Some("1")
        );
        assert!(daten::liste(&filtern_nach_ersteller(&liste, "niemand"), "value").is_empty());
    }

    #[test]
    fn eine_kaputte_organisationsliste_ist_ein_parameterfehler() {
        let server = DevopsServer::mit(
            Zugang::mit_umgebung(&Devops, |_| None),
            Sammlung::mit_umgebung(|_| Some("[{\"name\":".to_string())),
        );
        let fehler = aufruf(&server, "devops_status", json!({})).unwrap_err();
        assert!(
            fehler.message.contains("QUIVER_ACCESS"),
            "{}",
            fehler.message
        );
    }
}
