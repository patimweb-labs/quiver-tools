// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! `quiver-personio` – Personio als MCP-Tool (ADR 0024).
//!
//! Ein **Vermittler** vor dem offiziellen Personio-MCP
//! (`https://app.personio.com/mcp`): ein lokaler stdio-MCP, der die Werkzeuge
//! von Personio unverändert durchreicht. Sein eigener Beitrag ist die
//! Anmeldung: Authorization Code + PKCE im Browser, dauerhaft angemeldet über
//! ein Refresh-Token im eigenen Tresor.
//!
//! | Modul | Aufgabe |
//! |---|---|
//! | [`werkzeug`] | Felder des Zugangs, Anmelde-Knöpfe, `testen` |
//! | [`anmeldung`] | Ziel, Browser-Ablauf (Loopback), Token, Tresor, Erneuerung |
//! | [`metadaten`] | die Metadaten von MCP und Anmeldedienst (RFC 9728/8414) |
//! | [`oauth`] | Authorize-Adresse, Code-Tausch, Erneuerung |
//! | [`pkce`] | PKCE (S256) und `state` |
//! | [`tresor`] | der verschlüsselte Tresor dieses Programms |
//! | [`transport`] | HTTP-Client, der je Anfrage ein gültiges Token einsetzt |
//! | [`vermittler`] | rmcp-Client zum Personio-MCP |
//! | [`server`] | der eigene MCP-Server: durchreichen, Schreibschutz |
//! | [`befehle`] | `anmelden`, `status`, `abmelden` |
//!
//! Kein Token erscheint je in einer Antwort, einem Fehler oder einem Log.

pub mod anmeldung;
pub mod befehle;
pub mod metadaten;
pub mod oauth;
pub mod pkce;
pub mod server;
pub mod transport;
pub mod tresor;
pub mod vermittler;
pub mod werkzeug;

pub use server::PersonioServer;
pub use werkzeug::{Personio, FELD_CLIENT_ID, FELD_SCHREIBEN, NAME, TITEL};

pub use quiver_tools_kern::{starten, Profil, Werkzeug, Zugang};
