// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Das Programm-Gerüst aller quiver-Tools (SPEC §4).
//!
//! Jedes Tool ist ein Programm mit vier Aufgaben: **MCP über stdio** (der
//! Normalfall, so startet quiver es), **`eintrag`** (der Bibliothekseintrag für
//! quiver als JSON), **`testen`** (den Zugang aus der Umgebung prüfen) und
//! `--version`/`--help`. Der Kern kennt alle Wege, das Tool liefert nur sein
//! [`Werkzeug`] und seinen rmcp-Server. Der Server bekommt den [`Zugang`] aus
//! der Umgebung; ein beim Start gelesener Zugang bleibt gültig, weil quiver die
//! Umgebung des Prozesses setzt.
//!
//! Logs und Meldungen gehen nach **stderr**: stdout gehört dem MCP-Protokoll.

use std::process::ExitCode;

use crate::eintrag;
use crate::profil::Profil;
use crate::umgebung::Zugang;
use crate::verbindung::{fehlerzeile, zeitueberschreitung, FRIST};
use crate::{hinweis_zugang, Werkzeug};
use rmcp::ServiceExt;

/// Das Argument, mit dem ein Programm seinen Zugang prüft.
///
/// Derselbe Text steht im Bibliothekseintrag unter `connectionTest`
/// (`quiver_domain::Eintrag`): quiver ruft `quiver-<tool> testen` auf.
pub const TESTEN: &str = "testen";

/// Was auf der Kommandozeile stand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Aufruf {
    /// Ohne Argument: MCP über stdio.
    Mcp,
    /// `eintrag [--befehl <pfad>]`: der Bibliothekseintrag für mcp-quiver.
    Eintrag { befehl: Option<String> },
    /// `testen`: den Zugang aus der Umgebung prüfen.
    Testen,
    /// `--version`.
    Version,
    /// `--help`.
    Hilfe,
    /// Etwas anderes – das Programm sagt, was es kennt.
    Unbekannt(String),
}

/// Liest den Aufruf aus den Argumenten (ohne den Programmnamen).
pub fn aufruf_aus_args(args: impl IntoIterator<Item = String>) -> Aufruf {
    let mut args = args.into_iter();
    match args.next() {
        None => Aufruf::Mcp,
        Some(argument) => match argument.as_str() {
            "eintrag" => match befehl_aus_args(&mut args) {
                Ok(befehl) => Aufruf::Eintrag { befehl },
                Err(argument) => Aufruf::Unbekannt(argument),
            },
            sonst if sonst == TESTEN => Aufruf::Testen,
            "--version" | "-V" | "version" => Aufruf::Version,
            "--help" | "-h" | "help" => Aufruf::Hilfe,
            sonst => Aufruf::Unbekannt(sonst.to_string()),
        },
    }
}

/// `--befehl <pfad>` oder `--befehl=<pfad>` nach `eintrag`.
fn befehl_aus_args(args: &mut impl Iterator<Item = String>) -> Result<Option<String>, String> {
    let mut befehl = None;
    while let Some(argument) = args.next() {
        if let Some(wert) = argument.strip_prefix("--befehl=") {
            befehl = Some(wert.to_string());
        } else if argument == "--befehl" {
            let wert = args
                .next()
                .ok_or_else(|| "--befehl ohne Pfad".to_string())?;
            befehl = Some(wert);
        } else {
            return Err(argument);
        }
    }
    Ok(befehl)
}

/// Startet das Tool: `eintrag`, `testen`, `--version`, `--help` oder MCP über stdio.
///
/// `server` baut den rmcp-Server aus dem Zugang; er wird nur im MCP-Fall
/// aufgerufen.
pub async fn starten<W, S, F>(werkzeug: W, server: F) -> ExitCode
where
    W: Werkzeug,
    S: rmcp::ServerHandler,
    F: FnOnce(Zugang) -> S,
{
    // Der Vertrag „Schlüssel vom Client“ gilt vor allem anderen: hat quiver den
    // Schlüssel angekündigt, muss er lesbar sein – sonst endet das Programm
    // hier, statt auf einen Dateischlüssel zurückzufallen.
    if let Err(fehler) = crate::schluessel::vertrag_pruefen() {
        eprintln!("{}: {}", werkzeug.titel(), fehler.start_text());
        return ExitCode::FAILURE;
    }

    match aufruf_aus_args(std::env::args().skip(1)) {
        Aufruf::Mcp => mcp(werkzeug, server).await,
        Aufruf::Eintrag { befehl } => {
            let eintrag = eintrag::eintrag(&werkzeug, befehl);
            match serde_json::to_string_pretty(&eintrag) {
                Ok(text) => {
                    println!("{text}");
                    ExitCode::SUCCESS
                }
                Err(fehler) => {
                    eprintln!("Der Eintrag lässt sich nicht schreiben: {fehler}");
                    ExitCode::FAILURE
                }
            }
        }
        Aufruf::Testen => testen(werkzeug).await,
        Aufruf::Version => {
            println!("{} {}", werkzeug.name(), env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Aufruf::Hilfe => {
            println!(
                "{}",
                hilfe(
                    werkzeug.name(),
                    werkzeug.titel(),
                    werkzeug.mehrfach().is_some(),
                    werkzeug.anmeldung().is_some()
                )
            );
            ExitCode::SUCCESS
        }
        Aufruf::Unbekannt(argument) => {
            eprintln!(
                "Unbekanntes Argument „{argument}“.\n\n{}",
                hilfe(
                    werkzeug.name(),
                    werkzeug.titel(),
                    werkzeug.mehrfach().is_some(),
                    werkzeug.anmeldung().is_some()
                )
            );
            ExitCode::from(2)
        }
    }
}

fn hilfe(name: &str, titel: &str, mehrfach: bool, anmeldung: bool) -> String {
    let angaben = if mehrfach {
        format!(
            "Die Verbindungen legt der User im quiver-Fenster unter Tools → {titel} an;\n\
             quiver übergibt sie als JSON in QUIVER_ACCESS. Geheimnisse liegen in\n\
             der Tresor-Datei von quiver und erreichen nie einen Agenten."
        )
    } else {
        format!(
            "Die Angaben trägt der User im quiver-Fenster unter Tools → {titel} ein;\n\
             quiver setzt sie als Umgebung ({name} in Großbuchstaben, Unterstrich, Feldname).\n\
             Geheimnisse liegen in der Tresor-Datei und erreichen nie einen Agenten."
        )
    };
    // Ein Werkzeug mit Anmeldung bekommt drei eigene Wege; der Browser geht nur
    // über `anmelden` auf, nie aus einem Werkzeugaufruf (SPEC §2).
    let anmeldewege = if anmeldung {
        format!(
            "\x20 quiver-{name} anmelden              Anmeldung im Browser (gilt danach)\n\
             \x20 quiver-{name} status                prüfen, ob die Anmeldung noch gilt\n\
             \x20 quiver-{name} abmelden              Anmeldung auf diesem Gerät löschen\n\
             \n"
        )
    } else {
        String::new()
    };
    format!(
        "{titel} – MCP-Tool von quiver.\n\
         \n\
         Aufruf:\n\
         \x20 quiver-{name}                       MCP über stdio (so startet quiver es)\n\
         \x20 quiver-{name} eintrag [--befehl X]  Bibliothekseintrag als JSON\n\
         \x20 quiver-{name} testen                Zugang aus der Umgebung prüfen\n\
         \x20 quiver-{name} --version             Version ausgeben\n\
         {anmeldewege}\
         \n\
         {angaben}"
    )
}

/// Der MCP-Weg: Zugang lesen, Server bauen, über stdio dienen, auf das Ende warten.
async fn mcp<W, S, F>(werkzeug: W, server: F) -> ExitCode
where
    W: Werkzeug,
    S: rmcp::ServerHandler,
    F: FnOnce(Zugang) -> S,
{
    let zugang = Zugang::neu(&werkzeug);
    if let Some(hinweis) = crate::schutz::start_hinweis_fuer(&zugang) {
        eprintln!("{hinweis}");
        tracing::info!("{hinweis}");
    }
    tracing::info!(
        werkzeug = werkzeug.name(),
        zugang = ?zugang.fehlende().iter().map(|feld| feld.name).collect::<Vec<_>>(),
        "MCP über stdio"
    );

    let dienst = match server(zugang).serve(rmcp::transport::stdio()).await {
        Ok(dienst) => dienst,
        Err(fehler) => {
            eprintln!("{} konnte nicht starten: {fehler}", werkzeug.titel());
            return ExitCode::FAILURE;
        }
    };

    match dienst.waiting().await {
        Ok(_) => ExitCode::SUCCESS,
        Err(fehler) => {
            eprintln!("{} wurde unsanft beendet: {fehler}", werkzeug.titel());
            ExitCode::FAILURE
        }
    }
}

/// `testen`: die Umgebung lesen, die Verbindung prüfen, Exit 0/1.
///
/// Die Meldung geht im Erfolgsfall nach stdout, ein Fehler nach stderr. Fehlt
/// der Zugang, nennt die Ausgabe die fehlenden Umgebungsvariablen – aber nie
/// einen Wert.
///
/// Die **erste Zeile** ist die, die das quiver-Fenster zeigt: im Erfolgsfall die
/// Zusammenfassung des Werkzeugs ([`crate::Bericht`]), im Fehlerfall Ursache und
/// Abhilfe ([`fehlerzeile`]). Die Frist ([`FRIST`]) gilt hier für **jedes**
/// Werkzeug und ist kürzer als die des Clients: eine Zeitüberschreitung kommt
/// damit als Meldung an, statt dass quiver den Prozess abbricht.
///
/// Öffentlich, weil ein Programm mit eigenem Befehlssatz (`quiver-rea`,
/// `quiver-zep`) den Weg nicht selbst nachbauen soll.
pub async fn testen<W: Werkzeug>(werkzeug: W) -> ExitCode {
    // Mehrere Zugänge: die Liste liest das Werkzeug selbst (QUIVER_ACCESS);
    // ein einzelnes Profil gibt es dafür nicht.
    if werkzeug.mehrfach().is_some() {
        return melden(werkzeug.testen(&Profil::leer())).await;
    }

    let zugang = Zugang::neu(&werkzeug);
    let profil = match zugang.profil() {
        Ok(profil) => profil,
        Err(_) => {
            eprintln!("{}", hinweis_zugang(werkzeug.titel()));
            for feld in zugang.fehlende() {
                eprintln!(
                    "  fehlt: {} ({})",
                    crate::umgebung::schluessel(werkzeug.name(), feld.name),
                    feld.titel
                );
            }
            return ExitCode::FAILURE;
        }
    };

    melden(werkzeug.testen(&profil)).await
}

/// Das Ergebnis eines Tests ausgeben: Meldung auf stdout, Fehler auf stderr.
async fn melden<F>(test: F) -> ExitCode
where
    F: std::future::Future<Output = anyhow::Result<String>>,
{
    match tokio::time::timeout(FRIST, test).await {
        // Eigene Frist: das Werkzeug hat zu lange gebraucht.
        Err(_) => {
            eprintln!("{}", zeitueberschreitung());
            ExitCode::FAILURE
        }
        Ok(Ok(meldung)) => {
            println!("{meldung}");
            ExitCode::SUCCESS
        }
        Ok(Err(fehler)) => {
            eprintln!("{}", fehlerzeile(&fehler));
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn aufruf(args: &[&str]) -> Aufruf {
        aufruf_aus_args(args.iter().map(|argument| argument.to_string()))
    }

    #[test]
    fn ohne_argument_ist_mcp() {
        assert_eq!(aufruf(&[]), Aufruf::Mcp);
    }

    #[test]
    fn eintrag_und_testen_werden_erkannt() {
        assert_eq!(aufruf(&["eintrag"]), Aufruf::Eintrag { befehl: None });
        assert_eq!(
            aufruf(&["eintrag", "--befehl", "/pfad/quiver-outline"]),
            Aufruf::Eintrag {
                befehl: Some("/pfad/quiver-outline".to_string())
            }
        );
        assert_eq!(
            aufruf(&["eintrag", "--befehl=/pfad/quiver-outline"]),
            Aufruf::Eintrag {
                befehl: Some("/pfad/quiver-outline".to_string())
            }
        );
        assert_eq!(aufruf(&["testen"]), Aufruf::Testen);
    }

    #[test]
    fn einrichten_gibt_es_nicht_mehr() {
        assert_eq!(
            aufruf(&["einrichten"]),
            Aufruf::Unbekannt("einrichten".into())
        );
    }

    #[test]
    fn falsche_eintrag_argumente_werden_gemeldet() {
        assert_eq!(
            aufruf(&["eintrag", "quatsch"]),
            Aufruf::Unbekannt("quatsch".into())
        );
        assert_eq!(
            aufruf(&["eintrag", "--befehl"]),
            Aufruf::Unbekannt("--befehl ohne Pfad".into())
        );
    }

    #[test]
    fn version_und_hilfe() {
        assert_eq!(aufruf(&["--version"]), Aufruf::Version);
        assert_eq!(aufruf(&["-V"]), Aufruf::Version);
        assert_eq!(aufruf(&["--help"]), Aufruf::Hilfe);
        assert_eq!(aufruf(&["-h"]), Aufruf::Hilfe);
    }

    #[test]
    fn unbekanntes_wird_gemeldet() {
        assert_eq!(aufruf(&["setup"]), Aufruf::Unbekannt("setup".to_string()));
    }

    #[test]
    fn hilfe_nennt_alle_wege_und_kein_geheimnis() {
        let text = hilfe("outline", "Outline-Wiki", false, false);
        assert!(text.contains("quiver-outline eintrag"));
        assert!(text.contains("quiver-outline testen"));
        assert!(text.contains("MCP über stdio"));
        assert!(text.contains("Tresor-Datei"));
        assert!(!text.contains("einrichten"));
        // Ohne Anmeldung keine Anmeldewege.
        assert!(!text.contains("quiver-outline anmelden"));
    }

    #[test]
    fn hilfe_mit_anmeldung_nennt_die_drei_wege() {
        let text = hilfe("dynamics", "Dynamics 365", false, true);
        for weg in ["anmelden", "status", "abmelden"] {
            assert!(
                text.contains(&format!("quiver-dynamics {weg}")),
                "{weg} fehlt:\n{text}"
            );
        }
    }
}
