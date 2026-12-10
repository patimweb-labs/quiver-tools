// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! `quiver-tonfeder`: MCP über stdio, `eintrag` für mcp-quiver, `testen` für
//! den Zugang. Alles andere entscheidet der Kern.

use std::process::ExitCode;

use quiver_tonfeder::{starten, Tonfeder, TonfederServer};

#[tokio::main]
async fn main() -> ExitCode {
    starten(Tonfeder, TonfederServer::neu).await
}
