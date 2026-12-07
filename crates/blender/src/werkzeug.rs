// SPDX-License-Identifier: GPL-3.0-or-later
//
// Portierung von Blender Lab `blender_mcp` (Blender Authors), GPL-3.0-or-later.

//! Das Werkzeug „Blender“ (Aufgabe 19, [ADR 0015](../../docs/adr/0015-blender.md)).
//!
//! Vier Felder, kein Geheimnis, keine Anmeldung: die Adresse des Add-ons, der
//! Pfad zum Blender-Programm und der Schalter für Python-Code. Die Namen der
//! Umgebungsvariablen sind die des Originals (`BLENDER_MCP_HOST`,
//! `BLENDER_MCP_PORT`, `BLENDER_PATH`, `BLENDER_EXECUTE_CODE`) – ein Agent und
//! eine Installation, die vorher mit `blender-mcp` liefen, finden dieselbe
//! Umgebung vor.
//!
//! **Das Add-on bringt der User mit.** Der offizielle Server ist eine Ableitung
//! von GPL-Code; wir liefern keine eigene Fassung aus, sondern nur dieses
//! Programm. Blender ab 5.1 mit dem Add-on „MCP“ von
//! <https://www.blender.org/lab/mcp-server/> ist die Voraussetzung, und jede
//! Meldung nennt diesen Weg.
//!
//! **Das Add-on hat keine Anmeldung.** Wer den Port erreicht, führt Code in
//! Blender aus. Darum verbindet dieses Werkzeug nur auf den eingestellten Host,
//! und `blender_status` warnt, sobald der nicht der eigene Rechner ist.

use quiver_tools_kern::{Bericht, Feld, FeldArt, Profil, Werkzeug};

use crate::addon::{self, Ziel};

/// Kurzname: Teil der Werkzeugnamen (`blender_status`) und des Programms.
pub const NAME: &str = "blender";
/// Anzeigename im quiver-Fenster und in MCP.
pub const TITEL: &str = "Blender";
/// Feld: Adresse des Add-ons (`BLENDER_MCP_HOST`).
pub const HOST: &str = "mcp_host";
/// Feld: Port des Add-ons (`BLENDER_MCP_PORT`).
pub const PORT: &str = "mcp_port";
/// Feld: Pfad zum Blender-Programm (`BLENDER_PATH`).
pub const PFAD: &str = "path";
/// Feld: Schalter für `execute_blender_code` (`BLENDER_EXECUTE_CODE`).
pub const AUSFUEHREN: &str = "execute_code";
/// Die Seite mit Add-on und Anleitung.
pub const ADDON_SEITE: &str = "https://www.blender.org/lab/mcp-server/";

/// Der Wert eines Feldes aus einem Profil (leer, wenn nicht gesetzt).
fn wert<'a>(profil: &'a Profil, name: &str) -> Option<&'a str> {
    profil
        .werte
        .get(name)
        .map(|wert| wert.trim())
        .filter(|wert| !wert.is_empty())
}

/// Ist der Python-Schalter an? Ohne Wert gilt der Standard: **an**.
///
/// Ein ausdrückliches Ausschalten ist alles, was zählt: `aus`, `nein`,
/// `false`, `0`, `off`, `no`. Alles andere – auch ein Tippfehler – lässt den
/// Schalter an, weil `execute_blender_code` im Original immer da war.
pub fn ausfuehren_erlaubt(profil: &Profil) -> bool {
    !matches!(
        wert(profil, AUSFUEHREN)
            .map(str::to_ascii_lowercase)
            .as_deref(),
        Some("aus" | "nein" | "false" | "0" | "off" | "no")
    )
}

/// Der Pfad zum Blender-Programm aus dem Profil.
pub fn blender_pfad(profil: &Profil) -> Option<&str> {
    wert(profil, PFAD)
}

/// Der Satz, der bei einem fremden Host in `blender_status` steht.
pub fn warnung_fremder_host(ziel: &Ziel) -> Option<String> {
    if ziel.ist_loopback() {
        return None;
    }
    Some(format!(
        "Warning: the add-on at {} is not on this machine and it has no sign-in – anyone who \
         reaches that port can run Python in Blender. Only use a host you trust.",
        ziel.als_text()
    ))
}

/// Das Blender-Werkzeug.
#[derive(Debug, Clone, Copy, Default)]
pub struct Blender;

impl Werkzeug for Blender {
    fn name(&self) -> &'static str {
        NAME
    }

    fn titel(&self) -> &'static str {
        TITEL
    }

    fn beschreibung(&self) -> &'static str {
        "Blender über das offizielle MCP-Add-on („MCP“, Blender ab 5.1): Szene und Objekte \
         lesen, Screenshots holen, Arbeitsbereiche wechseln, rendern und Python-Code ausführen. \
         Dazu die mitgelieferte Blender-Python-API und das Handbuch durchsuchen. Keine \
         Anmeldung; das Add-on läuft auf dem eigenen Rechner."
    }

    fn felder(&self) -> Vec<Feld> {
        vec![
            Feld {
                name: HOST,
                titel: "Host",
                art: FeldArt::Text,
                pflicht: false,
                standard: Some(addon::STANDARD_HOST),
                hilfe: "Adresse, unter der das Blender-Add-on lauscht. Standard: localhost. Steht \
                        hier ein anderer Rechner, warnt blender_status: das Add-on hat keine \
                        Anmeldung.",
                link: None,
            },
            Feld {
                name: PORT,
                titel: "Port",
                art: FeldArt::Zahl,
                pflicht: false,
                standard: Some("9876"),
                hilfe:
                    "Port des Add-ons. Muss zu den Einstellungen des Add-ons in Blender passen; \
                        Standard: 9876.",
                link: None,
            },
            Feld {
                name: PFAD,
                titel: "Blender-Programm",
                art: FeldArt::Text,
                pflicht: false,
                standard: None,
                hilfe: "Nur für die _for_cli-Werkzeuge: Pfad zum Blender-Programm. Ohne Angabe wird \
                        gesucht: beim laufenden Blender, im Suchpfad und an den üblichen Orten \
                        (Installer, Microsoft Store, Steam, Homebrew, Flatpak, Snap). Eine portable \
                        Installation trägt hier ihren Pfad ein.",
                link: None,
            },
            Feld {
                name: AUSFUEHREN,
                titel: "Python-Code ausführen",
                art: FeldArt::Schalter,
                pflicht: false,
                standard: Some("an"),
                hilfe:
                    "Erlaubt execute_blender_code und execute_blender_code_for_cli: damit läuft \
                        beliebiger Python-Code in Blender, mit allen Rechten des angemeldeten \
                        Benutzers. Ist der Schalter aus, fehlen beide Werkzeuge in der Liste. \
                        Lesen, Screenshots und Rendern gehen weiter.",
                link: Some((
                    "Add-on und Anleitung",
                    "https://www.blender.org/lab/mcp-server/",
                )),
            },
        ]
    }

    /// `quiver-blender testen`: das Add-on ansprechen und Blender nennen.
    /// `quiver-blender testen`: das Add-on im laufenden Blender fragen.
    ///
    /// Die erste Zeile ist die Zusammenfassung für das quiver-Fenster, z. B.
    /// `OK · Blender 5.1.0 · localhost:9876 · 40 ms`; alles Weitere folgt
    /// darunter.
    async fn testen(&self, profil: &Profil) -> anyhow::Result<String> {
        let ziel = Ziel::aus_profil(profil);
        let abfrage = "import bpy\n\
                       result = {\"version\": bpy.app.version_string, \"filepath\": bpy.data.filepath, \
                       \"is_dirty\": bpy.data.is_dirty}\n";
        let antwort = tokio::task::spawn_blocking({
            let ziel = ziel.clone();
            move || addon::senden_mit(&ziel, abfrage, true, addon::KURZE_FRIST)
        })
        .await
        .map_err(|fehler| anyhow::anyhow!("{fehler}"))??;
        antwort
            .pruefe_ok()
            .map_err(|fehler| anyhow::anyhow!("{fehler}"))?;
        let ergebnis = antwort
            .ergebnis()
            .map_err(|fehler| anyhow::anyhow!("{fehler}"))?;

        let version = ergebnis
            .get("version")
            .and_then(|wert| wert.as_str())
            .unwrap_or("unknown");
        let datei = ergebnis
            .get("filepath")
            .and_then(|wert| wert.as_str())
            .filter(|wert| !wert.is_empty());
        let schmutzig = ergebnis
            .get("is_dirty")
            .and_then(|wert| wert.as_bool())
            .unwrap_or(false);

        let mut bericht = Bericht::neu();
        bericht.ok(format!("Blender {version}"), ziel.als_text());
        let mut text = bericht.text();
        match datei {
            Some(datei) => text.push_str(&format!("\n- geöffnet: {datei}")),
            None => text.push_str("\n- keine Datei geöffnet"),
        }
        if schmutzig {
            text.push_str(" (mit ungesicherten Änderungen)");
        }
        text.push_str(&format!(
            "\n- Python-Code ist {}.",
            if ausfuehren_erlaubt(profil) {
                "erlaubt"
            } else {
                "aus"
            }
        ));
        if let Some(warnung) = warnung_fremder_host(&ziel) {
            text.push_str(&format!("\n- {warnung}"));
        }
        Ok(text)
    }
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

    #[test]
    fn das_werkzeug_hat_vier_felder_und_kein_geheimnis() {
        let felder = Blender.felder();
        assert_eq!(Blender.name(), "blender");
        assert_eq!(Blender.titel(), "Blender");
        assert_eq!(
            felder.iter().map(|feld| feld.name).collect::<Vec<_>>(),
            vec!["mcp_host", "mcp_port", "path", "execute_code"]
        );
        assert!(felder.iter().all(|feld| !feld.pflicht));
        assert_eq!(felder[1].art, FeldArt::Zahl);
        assert_eq!(felder[3].art, FeldArt::Schalter);
        assert_eq!(felder[3].standard, Some("an"));
        // Kein Passwortfeld: das Add-on kennt keine Anmeldung.
        assert!(felder
            .iter()
            .all(|feld| !matches!(feld.art, FeldArt::Passwort)));
        assert!(felder.iter().all(|feld| !feld.hilfe.is_empty()));
        assert_eq!(felder[3].link.map(|(_, url)| url), Some(ADDON_SEITE));
    }

    /// Die Namen der Umgebungsvariablen sind die des Originals.
    #[test]
    fn die_umgebungsnamen_sind_die_des_originals() {
        let zugang = quiver_tools_kern::Zugang::mit_umgebung(&Blender, |name| match name {
            "BLENDER_MCP_HOST" => Some("localhost".to_string()),
            "BLENDER_MCP_PORT" => Some("9876".to_string()),
            "BLENDER_PATH" => Some("/opt/blender".to_string()),
            "BLENDER_EXECUTE_CODE" => Some("aus".to_string()),
            _ => None,
        });
        let profil = zugang.profil().unwrap();
        assert_eq!(Ziel::aus_profil(&profil).als_text(), "localhost:9876");
        assert_eq!(blender_pfad(&profil), Some("/opt/blender"));
        assert!(!ausfuehren_erlaubt(&profil));
    }

    #[test]
    fn der_schalter_ist_ohne_wert_an() {
        assert!(ausfuehren_erlaubt(&profil(&[])));
        assert!(ausfuehren_erlaubt(&profil(&[("execute_code", "an")])));
        assert!(ausfuehren_erlaubt(&profil(&[("execute_code", "true")])));
        assert!(!ausfuehren_erlaubt(&profil(&[("execute_code", "aus")])));
        assert!(!ausfuehren_erlaubt(&profil(&[("execute_code", " AUS ")])));
        assert!(!ausfuehren_erlaubt(&profil(&[("execute_code", "false")])));
        assert!(!ausfuehren_erlaubt(&profil(&[("execute_code", "0")])));
        assert!(!ausfuehren_erlaubt(&profil(&[("execute_code", "off")])));
    }

    #[test]
    fn der_pfad_kommt_aus_dem_profil() {
        assert_eq!(blender_pfad(&profil(&[])), None);
        assert_eq!(blender_pfad(&profil(&[("path", "  ")])), None);
        assert_eq!(
            blender_pfad(&profil(&[("path", "/opt/blender")])),
            Some("/opt/blender")
        );
    }

    #[test]
    fn nur_ein_fremder_host_wird_gewarnt() {
        assert_eq!(warnung_fremder_host(&Ziel::default()), None);
        let weit = Ziel {
            host: "10.0.0.9".into(),
            port: 9876,
        };
        let warnung = warnung_fremder_host(&weit).expect("Warnung");
        assert!(warnung.contains("10.0.0.9:9876"), "{warnung}");
        assert!(warnung.contains("no sign-in"), "{warnung}");
    }
}
