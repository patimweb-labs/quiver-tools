// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! `quiver-browser`: Native Host, wenn der Browser es startet; die
//! Unterbefehle hinter dem Knopf; sonst entscheidet der Kern (MCP, `eintrag`,
//! `testen`, `--version`, `--help`).

use std::process::ExitCode;

use quiver_browser::orte::{Basis, Plattform, Treffpunkt};
use quiver_browser::{befehle, einrichten, host, starten, BrowserServer, BrowserWerkzeug};

#[tokio::main]
async fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if host::ist_host_aufruf(&args) {
        if !host::herkunft_erlaubt(&args) {
            eprintln!("quiver-browser: fremde Erweiterung – abgelehnt.");
            return ExitCode::FAILURE;
        }
        return match Treffpunkt::aus_umgebung() {
            Ok(treffpunkt) => host::laufen(treffpunkt).await,
            Err(fehler) => {
                eprintln!("quiver-browser (Host): {fehler}");
                ExitCode::FAILURE
            }
        };
    }
    if let Some(befehl) = befehle::aus_args(&args) {
        return befehle::ausfuehren(befehl).await;
    }
    if args.is_empty() {
        // MCP-Start: Manifeste und Erweiterung nachziehen, falls quiver-tools
        // aktualisiert wurde (der Pfad des Programms ändert sich dabei).
        if let (Ok(basis), Ok(programm)) = (Basis::aus_umgebung(), std::env::current_exe()) {
            for zeile in einrichten::auffrischen(&basis, Plattform::jetzt(), &programm) {
                eprintln!("quiver-browser: {zeile}");
            }
        }
    }
    starten(BrowserWerkzeug, BrowserServer::neu).await
}
