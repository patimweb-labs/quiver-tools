// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! `quiver-skills`: MCP über stdio, `eintrag` für mcp-quiver, `testen` für den
//! eingebetteten Katalog.
//!
//! Die `main` bleibt zwei Zeilen – den Rest entscheidet der Kern (ADR 0001).

use quiver_skills::{starten, Skills, SkillsServer};

#[tokio::main]
async fn main() -> std::process::ExitCode {
    starten(Skills, SkillsServer::neu).await
}
