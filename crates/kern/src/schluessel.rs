// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Der Schlüssel vom Client (Vertrag „Schlüssel vom Client“ v1).
//!
//! Startet quiver ein verteiltes Tool, so setzt es zwei Variablen und schreibt
//! **als Allererstes** eine Zeile auf stdin:
//!
//! ```text
//! QUIVER_TOOL_DATA=<absoluter Ordner>   Datenordner nur dieses Eintrags
//! QUIVER_KEY=stdin                      die Zeile kommt auf stdin
//! <64 Zeichen Kleinbuchstaben-Hex>\n           der Schlüssel (32 Byte)
//! ```
//!
//! Danach folgt der MCP-Strom. Der Schlüssel selbst liegt nie in einer Datei,
//! nie in einer Umgebungsvariablen, nie in einem Log: der Client holt den
//! Hauptschlüssel aus dem Schlüsselspeicher des Systems und leitet daraus je
//! Eintrag einen eigenen Schlüssel ab. Die Tools bekommen nur das Ergebnis.
//!
//! Gelesen wird über [`std::io::stdin`] – **denselben** gepufferten Eingang,
//! aus dem danach rmcp liest. So geht kein Byte des MCP-Stroms verloren.
//!
//! Ist [`SCHLUESSEL`] nicht gesetzt (Tool allein gestartet, Entwicklung), gilt
//! das bisherige Verhalten; die Funktionen hier liefern dann [`Vertrag::NichtGesetzt`].

use std::io::{BufRead, ErrorKind};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;

use zeroize::{Zeroize, Zeroizing};

/// Umgebungsvariable, die den Weg des Schlüssels nennt (nur `stdin`).
pub const SCHLUESSEL: &str = "QUIVER_KEY";
/// Umgebungsvariable mit dem Datenordner dieses Eintrags.
pub const DATEN: &str = "QUIVER_TOOL_DATA";
/// Der einzige erlaubte Wert von [`SCHLUESSEL`].
pub const STDIN: &str = "stdin";
/// So lang darf die Zeile mit dem Schlüssel höchstens sein.
pub const MAX_BYTES: usize = 128;
/// So lange wird auf die Zeile mit dem Schlüssel gewartet.
pub const GEDULD: Duration = Duration::from_secs(10);

/// Ein Schlüssel von 32 Byte, wie ihn der Client übergibt.
///
/// Der Inhalt wird beim Ablegen überschrieben und beim Verwerfen genullt
/// (zeroize); `Debug` zeigt ihn nie.
#[derive(Clone, PartialEq, Eq)]
pub struct Schluessel {
    bytes: [u8; 32],
}

impl Schluessel {
    /// Ein Schlüssel aus seinen 32 Byte (Tests, Sonderfälle).
    pub fn aus_bytes(bytes: [u8; 32]) -> Self {
        Self { bytes }
    }

    /// Ein Schlüssel aus 64 Kleinbuchstaben-Hex-Zeichen.
    pub fn aus_hex(text: &str) -> Result<Self, Fehler> {
        let roh = Zeroizing::new(text.trim().as_bytes().to_vec());
        Self::aus_hex_bytes(&roh)
    }

    /// Die 32 Byte – nie ausgeben, nur zum Ver- und Entschlüsseln benutzen.
    pub fn bytes(&self) -> &[u8; 32] {
        &self.bytes
    }

    fn aus_hex_bytes(zeile: &[u8]) -> Result<Self, Fehler> {
        if zeile.len() != 64 {
            return Err(Fehler::KeinHex);
        }
        let mut bytes = [0u8; 32];
        let (paare, rest) = zeile.as_chunks::<2>();
        if !rest.is_empty() {
            return Err(Fehler::KeinHex);
        }
        for (stelle, paar) in paare.iter().enumerate() {
            let hoch = hexwert(paar[0]).ok_or(Fehler::KeinHex)?;
            let tief = hexwert(paar[1]).ok_or(Fehler::KeinHex)?;
            bytes[stelle] = (hoch << 4) | tief;
        }
        Ok(Self { bytes })
    }
}

/// Nie ein Inhalt, nur die Tatsache, dass es einen Schlüssel gibt.
impl std::fmt::Debug for Schluessel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Schluessel(<verdeckt>)")
    }
}

impl Drop for Schluessel {
    fn drop(&mut self) {
        self.bytes.zeroize();
    }
}

fn hexwert(zeichen: u8) -> Option<u8> {
    match zeichen {
        b'0'..=b'9' => Some(zeichen - b'0'),
        b'a'..=b'f' => Some(zeichen - b'a' + 10),
        // Großbuchstaben sind laut Vertrag nicht erlaubt.
        _ => None,
    }
}

/// Was beim Lesen des Schlüssels oder beim Datenordner schiefgeht.
///
/// Kein Text enthält je einen Teil des Schlüssels.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Fehler {
    #[error("QUIVER_KEY ist gesetzt, nennt aber nicht „stdin“.")]
    UnbekannteQuelle,
    #[error("Auf der Standardeingabe fehlt die Zeile mit dem Schlüssel.")]
    Fehlt,
    #[error("Die Zeile mit dem Schlüssel endet nicht mit einem Zeilenumbruch.")]
    OhneZeilenende,
    #[error("Die Zeile mit dem Schlüssel ist länger als 128 Byte.")]
    ZuLang,
    #[error("Die Zeile mit dem Schlüssel ist keine Folge aus 64 Kleinbuchstaben-Hex-Zeichen.")]
    KeinHex,
    #[error("Der Schlüssel kam nicht innerhalb von 10 Sekunden.")]
    Zeitlimit,
    #[error("Die Standardeingabe ließ sich nicht lesen: {0}")]
    Lesen(String),
    #[error("QUIVER_TOOL_DATA fehlt – der Client nennt den Datenordner des Eintrags.")]
    DatenFehlt,
    #[error("QUIVER_TOOL_DATA ist kein absoluter Pfad: {0}")]
    DatenRelativ(String),
}

impl Fehler {
    /// Ein Satz für den Start: was der User tun kann.
    pub fn start_text(&self) -> String {
        format!(
            "{self} Bitte das Werkzeug über das quiver-Fenster starten – dort wird der \
             Schlüssel übergeben."
        )
    }
}

/// Was der Client mitgibt.
#[derive(Debug)]
pub enum Vertrag {
    /// `QUIVER_KEY` fehlt: das Tool läuft allein (Entwicklung) wie bisher.
    NichtGesetzt,
    /// Schlüssel und Datenordner des Eintrags.
    Gesetzt {
        schluessel: Schluessel,
        daten: PathBuf,
    },
    /// Der Client hat den Vertrag angekündigt, aber Schlüssel oder Ordner sind
    /// nicht nutzbar. Das Tool beendet sich dann mit einer Meldung.
    Ungueltig {
        daten: Option<PathBuf>,
        grund: Fehler,
    },
}

/// Liest genau eine Zeile und macht daraus den Schlüssel.
///
/// Die Quelle ist für Tests ein beliebiger [`BufRead`]; im Betrieb ist es die
/// Standardeingabe. Gelesen wird ausschließlich bis zum Zeilenende, damit der
/// Rest des Stroms (der MCP-Verkehr) unberührt bleibt.
pub fn lies_schluessel(quelle: &mut impl BufRead) -> Result<Schluessel, Fehler> {
    let mut zeile: Zeroizing<Vec<u8>> = Zeroizing::new(Vec::with_capacity(65));
    let mut byte = [0u8; 1];
    loop {
        match quelle.read(&mut byte) {
            Ok(0) => {
                return Err(if zeile.is_empty() {
                    Fehler::Fehlt
                } else {
                    Fehler::OhneZeilenende
                })
            }
            Ok(_) => {}
            Err(fehler) if fehler.kind() == ErrorKind::Interrupted => continue,
            Err(fehler) => return Err(Fehler::Lesen(fehler.to_string())),
        }
        if byte[0] == b'\n' {
            break;
        }
        // Die Zeile selbst darf höchstens [`MAX_BYTES`] Byte haben.
        if zeile.len() >= MAX_BYTES {
            return Err(Fehler::ZuLang);
        }
        zeile.push(byte[0]);
    }
    Schluessel::aus_hex_bytes(&zeile)
}

/// Der Schlüssel vom Client – höchstens einmal je Prozess gelesen.
///
/// `None` heißt: [`SCHLUESSEL`] ist nicht gesetzt (das Tool läuft allein).
pub fn schluessel_vom_client() -> Option<Result<Schluessel, Fehler>> {
    einmal_gelesen()
        .as_ref()
        .map(|ergebnis| ergebnis.clone().map_err(|fehler| fehler.clone()))
}

/// Der Datenordner dieses Eintrags, falls der Client einen nennt.
pub fn werkzeug_daten() -> Option<PathBuf> {
    daten_aus(|name| std::env::var_os(name)).and_then(Result::ok)
}

/// Der ganze Vertrag: Schlüssel und Datenordner oder der Grund, warum nicht.
pub fn auftrag() -> Vertrag {
    let daten = daten_aus(|name| std::env::var_os(name));
    match (schluessel_vom_client(), daten) {
        (None, _) => Vertrag::NichtGesetzt,
        (Some(Err(grund)), daten) => Vertrag::Ungueltig {
            daten: daten.and_then(Result::ok),
            grund,
        },
        (Some(Ok(_)), Some(Err(grund))) => Vertrag::Ungueltig { daten: None, grund },
        (Some(Ok(schluessel)), Some(Ok(daten))) => Vertrag::Gesetzt { schluessel, daten },
        // `daten_aus` liefert bei gesetztem Schlüssel immer `Some`.
        (Some(Ok(_)), None) => Vertrag::Ungueltig {
            daten: None,
            grund: Fehler::DatenFehlt,
        },
    }
}

/// Startprüfung: Ist der Vertrag gesetzt, muss der Schlüssel lesbar sein.
///
/// Das Tool beendet sich bei einem Fehler, statt auf einen Dateischlüssel
/// zurückzufallen.
pub fn vertrag_pruefen() -> Result<(), Fehler> {
    match auftrag() {
        Vertrag::Ungueltig { grund, .. } => Err(grund),
        _ => Ok(()),
    }
}

// ------------------------------------------------------------ innen

static GELESEN: OnceLock<Option<Result<Schluessel, Fehler>>> = OnceLock::new();

fn einmal_gelesen() -> &'static Option<Result<Schluessel, Fehler>> {
    GELESEN.get_or_init(aus_umgebung)
}

/// Der Schlüssel aus der Umgebung; `None`, wenn der Client ihn nicht ankündigt.
fn aus_umgebung() -> Option<Result<Schluessel, Fehler>> {
    let quelle = std::env::var(SCHLUESSEL).ok()?;
    if quelle.trim() != STDIN {
        return Some(Err(Fehler::UnbekannteQuelle));
    }
    Some(aus_stdin())
}

/// Eine Zeile von der Standardeingabe, mit Zeitlimit.
///
/// Der Leser läuft in einem eigenen Faden, damit ein Client, der die Zeile
/// nicht schreibt, das Tool nicht hängen lässt. Er liest über den gepufferten
/// `std::io::Stdin`, den danach rmcp benutzt.
fn aus_stdin() -> Result<Schluessel, Fehler> {
    let (sender, empfaenger) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("quiver-schluessel".to_string())
        .spawn(move || {
            let mut eingabe = std::io::stdin().lock();
            let _ = sender.send(lies_schluessel(&mut eingabe));
        })
        .map_err(|fehler| Fehler::Lesen(fehler.to_string()))?;
    match empfaenger.recv_timeout(GEDULD) {
        Ok(ergebnis) => ergebnis,
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Err(Fehler::Zeitlimit),
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => Err(Fehler::Fehlt),
    }
}

/// Der Datenordner aus einer beliebigen Quelle (Tests, Sonderfälle).
///
/// `None` heißt: nicht gesetzt. Ein gesetzter, aber leerer oder relativer Wert
/// ist ein Fehler – der Vertrag verlangt einen absoluten Ordner.
fn daten_aus(
    lesen: impl Fn(&str) -> Option<std::ffi::OsString>,
) -> Option<Result<PathBuf, Fehler>> {
    let roh = lesen(DATEN)?;
    if roh.is_empty() {
        return Some(Err(Fehler::DatenFehlt));
    }
    let pfad = PathBuf::from(roh);
    if !pfad.is_absolute() {
        return Some(Err(Fehler::DatenRelativ(pfad.display().to_string())));
    }
    Some(Ok(pfad))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    const GUELTIG: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

    fn lies(text: &[u8]) -> Result<Schluessel, Fehler> {
        lies_schluessel(&mut std::io::Cursor::new(text.to_vec()))
    }

    #[test]
    fn ein_gueltiger_schluessel_wird_gelesen_und_der_rest_bleibt_stehen() {
        let mut strom = std::io::Cursor::new(
            format!("{GUELTIG}\n{{\"jsonrpc\":\"2.0\",\"id\":1}}\n").into_bytes(),
        );
        let schluessel = lies_schluessel(&mut strom).expect("gültig");
        assert_eq!(schluessel.bytes().len(), 32);
        assert_eq!(schluessel.bytes()[0], 0x00);
        assert_eq!(schluessel.bytes()[1], 0x11);
        assert_eq!(schluessel.bytes()[31], 0xff);

        // Der MCP-Strom beginnt genau nach dem Zeilenende.
        let mut rest = String::new();
        strom.read_to_string(&mut rest).unwrap();
        assert_eq!(rest, "{\"jsonrpc\":\"2.0\",\"id\":1}\n");
    }

    #[test]
    fn debug_zeigt_den_schluessel_nie() {
        let schluessel = lies(format!("{GUELTIG}\n").as_bytes()).expect("gültig");
        let text = format!("{schluessel:?}");
        assert!(!text.contains("00112233"), "{text}");
        assert!(text.contains("verdeckt"), "{text}");
    }

    #[test]
    fn zu_kurz_ist_ein_fehler() {
        assert_eq!(lies(b"001122\n").unwrap_err(), Fehler::KeinHex);
        assert_eq!(lies(b"\n").unwrap_err(), Fehler::KeinHex);
    }

    #[test]
    fn kein_hex_ist_ein_fehler() {
        let gross = GUELTIG.to_uppercase();
        assert_eq!(
            lies(format!("{gross}\n").as_bytes()).unwrap_err(),
            Fehler::KeinHex
        );
        let fremd = format!("{}zz\n", &GUELTIG[..62]);
        assert_eq!(lies(fremd.as_bytes()).unwrap_err(), Fehler::KeinHex);
        let leerzeichen = format!("{} \n", &GUELTIG[..63]);
        assert_eq!(lies(leerzeichen.as_bytes()).unwrap_err(), Fehler::KeinHex);
    }

    #[test]
    fn ein_fehlendes_zeilenende_ist_ein_fehler() {
        assert_eq!(
            lies(GUELTIG.as_bytes()).unwrap_err(),
            Fehler::OhneZeilenende
        );
        assert_eq!(lies(b"").unwrap_err(), Fehler::Fehlt);
    }

    #[test]
    fn mehr_als_128_byte_sind_ein_fehler() {
        let lang = format!("{}\n", "a".repeat(MAX_BYTES + 1));
        assert_eq!(lies(lang.as_bytes()).unwrap_err(), Fehler::ZuLang);
        // Genau die Grenze ohne Zeilenende ist noch kein „zu lang“, sondern
        // ein abgebrochener Strom.
        let grenze = "a".repeat(MAX_BYTES);
        assert_eq!(lies(grenze.as_bytes()).unwrap_err(), Fehler::OhneZeilenende);
    }

    #[test]
    fn der_datenordner_muss_absolut_sein() {
        let vorhanden = std::ffi::OsString::from("/tmp/quiver-eintrag");
        assert_eq!(
            daten_aus(|_| None),
            None,
            "ohne Variable gilt das alte Verhalten"
        );
        assert_eq!(
            daten_aus(|_| Some(std::ffi::OsString::new())),
            Some(Err(Fehler::DatenFehlt))
        );
        assert!(matches!(
            daten_aus(|_| Some(std::ffi::OsString::from("relativ/ordner"))),
            Some(Err(Fehler::DatenRelativ(_)))
        ));
        assert_eq!(
            daten_aus(|_| Some(vorhanden.clone())),
            Some(Ok(PathBuf::from("/tmp/quiver-eintrag")))
        );
    }

    #[test]
    fn ohne_vertrag_ist_nichts_gesetzt() {
        if std::env::var_os(SCHLUESSEL).is_some() {
            return;
        }
        assert!(schluessel_vom_client().is_none());
        assert!(matches!(auftrag(), Vertrag::NichtGesetzt));
        assert!(vertrag_pruefen().is_ok());
    }

    #[test]
    fn die_startmeldung_nennt_das_quiver_fenster_und_kein_geheimnis() {
        let text = Fehler::KeinHex.start_text();
        assert!(text.contains("quiver-Fenster"), "{text}");
        assert!(!text.contains(GUELTIG), "{text}");
    }
}
