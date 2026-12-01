// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Der MCP-Server: Skills über stdio (Aufgabe 22, ADR 0017).
//!
//! Vier Werkzeuge, davon zwei nur mit dem Schalter `install`:
//!
//! | lesend (`read_only_hint`) | verändernd (`destructive_hint`) |
//! |---|---|
//! | `skills_list`, `skill_read` | `skill_install`, `skill_uninstall` |
//!
//! **Werkzeuge, keine Resources.** Der quiver-Client reicht heute nur die
//! Werkzeuge eines Eintrags an die Agenten durch; Resources und die offizielle
//! Skills-Erweiterung von MCP (SEP-2640, `skills/list`, `skill://`) kommen
//! später dazu, ohne dass die Daten anders aussehen müssten.
//!
//! Der Filter (`SKILLS_FILTER`) ist Teil des Katalogs: er entscheidet, was
//! `skills_list` zeigt, was `skill_read` liest und was `skill_install` ablegt.
//!
//! Die Antworten sind englisch wie bei allen anderen Programmen; die
//! Bibliothekseinträge und die Hilfe im quiver-Fenster bleiben deutsch.

use std::any::Any;

use quiver_tools_kern::{antwort, Zugang};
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
use serde_json::Value;

use crate::fehler::Fehler;
use crate::install::{self, Agent, Bestand, Entfernt, Heim, Plan};
use crate::katalog::{einzeiler, Katalog, STANDARD_DATEI};
use crate::quelle;
use crate::werkzeug::{FILTER, INSTALL};

/// Was ein Werkzeug zurückgibt.
type Ergebnis = Result<CallToolResult, McpError>;

/// Die Server-Instruktionen bleiben unter dieser Grenze.
pub const INSTRUKTIONEN_GRENZE: usize = 2000;

/// Der Skills-Server: der Katalog aus der Umgebung und – für Tests – ein
/// festes Home.
pub struct SkillsServer {
    zugang: Zugang,
    katalog: Katalog,
    /// Dürfen `skill_install` und `skill_uninstall` erscheinen?
    install: bool,
    /// Ein festes Home (Tests). Im Betrieb `None`: dann gilt `HOME`.
    heim: Option<Heim>,
}

impl SkillsServer {
    /// Der Normalfall: Filter und Schalter aus der Umgebung, Home vom System.
    pub fn neu(zugang: Zugang) -> Self {
        SkillsServer::mit_home(zugang, None)
    }

    /// Ein festes Home – der einzige Weg, den Tests nehmen. Das echte Home
    /// wird nie angefasst.
    pub fn mit_home(zugang: Zugang, heim: Option<Heim>) -> Self {
        let filter = zugang.wert(FILTER).unwrap_or_default().to_string();
        let install = install_an(&zugang);
        SkillsServer {
            katalog: Katalog::aus_filter(&filter),
            zugang,
            install,
            heim,
        }
    }

    /// Die Server-Instruktionen für diesen Katalog.
    pub fn instruktionen(&self) -> String {
        instruktionen(&self.katalog, self.install)
    }

    /// Alle Werkzeuge, wie `tools/list` sie meldet.
    pub fn werkzeuge(&self) -> Vec<Tool> {
        let mut alle = self.lesende_werkzeuge();
        if self.install {
            alle.extend(self.schreibende_werkzeuge());
        }
        alle
    }

    fn lesende_werkzeuge(&self) -> Vec<Tool> {
        vec![
            lesend::<ListenParam>(
                "skills_list",
                "List skills",
                "Lists every skill this program offers: name, the description from the SKILL.md \
                 frontmatter, category, source (repository, commit, license) and the extra files \
                 that belong to it. With `query`, the list is filtered over name and description.",
            ),
            lesend::<LesenParam>(
                "skill_read",
                "Read skill",
                "Returns one file of a skill as text, `SKILL.md` by default. Only the files \
                 listed by skills_list are allowed, plus `LICENSE` (the license of the source). \
                 Paths cannot leave the skill: no `..`, no absolute paths.",
            ),
        ]
    }

    fn schreibende_werkzeuge(&self) -> Vec<Tool> {
        vec![
            schreibend::<InstallierenParam>(
                "skill_install",
                "Install skill",
                "Copies a skill into the skill folder of an agent (`claude_code` → \
                 ~/.claude/skills/<name>/, `pi` → ~/.pi/agent/skills/<name>/). Without `confirm: \
                 true` it only describes the plan. It never writes over a folder it did not \
                 create: an installation carries the marker `.quiver-skills.json`, foreign \
                 folders are refused. Scripts are copied as text and never executed.",
            ),
            schreibend::<EntfernenParam>(
                "skill_uninstall",
                "Remove skill",
                "Removes a skill folder that quiver-skills installed, recognised by the marker \
                 `.quiver-skills.json`. Without `confirm: true` it only describes the plan. \
                 Folders without that marker stay untouched.",
            ),
        ]
    }

    /// Ein Werkzeug aufrufen. Auch der Weg, den die Tests nehmen.
    pub fn aufrufen(&self, name: &str, roh: Option<JsonObject>) -> Ergebnis {
        match name {
            "skills_list" => self.liste(roh),
            "skill_read" => self.lesen(roh),
            "skill_install" if self.install => self.installieren(roh),
            "skill_uninstall" if self.install => self.entfernen(roh),
            sonst => Err(McpError::invalid_params(
                format!(
                    "Unknown tool „{sonst}“. This program offers: {}.",
                    self.werkzeuge()
                        .iter()
                        .map(|werkzeug| werkzeug.name.to_string())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                None,
            )),
        }
    }

    // ---------------------------------------------------------- lesend

    fn liste(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: ListenParam = argumente(roh)?;
        Ok(antwort(self.katalog.liste(p.query.as_deref())))
    }

    fn lesen(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: LesenParam = argumente(roh)?;
        let datei = p.datei.as_deref().unwrap_or(STANDARD_DATEI);
        let gelesen = self.katalog.lesen(&p.name, Some(datei)).map_err(fehler)?;
        Ok(antwort(gelesen.text))
    }

    // ------------------------------------------------------ verändernd

    fn installieren(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: InstallierenParam = argumente(roh)?;
        let skill = self.katalog.finden(&p.name).map_err(fehler)?;
        let agent = Agent::aus_text(&p.agent).map_err(fehler)?;
        let heim = self.heim()?;
        let plan = Plan::neu(skill, agent, &heim);
        if !p.confirm.unwrap_or(false) {
            return Ok(antwort(plan.text()));
        }
        if plan.bestand == Bestand::Fremd {
            return Err(fehler(Fehler::FremderOrdner(plan.ziel.clone())));
        }
        Ok(antwort(plan.ausfuehren().map_err(fehler)?))
    }

    fn entfernen(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: EntfernenParam = argumente(roh)?;
        let agent = Agent::aus_text(&p.agent).map_err(fehler)?;
        let heim = self.heim()?;
        let (ziel, bestand) = install::plan_entfernen(&p.name, agent, &heim).map_err(fehler)?;
        if !p.confirm.unwrap_or(false) {
            return Ok(antwort(entfernungsplan(&p.name, agent, &ziel, &bestand)));
        }
        match install::deinstallieren(&p.name, agent, &heim).map_err(fehler)? {
            Entfernt::Nichts => Ok(antwort(format!(
                "No skill „{}“ in {} – nothing to remove.",
                p.name.trim(),
                agent.titel()
            ))),
            Entfernt::Ordner(markierung) => Ok(antwort(format!(
                "Removed skill „{}“ for {} from {} (installed from {} at commit {}).",
                p.name.trim(),
                agent.titel(),
                ziel.display(),
                markierung.quelle,
                quelle::schonend(&markierung.commit)
            ))),
        }
    }

    /// Das Home: fest gesetzt (Tests) oder aus der Umgebung.
    fn heim(&self) -> Result<Heim, McpError> {
        match &self.heim {
            Some(heim) => Ok(heim.clone()),
            None => Heim::aus_umgebung().map_err(fehler),
        }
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

/// Ein veränderndes Werkzeug (`destructive_hint`, AGENTS.md §8).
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
        McpError::invalid_params(format!("The parameters do not fit: {fehler}"), None)
    })
}

/// Ein Fehler dieses Werkzeugs als MCP-Fehler (ohne Geheimnisse).
fn fehler(fehler: Fehler) -> McpError {
    McpError::invalid_params(fehler.to_string(), None)
}

/// Ist der Schalter `install` an? Er kommt aus dem Zugang des Kerns.
fn install_an(zugang: &Zugang) -> bool {
    quiver_tools_kern::schalter_aus(zugang.wert(INSTALL))
}

/// Der Plan für `skill_uninstall`, als Text.
fn entfernungsplan(name: &str, agent: Agent, ziel: &std::path::Path, bestand: &Bestand) -> String {
    let mut text = format!(
        "skill_uninstall · {}\n- skill: {}\n- agent: {} → {}\n",
        agent.name(),
        name.trim(),
        agent.titel(),
        ziel.display()
    );
    match bestand {
        Bestand::Nichts => text.push_str("- target: does not exist; nothing to remove.\n"),
        Bestand::Eigen(markierung) => text.push_str(&format!(
            "- target: installed by quiver-skills from {} (commit {}, installed {}); the whole \
             folder will be removed.\n",
            markierung.quelle,
            quelle::schonend(&markierung.commit),
            markierung.installiert_am
        )),
        Bestand::Fremd => text.push_str(
            "- target: exists but carries no `.quiver-skills.json` marker from quiver-skills. It \
             stays untouched.\n",
        ),
    }
    text.push_str("Nothing has been removed. Call again with confirm: true to do it.");
    text
}

/// Die Server-Instruktionen (MCP `instructions`).
///
/// Der Agent soll wissen, dass es Skills gibt und wie er sie liest. Solange
/// Namen und Einzeiler unter [`INSTRUKTIONEN_GRENZE`] Zeichen bleiben, stehen
/// sie hier; sonst nennt der Text nur die Anzahl und verweist auf
/// `skills_list`.
pub fn instruktionen(katalog: &Katalog, install: bool) -> String {
    let mut text = String::from(
        "This program carries agent skills: folders with a SKILL.md and sometimes extra files. \
         When a task matches one, check skills_list, read the matching skill with skill_read and \
         follow it. Skills are text; nothing here is executed.",
    );

    if katalog.anzahl() == 0 {
        text.push_str(
            "\n\nThe filter in the quiver window currently hides every skill. Ask the user to \
             widen it.",
        );
        return text;
    }

    let mut liste = format!("\n\n{} skills available:\n", katalog.anzahl());
    for skill in katalog.skills() {
        liste.push_str(&format!(
            "- {}: {}\n",
            skill.name,
            einzeiler(skill.beschreibung, 120)
        ));
    }
    if install {
        liste.push_str(
            "\nskill_install copies a skill into an agent's skill folder (claude_code, pi); \
             skill_uninstall removes one this program installed.",
        );
    }

    if text.chars().count() + liste.chars().count() <= INSTRUKTIONEN_GRENZE {
        text.push_str(&liste);
    } else {
        let quellen = katalog
            .quellen()
            .iter()
            .map(|quelle| quelle.id)
            .collect::<Vec<_>>()
            .join(", ");
        text.push_str(&format!(
            "\n\n{} skills from {quellen} are available; skills_list lists their names, \
             descriptions and files.",
            katalog.anzahl()
        ));
        if install {
            text.push_str(
                " skill_install copies a skill into an agent's skill folder, skill_uninstall \
                 removes one this program installed.",
            );
        }
    }
    text
}

// ------------------------------------------------------------- Parameter

/// Parameters of `skills_list`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct ListenParam {
    /// Filters over name and description; without it every skill is listed.
    #[serde(default)]
    pub query: Option<String>,
}

/// Parameters of `skill_read`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct LesenParam {
    /// Skill name from skills_list, e.g. `tdd`.
    #[serde(rename = "name")]
    pub name: String,
    /// File inside the skill (default `SKILL.md`); `LICENSE` returns the
    /// license of the source.
    #[serde(rename = "file", alias = "datei", default)]
    pub datei: Option<String>,
}

/// Parameters of `skill_install`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct InstallierenParam {
    /// Skill name from skills_list.
    #[serde(rename = "name")]
    pub name: String,
    /// Target agent: `claude_code` (~/.claude/skills/) or `pi`
    /// (~/.pi/agent/skills/). Other agents are not offered.
    #[serde(rename = "agent")]
    pub agent: String,
    /// Without `true` the tool only describes the plan and writes nothing.
    #[serde(rename = "confirm", default)]
    pub confirm: Option<bool>,
}

/// Parameters of `skill_uninstall`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct EntfernenParam {
    /// Name of the installed skill folder.
    #[serde(rename = "name")]
    pub name: String,
    /// Target agent: `claude_code` or `pi`.
    #[serde(rename = "agent")]
    pub agent: String,
    /// Without `true` the tool only describes the plan and removes nothing.
    #[serde(rename = "confirm", default)]
    pub confirm: Option<bool>,
}

// -------------------------------------------------------------- MCP-Anker

impl ServerHandler for SkillsServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(quiver_tools_kern::mcp::server_info(&self.zugang))
            .with_instructions(self.instruktionen())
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
            .map(CallToolResponse::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn katalog(filter: &str) -> Katalog {
        Katalog::aus_filter(filter)
    }

    #[test]
    fn die_instruktionen_bleiben_unter_der_grenze() {
        let text = instruktionen(&katalog(""), true);
        assert!(
            text.chars().count() <= INSTRUKTIONEN_GRENZE,
            "{} Zeichen",
            text.chars().count()
        );
        assert!(text.contains("skills_list"), "{text}");
        assert!(text.contains("skill_read"), "{text}");
    }

    #[test]
    fn ein_kleiner_katalog_nennt_namen_und_einzeiler() {
        let text = instruktionen(&katalog("tdd"), false);
        assert!(text.contains("- tdd: "), "{text}");
        assert!(!text.contains("skill_install"), "{text}");
        assert!(
            text.chars().count() <= INSTRUKTIONEN_GRENZE,
            "{} Zeichen",
            text.chars().count()
        );
    }

    #[test]
    fn ein_leerer_katalog_sagt_es() {
        let text = instruktionen(&katalog("gibtsnicht"), false);
        assert!(text.contains("hides every skill"), "{text}");
    }
}
