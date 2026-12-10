// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! `quiver-dynamics`: MCP über stdio, `eintrag` für mcp-quiver, `testen` für den
//! Zugang – und die eigenen Wege `anmelden`, `status`, `abmelden`.
//!
//! Die Reihenfolge ist wichtig: was der Kern nicht kennt, entscheidet dieses
//! Programm. `anmelden`, `status` und `abmelden` gibt es nur hier, weil nur
//! dieses Tool eine Anmeldung im Browser braucht.

use std::process::ExitCode;

use quiver_dynamics::befehle;
use quiver_dynamics::{starten, Dynamics, DynamicsServer};

#[tokio::main]
async fn main() -> ExitCode {
    if let Some(befehl) = befehle::aus_args(std::env::args().skip(1)) {
        // Der Vertrag „Schlüssel vom Client“ gilt auch für die Anmelde-Wege
        // (SPEC §2e): hat quiver den Schlüssel angekündigt, muss er lesbar
        // sein. Für alles andere prüft es `starten`.
        if let Err(fehler) = quiver_tools_kern::schluessel::vertrag_pruefen() {
            eprintln!("quiver-dynamics: {}", fehler.start_text());
            return ExitCode::from(2);
        }
        return befehle::ausfuehren(befehl).await;
    }
    starten(Dynamics, DynamicsServer::neu).await
}
