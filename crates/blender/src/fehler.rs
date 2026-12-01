// SPDX-License-Identifier: GPL-3.0-or-later
//
// Portierung von Blender Lab `blender_mcp` (Blender Authors), GPL-3.0-or-later.

//! Die Fehler des Add-on-Protokolls und des Hintergrund-Starts.
//!
//! Die Texte sind die der Vorlage (`tools_helpers/connection.py` und
//! `tools_helpers/blender_cli.py`) und bleiben **englisch**: ein Agent, der
//! vorher mit dem Original gearbeitet hat, liest dieselbe Meldung. Neu ist nur,
//! was die Vorlage nicht hatte – eine Größengrenze für die Antwort und der
//! Hinweis auf die Add-on-Seite.

/// Adresse des Add-ons für eine Meldung.
fn ziel(host: &str, port: u16) -> String {
    format!("{host}:{port}")
}

/// Was beim Sprechen mit dem Add-on schiefgehen kann.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AddonFehler {
    /// Es lauscht niemand – Blender läuft nicht oder das Add-on ist aus.
    #[error(
        "Cannot connect to Blender at {ziel}. Ensure Blender is running with the MCP add-on \
         enabled and the server started (https://www.blender.org/lab/mcp-server/)."
    )]
    NichtErreichbar { ziel: String },

    /// Das Add-on hat nicht rechtzeitig geantwortet.
    #[error("Blender connection timed out at {ziel}")]
    Zeitlimit { ziel: String },

    /// Ein anderer Fehler am Socket.
    #[error("Socket error communicating with Blender at {ziel}: {text}")]
    Socket { ziel: String, text: String },

    /// Verbindung stand, aber niemand hat etwas geschickt.
    #[error("Empty response from Blender")]
    Leer,

    /// Die Antwort war kein JSON bis zum Null-Byte.
    #[error("Invalid response from Blender at {ziel}: {text}")]
    Kaputt { ziel: String, text: String },

    /// Die Antwort war größer als die Grenze.
    #[error("Response from Blender exceeds the {max} byte limit")]
    ZuGross { max: usize },

    /// Die Antwort hatte nicht die Form, die das Protokoll verlangt.
    #[error("Unexpected response from Blender: {text}")]
    Form { text: String },
}

impl AddonFehler {
    pub fn nicht_erreichbar(host: &str, port: u16) -> Self {
        AddonFehler::NichtErreichbar {
            ziel: ziel(host, port),
        }
    }

    pub fn zeitlimit(host: &str, port: u16) -> Self {
        AddonFehler::Zeitlimit {
            ziel: ziel(host, port),
        }
    }

    pub fn socket(host: &str, port: u16, text: impl Into<String>) -> Self {
        AddonFehler::Socket {
            ziel: ziel(host, port),
            text: text.into(),
        }
    }

    pub fn kaputt(host: &str, port: u16, text: impl Into<String>) -> Self {
        AddonFehler::Kaputt {
            ziel: ziel(host, port),
            text: text.into(),
        }
    }
}

/// Was beim Aufruf von `blender --background` schiefgehen kann.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum CliFehler {
    /// Das Programm wurde nicht rechtzeitig fertig.
    #[error("Blender CLI timed out after {sekunden:.0}s")]
    Zeitlimit { sekunden: f64 },

    /// Das Programm gibt es nicht.
    #[error(
        "Blender executable not found at '{pfad}'. Looked at the `path` field (BLENDER_PATH), the \
         running Blender, the PATH and the usual install locations – set the `path` field to the \
         Blender program (https://www.blender.org/lab/mcp-server/)."
    )]
    NichtGefunden { pfad: String },

    /// Das Skript in Blender hat einen Fehler gemeldet.
    #[error("Blender error: {text}")]
    Blender { text: String },

    /// Im Ausgang stand keine Antwort.
    #[error("No result marker in Blender output.\nstdout: {stdout}\nstderr: {stderr}")]
    OhneAntwort { stdout: String, stderr: String },

    /// Die Antwort war kein Objekt.
    #[error("Expected dict from Blender CLI, got {text}")]
    KeinObjekt { text: String },
}

/// Alles, was ein Werkzeug schiefgehen lassen kann.
///
/// Der Text geht als MCP-Fehler an den Agenten; er enthält nie Code, Antwort
/// oder Zugangsdaten, sondern nur, was zum Weiterkommen nötig ist.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum Fehler {
    #[error(transparent)]
    Addon(#[from] AddonFehler),
    #[error(transparent)]
    Cli(#[from] CliFehler),
    #[error(transparent)]
    Form(#[from] FormFehler),
    /// Blender hat die Ausführung abgelehnt; der Text kommt aus dem Add-on.
    #[error("{0}")]
    Blender(String),
    /// Eine Meldung dieses Programms (etwa eine falsche Grenze).
    #[error("{0}")]
    Meldung(String),
}

/// Das Protokoll selbst hat eine falsche Form geliefert.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FormFehler {
    #[error("Missing field `{0}` in the response from Blender")]
    Feld(&'static str),

    #[error("The `result` value is not an object: {0}")]
    KeinObjekt(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn die_meldungen_nennen_adresse_und_weg_zur_hilfe() {
        let text = AddonFehler::nicht_erreichbar("localhost", 9876).to_string();
        assert!(text.contains("localhost:9876"), "{text}");
        assert!(text.contains("blender.org/lab/mcp-server"), "{text}");

        let text = AddonFehler::zeitlimit("127.0.0.1", 1).to_string();
        assert_eq!(text, "Blender connection timed out at 127.0.0.1:1");

        let text = AddonFehler::Leer.to_string();
        assert_eq!(text, "Empty response from Blender");

        let text = CliFehler::NichtGefunden {
            pfad: "/gibt/es/nicht".into(),
        }
        .to_string();
        assert!(text.contains("/gibt/es/nicht"), "{text}");
        assert!(text.contains("BLENDER_PATH"), "{text}");
        // Die Meldung nennt dieselben Wege wie `blender_status`.
        assert!(text.contains(crate::finden::WEGE), "{text}");
    }

    #[test]
    fn keine_meldung_traegt_inhalt_aus_dem_python_code() {
        // Ein Fehler im Skript wird gemeldet, aber nie mit dem Code davor.
        let text = CliFehler::Blender {
            text: "NameError: name 'x' is not defined".into(),
        }
        .to_string();
        assert_eq!(text, "Blender error: NameError: name 'x' is not defined");
    }
}
