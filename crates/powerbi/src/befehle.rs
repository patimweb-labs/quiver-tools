// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Die Unterbefehle hinter den Knöpfen im quiver-Fenster (SPEC §2f).
//!
//! * `anmelden` – Browser-Ablauf (5 min Wartezeit); Exit 0 = angemeldet.
//! * `status`   – ohne Browser: gilt die Anmeldung noch? Exit 1 = nein.
//! * `abmelden` – Refresh-Token löschen, ohne Netz.

use std::process::ExitCode;

use m365_anmeldung::{AnmeldeFehler, Anmeldung as _, Token};
use quiver_tools_kern::{Profil, Zugang};

use crate::anmeldung::{self, BrowserWahl, TresorWahl, Ziel};
use crate::vermittler::VermittlerFehler;
use crate::werkzeug::{PowerBi, TITEL};

/// Was auf der Kommandozeile stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Befehl {
    /// Anmeldung im Browser.
    Anmelden,
    /// Prüfen, ob die Anmeldung noch gilt.
    Status,
    /// Anmeldung auf diesem Gerät vergessen.
    Abmelden,
}

/// Liest einen der drei Befehle; `None` heißt: der Kern entscheidet.
pub fn aus_args(args: impl IntoIterator<Item = String>) -> Option<Befehl> {
    let args: Vec<String> = args.into_iter().collect();
    match args.as_slice() {
        [einziges] => match einziges.as_str() {
            "anmelden" => Some(Befehl::Anmelden),
            "status" => Some(Befehl::Status),
            "abmelden" => Some(Befehl::Abmelden),
            _ => None,
        },
        _ => None,
    }
}

/// Was ein Befehl ergibt; [`ausfuehren`] macht daraus Ausgabe und Exit-Code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ausgang {
    /// Exit 0, Text auf stdout.
    Gut(String),
    /// Exit 1, ohne Text: nicht angemeldet.
    NichtAngemeldet,
    /// Exit 2, Text auf stderr.
    Fehler(String),
}

/// Führt einen Befehl mit der Umgebung des Prozesses aus.
pub async fn ausfuehren(befehl: Befehl) -> ExitCode {
    let ausgang = match Zugang::neu(&PowerBi).profil() {
        Ok(profil) => ergebnis(befehl, &profil, TresorWahl::aus_umgebung()).await,
        Err(_) => Ausgang::Fehler(quiver_tools_kern::hinweis_zugang(TITEL)),
    };
    match ausgang {
        Ausgang::Gut(text) => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        Ausgang::NichtAngemeldet => ExitCode::from(1),
        Ausgang::Fehler(text) => {
            eprintln!("quiver-powerbi: {text}");
            ExitCode::from(2)
        }
    }
}

/// Der Befehl ohne Prozess: Profil und Tresor kommen herein.
pub async fn ergebnis(befehl: Befehl, profil: &Profil, tresor: TresorWahl) -> Ausgang {
    let ziel = match Ziel::aus_profil(profil) {
        Ok(ziel) => ziel,
        Err(text) => return Ausgang::Fehler(text),
    };
    let (browser, warten) = match befehl {
        Befehl::Anmelden => (BrowserWahl::erlaubt(), anmeldung::ANMELDEN_WARTEN),
        Befehl::Status | Befehl::Abmelden => (BrowserWahl::aus(), anmeldung::AUFRUF_WARTEN),
    };
    let anmeldung = match anmeldung::bauen(&ziel, tresor, browser, warten) {
        Ok(anmeldung) => anmeldung,
        Err(fehler) => return Ausgang::Fehler(format!("Anmeldung baut nicht: {fehler}")),
    };
    if befehl == Befehl::Abmelden {
        return match anmeldung.abmelden() {
            Ok(()) => Ausgang::Gut(
                "Von Power BI abgemeldet. Microsoft 365 und Dynamics 365 bleiben davon unberührt."
                    .to_string(),
            ),
            Err(fehler) => Ausgang::Fehler(format!("Abmelden: {fehler}")),
        };
    }
    match anmeldung.access_token().await {
        Ok(Token::Bereit(_)) => Ausgang::Gut("Angemeldet".to_string()),
        Ok(Token::WartetAufBrowser) | Err(AnmeldeFehler::NichtAngemeldet) => match befehl {
            Befehl::Anmelden => Ausgang::Fehler(
                "Anmeldung nicht abgeschlossen – bitte erneut versuchen".to_string(),
            ),
            _ => Ausgang::NichtAngemeldet,
        },
        Err(fehler) => Ausgang::Fehler(VermittlerFehler::from(fehler).to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(liste: &[&str]) -> Vec<String> {
        liste.iter().map(|arg| arg.to_string()).collect()
    }

    #[test]
    fn nur_die_drei_befehle_allein() {
        assert_eq!(aus_args(args(&["anmelden"])), Some(Befehl::Anmelden));
        assert_eq!(aus_args(args(&["status"])), Some(Befehl::Status));
        assert_eq!(aus_args(args(&["abmelden"])), Some(Befehl::Abmelden));
        assert_eq!(aus_args(args(&["testen"])), None);
        assert_eq!(aus_args(args(&["status", "x"])), None);
        assert_eq!(aus_args(args(&[])), None);
    }

    #[tokio::test]
    async fn ohne_anmeldung_ist_der_status_kein_fehler() {
        let mut profil = Profil::leer();
        profil
            .werte
            .insert("client_id".to_string(), "test-client".to_string());
        let speicher = || TresorWahl::aus_wert(Some("memory"));
        assert_eq!(
            ergebnis(Befehl::Status, &profil, speicher()).await,
            Ausgang::NichtAngemeldet
        );
        assert!(matches!(
            ergebnis(Befehl::Abmelden, &profil, speicher()).await,
            Ausgang::Gut(_)
        ));
    }
}
