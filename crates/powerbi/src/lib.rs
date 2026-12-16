// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! `quiver-powerbi` – Power BI als MCP-Tool (ADR 0023).
//!
//! Ein **Vermittler** vor zwei offiziellen MCP-Servern von Microsoft, mit einer
//! Anmeldung und einem Schalter:
//!
//! - **Fabric IQ** (nur lesend): Berichte und Semantikmodelle finden, Schema
//!   lesen, DAX abfragen. Immer an.
//! - **Power BI Authoring** (Modelle bauen): Tabellen, Measures, Beziehungen
//!   anlegen und ändern. Nur mit dem Schalter „Schreiben erlauben“ – ohne ihn
//!   wird dieser Server nicht einmal angesprochen.
//!
//! | Modul | Aufgabe | Zustand |
//! |---|---|---|
//! | [`werkzeug`] | Felder des Zugangs, Anmelde-Knöpfe, `testen` | keiner |
//! | [`anmeldung`] | Ziel, Entra-Anmeldung (PKCE), Tresor, Browser-Wahl | Tresor-Datei |
//! | [`transport`] | HTTP-Client, der je Anfrage ein gültiges Token einsetzt | keiner |
//! | [`vermittler`] | rmcp-Client zu **einem** Server, Sitzung bleibt bestehen | eine Verbindung |
//! | [`server`] | der eigene MCP-Server: Listen zusammenführen, Schreibschutz | Werkzeuglisten |
//! | [`befehle`] | `anmelden`, `status`, `abmelden` | Tresor-Datei |
//!
//! Kein Token erscheint je in einer Antwort, einem Fehler oder einem Log.

pub mod anmeldung;
pub mod befehle;
pub mod server;
pub mod transport;
pub mod vermittler;
pub mod werkzeug;

pub use server::PowerBiServer;
pub use werkzeug::{PowerBi, NAME, TITEL};

pub use quiver_tools_kern::{starten, Profil, Werkzeug, Zugang};
