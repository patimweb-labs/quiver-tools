// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! `quiver-powerbi`: MCP über stdio, `eintrag` für mcp-quiver, `testen` für den
//! Zugang – und die eigenen Wege `anmelden`, `status`, `abmelden`.

use std::process::ExitCode;

use quiver_powerbi::{befehle, starten, PowerBi, PowerBiServer};

#[tokio::main]
async fn main() -> ExitCode {
    if let Some(befehl) = befehle::aus_args(std::env::args().skip(1)) {
        // Der Vertrag „Schlüssel vom Client“ gilt auch für die Anmelde-Wege
        // (SPEC §2e). Für alles andere prüft es `starten`.
        if let Err(fehler) = quiver_tools_kern::schluessel::vertrag_pruefen() {
            eprintln!("quiver-powerbi: {}", fehler.start_text());
            return ExitCode::from(2);
        }
        return befehle::ausfuehren(befehl).await;
    }
    starten(PowerBi, PowerBiServer::neu).await
}
