// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! `quiver-dynamics` – Microsoft Dynamics 365 / Dataverse als MCP-Tool.
//!
//! Dynamics 365 Sales ist keine Microsoft-Graph-API: die Geschäftsdaten
//! (Kunden, Kontakte, Verkaufschancen, Leads) liegen in **Dataverse** und sind
//! über die OData-Web API je Umgebung erreichbar
//! (`https://<org>/api/data/v9.2`). Das Token dafür kommt aus demselben
//! Entra-Tenant wie Graph, hat aber eine andere Audience: die Organisations-URL.
//!
//! | Modul | Aufgabe | Zustand |
//! |---|---|---|
//! | [`werkzeug`] | die Felder des Zugangs, die Anmelde-Knöpfe, `testen` | keiner |
//! | [`anmeldung`] | Entra-Anmeldung im Browser (PKCE), Tresor, Browser-Wahl | Tresor-Datei |
//! | [`client`] | der einzige Ort mit Netzverkehr (reqwest): Bearer, OData-Köpfe, 401, 429 | keiner |
//! | [`fehler`] | Anmeldung, HTTP, Netz – ohne Token | keiner |
//! | [`daten`] | JSON → Werte (Punktpfade, formatierte Werte, Listen) | keiner |
//! | [`odata`] | OData-Abfragen: `$select`, `$filter`, `$top`, Escaping | keiner |
//! | [`format`] | reine Funktionen: Datensätze → Text | keiner |
//! | [`server`] | die MCP-Werkzeuge | Zugang aus der Umgebung |
//! | [`befehle`] | `anmelden`, `status`, `abmelden` | Tresor-Datei |
//!
//! Kein Token, kein Refresh-Token und kein Konto-Passwort erscheint je in einer
//! Antwort, einem Fehler, einem Log oder einer Datei außerhalb des Tresors.

pub mod anmeldung;
pub mod befehle;
pub mod client;
pub mod daten;
pub mod fehler;
pub mod format;
pub mod odata;
pub mod server;
pub mod umgebung;
pub mod werkzeug;

pub use server::DynamicsServer;
pub use werkzeug::{Dynamics, NAME, TITEL};

pub use quiver_tools_kern::{starten, Profil, Werkzeug, Zugang};
