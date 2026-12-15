// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! `quiver-web` – das Web lesen und durchsuchen (Aufgabe 41, ADR 0022).
//!
//! | Modul | Aufgabe |
//! |---|---|
//! | [`ziel`] | welche Adressen erlaubt sind (öffentlich, Sperrliste) |
//! | [`abruf`] | eine Seite holen: Weiterleitungen, Grenzen, keine Cookies |
//! | [`umwandeln`] | HTML → Markdown (Readability), PDF → Text, Links |
//! | [`suche`] | SearXNG, Brave Search |
//! | [`speicher`] | kurzer Zwischenspeicher für Stücke langer Seiten |
//! | [`werkzeug`] | Felder und Verbindungstest |
//! | [`server`] | die MCP-Werkzeuge |

pub mod abruf;
pub mod fehler;
pub mod server;
pub mod speicher;
pub mod suche;
pub mod umwandeln;
pub mod werkzeug;
pub mod ziel;

pub use fehler::Fehler;
pub use quiver_tools_kern::{starten, Profil, Werkzeug, Zugang};
pub use server::WebServer;
pub use werkzeug::{Einstellungen, Web, NAME, TITEL};
