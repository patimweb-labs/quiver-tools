// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! `quiver-web`: MCP über stdio, `eintrag` für mcp-quiver, `testen` für den
//! Zugang. Alles andere entscheidet der Kern.

use std::process::ExitCode;

use quiver_web::{starten, Web, WebServer};

#[tokio::main]
async fn main() -> ExitCode {
    starten(Web, WebServer::neu).await
}
