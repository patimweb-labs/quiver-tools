// SPDX-License-Identifier: GPL-3.0-or-later
//
// Portierung von Blender Lab `blender_mcp` (Blender Authors), GPL-3.0-or-later.

//! `quiver-blender` – Blender als MCP-Tool (Aufgabe 19,
//! [ADR 0015](../../docs/adr/0015-blender.md)).
//!
//! Der offizielle Blender-MCP-Server von Blender Lab, portiert nach Rust: kein
//! Python, kein `uv`, nichts von PyPI auf dem Gerät. Verhalten, Werkzeugnamen,
//! Beschreibungen und Antwortformen sind die des Originals (Version 1.0.2), die
//! Python-Schnipsel, die in Blender laufen, sind **unverändert** eingebettet.
//!
//! | Modul | Aufgabe |
//! |---|---|
//! | [`werkzeug`] | Name, Titel, Felder (`BLENDER_MCP_HOST`, `BLENDER_MCP_PORT`, `BLENDER_PATH`, `BLENDER_EXECUTE_CODE`) |
//! | [`addon`] | das Protokoll zum Add-on: TCP, JSON, Null-Byte als Grenze |
//! | [`cli`] | `blender --background` für die `_for_cli`-Werkzeuge |
//! | [`finden`] | wo das Blender-Programm liegt – Feld, laufendes Blender, `PATH`, übliche Orte |
//! | [`toolcode`] | die Python-Schnipsel (`include_str!`), Einfügen und Aufrufform |
//! | [`python`] | `repr()` für die Parameter, damit dasselbe Skript entsteht |
//! | [`werkzeuge`] | die Werkzeugliste: Namen, Titel, Parameter, Kennzeichnung |
//! | [`server`] | der MCP-Server über stdio |
//! | [`doku`] | die eingebettete API und das Handbuch, Suche und Nachschlagen |
//! | [`fehler`] | die Meldungen – englisch wie im Original |
//!
//! **Das Add-on bringt der Benutzer mit.** Es ist eine Blender-Erweiterung ab
//! Blender 5.1 und wird von Blender Lab verteilt; wir liefern es nicht aus.
//! Dieses Crate steht unter GPL-3.0-or-later, weil es eine Ableitung von
//! GPL-Code ist; der übrige Arbeitsbereich bleibt MIT.

#![forbid(unsafe_code)]

pub mod addon;
pub mod cli;
pub mod doku;
pub mod fehler;
pub mod finden;
pub mod python;
pub mod server;
pub mod texte;
pub mod toolcode;
pub mod werkzeug;
pub mod werkzeuge;

pub use server::BlenderServer;
pub use werkzeug::{Blender, TITEL};

pub use quiver_tools_kern::{starten, Profil, Werkzeug, Zugang};
