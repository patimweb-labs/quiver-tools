// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Skills in den Skill-Ordner eines Agenten legen – und wieder entfernen
//! (ADR 0017).
//!
//! **Nur geprüfte Ziele.** Angeboten werden die zwei Orte, die auf diesem Gerät
//! nachgesehen wurden:
//!
//! | Agent | Ordner | geprüft an |
//! |---|---|---|
//! | `claude_code` | `~/.claude/skills/<name>/` | Claude Code |
//! | `pi` | `~/.pi/agent/skills/<name>/` | pi (`dist/core/resource-loader.js`: `<agentDir>/skills`) |
//!
//! Codex fehlt bewusst: auf diesem Gerät liegt kein Codex, also ist sein
//! Skill-Ort nicht geprüft. Ungeprüfte Orte werden nicht angeboten.
//!
//! **Fremde Ordner bleiben unangetastet.** Ein von quiver-skills abgelegter
//! Skill trägt die Markierung [`.quiver-skills.json`](MARKER) mit Quelle und
//! Commit. Nur ein Ordner mit dieser Markierung darf ersetzt oder entfernt
//! werden; alles andere ist ein Fehler, kein Überschreiben.
//!
//! **Erst der Plan, dann die Tat.** Ohne `confirm: true` beschreibt
//! [`Plan::text`] nur, was geschehen würde. Geschrieben wird ausschließlich in
//! [`Plan::ausfuehren`].

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::fehler::Fehler;
use crate::katalog::LIZENZ_DATEI;
use crate::quelle::{self, Skill};

/// Die Markierungsdatei, die einen von quiver-skills abgelegten Ordner
/// ausweist.
pub const MARKER: &str = ".quiver-skills.json";

/// Ein Agent mit geprüftem Skill-Ordner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Agent {
    /// Claude Code: `~/.claude/skills/<name>/`.
    ClaudeCode,
    /// pi: `~/.pi/agent/skills/<name>/`.
    Pi,
}

impl Agent {
    /// Alle Ziele, die angeboten werden.
    pub const ALLE: &'static [Agent] = &[Agent::ClaudeCode, Agent::Pi];

    /// Der Name im Parameter `agent`.
    pub fn name(self) -> &'static str {
        match self {
            Agent::ClaudeCode => "claude_code",
            Agent::Pi => "pi",
        }
    }

    /// Ein Satz für die Antwort an den Agenten.
    pub fn titel(self) -> &'static str {
        match self {
            Agent::ClaudeCode => "Claude Code",
            Agent::Pi => "pi",
        }
    }

    /// Der Ort, an dem dieser Agent seine Skills sucht: `<heim>/…`.
    pub fn ordner(self, heim: &Path) -> PathBuf {
        match self {
            Agent::ClaudeCode => heim.join(".claude").join("skills"),
            Agent::Pi => heim.join(".pi").join("agent").join("skills"),
        }
    }

    /// Der Agent zu einem Namen; unbekannt ist ein Fehler, kein Raten.
    pub fn aus_text(text: &str) -> Result<Agent, Fehler> {
        let gesucht = text.trim().to_ascii_lowercase();
        Agent::ALLE
            .iter()
            .copied()
            .find(|agent| agent.name() == gesucht)
            .ok_or_else(|| Fehler::UnbekannterAgent {
                name: text.trim().to_string(),
                bekannt: Agent::namen(),
            })
    }

    /// Die Namen aller angebotenen Ziele, für Meldungen und das Schema.
    pub fn namen() -> String {
        Agent::ALLE
            .iter()
            .map(|agent| agent.name())
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// Das Home-Verzeichnis, unter dem die Skill-Ordner liegen.
///
/// Im Betrieb aus `HOME` (bzw. `USERPROFILE` unter Windows). Tests bauen es
/// mit [`Heim::neu`] auf einen temporären Ordner – **nie** auf das echte Home.
#[derive(Debug, Clone)]
pub struct Heim {
    wurzel: PathBuf,
}

impl Heim {
    /// Ein festes Home (Tests, Sonderfälle).
    pub fn neu(wurzel: impl Into<PathBuf>) -> Heim {
        Heim {
            wurzel: wurzel.into(),
        }
    }

    /// Das Home des laufenden Benutzers.
    pub fn aus_umgebung() -> Result<Heim, Fehler> {
        let wert = std::env::var("HOME")
            .or_else(|_| std::env::var("USERPROFILE"))
            .ok()
            .map(|wert| wert.trim().to_string())
            .filter(|wert| !wert.is_empty());
        match wert {
            Some(wert) => Ok(Heim::neu(wert)),
            None => Err(Fehler::KeinHeim),
        }
    }

    /// Der Ordner selbst.
    pub fn wurzel(&self) -> &Path {
        &self.wurzel
    }
}

/// Was in der Markierungsdatei steht: welcher Skill, aus welcher Quelle, aus
/// welchem Commit, wann abgelegt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Markierung {
    /// Immer `quiver-skills` – ein anderer Wert ist keine Markierung von uns.
    pub werkzeug: String,
    pub name: String,
    pub quelle: String,
    pub commit: String,
    pub installiert_am: u64,
}

impl Markierung {
    /// Die Markierung für einen Skill.
    pub fn neu(skill: &Skill) -> Markierung {
        let quelle = skill.quelle_daten();
        Markierung {
            werkzeug: crate::werkzeug::NAME.to_string(),
            name: skill.name.to_string(),
            quelle: skill.quelle.to_string(),
            commit: quelle
                .map(|quelle| quelle.commit.to_string())
                .unwrap_or_default(),
            installiert_am: jetzt(),
        }
    }

    /// Steht in dieser Datei eine Markierung von quiver-skills?
    pub fn gelesen(pfad: &Path) -> Option<Markierung> {
        let text = fs::read_to_string(pfad).ok()?;
        let markierung: Markierung = serde_json::from_str(&text).ok()?;
        (markierung.werkzeug == crate::werkzeug::NAME).then_some(markierung)
    }

    fn als_text(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }
}

/// Was am Zielort schon steht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Bestand {
    /// Es gibt noch keinen Ordner.
    Nichts,
    /// Ein von quiver-skills abgelegter Skill (darf ersetzt werden).
    Eigen(Markierung),
    /// Ein fremder Ordner (bleibt unangetastet).
    Fremd,
}

/// Was geschehen würde bzw. geschehen ist.
#[derive(Debug, Clone)]
pub struct Plan {
    pub skill: &'static Skill,
    pub agent: Agent,
    /// Der Zielordner `<skills>/<name>`.
    pub ziel: PathBuf,
    pub bestand: Bestand,
}

impl Plan {
    /// Den Plan für einen Skill und einen Agenten bauen – ohne etwas zu
    /// schreiben.
    pub fn neu(skill: &'static Skill, agent: Agent, heim: &Heim) -> Plan {
        let ziel = agent.ordner(heim.wurzel()).join(skill.name);
        let bestand = bestand(&ziel, skill.name);
        Plan {
            skill,
            agent,
            ziel,
            bestand,
        }
    }

    /// Die Dateien, die abgelegt werden: alle aus dem Skill plus `LICENSE`.
    pub fn dateien(&self) -> Vec<&'static str> {
        let mut aus: Vec<&'static str> =
            self.skill.dateien.iter().map(|datei| datei.pfad).collect();
        if self.skill.datei(LIZENZ_DATEI).is_none() {
            aus.push(LIZENZ_DATEI);
        }
        aus
    }

    /// Der Plan als Text für den Agenten – englisch wie alle Antworten der
    /// Werkzeuge.
    pub fn text(&self) -> String {
        let quelle = self
            .skill
            .quelle_daten()
            .map(|quelle| {
                format!(
                    "{} · commit {} · {} · {}",
                    quelle.id, quelle.commit, quelle.lizenz, quelle.urheber
                )
            })
            .unwrap_or_default();
        let mut text = format!(
            "skill_install · {}\n- skill: {} ({})\n- source: {}\n- agent: {} → {}\n- files: \
             {}\n",
            self.agent.name(),
            self.skill.name,
            self.skill.kategorie,
            quelle,
            self.agent.titel(),
            self.ziel.display(),
            self.dateien().join(", ")
        );
        match &self.bestand {
            Bestand::Nichts => text.push_str(
                "- target: does not exist yet; the folder will be created with the marker \
                 `.quiver-skills.json`.\n",
            ),
            Bestand::Eigen(markierung) => text.push_str(&format!(
                "- target: holds a quiver-skills installation ({}, commit {}, installed {}); it \
                 will be replaced.\n",
                markierung.quelle,
                quelle::schonend(&markierung.commit),
                markierung.installiert_am
            )),
            Bestand::Fremd => text.push_str(
                "- target: exists and was NOT installed by quiver-skills (no `.quiver-skills.json` \
                 marker or a different tool). It stays untouched – choose another agent or \
                 another name.\n",
            ),
        }
        text.push_str("Nothing has been written. Call again with confirm: true to do it.");
        text
    }

    /// Die Tat: Ordner anlegen (einen eigenen vorher ersetzen), Dateien und
    /// Markierung schreiben.
    pub fn ausfuehren(self) -> Result<String, Fehler> {
        if self.bestand == Bestand::Fremd {
            return Err(Fehler::FremderOrdner(self.ziel));
        }
        if let Some(eltern) = self.ziel.parent() {
            fs::create_dir_all(eltern).map_err(ablage)?;
        }
        if matches!(self.bestand, Bestand::Eigen(_)) {
            fs::remove_dir_all(&self.ziel).map_err(ablage)?;
        }
        fs::create_dir_all(&self.ziel).map_err(ablage)?;

        for datei in self.skill.dateien {
            let ziel = pfad_im_ordner(&self.ziel, datei.pfad)?;
            if let Some(eltern) = ziel.parent() {
                fs::create_dir_all(eltern).map_err(ablage)?;
            }
            fs::write(&ziel, datei.bytes()?).map_err(ablage)?;
        }

        // Die Lizenz der Quelle gehört zum ausgelieferten Text (MIT).
        if self.skill.datei(LIZENZ_DATEI).is_none() {
            if let Some(quelle) = self.skill.quelle_daten() {
                fs::write(
                    self.ziel.join(LIZENZ_DATEI),
                    quelle.lizenz_als_text()?.as_bytes(),
                )
                .map_err(ablage)?;
            }
        }

        let markierung = Markierung::neu(self.skill);
        fs::write(self.ziel.join(MARKER), markierung.als_text()).map_err(ablage)?;

        Ok(format!(
            "Installed skill „{}“ for {} in {}.\n\n- files: {}\n- marker: {} (source {}, commit \
             {})\nNothing was executed. Read the skill with skill_read or a file browser.",
            self.skill.name,
            self.agent.titel(),
            self.ziel.display(),
            self.dateien().join(", "),
            MARKER,
            markierung.quelle,
            quelle::schonend(&markierung.commit)
        ))
    }
}

/// Was am Zielort für einen Skill steht.
fn bestand(ziel: &Path, name: &str) -> Bestand {
    if !ziel.exists() {
        return Bestand::Nichts;
    }
    if !ziel.is_dir() {
        return Bestand::Fremd;
    }
    match Markierung::gelesen(&ziel.join(MARKER)) {
        Some(markierung) if markierung.name == name => Bestand::Eigen(markierung),
        _ => Bestand::Fremd,
    }
}

/// Ein Pfad innerhalb des Zielordners – `..` und absolute Pfade sind gesperrt.
fn pfad_im_ordner(ordner: &Path, relativ: &str) -> Result<PathBuf, Fehler> {
    crate::katalog::pfad_pruefen(relativ)?;
    Ok(ordner.join(relativ))
}

/// Sekunden seit 1970 – nur für die Markierung.
fn jetzt() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|dauer| dauer.as_secs())
        .unwrap_or_default()
}

fn ablage(fehler: std::io::Error) -> Fehler {
    Fehler::Ablage(fehler.to_string())
}

/// Das Ergebnis von [`deinstallieren`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entfernt {
    /// Der Ordner war nicht da – nichts zu tun.
    Nichts,
    /// Der Ordner wurde entfernt; mit der Markierung, die darin stand.
    Ordner(Markierung),
}

/// Den Plan für `skill_uninstall`: beschreiben, ohne zu löschen.
pub fn plan_entfernen(name: &str, agent: Agent, heim: &Heim) -> Result<(PathBuf, Bestand), Fehler> {
    let name = name.trim();
    if name.is_empty() || name.contains('/') || name.contains('\\') || name == ".." || name == "." {
        return Err(Fehler::PfadAusbruch(name.to_string()));
    }
    let ziel = agent.ordner(heim.wurzel()).join(name);
    Ok((ziel.clone(), bestand(&ziel, name)))
}

/// Einen Ordner entfernen, **nur** wenn er die Markierung von quiver-skills
/// trägt.
pub fn deinstallieren(name: &str, agent: Agent, heim: &Heim) -> Result<Entfernt, Fehler> {
    let (ziel, bestand) = plan_entfernen(name, agent, heim)?;
    match bestand {
        Bestand::Nichts => Ok(Entfernt::Nichts),
        Bestand::Fremd => Err(Fehler::FremderOrdner(ziel)),
        Bestand::Eigen(markierung) => {
            fs::remove_dir_all(&ziel).map_err(ablage)?;
            Ok(Entfernt::Ordner(markierung))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::katalog::Katalog;

    fn skill(name: &str) -> &'static Skill {
        Katalog::alle().finden(name).expect("Skill")
    }

    #[test]
    fn die_gepruefen_ziele_liegen_unter_dem_home() {
        let heim = Heim::neu("/tmp/heim");
        assert_eq!(
            Agent::ClaudeCode.ordner(heim.wurzel()),
            PathBuf::from("/tmp/heim/.claude/skills")
        );
        assert_eq!(
            Agent::Pi.ordner(heim.wurzel()),
            PathBuf::from("/tmp/heim/.pi/agent/skills")
        );
    }

    #[test]
    fn nur_gepruefte_agenten_werden_erkannt() {
        assert_eq!(Agent::aus_text("claude_code").unwrap(), Agent::ClaudeCode);
        assert_eq!(Agent::aus_text(" PI ").unwrap(), Agent::Pi);
        assert!(Agent::aus_text("codex").is_err());
        assert!(Agent::aus_text("").is_err());
        assert_eq!(Agent::namen(), "claude_code, pi");
    }

    #[test]
    fn ein_plan_ohne_confirm_schreibt_nichts() {
        let heim = std::env::temp_dir().join("quiver-skills-plan-test");
        let _ = fs::remove_dir_all(&heim);
        let plan = Plan::neu(skill("tdd"), Agent::Pi, &Heim::neu(&heim));
        assert_eq!(plan.bestand, Bestand::Nichts);
        assert!(plan.text().contains("Nothing has been written"));
        assert!(!heim.exists(), "der Plan darf nichts anlegen");
    }

    #[test]
    fn ein_fremder_ordner_ist_fremd() {
        let heim = tempfile::tempdir().unwrap();
        let ordner = Agent::ClaudeCode.ordner(heim.path()).join("tdd");
        fs::create_dir_all(&ordner).unwrap();
        fs::write(ordner.join("SKILL.md"), "fremd").unwrap();
        let plan = Plan::neu(skill("tdd"), Agent::ClaudeCode, &Heim::neu(heim.path()));
        assert_eq!(plan.bestand, Bestand::Fremd);
        assert!(plan.text().contains("stays untouched"));
        assert!(plan.ausfuehren().is_err());
        assert_eq!(
            fs::read_to_string(ordner.join("SKILL.md")).unwrap(),
            "fremd"
        );
    }

    #[test]
    fn die_markierung_weist_einen_eigenen_ordner_aus() {
        let heim = tempfile::tempdir().unwrap();
        let plan = Plan::neu(skill("tdd"), Agent::Pi, &Heim::neu(heim.path()));
        let bericht = plan.ausfuehren().expect("ablegen");
        assert!(bericht.contains("Installed skill „tdd“"));

        let ziel = Agent::Pi.ordner(heim.path()).join("tdd");
        let markierung = Markierung::gelesen(&ziel.join(MARKER)).expect("Markierung");
        assert_eq!(markierung.werkzeug, "skills");
        assert_eq!(markierung.name, "tdd");
        assert_eq!(markierung.quelle, "mattpocock");
        assert_eq!(markierung.commit.len(), 40);
        assert!(ziel.join(LIZENZ_DATEI).is_file());
        assert!(fs::read_to_string(ziel.join(LIZENZ_DATEI))
            .unwrap()
            .contains("Matt Pocock"));

        let wieder = Plan::neu(skill("tdd"), Agent::Pi, &Heim::neu(heim.path()));
        assert!(matches!(wieder.bestand, Bestand::Eigen(_)));
        assert!(wieder.text().contains("will be replaced"));
    }

    #[test]
    fn eine_markierung_eines_anderen_werkzeugs_gilt_nicht() {
        let heim = tempfile::tempdir().unwrap();
        let ziel = Agent::Pi.ordner(heim.path()).join("tdd");
        fs::create_dir_all(&ziel).unwrap();
        fs::write(
            ziel.join(MARKER),
            r#"{"werkzeug":"etwas-anderes","name":"tdd","quelle":"x","commit":"y","installiert_am":0}"#,
        )
        .unwrap();
        assert_eq!(
            Plan::neu(skill("tdd"), Agent::Pi, &Heim::neu(heim.path())).bestand,
            Bestand::Fremd
        );
    }

    #[test]
    fn deinstallieren_trifft_nur_markierte_ordner() {
        let heim = tempfile::tempdir().unwrap();
        let eigenes = Heim::neu(heim.path());

        // Nichts da: nichts zu tun.
        assert_eq!(
            deinstallieren("tdd", Agent::Pi, &eigenes).unwrap(),
            Entfernt::Nichts
        );

        // Fremd: Fehler, Ordner bleibt.
        let fremd = Agent::Pi.ordner(heim.path()).join("fremd");
        fs::create_dir_all(&fremd).unwrap();
        assert!(deinstallieren("fremd", Agent::Pi, &eigenes).is_err());
        assert!(fremd.is_dir());

        // Eigen: weg.
        Plan::neu(skill("tdd"), Agent::Pi, &eigenes)
            .ausfuehren()
            .unwrap();
        assert!(matches!(
            deinstallieren("tdd", Agent::Pi, &eigenes).unwrap(),
            Entfernt::Ordner(_)
        ));
        assert!(!Agent::Pi.ordner(heim.path()).join("tdd").exists());
    }

    #[test]
    fn ein_ausbruch_im_namen_ist_ein_fehler() {
        let heim = Heim::neu("/tmp/heim");
        for name in ["../x", "a/b", "a\\b", "..", ""] {
            assert!(
                plan_entfernen(name, Agent::Pi, &heim).is_err(),
                "„{name}“ müsste abgelehnt werden"
            );
        }
    }
}
