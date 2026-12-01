// SPDX-License-Identifier: GPL-3.0-or-later
//
// Portierung von Blender Lab `blender_mcp` (Blender Authors), GPL-3.0-or-later.

//! Die mitgelieferte Blender-Dokumentation: Python-API und Handbuch als RST.
//!
//! Die 16 MB Quelltext liegen gzip-gepackt im Programm ([`crate::build`] packt
//! sie beim Bauen, rund 3,5 MB) und werden beim ersten Zugriff einmal
//! entpackt. Danach liegen dieselben Dateien im Speicher, die das Original aus
//! `mcp/blmcp/data/` liest – dieselben Pfade, derselbe Inhalt, dieselbe
//! Reihenfolge.
//!
//! | Modul | Aufgabe |
//! |---|---|
//! | [`rst`] | RST lesen: Abschnitte, Absätze, Anweisungen, Definitionen |
//! | [`suche`] | Volltextsuche mit TF-IDF, Pfad- und Titel-Bonus |
//! | [`api`] | `get_python_api_docs`: Blöcke, Namensräume, Vorschläge, Beispiele |

pub mod api;
pub mod rst;
pub mod suche;

use std::collections::HashMap;
use std::io::Read;
use std::sync::OnceLock;

/// Eine Datei der Dokumentation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Datei {
    /// Pfad relativ zum Datenordner, immer mit `/`, z. B. `api/bpy.props.rst`.
    pub pfad: String,
    pub inhalt: String,
}

/// Die gepackte Dokumentation, so wie `build.rs` sie hinterlegt hat.
const GEPACKT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/doku.gz"));

struct Bestand {
    dateien: Vec<Datei>,
    nach_pfad: HashMap<String, usize>,
}

static BESTAND: OnceLock<Bestand> = OnceLock::new();

fn bestand() -> &'static Bestand {
    BESTAND.get_or_init(|| {
        let mut entpacker = flate2::read::GzDecoder::new(GEPACKT);
        let mut roh: Vec<u8> = Vec::new();
        entpacker
            .read_to_end(&mut roh)
            .expect("Die eingebettete Dokumentation lässt sich nicht entpacken.");
        let dateien = zerlege(&roh);
        let nach_pfad = dateien
            .iter()
            .enumerate()
            .map(|(stelle, datei)| (datei.pfad.clone(), stelle))
            .collect();
        Bestand { dateien, nach_pfad }
    })
}

/// Das Archiv auslesen: je Datei Länge und Pfad, Länge und Inhalt (LE, u32).
fn zerlege(roh: &[u8]) -> Vec<Datei> {
    let mut dateien = Vec::new();
    let mut i = 0;
    while i + 4 <= roh.len() {
        let pfad_len = u32::from_le_bytes(roh[i..i + 4].try_into().unwrap()) as usize;
        i += 4;
        if i + pfad_len + 4 > roh.len() {
            break;
        }
        let pfad = String::from_utf8_lossy(&roh[i..i + pfad_len]).into_owned();
        i += pfad_len;
        let inhalt_len = u32::from_le_bytes(roh[i..i + 4].try_into().unwrap()) as usize;
        i += 4;
        if i + inhalt_len > roh.len() {
            break;
        }
        let inhalt = String::from_utf8_lossy(&roh[i..i + inhalt_len]).into_owned();
        i += inhalt_len;
        dateien.push(Datei { pfad, inhalt });
    }
    dateien
}

/// Alle Dateien in der Reihenfolge von `os.walk` (Dateien eines Ordners vor
/// seinen Unterordnern, jeweils sortiert).
pub fn dateien() -> &'static [Datei] {
    &bestand().dateien
}

/// Eine Datei über ihren Pfad.
pub fn datei(pfad: &str) -> Option<&'static Datei> {
    bestand()
        .nach_pfad
        .get(pfad)
        .map(|stelle| &bestand().dateien[*stelle])
}

/// Alle `.rst`-Dateien eines Bereichs (`api` oder `manual`).
pub fn rst_dateien(bereich: &str) -> impl Iterator<Item = &'static Datei> {
    let praefix = format!("{bereich}/");
    dateien()
        .iter()
        .filter(move |datei| datei.pfad.starts_with(&praefix) && datei.pfad.ends_with(".rst"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Die Dokumentation ist vollständig eingebettet.
    #[test]
    fn beide_bereiche_sind_da() {
        assert_eq!(rst_dateien("api").count(), 2150);
        assert_eq!(rst_dateien("manual").count(), 2358);
        // Die Beispiele der API-Doku gehören dazu: `get_python_api_docs`
        // liefert sie mit.
        assert!(datei("api/examples/bpy.props.0.py").is_some());
        assert!(datei("api/bpy.props.rst").is_some());
        assert!(datei("manual/render/shader_nodes/shader/principled.rst").is_some());
    }

    #[test]
    fn die_reihenfolge_ist_die_der_vorlage() {
        // `os.walk` gibt erst die Dateien eines Ordners aus (sortiert), dann
        // seine Unterordner (sortiert, rekursiv). Global sortiert ist die
        // Liste darum nicht: `manual/versions.rst` steht vor
        // `manual/addons/…`.
        let pfade: Vec<&str> = dateien().iter().map(|datei| datei.pfad.as_str()).collect();
        let direkt_api: Vec<&str> = pfade
            .iter()
            .copied()
            .filter(|pfad| {
                pfad.strip_prefix("api/")
                    .is_some_and(|rest| !rest.contains('/'))
            })
            .collect();
        let mut sortiert = direkt_api.clone();
        sortiert.sort_unstable();
        assert_eq!(direkt_api, sortiert);

        // Die Beispiele kommen nach allen Dateien direkt in `api/`.
        let letzte_direkt = pfade
            .iter()
            .rposition(|pfad| pfad.starts_with("api/") && !pfad["api/".len()..].contains('/'))
            .unwrap();
        let erster_beispiel = pfade
            .iter()
            .position(|pfad| pfad.starts_with("api/examples/"))
            .unwrap();
        assert!(letzte_direkt < erster_beispiel);
        // Direkt nach den Dateien kommen die Unterordner von `api/`.
        assert!(
            pfade[letzte_direkt + 1].starts_with("api/examples/")
                || pfade[letzte_direkt + 1].starts_with("api/bpy_types_enum_items/"),
            "{}",
            pfade[letzte_direkt + 1]
        );
    }

    #[test]
    fn der_inhalt_kommt_unveraendert_an() {
        let datei = datei("api/bpy.props.rst").expect("bpy.props");
        assert!(datei.inhalt.starts_with("Property Definitions (bpy.props)"));
        assert!(datei.inhalt.contains(".. module:: bpy.props"));
        assert!(datei.inhalt.ends_with('\n'));
    }

    #[test]
    fn ein_unbekannter_pfad_ist_none() {
        assert!(datei("api/gibtsnicht.rst").is_none());
        assert!(datei("").is_none());
    }

    #[test]
    fn das_archiv_haelt_lange_inhalte_aus() {
        let dateien = zerlege(&[]);
        assert!(dateien.is_empty());
        // Ein abgeschnittenes Archiv endet still, statt zu panicken.
        let dateien = zerlege(&[3, 0, 0, 0, b'a']);
        assert!(dateien.is_empty());
    }
}
