// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Gemeinsamer Kern aller quiver-tools (SPEC.md §2–§4).
//!
//! Ein Tool beschreibt sich über [`Werkzeug`]: Name, Titel, Beschreibung, die
//! Felder seines Zugangs und wie man eine Verbindung testet. Der Kern liest
//! daraus den Zugang aus der Umgebung (quiver füllt die Felder des
//! Bibliothekseintrags), baut den Bibliothekseintrag für mcp-quiver und liefert
//! die MCP-Hilfen.

pub mod ablage;
pub mod eintrag;
pub mod mcp;
pub mod net;
pub mod profil;
pub mod rechte;
pub mod schluessel;
pub mod schutz;
pub mod start;
pub mod umgebung;
pub mod umzug;
pub mod verbindung;
pub mod zugaenge;

pub use ablage::Ablage;
pub use eintrag::{eintrag, Anmeldung, Eintrag, Herkunft, Laufzeit, Quelle};
pub use mcp::{antwort, kuerzen, zugang, OhneProfil};
pub use profil::{Profil, ProfilFehler};
pub use schluessel::{schluessel_vom_client, werkzeug_daten, Schluessel, Vertrag};
pub use schutz::{schreibschutz, FELD_SCHREIBEN, TITEL_SCHREIBEN};
pub use start::{aufruf_aus_args, starten, testen, Aufruf, TESTEN};
pub use umgebung::{env_with_legacy, mit_rueckfall, Zugang};
pub use verbindung::Bericht;

/// Art eines Feldes im quiver-Fenster.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeldArt {
    Text,
    /// Geheim: kommt als Umgebungsvariable, aber nie zurück an Agent, Log oder Datei.
    Passwort,
    Zahl,
    Schalter,
    Url,
    /// Ein Ordner auf dem Gerät; quiver öffnet dafür den Datei-Dialog.
    Ordner,
    /// Feste Auswahl (Wert, Anzeige).
    Auswahl(Vec<(String, String)>),
}

/// Ein Feld des Zugangs, wie der User es im quiver-Fenster sieht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Feld {
    /// Schlüssel, z. B. `api_key`; Teil der Umgebungsvariablen `<NAME>_<FELD>`.
    pub name: &'static str,
    /// Beschriftung im quiver-Fenster.
    pub titel: &'static str,
    pub art: FeldArt,
    pub pflicht: bool,
    pub standard: Option<&'static str>,
    /// Kurzer Hilfetext unter dem Feld.
    pub hilfe: &'static str,
    /// Optionaler Hilfe-Link (Text, Adresse). Die Adresse darf `${feld}` anderer Felder enthalten;
    /// quiver zeigt ihn als Knopf neben dem Feld und öffnet ihn im Browser.
    pub link: Option<(&'static str, &'static str)>,
}

/// Was ein Tool dem Kern über sich sagt.
pub trait Werkzeug: Send + Sync + 'static {
    /// Kurzname, Teil der Umgebungsvariablen und der Werkzeugnamen: `outline` → `quiver-outline`.
    fn name(&self) -> &'static str;
    /// Anzeigename, z. B. „Outline-Wiki“.
    fn titel(&self) -> &'static str;
    /// Ein Satz, der im quiver-Fenster unter dem Titel steht.
    fn beschreibung(&self) -> &'static str;
    /// Die Felder des Zugangs.
    fn felder(&self) -> Vec<Feld>;
    /// Gibt es mehrere gleichartige Zugänge statt eines einzelnen?
    ///
    /// `Some((Titel, Einzahl))` – etwa `("Verbindungen", "Verbindung")` – heißt:
    /// der Bibliothekseintrag beschreibt die Felder unter `mehrfach`, hat keine
    /// eigenen Felder und keine `umgebung`; der User legt die Einträge selbst an
    /// und quiver übergibt sie in [`zugaenge::UMGEBUNG`]. Standard ist `None`
    /// (genau ein Zugang, SPEC §2).
    fn mehrfach(&self) -> Option<(&'static str, &'static str)> {
        None
    }
    /// Bietet das quiver-Fenster für dieses Werkzeug „Verbindung testen“ an?
    ///
    /// `true` (der Standard) heißt: der Bibliothekseintrag trägt
    /// `connectionTest: ["testen"]` und quiver zeigt je Zugang einen Knopf, der
    /// [`Werkzeug::testen`] ausführt. `false` ist für Werkzeuge richtig, bei
    /// denen es **nichts zu verbinden** gibt – sie arbeiten nur auf Dateien
    /// dieses Geräts, ohne Adresse, Konto oder Zertifikat. Ein Knopf, der dann
    /// grün meldet, verspräche eine Verbindung, die es nicht gibt.
    fn verbindungstest(&self) -> bool {
        true
    }

    /// Felder, deren Wert der **Admin im Satz** setzt, nicht der User am Gerät
    /// (Quelle `server` im Bibliothekseintrag).
    ///
    /// Dafür stehen Felder, die für alle Geräte einer Firma gleich sind – eine
    /// Organisationsadresse, ein Mandant. Alles andere füllt der User; ein
    /// `Passwort` ist unabhängig davon immer geheim.
    fn felder_vom_server(&self) -> &'static [&'static str] {
        &[]
    }
    /// Meldet sich der User im quiver-Fenster an (Browser)?
    ///
    /// `Some` heißt: der Bibliothekseintrag bekommt den Block `anmeldung` mit
    /// den drei Unterbefehlen, und quiver zeigt den Knopf „Anmelden“. Der
    /// Browser geht **nie** aus einem Tool-Aufruf auf (SPEC §2).
    fn anmeldung(&self) -> Option<crate::eintrag::Anmeldung> {
        None
    }
    /// Verbindung prüfen; `Ok` mit einer kurzen Meldung („Angemeldet als …“).
    /// Fehlertexte dürfen keine Geheimnisse enthalten.
    ///
    /// Die **erste Zeile** ist die Zusammenfassung für das quiver-Fenster und
    /// passt in eine Zeile ([`crate::Bericht`]); ein Fehler nennt Ursache und
    /// Abhilfe ([`crate::verbindung::fehlerzeile`]) und endet mit Exit ≠ 0.
    /// Der Kern setzt die Frist ([`crate::verbindung::FRIST`]), das Werkzeug
    /// braucht keine eigene.
    fn testen(
        &self,
        profil: &Profil,
    ) -> impl std::future::Future<Output = anyhow::Result<String>> + Send;
}

/// Text, den jedes Tool liefert, wenn der Zugang fehlt (SPEC §2).
pub fn hinweis_zugang(titel: &str) -> String {
    format!("Zugang fehlt – bitte im quiver-Fenster unter Tools → {titel} die Angaben eintragen.")
}

/// Ein Schalter, der im Zweifel **aus** ist (Feld `schreiben`, SPEC §2a).
///
/// Nur ein ausdrückliches Einschalten (`an`, `ja`, `1`, `true`, `ein`, `on`)
/// gilt; ein fehlendes Feld und jede andere Schreibweise bleiben aus.
pub fn schalter_aus(wert: Option<&str>) -> bool {
    match wert.map(str::trim) {
        None | Some("") => false,
        Some(wert) => matches!(
            wert.to_ascii_lowercase().as_str(),
            "an" | "ja" | "1" | "true" | "ein" | "on"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn der_hinweis_nennt_das_quiver_fenster_und_den_titel() {
        let text = hinweis_zugang("Outline-Wiki");
        assert_eq!(
            text,
            "Zugang fehlt – bitte im quiver-Fenster unter Tools → Outline-Wiki die Angaben eintragen."
        );
    }

    #[test]
    fn der_schalter_ist_im_zweifel_aus() {
        assert!(!schalter_aus(None));
        assert!(!schalter_aus(Some("")));
        assert!(!schalter_aus(Some("aus")));
        assert!(!schalter_aus(Some("quatsch")));
        assert!(schalter_aus(Some("an")));
        assert!(schalter_aus(Some(" TRUE ")));
    }
}
