// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! `quiver-rea`: MCP über stdio, `eintrag` für mcp-quiver, `testen` für den
//! Start — und sonst nichts.
//!
//! rea hat einen eigenen Befehlssatz (`setup`, `update`, `doctor`). Über dieses
//! Programm ist nur erreichbar, was quiver und die Release-Prüfung brauchen; ein
//! unbekanntes Argument endet mit Hinweis und Status 2. Was hier nicht steht,
//! entscheidet der Kern.

use std::process::ExitCode;

use quiver_rea::{eintrag, hilfe, laufzeit, Rea};
use quiver_tools_kern::{aufruf_aus_args, Aufruf};

fn main() -> ExitCode {
    match aufruf_aus_args(std::env::args().skip(1)) {
        Aufruf::Mcp => match laufzeit::starten() {
            Ok(status) => ExitCode::from(u8::try_from(status).unwrap_or(1)),
            Err(fehler) => {
                eprintln!("quiver-rea startet nicht: {fehler}");
                ExitCode::FAILURE
            }
        },
        Aufruf::Eintrag { befehl } => {
            let eintrag = eintrag(&Rea, befehl);
            match serde_json::to_string_pretty(&eintrag) {
                Ok(json) => {
                    println!("{json}");
                    ExitCode::SUCCESS
                }
                Err(fehler) => {
                    eprintln!("quiver-rea: Eintrag nicht als JSON: {fehler}");
                    ExitCode::FAILURE
                }
            }
        }
        Aufruf::Testen => {
            // `testen` ist im Kern asynchron; hier genügt ein kleiner Lauf.
            let laufzeit = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build();
            let ergebnis = match laufzeit {
                Ok(laufzeit) => laufzeit.block_on(quiver_tools_kern::Werkzeug::testen(
                    &Rea,
                    &quiver_tools_kern::Profil::leer(),
                )),
                Err(fehler) => Err(anyhow::anyhow!("Laufzeit: {fehler}")),
            };
            match ergebnis {
                Ok(text) => {
                    println!("{text}");
                    ExitCode::SUCCESS
                }
                Err(fehler) => {
                    eprintln!("quiver-rea: {fehler}");
                    ExitCode::FAILURE
                }
            }
        }
        Aufruf::Version => {
            println!("rea {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Aufruf::Hilfe => {
            print!("{}", hilfe());
            ExitCode::SUCCESS
        }
        Aufruf::Unbekannt(argument) => {
            eprintln!(
                "quiver-rea kennt nur: (ohne Argument) mcp, eintrag, testen, --version, --help.\n\
                 Den Befehl `{argument}` gibt es hier nicht."
            );
            ExitCode::from(2)
        }
    }
}
