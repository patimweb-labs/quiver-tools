// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Die Unterbefehle `anmelden`, `status`, `abmelden`.
//!
//! Die Anmeldung löst der User im quiver-Fenster aus (Knopf „Anmelden“);
//! quiver ruft dafür diese drei Unterbefehle von `quiver-dynamics` auf, mit
//! derselben Umgebung wie das Werkzeug. Deshalb sind sie reine Funktionen, die
//! einen [`Ausgang`] liefern – `main` gibt ihn aus und macht daraus den
//! Exit-Code. So sind die Befehle ohne Prozessstart prüfbar.
//!
//! * `anmelden` – Browser-Ablauf (5 min Wartezeit), danach `WhoAmI`.
//! * `status`   – **ohne** Browser: Refresh-Token erneuern und `WhoAmI`.
//! * `abmelden` – Refresh-Token löschen, ohne Netz.
//!
//! Kein Token in einer Ausgabe: stdout trägt das Konto, stderr den Fehlertext.

use std::time::Duration;

use m365_anmeldung::Anmeldung as _;
use quiver_tools_kern::{Profil, Zugang};

use crate::anmeldung::{self, Anmeldung, BrowserWahl, TresorWahl, Ziel};
use crate::client::Dataverse;
use crate::fehler::DynamicsFehler;
use crate::werkzeug::Dynamics;

/// Was auf der Kommandozeile stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Befehl {
    /// Anmeldung im Browser.
    Anmelden,
    /// Prüfen, ob die Anmeldung noch gilt: ohne Browser.
    Status,
    /// Anmeldung auf diesem Gerät vergessen.
    Abmelden,
}

/// Liest einen der drei Anmelde-Befehle aus den Argumenten.
///
/// `None` heißt: es ist keiner davon – dann entscheidet der Kern (MCP,
/// `eintrag`, `testen`, `--version`, `--help`).
pub fn aus_args(args: impl IntoIterator<Item = String>) -> Option<Befehl> {
    let mut args = args.into_iter();
    let erster = args.next()?;
    // Zusatzargumente gehören nicht hierher: der Kern meldet sie.
    let allein = args.next().is_none();
    match erster.as_str() {
        "anmelden" if allein => Some(Befehl::Anmelden),
        "status" if allein => Some(Befehl::Status),
        "abmelden" if allein => Some(Befehl::Abmelden),
        _ => None,
    }
}

/// Führt einen Anmelde-Befehl mit der Umgebung des Prozesses aus.
pub async fn ausfuehren(befehl: Befehl) -> std::process::ExitCode {
    let zugang = Zugang::neu(&Dynamics);
    let profil = match zugang.profil() {
        Ok(profil) => profil,
        Err(_) => {
            eprintln!(
                "{}",
                quiver_tools_kern::hinweis_zugang(crate::werkzeug::TITEL)
            );
            for feld in zugang.fehlende() {
                eprintln!("  fehlt: {}", feld.titel);
            }
            return std::process::ExitCode::from(2);
        }
    };

    let ausgang = match befehl {
        Befehl::Anmelden => anmelden(&profil).await,
        Befehl::Status => status(&profil).await,
        Befehl::Abmelden => abmelden(&profil),
    };
    ausgang_ausgeben(ausgang)
}

/// Was ein Unterbefehl ausgibt und welchen Exit-Code er setzt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ausgang {
    /// Text für stdout (ohne Zeilenende), `None` = nichts.
    pub stdout: Option<String>,
    /// Text für stderr (ohne Zeilenende), `None` = nichts.
    pub stderr: Option<String>,
    /// 0 = in Ordnung, 1 = nicht angemeldet, 2 = Fehler.
    pub code: u8,
}

impl Ausgang {
    /// Etwas gelungen (Konto, Meldung) → Exit 0.
    pub fn erfolg(text: impl Into<String>) -> Self {
        Self {
            stdout: Some(text.into()),
            stderr: None,
            code: 0,
        }
    }

    /// Kein (gültiges) Refresh-Token → Exit 1.
    pub fn nicht_angemeldet() -> Self {
        Self {
            stdout: None,
            stderr: None,
            code: 1,
        }
    }

    /// Fehler → Exit 2, Text nach stderr.
    pub fn fehler(text: impl Into<String>) -> Self {
        Self {
            stdout: None,
            stderr: Some(text.into()),
            code: 2,
        }
    }
}

/// Warum kein Konto gelesen werden konnte.
enum KontoFehler {
    /// Kein gültiges Refresh-Token: der User muss sich anmelden.
    NichtAngemeldet,
    /// Netz, Dataverse, kaputte Antwort – als Text, ohne Token.
    Fehler(String),
}

/// `quiver-dynamics anmelden`: Browser-Ablauf, danach das Konto ausgeben.
pub async fn anmelden(profil: &Profil) -> Ausgang {
    ausgang(
        konto(
            profil,
            BrowserWahl::mit_browser(),
            TresorWahl::aus_umgebung(),
            anmeldung::ANMELDEN_WARTEN,
        )
        .await,
        // Beim Anmelden ist ein Nicht-Anmelden ein Fehler, keine Zustandsfrage.
        false,
    )
}

/// `quiver-dynamics status`: ohne Browser prüfen, ob die Anmeldung noch gilt.
pub async fn status(profil: &Profil) -> Ausgang {
    ausgang(
        konto(
            profil,
            BrowserWahl::aus_wert(None),
            TresorWahl::aus_umgebung(),
            anmeldung::AUFRUF_WARTEN,
        )
        .await,
        true,
    )
}

/// Was `abmelden` meldet. Der Tresor gehört nur diesem Programm (ADR 0020
/// §3): Microsoft 365 bleibt angemeldet, und das sagt die Meldung dazu.
pub const ABGEMELDET: &str =
    "Von Dynamics 365 abgemeldet. Microsoft 365 (quiver-m365) bleibt davon unberührt.";

/// `quiver-dynamics abmelden`: Refresh-Token löschen.
pub fn abmelden(profil: &Profil) -> Ausgang {
    abmelden_mit(profil, TresorWahl::aus_umgebung())
}

/// Wie [`abmelden`], mit gewähltem Tresor (Tests: Speicher, nie die echte Datei).
fn abmelden_mit(profil: &Profil, tresor: TresorWahl) -> Ausgang {
    let anmeldung = match bauen(
        profil,
        BrowserWahl::aus_wert(None),
        tresor,
        Duration::from_secs(1),
    ) {
        Ok((_, anmeldung)) => anmeldung,
        Err(KontoFehler::Fehler(text)) => return Ausgang::fehler(text),
        // Ohne Ziel gibt es auch nichts zu löschen – aber keinen Fehler.
        Err(KontoFehler::NichtAngemeldet) => return Ausgang::nicht_angemeldet(),
    };

    match anmeldung.abmelden() {
        Ok(()) => Ausgang::erfolg(ABGEMELDET),
        Err(fehler) => Ausgang::fehler(format!("Abmelden: {fehler}")),
    }
}

/// Aus einem Konto-Ergebnis den Ausgang machen.
fn ausgang(ergebnis: Result<String, KontoFehler>, nicht_angemeldet_ist_zustand: bool) -> Ausgang {
    match ergebnis {
        Ok(konto) => Ausgang::erfolg(konto),
        Err(KontoFehler::NichtAngemeldet) if nicht_angemeldet_ist_zustand => {
            Ausgang::nicht_angemeldet()
        }
        Err(KontoFehler::NichtAngemeldet) => {
            Ausgang::fehler("Anmeldung nicht abgeschlossen – bitte erneut versuchen")
        }
        Err(KontoFehler::Fehler(text)) => Ausgang::fehler(text),
    }
}

/// `WhoAmI` über die Anmeldung; liefert das Konto als eine Zeile.
async fn konto(
    profil: &Profil,
    browser: BrowserWahl,
    tresor: TresorWahl,
    warten: Duration,
) -> Result<String, KontoFehler> {
    let (ziel, anmeldung) = bauen(profil, browser, tresor, warten)?;
    let client = Dataverse::neu(ziel.api_basis(), anmeldung)
        .map_err(|fehler| KontoFehler::Fehler(format!("Client baut nicht: {fehler}")))?;

    match client.wer().await {
        Ok(text) => Ok(text),
        Err(DynamicsFehler::NichtAngemeldet) | Err(DynamicsFehler::WartetAufBrowser) => {
            Err(KontoFehler::NichtAngemeldet)
        }
        Err(fehler) => Err(KontoFehler::Fehler(fehler.to_string())),
    }
}

/// Ziel und Anmeldung aus dem Zugang.
fn bauen(
    profil: &Profil,
    browser: BrowserWahl,
    tresor: TresorWahl,
    warten: Duration,
) -> Result<(Ziel, Anmeldung), KontoFehler> {
    let ziel =
        Ziel::aus_profil(profil).map_err(|fehler| KontoFehler::Fehler(fehler.to_string()))?;
    let anmeldung = anmeldung::bauen(&ziel, tresor, browser, warten)
        .map_err(|fehler| KontoFehler::Fehler(format!("Anmeldung baut nicht: {fehler}")))?;
    Ok((ziel, anmeldung))
}

/// Ausgang ausgeben und in einen Exit-Code übersetzen.
fn ausgang_ausgeben(ausgang: Ausgang) -> std::process::ExitCode {
    if let Some(text) = ausgang.stdout {
        println!("{text}");
    }
    if let Some(text) = ausgang.stderr {
        eprintln!("quiver-dynamics: {text}");
    }
    std::process::ExitCode::from(ausgang.code)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profil(werte: &[(&str, &str)]) -> Profil {
        let mut profil = Profil::leer();
        for (name, wert) in werte {
            profil
                .werte
                .insert((*name).to_string(), (*wert).to_string());
        }
        profil
    }

    fn args(teile: &[&str]) -> Option<Befehl> {
        aus_args(teile.iter().map(|teil| teil.to_string()))
    }

    #[test]
    fn die_drei_befehle_werden_erkannt() {
        assert_eq!(args(&["anmelden"]), Some(Befehl::Anmelden));
        assert_eq!(args(&["status"]), Some(Befehl::Status));
        assert_eq!(args(&["abmelden"]), Some(Befehl::Abmelden));
    }

    #[test]
    fn alles_andere_geht_an_den_kern() {
        assert_eq!(args(&[]), None);
        assert_eq!(args(&["eintrag"]), None);
        assert_eq!(args(&["testen"]), None);
        // Ein Zusatzargument macht es zu keinem Anmelde-Befehl.
        assert_eq!(args(&["anmelden", "extra"]), None);
    }

    #[test]
    fn die_exit_codes_sind_die_der_abmachung() {
        assert_eq!(Ausgang::erfolg("anna@firma.de").code, 0);
        assert_eq!(Ausgang::nicht_angemeldet().code, 1);
        let fehler = Ausgang::fehler("kaputt");
        assert_eq!(fehler.code, 2);
        assert_eq!(fehler.stderr.as_deref(), Some("kaputt"));
        assert!(fehler.stdout.is_none());
    }

    #[test]
    fn beim_status_ist_nicht_angemeldet_ein_zustand() {
        let zustand = ausgang(Err(KontoFehler::NichtAngemeldet), true);
        assert_eq!(zustand.code, 1);
        assert!(zustand.stderr.is_none());

        let fehler = ausgang(Err(KontoFehler::NichtAngemeldet), false);
        assert_eq!(fehler.code, 2);
        assert!(fehler
            .stderr
            .as_deref()
            .unwrap()
            .contains("nicht abgeschlossen"));
    }

    /// Ohne Token und ohne Browser antwortet `status` mit Exit 1 – und ohne Netz.
    #[tokio::test]
    async fn ohne_token_ist_status_nicht_angemeldet() {
        let ausgang = konto(
            &profil(&[
                ("client_id", "test-client"),
                ("url", "https://contoso.crm.dynamics.com"),
                ("tenant", "organizations"),
            ]),
            BrowserWahl::aus_wert(None),
            TresorWahl::aus_wert(Some("speicher")),
            Duration::from_millis(1),
        )
        .await;
        assert!(matches!(ausgang, Err(KontoFehler::NichtAngemeldet)));
    }

    /// Abmelden betrifft nur Dynamics und sagt das (ADR 0020 §3).
    #[test]
    fn abmelden_laesst_microsoft_365_unberuehrt() {
        let ausgang = abmelden_mit(
            &profil(&[
                ("client_id", "test-client"),
                ("url", "https://contoso.crm.dynamics.com"),
            ]),
            TresorWahl::aus_wert(Some("speicher")),
        );
        assert_eq!(ausgang.code, 0, "{ausgang:?}");
        let text = ausgang.stdout.expect("eine Meldung");
        assert!(text.contains("Dynamics 365"), "{text}");
        assert!(text.contains("unberührt"), "{text}");
    }

    #[test]
    fn ohne_adresse_meldet_der_befehl_das_feld() {
        let ausgang = abmelden(&Profil::leer());
        assert_eq!(ausgang.code, 2);
        let text = ausgang.stderr.expect("ein Fehlertext");
        assert!(text.contains("Adresse"), "{text}");
    }
}
