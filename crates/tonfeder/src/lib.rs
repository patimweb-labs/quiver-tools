// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! `quiver-tonfeder` – die Gespräche aus Tonfeder als MCP-Tool.
//!
//! Tonfeder (Diktat- und Gesprächs-App, lokal) bringt selbst einen MCP-Server
//! mit: `http://127.0.0.1:29813/mcp`, nur auf dem Loopback, mit Token, nur
//! lesend. Dieses Programm ist ein **Vermittler** wie `quiver-zep`: ein
//! stdio-MCP, der die Werkzeuge von Tonfeder unverändert durchreicht. Sein
//! eigener Beitrag ist, dass ein Agent eine verständliche Antwort bekommt, wenn
//! Tonfeder gerade nicht läuft oder das Token nicht passt – statt dass der
//! Eintrag in quiver ausfällt.
//!
//! | Modul | Aufgabe |
//! |---|---|
//! | [`werkzeug`] | Felder (Adresse, Token) und `testen` |
//! | [`verbindung`] | JSON-RPC über HTTP an Tonfeder |
//! | [`server`] | der MCP-Server über stdio |

pub mod server;
pub mod verbindung;
pub mod werkzeug;

pub use quiver_tools_kern::{starten, Profil, Werkzeug, Zugang};
pub use server::TonfederServer;
pub use verbindung::{TonfederFehler, Verbindung};
pub use werkzeug::{Tonfeder, ADRESSE, NAME, STANDARD_ADRESSE, TITEL, TOKEN};
