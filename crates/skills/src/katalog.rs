// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Der Katalog: welche Skills es gibt, welcher Filter gilt und wie man sie
//! liest. Reine Funktionen über den eingebetteten Daten – kein Dateizugriff,
//! kein Netz (ADR 0017).
//!
//! Der Filter (`filter` im quiver-Fenster, Umgebungsvariable `SKILLS_FILTER`)
//! ist eine kommagetrennte Liste aus **Kategorien** und **Namen**. Er
//! entscheidet, was das Programm überhaupt anbietet: `skills_list` zeigt den
//! gefilterten Katalog, `skill_read` liest daraus, `skill_install` legt daraus
//! ab. Ein leerer Filter heißt „alles“.

use crate::fehler::Fehler;
use crate::quelle::{self, Quelle, Skill};

/// Die Datei, die beim Lesen ohne `file` gemeint ist.
pub const STANDARD_DATEI: &str = "SKILL.md";

/// Die Lizenzdatei: sie gehört zur Quelle, nicht zum Skill, wird aber je Skill
/// mit ausgeliefert (MIT verlangt den Vermerk beim Verteilen).
pub const LIZENZ_DATEI: &str = "LICENSE";

/// Der gefilterte Katalog.
#[derive(Debug, Clone)]
pub struct Katalog {
    skills: Vec<&'static Skill>,
    filter: Vec<String>,
}

/// Eine gelesene Datei samt Kopfzeile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gelesen {
    /// Die Antwort für den Agenten: Kopfzeile und Inhalt.
    pub text: String,
    /// Der reine Inhalt der Datei.
    pub inhalt: String,
    /// Der Pfad innerhalb des Skills.
    pub datei: String,
    /// Der Skill, aus dem gelesen wurde.
    pub skill: &'static str,
}

impl Katalog {
    /// Alle eingebetteten Skills, ohne Filter.
    pub fn alle() -> Katalog {
        Katalog {
            skills: quelle::skills().iter().collect(),
            filter: Vec::new(),
        }
    }

    /// Der Katalog für einen Filter: Kategorien und Namen, kommagetrennt.
    pub fn aus_filter(filter: &str) -> Katalog {
        let gesucht: Vec<String> = filter
            .split(',')
            .map(|teil| teil.trim().to_ascii_lowercase())
            .filter(|teil| !teil.is_empty())
            .collect();
        if gesucht.is_empty() {
            return Katalog::alle();
        }
        let skills = quelle::skills()
            .iter()
            .filter(|skill| {
                gesucht.iter().any(|teil| {
                    skill.name.to_ascii_lowercase() == *teil
                        || skill.kategorie.to_ascii_lowercase() == *teil
                })
            })
            .collect();
        Katalog {
            skills,
            filter: gesucht,
        }
    }

    /// Die Skills dieses Katalogs.
    pub fn skills(&self) -> &[&'static Skill] {
        &self.skills
    }

    /// Wie viele Skills übrig sind.
    pub fn anzahl(&self) -> usize {
        self.skills.len()
    }

    /// Der Filter als Text (leer, wenn keiner gesetzt ist).
    pub fn filter(&self) -> String {
        self.filter.join(", ")
    }

    /// Die Quellen, die im Katalog vorkommen.
    pub fn quellen(&self) -> Vec<&'static Quelle> {
        let mut aus: Vec<&'static Quelle> = Vec::new();
        for skill in &self.skills {
            if !aus.iter().any(|quelle| quelle.id == skill.quelle) {
                if let Some(quelle) = quelle::quelle(skill.quelle) {
                    aus.push(quelle);
                }
            }
        }
        aus
    }

    /// Die Kategorien mit ihrer Anzahl, alphabetisch.
    pub fn kategorien(&self) -> Vec<(&'static str, usize)> {
        kategorien(&self.skills)
    }

    /// Ein Skill nach Namen.
    pub fn finden(&self, name: &str) -> Result<&'static Skill, Fehler> {
        let gesucht = name.trim().to_ascii_lowercase();
        if gesucht.is_empty() {
            return Err(Fehler::UnbekannterSkill(name.to_string()));
        }
        self.skills
            .iter()
            .find(|skill| skill.name.to_ascii_lowercase() == gesucht)
            .copied()
            .ok_or(Fehler::UnbekannterSkill(gesucht))
    }

    /// `skills_list`: alle Skills mit Name, Beschreibung, Kategorie, Quelle und
    /// Zusatzdateien; `query` filtert über Name und Beschreibung.
    pub fn liste(&self, query: Option<&str>) -> String {
        let query = query.map(str::trim).filter(|query| !query.is_empty());
        let gesucht = query.map(str::to_ascii_lowercase);
        let passend: Vec<&'static Skill> = self
            .skills
            .iter()
            .copied()
            .filter(|skill| match &gesucht {
                None => true,
                Some(gesucht) => {
                    skill.name.to_ascii_lowercase().contains(gesucht)
                        || skill.beschreibung.to_ascii_lowercase().contains(gesucht)
                }
            })
            .collect();

        let mut text = format!("{} of {} skills", passend.len(), self.skills.len());
        let filter = self.filter();
        if !filter.is_empty() {
            text.push_str(&format!(" (filter: {filter})"));
        }
        if let Some(query) = query {
            text.push_str(&format!(" · query „{query}“"));
        }
        text.push('\n');

        for quelle in self.quellen() {
            text.push_str(&format!(
                "source {}: {} · commit {} ({}) · {} · {}\n",
                quelle.id, quelle.url, quelle.commit, quelle.datum, quelle.lizenz, quelle.urheber
            ));
        }

        if passend.is_empty() {
            text.push_str(
                "\nNo skill matches. `skills_list` without `query` shows everything this program \
                 offers.",
            );
            return text;
        }

        for (kategorie, anzahl) in kategorien(&passend) {
            text.push_str(&format!("\n{kategorie} ({anzahl})\n"));
            for skill in passend.iter().filter(|skill| skill.kategorie == kategorie) {
                let dateien: Vec<&str> = skill.dateien.iter().map(|datei| datei.pfad).collect();
                text.push_str(&format!(
                    "- {} — {}\n  source: {} ({}) · files: {}\n",
                    skill.name,
                    einzeiler(skill.beschreibung, 240),
                    skill.quelle,
                    quelle::schonend(
                        quelle::quelle(skill.quelle)
                            .map(|quelle| quelle.commit)
                            .unwrap_or_default()
                    ),
                    dateien.join(", ")
                ));
            }
        }
        text.push_str("\nRead a skill with skill_read (name, and file for anything but SKILL.md).");
        text
    }

    /// `skill_read`: eine Datei eines Skills, als Text.
    ///
    /// Erlaubt ist jeder Pfad, der **in der Liste des Skills** steht, und
    /// `LICENSE` (die Lizenz der Quelle, die beim Ablegen mitgeliefert wird).
    pub fn lesen(&self, name: &str, datei: Option<&str>) -> Result<Gelesen, Fehler> {
        let skill = self.finden(name)?;
        let pfad = datei.map(str::trim).filter(|pfad| !pfad.is_empty());
        let pfad = pfad.unwrap_or(STANDARD_DATEI);
        pfad_pruefen(pfad)?;

        let (inhalt, datei) = if let Some(datei) = skill.datei(pfad) {
            (datei.text()?, datei.pfad.to_string())
        } else if pfad == LIZENZ_DATEI {
            let quelle = skill
                .quelle_daten()
                .ok_or_else(|| Fehler::UnbekannteDatei {
                    skill: skill.name.to_string(),
                    datei: pfad.to_string(),
                })?;
            (quelle.lizenz_als_text()?, LIZENZ_DATEI.to_string())
        } else {
            return Err(Fehler::UnbekannteDatei {
                skill: skill.name.to_string(),
                datei: pfad.to_string(),
            });
        };

        let mut text = kopfzeile(skill);
        text.push_str(&format!("file: {datei}\n\n{inhalt}"));
        Ok(Gelesen {
            text,
            inhalt,
            datei,
            skill: skill.name,
        })
    }
}

/// Die Kopfzeile einer Lese-Antwort: wer, woher, unter welcher Lizenz.
pub fn kopfzeile(skill: &Skill) -> String {
    match skill.quelle_daten() {
        Some(quelle) => format!(
            "# {} ({} · commit {} · {} · {})\n",
            skill.name, quelle.id, quelle.commit, quelle.lizenz, quelle.urheber
        ),
        None => format!("# {}\n", skill.name),
    }
}

/// Die Dateien eines Skills, mit Hinweis auf die Lizenz.
pub fn dateiliste(skill: &Skill) -> Vec<&'static str> {
    let mut aus: Vec<&'static str> = skill.dateien.iter().map(|datei| datei.pfad).collect();
    if skill.datei(LIZENZ_DATEI).is_none() {
        aus.push(LIZENZ_DATEI);
    }
    aus
}

/// Prüft einen Pfad innerhalb eines Skills: relativ, ohne `..`, ohne
/// Laufwerksbuchstaben und ohne Backslash.
pub fn pfad_pruefen(pfad: &str) -> Result<(), Fehler> {
    let verdaechtig = pfad.is_empty()
        || pfad.starts_with('/')
        || pfad.starts_with('\\')
        || pfad.contains('\\')
        || pfad.contains('\0')
        || pfad.split('/').any(|teil| teil == ".." || teil == ".");
    if verdaechtig {
        return Err(Fehler::PfadAusbruch(pfad.to_string()));
    }
    Ok(())
}

/// Der erste Satz einer Beschreibung, höchstens `max` Zeichen.
pub fn einzeiler(beschreibung: &str, max: usize) -> String {
    let satz = beschreibung
        .split_once(". ")
        .map(|(satz, _)| format!("{satz}."))
        .unwrap_or_else(|| beschreibung.to_string());
    if satz.chars().count() <= max {
        return satz;
    }
    let gekuerzt: String = satz.chars().take(max.saturating_sub(1)).collect();
    format!("{}…", gekuerzt.trim_end())
}

/// Die Kategorien einer Skill-Liste, alphabetisch.
fn kategorien(skills: &[&'static Skill]) -> Vec<(&'static str, usize)> {
    let mut aus: Vec<(&'static str, usize)> = Vec::new();
    for skill in skills {
        match aus.iter_mut().find(|(name, _)| *name == skill.kategorie) {
            Some((_, anzahl)) => *anzahl += 1,
            None => aus.push((skill.kategorie, 1)),
        }
    }
    aus.sort();
    aus
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ein_leerer_filter_ist_alles() {
        let alle = Katalog::alle();
        assert_eq!(Katalog::aus_filter("").anzahl(), alle.anzahl());
        assert_eq!(Katalog::aus_filter(" , ").anzahl(), alle.anzahl());
        assert_eq!(Katalog::aus_filter("  ").anzahl(), alle.anzahl());
    }

    #[test]
    fn der_filter_nimmt_kategorien_und_namen() {
        let katalog = Katalog::aus_filter("misc");
        assert!(!katalog.skills().is_empty());
        assert!(katalog
            .skills()
            .iter()
            .all(|skill| skill.kategorie == "misc"));

        let katalog = Katalog::aus_filter("TDD, misc");
        assert!(katalog.skills().iter().any(|skill| skill.name == "tdd"));
        assert!(katalog
            .skills()
            .iter()
            .any(|skill| skill.name == "setup-pre-commit"));
        assert_eq!(katalog.filter(), "tdd, misc");

        let katalog = Katalog::aus_filter("gibtsnicht");
        assert_eq!(katalog.anzahl(), 0);
        assert!(katalog.liste(None).contains("No skill matches"));
    }

    #[test]
    fn pfade_mit_ausbruch_werden_abgelehnt() {
        for pfad in [
            "../etc/passwd",
            "agents/../../x",
            "/etc/passwd",
            "a\\b",
            "./SKILL.md",
            "a/./b",
        ] {
            assert!(
                pfad_pruefen(pfad).is_err(),
                "„{pfad}“ müsste abgelehnt werden"
            );
        }
        assert!(pfad_pruefen("SKILL.md").is_ok());
        assert!(pfad_pruefen("agents/openai.yaml").is_ok());
    }

    #[test]
    fn der_einzeiler_nimmt_den_ersten_satz_und_kuerzt() {
        assert_eq!(einzeiler("Erster Satz. Zweiter Satz.", 100), "Erster Satz.");
        assert_eq!(einzeiler("Nur ein Satz", 100), "Nur ein Satz");
        assert_eq!(einzeiler("aaaaaaaaaaaaaaaaaaaa", 5), "aaaa…");
    }
}
