// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Das Werkzeug „ZEP“ (Aufgabe 06).
//!
//! `quiver-zep` baut den offiziellen ZEP-MCP **nicht** nach: es reicht dessen
//! Werkzeuge durch und hält die Anmeldung am Leben. Der User trägt Adresse und
//! den Anmeldeweg im quiver-Fenster ein; quiver setzt sie als Umgebung
//! (`ZEP_URL`, `ZEP_LOGIN_METHOD`, `ZEP_USER`, `ZEP_PASSWORD`; früher
//! `ZEP_BENUTZER` und `ZEP_PASSWORT`, die weiterhin gelesen werden).
//!
//! Zwei **gleichwertige** Wege (Aufgabe 21):
//!
//! - [`Anmeldeweg::Passwort`] – Routine ohne Browser mit Benutzer und Passwort.
//!   Nur hier sind Benutzer und Passwort Pflicht.
//! - [`Anmeldeweg::Browser`] – die Anmeldeseite öffnet sich im Browser, dort
//!   wählt der User „Mit Microsoft anmelden“ (Entra-SSO). Benutzer und Passwort
//!   braucht es dann nicht; das Werkzeug erneuert nur noch das Refresh-Token.
//!
//! Die Pflichtfelder prüft das Werkzeug selbst: der quiver-Client kann nur
//! „Pflicht“ oder „nicht Pflicht“, keine Bedingung (siehe [`Zep::felder`]).

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use quiver_tools_kern::{Bericht, Feld, FeldArt, Profil, Werkzeug};

use crate::anmeldung::Anmeldung;
use crate::browser::{Browser, KeinBrowser};

/// Kurzname: Teil der Umgebungsvariablen (`ZEP_…`) und der Werkzeugnamen.
pub const NAME: &str = "zep";
/// Anzeigename im quiver-Fenster und in MCP.
pub const TITEL: &str = "ZEP";
/// Feldname der MCP-Adresse (`ZEP_URL`).
pub const ADRESSE: &str = "url";
/// Feldname des Benutzers (`ZEP_USER`, früher `ZEP_BENUTZER`).
pub const BENUTZER: &str = "user";
/// Feldname des Passworts (`ZEP_PASSWORD`, geheim; früher `ZEP_PASSWORT`).
pub const PASSWORT: &str = "password";
/// Feldname des Schalters „Schreiben erlauben“ (Standard **aus**).
pub const SCHREIBEN: &str = quiver_tools_kern::FELD_SCHREIBEN;
/// Feldname des Schalters „Unverschlüsselt erlauben“ (Standard **aus**).
pub const UNVERSCHLUESSELT: &str = quiver_tools_kern::net::FELD_UNVERSCHLUESSELT;
/// Feldname des Anmeldewegs (`ZEP_LOGIN_METHOD`, Standard `password`).
pub const ANMELDEWEG: &str = "login_method";

/// Wert des Anmeldewegs „Benutzer und Passwort“ (Standard).
pub const WEG_PASSWORT: &str = "password";
/// Wert des Anmeldewegs „Im Browser (z. B. mit Microsoft)“.
pub const WEG_BROWSER: &str = "browser";

/// Wie sich das Werkzeug bei ZEP anmeldet – zwei gleichwertige Wege.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Anmeldeweg {
    /// Routine ohne Browser: Benutzer und Passwort (der bisherige Weg).
    #[default]
    Passwort,
    /// Die Anmeldeseite im Browser; dort wählt der User, z. B. Microsoft.
    Browser,
}

impl Anmeldeweg {
    /// Der Weg aus dem Feldwert. Alles Unbekannte bleibt der Standardweg.
    pub fn aus_wert(wert: Option<&str>) -> Anmeldeweg {
        match wert.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
            Some(WEG_BROWSER) => Anmeldeweg::Browser,
            _ => Anmeldeweg::Passwort,
        }
    }

    /// Der gespeicherte Wert des Feldes.
    pub fn wert(self) -> &'static str {
        match self {
            Anmeldeweg::Passwort => WEG_PASSWORT,
            Anmeldeweg::Browser => WEG_BROWSER,
        }
    }

    /// Ist es der Weg über den Browser?
    pub fn ist_browser(self) -> bool {
        self == Anmeldeweg::Browser
    }
}

/// Werkzeuge des ZEP-MCP, die **nur lesen** – fest im Programm.
///
/// Die Kennzeichnung der Gegenseite allein genügt nicht: ein Vermittler, der
/// jede Behauptung übernimmt, reicht auch ein Schreibwerkzeug als „lesend“
/// durch. Alles, was hier nicht steht, gilt als schreibend und ist ohne
/// Schalter gesperrt.
///
/// Namen des ZEP-Servers (Stand 2026-11-24). `execute_tools` fehlt bewusst: es
/// führt andere Werkzeuge aus, auch schreibende.
pub const LESENDE: &[&str] = &[
    "analyze_report",
    "describe_data",
    "get_absences",
    "get_attendances",
    "get_customer_analytics",
    "get_customer_info",
    "get_dynamic_attributes",
    "get_employee_analytics",
    "get_employee_dossier",
    "get_employee_info",
    "get_invoice_analytics",
    "get_invoice_info",
    "get_offers",
    "get_project_analytics",
    "get_project_info",
    "get_receipt_info",
    "get_resource_planning",
    "get_suppliers",
    "get_tickets",
    "get_work_items",
    "list_tools",
    "search_tools",
    "whoami",
    "zep_profile",
];

/// Ist dieser Name nach der festen Liste lesend?
pub fn ist_lesend(name: &str) -> bool {
    LESENDE.contains(&name)
}

/// Der Standard für den Takt der Hintergrund-Erneuerung.
pub const TAKT: Duration = Duration::from_secs(60);
/// So lange wartet der Notfall über den Browser auf die Rückleitung.
pub const WARTEZEIT: Duration = Duration::from_secs(180);

/// Das ZEP-Werkzeug.
#[derive(Debug, Clone, Copy, Default)]
pub struct Zep;

impl Werkzeug for Zep {
    fn name(&self) -> &'static str {
        NAME
    }

    fn titel(&self) -> &'static str {
        TITEL
    }

    fn beschreibung(&self) -> &'static str {
        "ZEP über den offiziellen ZEP-MCP: Projekte, Zeiten und Berichte, dauerhaft angemeldet."
    }

    fn felder(&self) -> Vec<Feld> {
        vec![
            Feld {
                name: ADRESSE,
                titel: "MCP-Adresse",
                art: FeldArt::Url,
                pflicht: true,
                standard: None,
                hilfe: "Die MCP-Adresse eurer ZEP-Umgebung, z. B. https://www.zep-online.de/<firma>/next/mcp",
                link: None,
            },
            // Benutzer und Passwort sind nur beim Weg „Benutzer und Passwort“
            // nötig. Der Client kennt keine bedingten Pflichtfelder, darum sind
            // beide optional und das Werkzeug prüft selbst (ZepKonfig).
            Feld {
                name: BENUTZER,
                titel: "Benutzername",
                art: FeldArt::Text,
                pflicht: false,
                standard: None,
                hilfe: "Dein ZEP-Benutzername. Nur beim Anmeldeweg „Benutzer und Passwort“ nötig.",
                link: None,
            },
            Feld {
                name: PASSWORT,
                titel: "Passwort",
                art: FeldArt::Passwort,
                pflicht: false,
                standard: None,
                hilfe: "Dein ZEP-Passwort. Nur beim Anmeldeweg „Benutzer und Passwort“ nötig; bei \
                        „Im Browser“ kann es leer bleiben. Es bleibt verschlüsselt auf diesem Gerät \
                        und geht nie an einen Agenten.",
                link: None,
            },
            Feld {
                name: ANMELDEWEG,
                titel: "Anmeldeweg",
                art: FeldArt::Auswahl(vec![
                    (WEG_PASSWORT.to_string(), "Benutzer und Passwort".to_string()),
                    (WEG_BROWSER.to_string(), "Im Browser (z. B. mit Microsoft)".to_string()),
                ]),
                pflicht: false,
                standard: Some(WEG_PASSWORT),
                hilfe: "„Benutzer und Passwort“ meldet sich ohne Browser an. „Im Browser“ öffnet die \
                        ZEP-Anmeldeseite; dort wählst du „Mit Microsoft anmelden“ (Entra-SSO). \
                        Danach hält das Werkzeug die Anmeldung im Hintergrund frisch.",
                link: None,
            },
            Feld {
                name: UNVERSCHLUESSELT,
                titel: quiver_tools_kern::net::TITEL_UNVERSCHLUESSELT,
                art: FeldArt::Schalter,
                pflicht: false,
                standard: Some("aus"),
                hilfe: "Nur einschalten, wenn die Adresse mit http:// beginnt. Benutzername und \
                        Passwort gehen dann unverschlüsselt durchs Netz.",
                link: None,
            },
            Feld {
                name: SCHREIBEN,
                titel: quiver_tools_kern::TITEL_SCHREIBEN,
                art: FeldArt::Schalter,
                pflicht: false,
                standard: Some("aus"),
                hilfe: "Erlaubt die verändernden Werkzeuge des ZEP-MCP (Buchen, Löschen, \
                        Umschalten). Standard: aus – lesende Werkzeuge sind nicht betroffen.",
                link: None,
            },
        ]
    }

    /// `quiver-zep testen`: wirklich anmelden und den ZEP-MCP fragen.
    ///
    /// Die erste Zeile ist die Zusammenfassung für das quiver-Fenster, z. B.
    /// `OK · ZEP-MCP · anna · 800 ms`: angemeldetes Konto und Dauer. Die Zahl
    /// der Werkzeuge, die der ZEP-MCP meldet, steht in der zweiten Zeile.
    async fn testen(&self, profil: &Profil) -> anyhow::Result<String> {
        let konfig = ZepKonfig::aus_profil(profil)?;
        let benutzer = konfig.benutzer.clone();
        let anmeldung = Arc::new(Anmeldung::neu(
            konfig,
            crate::tresor::aus_umgebung(),
            Arc::new(KeinBrowser::neu()),
        ));
        let vermittler = crate::vermittler::Vermittler::neu(Arc::clone(&anmeldung));
        let werkzeuge = vermittler
            .werkzeuge()
            .await
            .map_err(|fehler| anyhow::anyhow!(fehler.to_string()))?;
        let mut bericht = Bericht::neu();
        let wer = if benutzer.is_empty() {
            "angemeldet".to_string()
        } else {
            benutzer
        };
        bericht.ok("ZEP-MCP", wer);
        Ok(format!(
            "{}\n- der ZEP-MCP meldet {} Werkzeug(e).",
            bericht.text(),
            werkzeuge.len()
        ))
    }
}

/// Der Bibliothekseintrag: die Felder des Werkzeugs, dazu der Knopf „Anmelden“
/// im quiver-Fenster.
///
/// Die Anmeldung läuft über **dieses** Programm (dieselbe Umgebung wie die
/// Laufzeit), wie bei `quiver-m365`: `anmelden` öffnet den Browser und wartet
/// (Exit 0 = angemeldet), `status` sagt Exit 0/1 und nennt in der ersten Zeile
/// das Konto, `abmelden` löscht das Refresh-Token.
pub fn eintrag(befehl: Option<&str>) -> serde_json::Value {
    let mut json =
        serde_json::to_value(quiver_tools_kern::eintrag(&Zep, befehl.map(str::to_string)))
            .expect("Eintrag als JSON");
    json["anmeldung"] = serde_json::json!({
        "anmelden": ["anmelden"],
        "status": ["status"],
        "abmelden": ["abmelden"],
    });
    json
}

/// Alles, was das Werkzeug über seinen Zugang wissen muss.
#[derive(Clone)]
pub struct ZepKonfig {
    /// Die MCP-Adresse, z. B. `https://www.zep-online.de/<mandant>/next/mcp`.
    pub url: String,
    /// ZEP-Benutzername (kein Geheimnis, aber persönlich).
    pub benutzer: String,
    /// ZEP-Passwort. `Debug` zeigt es nie.
    pub passwort: String,
    /// Wie sich das Werkzeug anmeldet (Feld `login_method`).
    pub anmeldeweg: Anmeldeweg,
    /// Ordner für den Sperrzustand der Routine.
    pub zustand: PathBuf,
    /// Takt der Hintergrund-Erneuerung.
    pub takt: Duration,
    /// Wie lange der Notfall über den Browser wartet.
    pub wartezeit: Duration,
    /// Wie lange die Routine nach einem Fehlschlag **vor** dem Absenden
    /// pausiert (kein Fehlversuch bei ZEP, Merker im Speicher).
    pub pause: Duration,
}

impl std::fmt::Debug for ZepKonfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ZepKonfig")
            .field("url", &self.url)
            .field("anmeldeweg", &self.anmeldeweg)
            .field("user", &self.benutzer)
            .field("password", &"<geheim>")
            .field("zustand", &self.zustand)
            .field("takt", &self.takt)
            .field("wartezeit", &self.wartezeit)
            .field("pause", &self.pause)
            .finish()
    }
}

impl ZepKonfig {
    /// Die Angaben aus dem einen Zugang (Umgebung), mit den Standardwerten.
    pub fn aus_profil(profil: &Profil) -> anyhow::Result<ZepKonfig> {
        ZepKonfig::aus_profil_mit(profil, zustandsordner(), TAKT, WARTEZEIT)
    }

    /// Wie [`ZepKonfig::aus_profil`], aber mit eigenem Zustandsordner und
    /// eigenem Takt (Tests, betriebliche Sonderfälle).
    pub fn aus_profil_mit(
        profil: &Profil,
        zustand: PathBuf,
        takt: Duration,
        wartezeit: Duration,
    ) -> anyhow::Result<ZepKonfig> {
        let url = pflichtwert(profil, ADRESSE, "MCP-Adresse")?;
        let anmeldeweg = Anmeldeweg::aus_wert(profil.werte.get(ANMELDEWEG).map(String::as_str));
        let benutzer = profil
            .werte
            .get(BENUTZER)
            .map(String::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        let passwort = profil
            .geheim
            .get(PASSWORT)
            .map(String::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        // Nur der Weg „Benutzer und Passwort“ braucht beides. Beim Browser-Weg
        // meldet sich der User selbst an (z. B. mit Microsoft), und ein leeres
        // Feld ist kein Fehler. Was fehlt, sagt der Fehler beim Namen – nie
        // einen Wert.
        if !anmeldeweg.ist_browser() {
            if benutzer.is_empty() {
                anyhow::bail!("Im Zugang fehlt „Benutzername“.");
            }
            if passwort.is_empty() {
                anyhow::bail!("Im Zugang fehlt das ZEP-Passwort.");
            }
        }
        // Eine Regel für alle Tools (kern::net): https immer, http nur auf dem
        // Loopback oder mit eingeschaltetem Feld „Unverschlüsselt erlauben“.
        quiver_tools_kern::net::adresse_erlaubt(
            &url,
            quiver_tools_kern::schalter_aus(profil.werte.get(UNVERSCHLUESSELT).map(String::as_str)),
        )
        .map_err(|fehler| anyhow::anyhow!(fehler.to_string()))?;

        Ok(ZepKonfig {
            url,
            anmeldeweg,
            benutzer,
            passwort,
            zustand,
            takt,
            wartezeit,
            pause: crate::anmeldung::NEUER_VERSUCH,
        })
    }
}

/// Ein Pflichtwert aus den offenen Feldern – der Fehler nennt nur den Feldnamen.
fn pflichtwert(profil: &Profil, feld: &str, titel: &str) -> anyhow::Result<String> {
    let wert = profil
        .werte
        .get(feld)
        .map(String::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if wert.is_empty() {
        anyhow::bail!("Im Zugang fehlt „{titel}“.");
    }
    Ok(wert)
}

/// Der Name der zuletzt abgelegten Seite im Zustandsordner.
pub const LETZTE_SEITE: &str = "last-page.txt";
/// Der bisherige Name derselben Datei.
pub const LETZTE_SEITE_ALT: &str = "letzte-seite.txt";

/// Wo der Sperrzustand liegt: `ZEP_STATE` (früher `ZEP_ZUSTAND`); startet quiver das Werkzeug
/// (`QUIVER_TOOL_DATA`), der Datenordner von quiver; sonst der
/// Zustandsordner des Users.
///
/// Mit `QUIVER_TOOL_DATA` werden die Dateien vom alten Ort einmalig dorthin
/// verschoben (Sperre, zuletzt gesehene Seite) – der Tresor zieht getrennt um.
#[cfg(not(test))]
pub fn zustandsordner() -> PathBuf {
    if let Some(pfad) = quiver_tools_kern::umgebung::env_with_legacy("ZEP_STATE", "ZEP_ZUSTAND") {
        let pfad = PathBuf::from(pfad);
        // Auch ein selbst gesetzter Ordner wird umbenannt: erst die deutschen
        // Namen im Ordner selbst, dann die Übernahme vom alten Ort.
        namen_umbenennen(&pfad);
        if let Some(daten) = quiver_tools_kern::schluessel::werkzeug_daten() {
            if daten != pfad {
                zustand_umziehen(&pfad, &daten);
                return daten;
            }
        }
        return pfad;
    }
    if let Some(daten) = quiver_tools_kern::schluessel::werkzeug_daten() {
        static UMZUG: std::sync::Once = std::sync::Once::new();
        UMZUG.call_once(|| zustand_umziehen(&alter_zustandsordner(), &daten));
        namen_umbenennen(&daten);
        return daten;
    }
    let alt = alter_zustandsordner();
    namen_umbenennen(&alt);
    alt
}

/// Die deutschen Dateinamen im Zustandsordner auf die englischen umbenennen.
///
/// Ein Fehler ist nur eine Warnung: beide Dateien lassen sich neu erzeugen,
/// und die Sperre liest zur Sicherheit auch den alten Namen.
pub fn namen_umbenennen(ordner: &std::path::Path) {
    for meldung in quiver_tools_kern::umzug::dateien_umbenennen(
        ordner,
        &[
            (crate::sperre::DATEI_ALT, crate::sperre::DATEI),
            (LETZTE_SEITE_ALT, LETZTE_SEITE),
        ],
    ) {
        tracing::info!("{meldung}");
    }
}

/// Sperre und zuletzt gesehene Seite vom alten Ort übernehmen (Umbenennen,
/// sonst Kopieren und Löschen). Was schon am neuen Ort liegt, gewinnt; der
/// alte Eintrag bleibt dann als `<name>.old-<zeit>` liegen.
///
/// Gelesen wird der alte Name am alten Ort und der neue am neuen – eine
/// Installation aus 0.4.0 hat dort noch `routine-gesperrt.json` und
/// `letzte-seite.txt`. Fehler sind nur eine Warnung: beides lässt sich neu
/// erzeugen.
pub fn zustand_umziehen(alt: &std::path::Path, neu: &std::path::Path) {
    for (alt_name, neu_name) in [
        (crate::sperre::DATEI_ALT, crate::sperre::DATEI),
        (LETZTE_SEITE_ALT, LETZTE_SEITE),
    ] {
        let von = alt.join(alt_name);
        let von = if von.is_file() {
            von
        } else {
            alt.join(neu_name)
        };
        if !von.is_file() {
            continue;
        }
        let nach = neu.join(neu_name);
        if nach.exists() {
            // Am neuen Ort steht schon etwas: das Alte bleibt liegen.
            let ziel = quiver_tools_kern::umzug::beiseite_name(&von);
            if let Err(fehler) = std::fs::rename(&von, &ziel) {
                eprintln!(
                    "Warnung: {} ließ sich nicht beiseitelegen: {fehler}",
                    von.display()
                );
            }
            continue;
        }
        let ergebnis = std::fs::create_dir_all(neu).and_then(|()| {
            std::fs::rename(&von, &nach).or_else(|_| {
                std::fs::copy(&von, &nach)?;
                std::fs::remove_file(&von)
            })
        });
        if let Err(fehler) = ergebnis {
            eprintln!(
                "Warnung: {} ließ sich nicht übernehmen: {fehler}",
                von.display()
            );
        }
    }
    // Leer gewordenen alten Ordner entfernen (nur wenn wirklich leer).
    let _ = std::fs::remove_dir(alt);
}

/// Der Zustandsordner ohne quiver: die üblichen Umgebungsvariablen, zuletzt
/// das temporäre Verzeichnis (plattformneutral, kein `cfg(target_os)`).
#[cfg(not(test))]
pub fn alter_zustandsordner() -> PathBuf {
    let basis = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|heim| PathBuf::from(heim).join(".local/state")))
        .or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from))
        .unwrap_or_else(std::env::temp_dir);
    basis.join("quiver-zep")
}

/// Der Zustandsordner eines **Unit-Tests**: ein temporärer Ordner je Prozess.
///
/// Kein Unit-Test kommt so an den echten Zustand des Users – weder an die
/// Sperrdatei noch über [`crate::tresor::DateiTresor::standard`] an den echten
/// Tresor. Auch `ZEP_STATE` (früher `ZEP_ZUSTAND`) gilt hier nicht: was ein Test braucht, gibt er
/// über [`crate::ZepKonfig::zustand`] selbst an. Integrationstests setzen
/// weiterhin `ZEP_STATE`; die Bibliothek läuft dort ohne `cfg(test)`.
#[cfg(test)]
pub fn zustandsordner() -> PathBuf {
    std::env::temp_dir().join(format!("quiver-zep-test-{}", std::process::id()))
}

/// Im Unit-Test ist auch der „alte“ Ort der temporäre Ordner.
#[cfg(test)]
pub fn alter_zustandsordner() -> PathBuf {
    zustandsordner()
}

/// Der Anmeldezustand für dieses Werkzeug: `None`, wenn der Zugang fehlt.
///
/// Ein fehlender Zugang ist kein Fehler – der Kern antwortet dann mit dem
/// Hinweis auf das quiver-Fenster (SPEC §2).
pub fn anmeldung_aus_zugang(
    zugang: &quiver_tools_kern::Zugang,
    tresor: Arc<dyn crate::tresor::Tresor>,
    browser: Arc<dyn Browser>,
) -> Option<Anmeldung> {
    let profil = zugang.profil().ok()?;
    let konfig = ZepKonfig::aus_profil(&profil).ok()?;
    Some(Anmeldung::neu(konfig, tresor, browser))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profil() -> Profil {
        let mut profil = Profil::leer();
        profil.werte.insert(
            ADRESSE.to_string(),
            "https://www.zep-online.de/firma/next/mcp".to_string(),
        );
        profil.werte.insert(BENUTZER.to_string(), "ada".to_string());
        profil
            .geheim
            .insert(PASSWORT.to_string(), "streng-geheim-4711".to_string());
        profil
    }

    #[test]
    fn das_werkzeug_nennt_sechs_felder_und_ein_geheimes() {
        let werkzeug = Zep;
        assert_eq!(werkzeug.name(), "zep");
        assert_eq!(werkzeug.titel(), "ZEP");
        assert!(werkzeug.beschreibung().contains("ZEP"));
        let felder = werkzeug.felder();
        assert_eq!(felder.len(), 6);
        assert_eq!(felder[4].name, UNVERSCHLUESSELT);
        assert_eq!(felder[4].standard, Some("aus"));
        assert_eq!(felder[5].name, SCHREIBEN);
        assert_eq!(felder[5].standard, Some("aus"));
        assert_eq!(felder[0].name, "url");
        assert_eq!(felder[0].art, FeldArt::Url);
        assert!(felder[0].pflicht);
        // Benutzer und Passwort sind nur beim Weg „Benutzer und Passwort“
        // nötig: der Client kennt keine bedingten Pflichtfelder.
        assert_eq!(felder[1].name, "user");
        assert_eq!(felder[1].art, FeldArt::Text);
        assert!(!felder[1].pflicht);
        assert_eq!(felder[2].name, "password");
        assert_eq!(felder[2].art, FeldArt::Passwort);
        assert!(!felder[2].pflicht);
        assert_eq!(felder[3].name, ANMELDEWEG);
        assert_eq!(
            felder[3].art,
            FeldArt::Auswahl(vec![
                (
                    WEG_PASSWORT.to_string(),
                    "Benutzer und Passwort".to_string()
                ),
                (
                    WEG_BROWSER.to_string(),
                    "Im Browser (z. B. mit Microsoft)".to_string()
                ),
            ])
        );
        assert!(!felder[3].pflicht);
        assert_eq!(felder[3].standard, Some(WEG_PASSWORT));
        // Die Hilfe erklärt beide Wege und nennt keine Firma.
        assert!(felder[3].hilfe.contains("Microsoft"), "{}", felder[3].hilfe);
    }

    /// Was der Client an bedingten Pflichtfeldern kann: **nichts**. `pflicht`
    /// ist ein einfaches Ja/Nein, eine Bedingung („nur bei Anmeldeweg X“) gibt
    /// es nicht. Darum sind Benutzer und Passwort optional und das Werkzeug
    /// prüft selbst.
    #[test]
    fn benutzer_und_passwort_sind_nur_beim_passwort_weg_pflicht() {
        let ohne_beides = |weg: &str| {
            let mut profil = Profil::leer();
            profil.werte.insert(
                ADRESSE.to_string(),
                "https://zep.example.test/firma/next/mcp".to_string(),
            );
            profil.werte.insert(ANMELDEWEG.to_string(), weg.to_string());
            profil
        };

        // Browser: beides fehlt und darf fehlen.
        let konfig =
            ZepKonfig::aus_profil(&ohne_beides(WEG_BROWSER)).expect("Browser-Weg ohne Werte");
        assert_eq!(konfig.anmeldeweg, Anmeldeweg::Browser);
        assert!(konfig.benutzer.is_empty());
        assert!(konfig.passwort.is_empty());

        // Passwort: der Fehler nennt das Feld, aber keinen Wert.
        let fehler = ZepKonfig::aus_profil(&ohne_beides(WEG_PASSWORT))
            .unwrap_err()
            .to_string();
        assert!(fehler.contains("Benutzername"), "{fehler}");

        let mut mit_benutzer = ohne_beides(WEG_PASSWORT);
        mit_benutzer
            .werte
            .insert(BENUTZER.to_string(), "ada".to_string());
        let fehler = ZepKonfig::aus_profil(&mit_benutzer)
            .unwrap_err()
            .to_string();
        assert!(fehler.contains("Passwort"), "{fehler}");

        // Ein unbekannter Wert bleibt der Standardweg.
        let fehler = ZepKonfig::aus_profil(&ohne_beides("quatsch"))
            .unwrap_err()
            .to_string();
        assert!(fehler.contains("Benutzername"), "{fehler}");
        assert_eq!(Anmeldeweg::aus_wert(None), Anmeldeweg::Passwort);
        assert_eq!(Anmeldeweg::aus_wert(Some(" BROWSER ")), Anmeldeweg::Browser);
        assert_eq!(Anmeldeweg::Browser.wert(), "browser");
        assert!(Anmeldeweg::Browser.ist_browser());
        assert!(!Anmeldeweg::Passwort.ist_browser());
    }

    /// Der Eintrag trägt den Anmeldevertrag (Knopf im quiver-Fenster).
    #[test]
    fn der_eintrag_nennt_die_drei_anmeldebefehle() {
        let json = eintrag(Some("quiver-zep"));
        assert_eq!(json["id"], "zep");
        assert_eq!(json["laufzeit"]["befehl"], "quiver-zep");
        assert_eq!(
            json["anmeldung"],
            serde_json::json!({
                "anmelden": ["anmelden"],
                "status": ["status"],
                "abmelden": ["abmelden"],
            })
        );
        let felder = json["felder"].as_array().unwrap();
        let namen: Vec<&str> = felder
            .iter()
            .map(|feld| feld["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            namen,
            vec![
                "url",
                "benutzer",
                "passwort",
                ANMELDEWEG,
                "unverschluesselt_erlauben",
                "schreiben"
            ]
        );
        assert_eq!(
            json["laufzeit"]["umgebung"]["ZEP_LOGIN_METHOD"],
            "${login_method}"
        );
        assert!(json.get("einrichtung").is_none(), "{json}");
    }

    #[test]
    fn nur_die_feste_liste_gilt_als_lesend() {
        assert!(ist_lesend("get_project_info"));
        assert!(ist_lesend("get_attendances"));
        for schreibend in [
            "bulk_attendance",
            "create_attendance",
            "delete_attendance",
            "duplicate_attendance_day",
            "execute_tools",
            "fill_attendance_gaps",
            "insert_pause",
            "move_attendance",
            "submit_for_approval",
            "update_attendance",
            "upsert_meals",
            "zep_cancel_action",
            "zep_confirm_action",
        ] {
            assert!(!ist_lesend(schreibend), "{schreibend}");
        }
        assert!(!ist_lesend("zep_umschalten"));
        assert!(!ist_lesend("gibtsnicht"));
    }

    #[test]
    fn die_konfiguration_kommt_aus_dem_profil() {
        let konfig = ZepKonfig::aus_profil(&profil()).unwrap();
        assert_eq!(konfig.url, "https://www.zep-online.de/firma/next/mcp");
        assert_eq!(konfig.benutzer, "ada");
        assert_eq!(konfig.passwort, "streng-geheim-4711");
    }

    #[test]
    fn eine_http_adresse_ohne_schalter_wird_abgelehnt() {
        let mut mit_http = profil();
        mit_http.werte.insert(
            ADRESSE.to_string(),
            "http://zep.example.test/next/mcp".to_string(),
        );
        let fehler = ZepKonfig::aus_profil(&mit_http).unwrap_err().to_string();
        assert!(fehler.contains("Unverschlüsselt erlauben"), "{fehler}");
        assert!(!fehler.contains("streng-geheim-4711"));

        // Auf dem Loopback ist http ohne Schalter erlaubt (Attrappe).
        mit_http.werte.insert(
            ADRESSE.to_string(),
            "http://127.0.0.1:8080/next/mcp".to_string(),
        );
        assert!(ZepKonfig::aus_profil(&mit_http).is_ok());

        // Mit Schalter auch ein anderer Host.
        mit_http.werte.insert(
            ADRESSE.to_string(),
            "http://zep.example.test/next/mcp".to_string(),
        );
        mit_http
            .werte
            .insert(UNVERSCHLUESSELT.to_string(), "an".to_string());
        assert!(ZepKonfig::aus_profil(&mit_http).is_ok());
    }

    #[test]
    fn ein_fehlendes_feld_wird_ohne_wert_gemeldet() {
        let mut ohne_url = profil();
        ohne_url.werte.remove(ADRESSE);
        let fehler = ZepKonfig::aus_profil(&ohne_url).unwrap_err().to_string();
        assert!(fehler.contains("MCP-Adresse"), "{fehler}");

        let mut ohne_passwort = profil();
        ohne_passwort.geheim.remove(PASSWORT);
        let fehler = ZepKonfig::aus_profil(&ohne_passwort)
            .unwrap_err()
            .to_string();
        assert!(fehler.contains("Passwort"), "{fehler}");
        assert!(!fehler.contains("streng-geheim-4711"));
    }

    #[test]
    fn debug_zeigt_das_passwort_nicht() {
        let text = format!("{:?}", ZepKonfig::aus_profil(&profil()).unwrap());
        assert!(text.contains("ada"));
        assert!(!text.contains("streng-geheim-4711"));
    }

    #[test]
    fn sperre_und_letzte_seite_ziehen_in_den_quiver_ordner() {
        let wurzel = tempfile::tempdir().unwrap();
        let alt = wurzel.path().join("alt");
        let neu = wurzel.path().join("neu");
        std::fs::create_dir_all(&alt).unwrap();
        // Eine Installation aus 0.4.0: deutsche Namen am alten Ort.
        std::fs::write(alt.join(crate::sperre::DATEI_ALT), b"{\"grund\":\"x\"}").unwrap();
        std::fs::write(alt.join(LETZTE_SEITE_ALT), b"seite").unwrap();
        zustand_umziehen(&alt, &neu);
        assert_eq!(
            std::fs::read(neu.join(crate::sperre::DATEI)).unwrap(),
            b"{\"grund\":\"x\"}"
        );
        assert_eq!(std::fs::read(neu.join(LETZTE_SEITE)).unwrap(), b"seite");
        assert!(!alt.exists(), "der leere alte Ordner ist weg");

        // Was am neuen Ort schon liegt, gewinnt; der alte bleibt liegen.
        std::fs::create_dir_all(&alt).unwrap();
        std::fs::write(alt.join(LETZTE_SEITE_ALT), b"alt").unwrap();
        zustand_umziehen(&alt, &neu);
        assert_eq!(std::fs::read(neu.join(LETZTE_SEITE)).unwrap(), b"seite");
        let beiseite: Vec<_> = std::fs::read_dir(&alt)
            .unwrap()
            .flatten()
            .map(|eintrag| eintrag.file_name().to_string_lossy().to_string())
            .collect();
        assert_eq!(beiseite.len(), 1, "{beiseite:?}");
        assert!(
            beiseite[0].starts_with("letzte-seite.txt.old-"),
            "{beiseite:?}"
        );
    }

    /// Auch ein schon umgestellter Ordner (englische Namen) zieht um.
    #[test]
    fn auch_englische_namen_ziehen_um() {
        let wurzel = tempfile::tempdir().unwrap();
        let alt = wurzel.path().join("alt");
        let neu = wurzel.path().join("neu");
        std::fs::create_dir_all(&alt).unwrap();
        std::fs::write(alt.join(crate::sperre::DATEI), b"{\"grund\":\"x\"}").unwrap();
        std::fs::write(alt.join(LETZTE_SEITE), b"seite").unwrap();
        zustand_umziehen(&alt, &neu);
        assert!(neu.join(crate::sperre::DATEI).is_file());
        assert!(neu.join(LETZTE_SEITE).is_file());
    }

    /// Ein Ordner mit deutschen Namen wird an Ort und Stelle umbenannt.
    #[test]
    fn deutsche_namen_werden_im_ordner_umbenannt() {
        let ordner = tempfile::tempdir().unwrap();
        std::fs::write(ordner.path().join(crate::sperre::DATEI_ALT), b"{}").unwrap();
        std::fs::write(ordner.path().join(LETZTE_SEITE_ALT), b"seite").unwrap();
        namen_umbenennen(ordner.path());
        assert!(ordner.path().join(crate::sperre::DATEI).is_file());
        assert!(ordner.path().join(LETZTE_SEITE).is_file());
        assert!(!ordner.path().join(crate::sperre::DATEI_ALT).exists());
        assert!(!ordner.path().join(LETZTE_SEITE_ALT).exists());
    }

    #[test]
    fn der_zustandsordner_ist_ein_pfad_mit_namen() {
        let ordner = zustandsordner();
        assert!(
            ordner
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("quiver-zep")),
            "{ordner:?}"
        );
    }

    /// Wächter: im Test liegt der Zustandsordner nie unter `HOME`. Sonst
    /// schriebe ein Unit-Test in die echte Sperrdatei des Users und die
    /// automatische Anmeldung wäre danach gesperrt (Aufgabe 11).
    #[test]
    fn der_zustandsordner_liegt_im_test_nicht_unter_home() {
        let ordner = zustandsordner();
        for name in ["HOME", "USERPROFILE"] {
            let Some(heim) = std::env::var_os(name).filter(|wert| !wert.is_empty()) else {
                continue;
            };
            let heim = PathBuf::from(heim);
            assert!(
                !ordner.starts_with(&heim),
                "{ordner:?} liegt unter {name}={heim:?}"
            );
        }
        assert!(ordner.starts_with(std::env::temp_dir()), "{ordner:?}");
    }
}
