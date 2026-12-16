// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Includes von Funktionsgruppen (Paket B, Vorgabe 4).
//!
//! Lesen geht über das Programm-Include – `abap_read` bleibt darum unverändert:
//! `GET /sap/bc/adt/programs/includes/<inc>` (bzw. `…/source/main`). **Schreiben
//! und Sperren gehen dort nicht**: ADT antwortet mit „syntax cannot be used for
//! an object name“. Ein FUGR-Include wird über seine Funktionsgruppe gesperrt
//! und geschrieben:
//!
//! ```text
//! POST /sap/bc/adt/functions/groups/<fugr>/includes/<inc>?_action=LOCK
//! PUT  /sap/bc/adt/functions/groups/<fugr>/includes/<inc>/source/main
//! POST /sap/bc/adt/functions/groups/<fugr>/includes/<inc>?_action=UNLOCK
//! ```
//!
//! **Welche Gruppe?** Die Objektstruktur sagt es: ein Include trägt einen
//! Behälter (`adtcore:containerRef`). Bei einem FUGR-Include ist das das
//! Hauptprogramm `SAPL<fugr>`, der Rest nach `SAPL` ist die Gruppe; nennt der
//! Behälter direkt eine Gruppe (`FUGR/F`), ist er es selbst.
//!
//! **Ohne Behälter** entscheidet der Name: `L<fugr>TOP`, `L<fugr>U01`,
//! `L<fugr>F01` – Präfix `L`, drei Zeichen Zusatz am Ende. Diese Regel greift
//! nur, wenn die Objektstruktur **gar keinen** Behälter nennt; liegt ein Include
//! in einem gewöhnlichen Programm, ist es keines einer Funktionsgruppe, auch
//! wenn der Name zufällig passt.
//!
//! Kein Netz, kein Zustand: nur Text zu Text (unit-getestet).

use crate::adt::daten::Objekt;
use crate::schreiben::{im_kundennamensraum, url_name};

/// Ein Include, das zu einer Funktionsgruppe gehört.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fund {
    /// Die Funktionsgruppe in SAP-Schreibweise, z. B. `ZDEMO_FG`.
    pub gruppe: String,
    /// Das Include, z. B. `LZDEMO_FGF01`.
    pub include: String,
}

impl Fund {
    /// Die Adresse, unter der gesperrt und entsperrt wird.
    pub fn sperr_url(&self) -> String {
        format!(
            "/sap/bc/adt/functions/groups/{}/includes/{}",
            url_name(&self.gruppe),
            url_name(&self.include)
        )
    }

    /// Die Adresse, unter der der Quelltext geschrieben wird.
    pub fn quell_url(&self) -> String {
        format!("{}/source/main", self.sperr_url())
    }
}

/// Ist dieses Objekt ein Include einer Funktionsgruppe – und wenn ja, welche?
///
/// Nur Includes (`PROG/I`, über die Gruppe gelesen `FUGR/I`) kommen in Frage; eine Klasse, ein Report oder eine
/// Tabelle gehen unverändert ihren Weg.
pub fn fund(objekt: &Objekt) -> Option<Fund> {
    if !ist_include(objekt) {
        return None;
    }
    let gruppe = match &objekt.behaelter {
        // Ein Container, der direkt eine Funktionsgruppe nennt.
        Some(behaelter) if behaelter.typ.to_ascii_uppercase().starts_with("FUGR") => {
            Some(behaelter.name.clone())
        }
        // Das Hauptprogramm einer Funktionsgruppe heißt `SAPL<fugr>`.
        Some(behaelter) => sapl_gruppe(&behaelter.name),
        // Ohne Behälter bleibt der Name – die Regel aus der Vorgabe.
        None => gruppe_aus_name(&objekt.name).map(str::to_string),
    }?;
    let gruppe = gruppe.trim().to_string();
    if gruppe.is_empty() {
        return None;
    }
    Some(Fund {
        gruppe,
        include: objekt.name.clone(),
    })
}

/// Ist das Objekt ein Programm-Include?
fn ist_include(objekt: &Objekt) -> bool {
    let typ = objekt.typ.to_ascii_uppercase();
    let url = objekt.objekt_url.to_ascii_lowercase();
    typ.starts_with("PROG/I")
        || typ == "FUGR/I"
        || url.contains("/programs/includes/")
        || (url.contains("/functions/groups/") && url.contains("/includes/"))
}

/// Die Adresse eines FUGR-Includes allein aus seinem Namen.
///
/// Für Includes, die die Suche (noch) nicht kennt. `None`, wenn der Name nicht
/// wie ein FUGR-Include aussieht.
pub fn url_aus_name(name: &str) -> Option<String> {
    gruppe_aus_name(name).map(|gruppe| {
        Fund {
            gruppe: gruppe.to_string(),
            include: name.trim().to_string(),
        }
        .sperr_url()
    })
}

/// `SAPLZDEMO_FG` → `ZDEMO_FG`; alles andere → `None`.
pub fn sapl_name(name: &str) -> Option<&str> {
    let name = name.trim();
    if name.len() > 4 && name.is_char_boundary(4) && name[..4].eq_ignore_ascii_case("SAPL") {
        return Some(name[4..].trim());
    }
    None
}

/// Das Rahmenprogramm `SAPL<fg>` (auch `/NS/SAPL<fg>`) → seine Funktionsgruppe
/// (`ZDEMO_FG`, `/NS/ZDEMO_FG`).
pub fn sapl_gruppe(name: &str) -> Option<String> {
    let name = name.trim();
    if let Some(ohne) = name.strip_prefix('/') {
        if let Some((raum, rest)) = ohne.split_once('/') {
            return sapl_name(rest).map(|gruppe| format!("/{raum}/{gruppe}"));
        }
        return None;
    }
    sapl_name(name).map(str::to_string)
}

/// Die Funktionsgruppe aus einem Include-Namen: `L<fugr>TOP`, `L<fugr>F01`.
///
/// Der Zusatz am Ende hat immer drei Zeichen: `TOP` oder ein Buchstabe
/// (`U`, `F`, `I`, `O`, `E`) mit zwei Ziffern.
pub fn gruppe_aus_name(name: &str) -> Option<&str> {
    let name = name.trim();
    let rest = match name.as_bytes().first().copied() {
        Some(b'L' | b'l') => &name[1..],
        _ => return None,
    };
    if !rest.is_ascii() || rest.len() < 5 {
        return None;
    }
    let (gruppe, zusatz) = rest.split_at(rest.len() - 3);
    if !ist_zusatz(zusatz) || gruppe.is_empty() {
        return None;
    }
    Some(gruppe)
}

/// Ist das der Drei-Zeichen-Zusatz eines FUGR-Includes?
fn ist_zusatz(zusatz: &str) -> bool {
    if zusatz.eq_ignore_ascii_case("TOP") {
        return true;
    }
    let bytes = zusatz.as_bytes();
    matches!(
        bytes.first().copied(),
        Some(b'U' | b'u' | b'F' | b'f' | b'I' | b'i' | b'O' | b'o' | b'E' | b'e')
    ) && bytes[1..].iter().all(u8::is_ascii_digit)
}

/// Der Name, an dem die Namensraum-Regel greift.
///
/// Ein FUGR-Include heißt `L<fugr>…`; geprüft wird die Funktionsgruppe, nicht
/// das `L`. Alles andere bleibt unverändert – ein Objekt, dessen Name zufällig
/// wie ein Include aussieht, wird dadurch nicht erlaubt, denn die abgeleitete
/// Gruppe muss selbst im Kundennamensraum liegen.
pub fn namensraum_name(name: &str) -> &str {
    match gruppe_aus_name(name) {
        Some(gruppe) if !im_kundennamensraum(name) => gruppe,
        _ => name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adt::daten::Behaelter;

    fn include(name: &str, behaelter: Option<(&str, &str)>) -> Objekt {
        Objekt {
            name: name.to_string(),
            typ: "PROG/I".to_string(),
            objekt_url: format!(
                "/sap/bc/adt/programs/includes/{}",
                crate::schreiben::url_name(name)
            ),
            behaelter: behaelter.map(|(name, typ)| Behaelter {
                name: name.to_string(),
                typ: typ.to_string(),
            }),
            ..Objekt::default()
        }
    }

    #[test]
    fn das_hauptprogramm_sapl_nennt_die_gruppe() {
        let gefunden = fund(&include("LZDEMO_FGF01", Some(("SAPLZDEMO_FG", "PROG/P")))).unwrap();
        assert_eq!(gefunden.gruppe, "ZDEMO_FG");
        assert_eq!(gefunden.include, "LZDEMO_FGF01");
        assert_eq!(
            gefunden.sperr_url(),
            "/sap/bc/adt/functions/groups/zdemo_fg/includes/lzdemo_fgf01"
        );
        assert_eq!(
            gefunden.quell_url(),
            "/sap/bc/adt/functions/groups/zdemo_fg/includes/lzdemo_fgf01/source/main"
        );
        // Kleingeschrieben und mit Namensraum genauso.
        let gefunden = fund(&include("l/foo/barf01", Some(("sapl/foo/bar", "PROG/P")))).unwrap();
        assert_eq!(gefunden.gruppe, "/foo/bar");
        assert_eq!(
            gefunden.sperr_url(),
            "/sap/bc/adt/functions/groups/%2Ffoo%2Fbar/includes/l%2Ffoo%2Fbarf01"
        );
    }

    #[test]
    fn ein_behaelter_der_eine_gruppe_ist_gilt_direkt() {
        let gefunden = fund(&include("LZDEMO_FGTOP", Some(("ZDEMO_FG", "FUGR/F")))).unwrap();
        assert_eq!(gefunden.gruppe, "ZDEMO_FG");
    }

    #[test]
    fn ein_include_in_einem_report_ist_kein_fugr_include() {
        // Der Behälter ist ein gewöhnliches Programm – der Name täuscht.
        assert_eq!(
            fund(&include("LZDEMO_TOP", Some(("ZDEMO", "PROG/P")))),
            None
        );
        // Auch ohne Muster im Namen.
        assert_eq!(fund(&include("ZREPORT_TOP", None)), None);
    }

    #[test]
    fn ohne_behaelter_entscheidet_der_name() {
        assert_eq!(
            fund(&include("LZDEMO_FGF01", None)).unwrap().gruppe,
            "ZDEMO_FG"
        );
        assert_eq!(fund(&include("LZDEMOTOP", None)).unwrap().gruppe, "ZDEMO");
        assert_eq!(fund(&include("LZDEMOU01", None)).unwrap().gruppe, "ZDEMO");
        // Ein Trennstrich gehört zum Gruppennamen, nicht zum Zusatz.
        assert_eq!(
            fund(&include("LZDEMO_FGTOP", None)).unwrap().gruppe,
            "ZDEMO_FG"
        );
        // Kein gültiger Zusatz oder zu kurz: kein FUGR-Include.
        assert_eq!(fund(&include("LZDEMOF01X", None)), None);
        assert_eq!(fund(&include("LZDEMO_", None)), None);
        assert_eq!(fund(&include("LF01", None)), None);
        assert_eq!(fund(&include("ZDEMOF01", None)), None);
    }

    /// So meldet SAP das Include über die Gruppe (S/4HANA 816).
    #[test]
    fn ein_include_der_art_fugr_i_wird_erkannt() {
        let mut objekt = include("LZDEMO_FGF01", Some(("ZDEMO_FG", "FUGR/F")));
        objekt.typ = "FUGR/I".to_string();
        objekt.objekt_url =
            "/sap/bc/adt/functions/groups/zdemo_fg/includes/lzdemo_fgf01".to_string();
        assert_eq!(fund(&objekt).unwrap().sperr_url(), objekt.objekt_url);
        assert_eq!(
            url_aus_name("LZDEMO_FGF01").as_deref(),
            Some(objekt.objekt_url.as_str())
        );
        assert_eq!(url_aus_name("ZREPORT_TOP"), None);
    }

    #[test]
    fn nur_includes_kommen_in_frage() {
        let mut klasse = include("LZDEMO_FGF01", None);
        klasse.typ = "CLAS/OC".to_string();
        klasse.objekt_url = "/sap/bc/adt/oo/classes/lzdemo".to_string();
        assert_eq!(fund(&klasse), None);

        // Ohne Typ entscheidet die Adresse.
        let mut ohne_typ = include("LZDEMO_FGF01", None);
        ohne_typ.typ = String::new();
        assert!(fund(&ohne_typ).is_some());
        ohne_typ.objekt_url = "/sap/bc/adt/oo/classes/zcl_demo".to_string();
        assert_eq!(fund(&ohne_typ), None);
    }

    #[test]
    fn das_rahmenprogramm_nennt_seine_gruppe() {
        assert_eq!(sapl_name("SAPLZDEMO_FG"), Some("ZDEMO_FG"));
        assert_eq!(sapl_name("saplzdemo"), Some("zdemo"));
        assert_eq!(sapl_name("ZDEMO_FG"), None);
        assert_eq!(sapl_gruppe("SAPLZDEMO_FG").as_deref(), Some("ZDEMO_FG"));
        assert_eq!(
            sapl_gruppe("/NS/SAPLZDEMO_FG").as_deref(),
            Some("/NS/ZDEMO_FG")
        );
        assert_eq!(sapl_gruppe("/NS/ZDEMO_FG"), None);
    }

    #[test]
    fn der_namensraum_gilt_fuer_die_gruppe() {
        // Ein FUGR-Include im Kundennamensraum ist erlaubt, obwohl es mit `L` beginnt.
        assert_eq!(namensraum_name("LZDEMO_FGF01"), "ZDEMO_FG");
        assert_eq!(namensraum_name("lzdemotop"), "zdemo");
        // Alles andere bleibt, wie es ist.
        assert_eq!(namensraum_name("ZREPORT_TOP"), "ZREPORT_TOP");
        assert_eq!(namensraum_name("MARA"), "MARA");
        // Ein Standard-Include bleibt Standard: die abgeleitete Gruppe ist es auch.
        assert!(!im_kundennamensraum(namensraum_name("LCL_F01")));
        assert!(!im_kundennamensraum(namensraum_name("LCFOO_TOP")));
        assert!(im_kundennamensraum(namensraum_name("LZDEMO_FGF01")));
    }

    #[test]
    fn der_gruppenname_kommt_aus_dem_include_namen() {
        assert_eq!(gruppe_aus_name("LZDEMOTOP"), Some("ZDEMO"));
        assert_eq!(gruppe_aus_name("LZDEMOF01"), Some("ZDEMO"));
        assert_eq!(gruppe_aus_name("LZDEMOI12"), Some("ZDEMO"));
        assert_eq!(gruppe_aus_name("LZDEMOO01"), Some("ZDEMO"));
        assert_eq!(gruppe_aus_name("LZDEMOE99"), Some("ZDEMO"));
        assert_eq!(gruppe_aus_name("LZDEMOX01"), None);
        assert_eq!(gruppe_aus_name("ZDEMOTOP"), None);
        assert_eq!(gruppe_aus_name("LZDEMOTOP1"), None);
        assert_eq!(gruppe_aus_name(" LZDEMOTOP "), Some("ZDEMO"));
    }
}
