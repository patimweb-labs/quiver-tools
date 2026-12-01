// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! `quiver-skills` – Agent-Skills als MCP-Tool (Aufgabe 22).
//!
//! | Modul | Aufgabe |
//! |---|---|
//! | [`quelle`] | die eingebetteten Daten: Quellen, Skills, Dateien, Entpacken |
//! | [`frontmatter`] | `name` und `description` aus einer `SKILL.md` |
//! | [`katalog`] | Filtern, Suchen, Listen, Lesen – reine Funktionen |
//! | [`install`] | Markierung, Plan und Ablegen im Skill-Ordner eines Agenten |
//! | [`werkzeug`] | die zwei Felder (`install`, `filter`) und `testen` |
//! | [`server`] | die vier MCP-Werkzeuge und die Server-Instruktionen |
//!
//! Die Skills liegen als Text **im Programm**: es gibt keine Anmeldung, kein
//! Netz und keinen Zugriff auf fremde Ordner. `quiver-skills` führt nie etwas
//! aus, was in einem Skill steht.
//!
//! ```
//! use quiver_skills::Katalog;
//!
//! let katalog = Katalog::aus_filter("");
//! assert!(!katalog.skills().is_empty());
//! let gelesen = katalog.lesen("tdd", None).expect("SKILL.md von tdd");
//! assert!(gelesen.text.contains("name: tdd"));
//! ```

pub mod fehler;
pub mod frontmatter;
pub mod install;
pub mod katalog;
pub mod quelle;
pub mod server;
pub mod werkzeug;

pub use fehler::Fehler;
pub use install::{Agent, Heim, Markierung, Plan, MARKER};
pub use katalog::{Gelesen, Katalog};
pub use quelle::{Datei, Quelle, Skill};
pub use server::SkillsServer;
pub use werkzeug::{Skills, FILTER, INSTALL, NAME, TITEL};

pub use quiver_tools_kern::{starten, Profil, Werkzeug, Zugang};
