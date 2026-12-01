// SPDX-License-Identifier: GPL-3.0-or-later
//
// Portierung von Blender Lab `blender_mcp` (Blender Authors), GPL-3.0-or-later.

//! Volltextsuche über die eingebettete Dokumentation
//! (`tools_helpers/rst_doc_search.py`).
//!
//! Die Regeln sind die der Vorlage, und sie sind der ganze Wert dieses
//! Werkzeugs:
//!
//! - Die Anfrage wird an Leerraum zerlegt, englische Füllwörter fallen weg
//!   (`how to bake` → `bake`), und **jedes** übrige Wort muss vorkommen – im
//!   Absatz, im Dateipfad oder in einem Abschnittstitel, in beliebiger
//!   Reihenfolge.
//! - Gezählt wird mit TF-IDF: ein seltenes Wort zählt mehr als ein häufiges.
//! - Dazu zwei Zuschläge, beide mit der IDF gewichtet: ein Wort im Dateipfad
//!   (× 10) und ein Wort in einem Abschnittstitel (× 15, je Ebene).
//! - Treffer, deren Umgebung sich überschneidet und die im selben Abschnitt
//!   liegen, werden zu einem Treffer zusammengefasst.
//! - `index` aus einer früheren Antwort vertieft genau diesen Treffer: sein
//!   Text wächst auf mindestens drei Absätze je Seite, aber nie über die
//!   Abschnittsgrenze.
//!
//! Die Wortgrenzen sind die von Python: `\b` um ein Wortzeichen, damit `obj`
//! nicht in `object` trifft. Die Punktzahl wird wie in Python auf eine ganze
//! Zahl gerundet – bei genau `.5` zur **geraden** Nachbarzahl.

use std::collections::HashMap;
use std::rc::Rc;

use regex::Regex;
use serde_json::{json, Value};

use super::rst;
use super::{datei, rst_dateien};
use crate::fehler::Fehler;

/// Zuschlag je Anfragewort, das als Teil des Dateipfads vorkommt.
const PFAD_GEWICHT: f64 = 10.0;
/// Zuschlag je Anfragewort und Abschnittstitel, der es enthält.
const TITEL_GEWICHT: f64 = 15.0;
/// So viele Absätze holt ein vertiefter Treffer mindestens je Seite.
const VERTIEFEN_MINDESTENS: i64 = 3;

/// Englische Füllwörter, die aus der Anfrage fallen.
const FUELLWOERTER: &[&str] = &[
    "a", "an", "and", "any", "are", "as", "at", "be", "by", "can", "do", "does", "for", "from",
    "how", "if", "in", "is", "it", "its", "not", "of", "on", "or", "that", "the", "this", "to",
    "was", "were", "what", "when", "where", "which", "why", "will", "with", "you", "your",
];

/// Ein Absatz mit seinem Abschnittspfad.
type Absatz = (String, Vec<String>);

/// Ein Treffer, während er entsteht.
#[derive(Debug, Clone)]
struct Treffer {
    path: String,
    text: String,
    breadcrumb: String,
    seed_idx: usize,
    score: f64,
}

/// Ein Absatz, der alle Wörter der Anfrage trifft.
struct Kandidat {
    datei: usize,
    stelle: usize,
    je_wort: Vec<usize>,
}

/// Die Suche. `scope` ist `api` oder `manual`.
pub fn suchen(
    query: &str,
    scope: &str,
    max_results: i64,
    context: i64,
    index: Option<i64>,
) -> Result<Value, Fehler> {
    if context < 0 {
        return Err(Fehler::Meldung("context must be non-negative".into()));
    }
    let max_results = max_results.max(1) as usize;
    let context = context as usize;

    let tokens: Vec<String> = query
        .split_whitespace()
        .filter(|token| !FUELLWOERTER.contains(&token.to_lowercase().as_str()))
        .map(str::to_string)
        .collect();
    if tokens.is_empty() {
        return Ok(json!({"hits": [], "truncated": false}));
    }
    let muster: Vec<Regex> = tokens.iter().map(|token| muster(token)).collect();

    // Ein Durchgang: passende Absätze sammeln und zugleich die
    // Dokumenthäufigkeit je Wort zählen (für TF-IDF).
    let mut n_dateien = 0usize;
    let mut je_wort_df = vec![0usize; muster.len()];
    let mut gelesen: Vec<(String, Rc<Vec<Absatz>>)> = Vec::new();
    let mut kandidaten: Vec<Kandidat> = Vec::new();

    for datei in rst_dateien(scope) {
        n_dateien += 1;
        // Die Endung fällt weg, damit die Anfrage „rst“ nicht jede Datei
        // trifft.
        let rel_ohne_endung = datei.pfad.strip_suffix(".rst").unwrap_or(&datei.pfad);
        let im_text: Vec<bool> = muster
            .iter()
            .map(|muster| muster.is_match(&datei.inhalt))
            .collect();
        let im_pfad: Vec<bool> = muster
            .iter()
            .map(|muster| muster.is_match(rel_ohne_endung))
            .collect();
        for i in 0..muster.len() {
            if im_text[i] || im_pfad[i] {
                je_wort_df[i] += 1;
            }
        }
        // Vorfilter: jedes Wort muss irgendwo in dieser Datei stehen. Erst
        // danach wird der teure Absatzschnitt gemacht.
        if !(0..muster.len()).all(|i| im_text[i] || im_pfad[i]) {
            continue;
        }
        let absaetze = Rc::new(rst::absaetze_mit_abschnitten(&rst::parse(&datei.inhalt)));
        let stelle_der_datei = gelesen.len();
        for (stelle, (absatz, abschnitte)) in absaetze.iter().enumerate() {
            let je_wort: Vec<usize> = muster
                .iter()
                .map(|muster| muster.find_iter(absatz).count())
                .collect();
            let titelflaeche = abschnitte.join(" > ");
            if (0..muster.len())
                .all(|i| je_wort[i] > 0 || im_pfad[i] || muster[i].is_match(&titelflaeche))
            {
                kandidaten.push(Kandidat {
                    datei: stelle_der_datei,
                    stelle,
                    je_wort,
                });
            }
        }
        gelesen.push((datei.pfad.clone(), absaetze));
    }

    if kandidaten.is_empty() {
        return Ok(json!({"hits": [], "truncated": false}));
    }

    // Geglättete IDF: `log((N+1)/(df+1)) + 1`, immer mindestens 1.
    let idfs: Vec<f64> = je_wort_df
        .iter()
        .map(|df| ((n_dateien + 1) as f64 / (*df + 1) as f64).ln() + 1.0)
        .collect();

    // Jedes Teilwort einer Anfrage trägt die IDF des ganzen Wortes; bei
    // Kollisionen gewinnt die größere.
    let trenner = Regex::new(r"[-_./\s]+").expect("festes Muster");
    let mut bonus_woerter: HashMap<String, f64> = HashMap::new();
    for (token, idf) in tokens.iter().zip(idfs.iter()) {
        for teil in trenner.split(&token.to_lowercase()) {
            if teil.is_empty() {
                continue;
            }
            let eintrag = bonus_woerter.entry(teil.to_string()).or_insert(0.0);
            if *idf > *eintrag {
                *eintrag = *idf;
            }
        }
    }

    let mut treffer: Vec<Treffer> = Vec::new();
    let mut letzte_datei: Option<usize> = None;
    let mut letzte_stelle = 0usize;
    let mut letzter_abschnitt: Vec<String> = Vec::new();
    let mut pfad_bonus = 0.0f64;

    for kandidat in &kandidaten {
        let (rel, absaetze) = &gelesen[kandidat.datei];
        let abschnitte = &absaetze[kandidat.stelle].1;
        let tfidf: f64 = kandidat
            .je_wort
            .iter()
            .zip(idfs.iter())
            .map(|(anzahl, idf)| *anzahl as f64 * idf)
            .sum();

        if letzte_datei != Some(kandidat.datei) {
            let pfad_teile: Vec<String> = trenner
                .split(&rel.to_lowercase())
                .filter(|teil| !teil.is_empty())
                .map(str::to_string)
                .collect();
            pfad_bonus = PFAD_GEWICHT * summe_im_pfad(&bonus_woerter, &pfad_teile);
        }

        let mut titel_bonus = 0.0f64;
        for titel in abschnitte {
            let titel_teile: Vec<String> = trenner
                .split(&titel.to_lowercase())
                .filter(|teil| !teil.is_empty())
                .map(str::to_string)
                .collect();
            titel_bonus += TITEL_GEWICHT * summe_im_pfad(&bonus_woerter, &titel_teile);
        }

        if letzte_datei == Some(kandidat.datei)
            && kandidat.stelle <= letzte_stelle + 2 * context
            && *abschnitte == letzter_abschnitt
        {
            // Überschneidung im selben Abschnitt: der Treffer wächst weiter.
            if let Some(letzter) = treffer.last_mut() {
                letzter.score += tfidf;
            }
            letzte_stelle = kandidat.stelle;
            continue;
        }

        let lo = kandidat.stelle.saturating_sub(context);
        let hi = (kandidat.stelle + context + 1).min(absaetze.len());
        treffer.push(Treffer {
            path: rel.clone(),
            text: absaetze[lo..hi]
                .iter()
                .map(|(text, _)| text.as_str())
                .collect::<Vec<_>>()
                .join("\n\n"),
            breadcrumb: abschnitte.join(" > "),
            seed_idx: kandidat.stelle,
            score: tfidf + pfad_bonus + titel_bonus,
        });
        letzte_datei = Some(kandidat.datei);
        letzte_stelle = kandidat.stelle;
        letzter_abschnitt = abschnitte.clone();
    }

    // Einmal runden, nachdem alle Zusammenfassungen stehen.
    for treffer in &mut treffer {
        treffer.score = treffer.score.round_ties_even();
    }
    // Absteigend nach Punktzahl; bei Gleichstand bleibt die Fundreihenfolge.
    treffer.sort_by(|links, rechts| {
        rechts
            .score
            .partial_cmp(&links.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let truncated = treffer.len() > max_results;
    if truncated {
        treffer.truncate(max_results);
    }

    // `index` ist die Stelle in der gelieferten Liste.
    if let Some(index) = index {
        if index < 0 || index as usize >= treffer.len() {
            return Ok(json!({"hits": [], "truncated": false}));
        }
        let gewaehlt = &treffer[index as usize];
        let datei = datei(&gewaehlt.path).ok_or_else(|| {
            Fehler::Meldung(format!("{} is not part of the bundled docs", gewaehlt.path))
        })?;
        let absaetze = rst::absaetze_mit_abschnitten(&rst::parse(&datei.inhalt));
        let seed_abschnitt = &absaetze[gewaehlt.seed_idx].1;
        let seed_len = seed_abschnitt.len();

        let im_abschnitt = |stelle: usize| -> bool {
            stelle < absaetze.len()
                && absaetze[stelle].1.len() >= seed_len
                && absaetze[stelle].1[..seed_len] == seed_abschnitt[..]
        };

        let weite = VERTIEFEN_MINDESTENS.max(context as i64) as usize;
        let mut lo = gewaehlt.seed_idx;
        for _ in 0..weite {
            if lo > 0 && im_abschnitt(lo - 1) {
                lo -= 1;
            } else {
                break;
            }
        }
        let mut hi = gewaehlt.seed_idx;
        for _ in 0..weite {
            if im_abschnitt(hi + 1) {
                hi += 1;
            } else {
                break;
            }
        }
        let text = absaetze[lo..=hi]
            .iter()
            .map(|(text, _)| text.as_str())
            .collect::<Vec<_>>()
            .join("\n\n");
        return Ok(json!({
            "hits": [{
                "path": gewaehlt.path,
                "text": text,
                "breadcrumb": gewaehlt.breadcrumb,
                "index": 0,
                "score": gewaehlt.score as i64,
            }],
            "truncated": false
        }));
    }

    let hits: Vec<Value> = treffer
        .iter()
        .enumerate()
        .map(|(stelle, treffer)| {
            json!({
                "path": treffer.path,
                "text": treffer.text,
                "breadcrumb": treffer.breadcrumb,
                "index": stelle,
                "score": treffer.score as i64,
            })
        })
        .collect();
    Ok(json!({"hits": hits, "truncated": truncated}))
}

/// Die Summe der IDF der Anfragewörter, die in *teile* vorkommen.
fn summe_im_pfad(bonus_woerter: &HashMap<String, f64>, teile: &[String]) -> f64 {
    bonus_woerter
        .iter()
        .filter(|(wort, _)| teile.iter().any(|teil| teil == *wort))
        .map(|(_, idf)| *idf)
        .sum()
}

/// Ein Anfragewort als Muster: Groß- und Kleinschreibung egal, Wortgrenzen nur
/// dort, wo ein Wortzeichen steht.
fn muster(token: &str) -> Regex {
    let ist_wortzeichen = |zeichen: char| zeichen.is_alphanumeric() || zeichen == '_';
    let mut pattern = regex::escape(token);
    if token.chars().next().map(ist_wortzeichen).unwrap_or(false) {
        pattern.insert_str(0, r"\b");
    }
    if token
        .chars()
        .next_back()
        .map(ist_wortzeichen)
        .unwrap_or(false)
    {
        pattern.push_str(r"\b");
    }
    Regex::new(&format!("(?i){pattern}")).expect("Muster aus einer Zeichenkette")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuellwoerter_fallen_weg_und_dann_ist_die_liste_leer() {
        assert_eq!(
            suchen("the a how to", "api", 20, 0, None).unwrap(),
            json!({"hits": [], "truncated": false})
        );
    }

    #[test]
    fn ein_negativer_kontext_ist_ein_fehler() {
        let fehler = suchen("mesh", "api", 20, -1, None).unwrap_err();
        assert_eq!(fehler.to_string(), "context must be non-negative");
    }

    #[test]
    fn wortgrenzen_verhindern_das_treffen_in_einem_laengeren_wort() {
        assert!(muster("obj").is_match("das obj hier"));
        assert!(!muster("obj").is_match("object"));
        // Ein punktiertes Wort trifft sich selbst.
        assert!(muster("bpy.data").is_match("in bpy.data steht"));
    }

    /// Die Suche findet die Seite, die das Thema behandelt.
    #[test]
    fn eine_anfrage_findet_ihre_seite() {
        for (query, erwartet) in [
            (
                "depth of field",
                "manual/render/eevee/render_settings/depth_of_field.rst",
            ),
            (
                "Boolean modifier",
                "manual/modeling/modifiers/generate/booleans.rst",
            ),
            (
                "proportional editing",
                "manual/editors/3dview/controls/proportional_editing.rst",
            ),
            ("light probes", "manual/render/eevee/light_probes/index.rst"),
            (
                "subdivision surface",
                "manual/modeling/modifiers/generate/subdivision_surface.rst",
            ),
        ] {
            let ergebnis = suchen(query, "manual", 5, 0, None).unwrap();
            let hits = ergebnis["hits"].as_array().unwrap();
            assert!(!hits.is_empty(), "{query}: {ergebnis}");
            assert_eq!(hits[0]["path"], erwartet, "{query}: {ergebnis}");
        }
    }

    /// Füllwörter fallen weg: „how to bake“ sucht nach „bake“.
    #[test]
    fn fuellwoerter_veraendern_das_ergebnis_nicht() {
        let mit = suchen("how to bake", "manual", 3, 0, None).unwrap();
        let ohne = suchen("bake", "manual", 3, 0, None).unwrap();
        assert_eq!(mit, ohne);
        assert_eq!(
            mit["hits"][0]["path"],
            "manual/modeling/geometry_nodes/geometry/operations/bake.rst"
        );
    }

    /// Beim Gleichstand entscheidet die Reihenfolge der Dateien – wie beim
    /// Original. „Principled“ steht in drei Kapiteln gleich oft.
    #[test]
    fn gleichstand_bleibt_in_der_reihenfolge_der_dateien() {
        let ergebnis = suchen("Principled BSDF", "manual", 5, 0, None).unwrap();
        let hits = ergebnis["hits"].as_array().unwrap();
        let pfade: Vec<&str> = hits
            .iter()
            .map(|hit| hit["path"].as_str().unwrap())
            .collect();
        assert!(
            pfade.contains(&"manual/render/shader_nodes/shader/principled.rst"),
            "{pfade:?}"
        );
        assert!(
            pfade.contains(&"manual/render/shader_nodes/shader/hair_principled.rst"),
            "{pfade:?}"
        );
        // Gleiche Punktzahl, also alphabetisch zuerst die Haare.
        assert_eq!(
            hits[0]["path"],
            "manual/render/shader_nodes/shader/hair_principled.rst"
        );
        assert_eq!(hits[0]["score"], hits[1]["score"]);
    }

    /// Die API-Suche findet die Klassenseite.
    #[test]
    fn eine_api_anfrage_findet_ihre_klasse() {
        let ergebnis = suchen("IntProperty", "api", 3, 0, None).unwrap();
        assert_eq!(ergebnis["hits"][0]["path"], "api/bpy.types.IntProperty.rst");
        assert_eq!(ergebnis["hits"][0]["breadcrumb"], "IntProperty(Property)");
    }

    #[test]
    fn vertiefen_holt_nur_den_einen_treffer_und_mehr_text() {
        let ergebnis = suchen("Principled BSDF", "manual", 5, 0, Some(0)).unwrap();
        let hits = ergebnis["hits"].as_array().unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0]["index"], 0);
        let kurz = suchen("Principled BSDF", "manual", 5, 0, None).unwrap();
        let kurz_text = kurz["hits"][0]["text"].as_str().unwrap();
        let lang_text = hits[0]["text"].as_str().unwrap();
        assert!(
            lang_text.contains(kurz_text),
            "vertieft enthält den Treffer nicht: {lang_text}"
        );
    }

    #[test]
    fn ein_index_ausserhalb_ist_leer() {
        assert_eq!(
            suchen("Principled BSDF", "manual", 5, 0, Some(99)).unwrap(),
            json!({"hits": [], "truncated": false})
        );
        assert_eq!(
            suchen("Principled BSDF", "manual", 5, 0, Some(-1)).unwrap(),
            json!({"hits": [], "truncated": false})
        );
    }

    #[test]
    fn begrenzen_setzt_truncated() {
        let ergebnis = suchen("mesh", "api", 1, 0, None).unwrap();
        assert_eq!(ergebnis["truncated"], true);
        assert_eq!(ergebnis["hits"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn die_punktzahl_ist_eine_ganze_zahl() {
        let ergebnis = suchen("subdivision surface", "manual", 3, 0, None).unwrap();
        for hit in ergebnis["hits"].as_array().unwrap() {
            assert!(hit["score"].is_i64(), "{hit}");
        }
    }
}
