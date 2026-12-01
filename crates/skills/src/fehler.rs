// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Fehler dieses Werkzeugs. Keine Meldung enthält einen Pfadinhalt oder einen
//! Dateinamen aus einem Skill, den der Aufrufer nicht selbst genannt hat.

use std::path::PathBuf;

/// Was schiefgehen kann.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Fehler {
    #[error("Den Skill „{0}“ gibt es nicht. `skills_list` zeigt alle verfügbaren.")]
    UnbekannterSkill(String),

    #[error(
        "„{datei}“ gibt es im Skill „{skill}“ nicht. Erlaubt sind nur die Dateien aus \
         `skills_list` und `LICENSE`."
    )]
    UnbekannteDatei { skill: String, datei: String },

    #[error(
        "Der Pfad „{0}“ verlässt den Skill. Erlaubt sind nur relative Namen aus `skills_list`, \
         ohne „..“ und ohne führenden Schrägstrich."
    )]
    PfadAusbruch(String),

    #[error("Eine eingebettete Datei ließ sich nicht entpacken: {0}")]
    Entpacken(String),

    #[error(
        "Unknown agent „{name}“. Only verified targets are offered: {bekannt}. Others are not \
         offered because their skill folder has not been checked."
    )]
    UnbekannterAgent { name: String, bekannt: String },

    #[error(
        "Der Zielordner {0} wurde nicht von quiver-skills angelegt (die Markierung \
         `.quiver-skills.json` fehlt). Er bleibt unangetastet."
    )]
    FremderOrdner(PathBuf),

    #[error(
        "Das Home-Verzeichnis ist nicht gesetzt (HOME bzw. USERPROFILE). Ohne es lässt sich kein \
         Skill-Ordner eines Agenten finden."
    )]
    KeinHeim,

    #[error("Der Filter „{0}“ passt auf keinen Skill und keine Kategorie.")]
    LeererFilter(String),

    #[error("{0}")]
    Ablage(String),
}
