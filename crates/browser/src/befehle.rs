// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Die Unterbefehle hinter dem Knopf im quiver-Fenster (Vertrag `anmeldung`,
//! SPEC §2f): `einrichten`, `status`, `entfernen`. quiver ruft sie mit
//! derselben Umgebung wie das Werkzeug auf.
//!
//! | Befehl | Exit 0 | Exit 1 |
//! |---|---|---|
//! | `einrichten` | eingetragen, Erweiterungsseite geöffnet | etwas fehlt (Text auf stderr) |
//! | `status` | Erweiterung verbunden | nicht verbunden (Text sagt, was fehlt) |
//! | `entfernen` | ausgetragen | etwas blieb liegen |

use std::process::ExitCode;

use crate::bruecke::Verbindung;
use crate::einrichten::{self, System};
use crate::orte::{Basis, Browser, Plattform, Treffpunkt};
use crate::werkzeug::Einstellungen;

pub const EINRICHTEN: &str = "einrichten";
pub const STATUS: &str = "status";
pub const ENTFERNEN: &str = "entfernen";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Befehl {
    Einrichten,
    Status,
    Entfernen,
}

/// `None`: keiner davon – dann entscheidet der Kern.
pub fn aus_args(args: &[String]) -> Option<Befehl> {
    match args {
        [einer] => match einer.as_str() {
            EINRICHTEN => Some(Befehl::Einrichten),
            STATUS => Some(Befehl::Status),
            ENTFERNEN => Some(Befehl::Entfernen),
            _ => None,
        },
        _ => None,
    }
}

pub async fn ausfuehren(befehl: Befehl) -> ExitCode {
    let basis = match Basis::aus_umgebung() {
        Ok(b) => b,
        Err(f) => {
            eprintln!("{f}");
            return ExitCode::FAILURE;
        }
    };
    let plattform = Plattform::jetzt();
    let e = Einstellungen::aus_umgebung();
    match befehl {
        Befehl::Einrichten => {
            let programm = match std::env::current_exe() {
                Ok(p) => p,
                Err(f) => {
                    eprintln!("Eigener Pfad unbekannt: {f}");
                    return ExitCode::FAILURE;
                }
            };
            let ergebnis = einrichten::einrichten(
                &System, &basis, plattform, e.browser, e.flatpak, &programm, true,
            );
            ausgeben(ergebnis)
        }
        Befehl::Entfernen => ausgeben(einrichten::entfernen(&System, &basis, plattform)),
        Befehl::Status => {
            let stand = einrichten::stand(&basis, plattform, e.browser);
            let verbunden = match Treffpunkt::aus_umgebung() {
                Ok(t) => match Verbindung::verbinden(&t).await {
                    Ok(v) => v.hallo().await.ok(),
                    Err(_) => None,
                },
                Err(_) => None,
            };
            match verbunden {
                Some(hallo) => {
                    println!(
                        "Verbunden: Erweiterung {} in {}",
                        hallo.version,
                        crate::orte::anzeige_von(e.browser)
                    );
                    if !stand.erweiterung_aktuell {
                        println!("Die Erweiterung ist älter als quiver-browser – im Browser bei „quiver“ auf „Neu laden“ klicken.");
                    }
                    ExitCode::SUCCESS
                }
                None => {
                    let text = if !stand.host_eingetragen || !stand.erweiterung_da {
                        format!(
                            "Nicht eingerichtet für {} – „Anmelden“ klicken.",
                            crate::orte::anzeige_von(e.browser)
                        )
                    } else {
                        format!(
                            "Nicht verbunden – {} öffnen und prüfen, ob die Erweiterung „quiver“ geladen und eingeschaltet ist ({}).",
                            crate::orte::anzeige_von(e.browser),
                            e.browser.map_or("chrome://extensions", Browser::erweiterungsseite)
                        )
                    };
                    println!("{text}");
                    ExitCode::from(1)
                }
            }
        }
    }
}

fn ausgeben(ergebnis: einrichten::Ergebnis) -> ExitCode {
    for zeile in &ergebnis.zeilen {
        println!("{zeile}");
    }
    match ergebnis.fehler {
        None => ExitCode::SUCCESS,
        Some(fehler) => {
            eprintln!("{fehler}");
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nur_genau_ein_argument() {
        let a = |v: &[&str]| aus_args(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(a(&["einrichten"]), Some(Befehl::Einrichten));
        assert_eq!(a(&["status"]), Some(Befehl::Status));
        assert_eq!(a(&["entfernen"]), Some(Befehl::Entfernen));
        assert_eq!(a(&["status", "x"]), None);
        assert_eq!(a(&["eintrag"]), None);
        assert_eq!(a(&[]), None);
    }
}
