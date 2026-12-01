// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Die eingebetteten Daten: Quellen, Skills und ihre Dateien (ADR 0017).
//!
//! `build.rs` erzeugt `quellen.rs` in `OUT_DIR`; es enthält nur Konstanten. Jede
//! Datei liegt dort **gepackt** (gzip) und wird erst beim Lesen entpackt – so
//! kostet der Katalog im Programm rund ein Drittel des rohen Textes.
//!
//! Die Struktur ist bewusst offen für die offizielle Skills-Erweiterung von MCP
//! (SEP-2640): [`Skill`] und [`Datei`] bilden genau das ab, was `skills/list`
//! und `skill://`-Resources später brauchen. Was heute fehlt, ist allein der
//! Weg dorthin – der quiver-Client reicht noch keine Resources durch.

mod daten {
    use crate::quelle::{Datei, Quelle, Skill};

    include!(concat!(env!("OUT_DIR"), "/quellen.rs"));
}

use std::io::Read as _;

use crate::fehler::Fehler;

pub use daten::{QUELLEN, SKILLS};

/// Eine Datei eines Skills: relativer Pfad und der gepackte Inhalt.
#[derive(Debug, Clone, Copy)]
pub struct Datei {
    /// Pfad innerhalb des Skills, mit `/` als Trenner, z. B. `agents/openai.yaml`.
    pub pfad: &'static str,
    /// Der Inhalt, gzip-gepackt (siehe [`Datei::text`]).
    pub gepackt: &'static [u8],
}

impl Datei {
    /// Der Inhalt als Text.
    pub fn text(&self) -> Result<String, Fehler> {
        let mut aus = String::new();
        flate2::read::GzDecoder::new(self.gepackt)
            .read_to_string(&mut aus)
            .map_err(|fehler| Fehler::Entpacken(format!("{}: {fehler}", self.pfad)))?;
        Ok(aus)
    }

    /// Der Inhalt als Bytes (zum Ablegen in einen Ordner).
    pub fn bytes(&self) -> Result<Vec<u8>, Fehler> {
        let mut aus = Vec::new();
        flate2::read::GzDecoder::new(self.gepackt)
            .read_to_end(&mut aus)
            .map_err(|fehler| Fehler::Entpacken(format!("{}: {fehler}", self.pfad)))?;
        Ok(aus)
    }
}

/// Ein Skill: ein Ordner mit `SKILL.md` und Zusatzdateien.
#[derive(Debug, Clone, Copy)]
pub struct Skill {
    /// Kennung der Quelle, z. B. `mattpocock`.
    pub quelle: &'static str,
    /// `name` aus dem Frontmatter – eindeutig über alle Quellen.
    pub name: &'static str,
    /// `description` aus dem Frontmatter.
    pub beschreibung: &'static str,
    /// Kategorie aus dem Baum der Quelle, z. B. `engineering`.
    pub kategorie: &'static str,
    /// Alle Dateien; `SKILL.md` steht vorn.
    pub dateien: &'static [Datei],
}

impl Skill {
    /// Die `SKILL.md` selbst.
    pub fn skill_md(&self) -> Option<&'static Datei> {
        self.dateien.iter().find(|datei| datei.pfad == "SKILL.md")
    }

    /// Der Inhalt einer Datei aus der Liste des Skills.
    pub fn datei(&self, pfad: &str) -> Option<&'static Datei> {
        self.dateien.iter().find(|datei| datei.pfad == pfad)
    }

    /// Die Zusatzdateien (alles außer `SKILL.md`).
    pub fn zusatzdateien(&self) -> impl Iterator<Item = &'static Datei> {
        self.dateien.iter().filter(|datei| datei.pfad != "SKILL.md")
    }

    /// Die Quelle des Skills, falls sie eingebettet ist (immer).
    pub fn quelle_daten(&self) -> Option<&'static Quelle> {
        quelle(self.quelle)
    }
}

/// Herkunft und Lizenz einer eingebetteten Quelle.
#[derive(Debug, Clone, Copy)]
pub struct Quelle {
    /// Ordnername unter `quellen/`.
    pub id: &'static str,
    /// Adresse des Repositories.
    pub url: &'static str,
    /// Der festgeschriebene Commit.
    pub commit: &'static str,
    /// Datum dieses Commits (vom Autor, nicht vom Abruf).
    pub datum: &'static str,
    /// Kurzname der Lizenz, z. B. `MIT`.
    pub lizenz: &'static str,
    /// Der Urheberrechtsvermerk, z. B. `Copyright (c) 2026 Matt Pocock`.
    pub urheber: &'static str,
    /// Der vollständige Lizenztext.
    pub lizenz_text: &'static [u8],
}

impl Quelle {
    /// Der Lizenztext, entpackt.
    pub fn lizenz_als_text(&self) -> Result<String, Fehler> {
        let mut aus = String::new();
        flate2::read::GzDecoder::new(self.lizenz_text)
            .read_to_string(&mut aus)
            .map_err(|fehler| Fehler::Entpacken(format!("Lizenz von {}: {fehler}", self.id)))?;
        Ok(aus)
    }

    /// `mattpocock@5863806` – Quelle und Commit in Kurzform.
    pub fn kurz(&self) -> String {
        format!("{}@{}", self.id, schonend(self.commit))
    }
}

/// Die ersten sieben Zeichen eines Commits.
pub fn schonend(commit: &str) -> &str {
    commit.get(..7).unwrap_or(commit)
}

/// Alle eingebetteten Skills, in der Reihenfolge des Builds.
pub fn skills() -> &'static [Skill] {
    SKILLS
}

/// Alle eingebetteten Quellen, alphabetisch nach Ordnernamen.
pub fn quellen() -> &'static [Quelle] {
    QUELLEN
}

/// Eine Quelle nach ihrer Kennung.
pub fn quelle(id: &str) -> Option<&'static Quelle> {
    quellen().iter().find(|quelle| quelle.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jede_quelle_hat_eine_lizenz_mit_urheber() {
        assert!(!quellen().is_empty(), "keine Quelle eingebettet");
        for quelle in quellen() {
            let text = quelle.lizenz_als_text().expect("Lizenz");
            assert!(text.contains("MIT License"), "{}", quelle.id);
            assert!(text.contains(quelle.urheber), "{}", quelle.id);
            assert_eq!(quelle.commit.len(), 40, "{}", quelle.id);
        }
    }

    #[test]
    fn jede_datei_laesst_sich_entpacken() {
        for skill in skills() {
            for datei in skill.dateien {
                let text = datei.text().expect("Text");
                assert!(!text.is_empty(), "{}: {}", skill.name, datei.pfad);
            }
        }
    }

    #[test]
    fn die_skill_md_steht_vorn() {
        for skill in skills() {
            assert_eq!(
                skill.dateien.first().map(|datei| datei.pfad),
                Some("SKILL.md"),
                "{}",
                skill.name
            );
        }
    }
}
