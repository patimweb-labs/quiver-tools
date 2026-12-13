// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! `quiver-browser`: den eigenen Chromium-Browser sichtbar steuern
//! (Aufgabe 40, ADR 0021).
//!
//! ```text
//! Agent ─MCP─▶ quiver-browser ─Socket─▶ quiver-browser (Host) ─Native Messaging─▶ Erweiterung ─CDP─▶ Tab
//! ```
//!
//! Dasselbe Programm hat drei Rollen: MCP-Server (Normalfall), Native Host
//! (der Browser startet es mit `chrome-extension://…`) und die Unterbefehle
//! `einrichten`/`status`/`entfernen` hinter dem Knopf im quiver-Fenster.

pub mod aufzeichnung;
pub mod befehle;
pub mod bruecke;
pub mod einrichten;
pub mod host;
pub mod nachricht;
pub mod orte;
pub mod regeln;
pub mod server;
pub mod skript;
pub mod werkzeug;

pub use quiver_tools_kern::starten;
pub use server::BrowserServer;
pub use werkzeug::BrowserWerkzeug;
