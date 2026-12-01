// SPDX-License-Identifier: GPL-3.0-or-later
//
// Portierung von Blender Lab `blender_mcp` (Blender Authors), GPL-3.0-or-later.

//! `get_python_api_docs`: die Blender-Python-API nachschlagen
//! (`mcp/blmcp/tools/get_python_api_docs.py`).
//!
//! Sechs Antwortformen, dieselben wie im Original:
//!
//! | `kind` | wann |
//! |---|---|
//! | `exact` | `<identifier>.rst` gibt es; über 32 KB wird daraus eine Liste der Definitionen |
//! | `namespace` | kein eigenes RST, aber `<identifier>.<kind>.rst` daneben (`bpy.*`) |
//! | `definition` | im Eltern-RST definiert (`bpy.props.IntProperty`) |
//! | `partial` | Eltern-RST da, der letzte Teil fehlt darin – mit den verfügbaren Namen |
//! | `suggestions` | kein Treffer, aber der Name kommt als Teil anderer Dateien vor |
//! | `missing` | nichts |
//!
//! Die Dateien liegen nicht auf der Platte, sondern im eingebetteten Bestand –
//! die Suche nach Pfaden ist darum eine Suche im Verzeichnis der API-Doku. Nur
//! relative Namen ohne `..` sind erlaubt, genau wie die Vorlage es mit
//! `realpath` prüft.

use std::sync::OnceLock;

use serde_json::{json, Value};

use super::rst;
use super::Datei;
use crate::fehler::Fehler;

/// Ab dieser Größe wird die Datei nicht mehr ganz ausgeliefert, sondern als
/// Liste ihrer Definitionen (Vorlage: `_SUMMARY_CHAR_THRESHOLD`).
pub const ZUSAMMENFASSUNG_AB: usize = 32 * 1024;

/// Die Endung der Dokumentationsdateien.
const ENDUNG: &str = ".rst";

static STEMS: OnceLock<Vec<String>> = OnceLock::new();

/// Alle Namen im Verzeichnis der API-Doku, ohne Endung und sortiert.
fn stems() -> &'static [String] {
    STEMS.get_or_init(|| {
        let mut namen: Vec<String> = super::dateien()
            .iter()
            .filter_map(|datei| {
                let rest = datei.pfad.strip_prefix("api/")?;
                if rest.contains('/') {
                    return None;
                }
                if datei.pfad.ends_with(ENDUNG) {
                    Some(rest.trim_end_matches(ENDUNG).to_string())
                } else {
                    None
                }
            })
            .collect();
        namen.sort();
        namen
    })
}

/// Eine Datei unterhalb von `api/` auflösen. `None`, wenn der Name aus dem
/// Verzeichnis herausführt (`..`) oder es die Datei nicht gibt.
fn aufloesen(stem: &str) -> Option<&'static Datei> {
    if stem.is_empty()
        || stem.starts_with('/')
        || stem.starts_with('\\')
        || stem.contains('\\')
        || stem.split('/').any(|teil| teil == "..")
    {
        return None;
    }
    super::datei(&format!("api/{stem}{ENDUNG}"))
}

/// Die direkten Kinder eines Namens (`bpy` → `bpy.app`, `bpy.context`, …).
fn direkte_kinder(identifier: &str) -> Vec<String> {
    let praefix = format!("{identifier}.");
    let punkte = praefix.matches('.').count();
    let mut kinder: Vec<String> = stems()
        .iter()
        .filter(|name| name.starts_with(&praefix) && name.matches('.').count() == punkte)
        .cloned()
        .collect();
    kinder.sort();
    kinder
}

/// Die obersten Module: `bpy`, `bmesh`, `mathutils`, …
///
/// Ein Name ist ein Modul, wenn er Kinder hat oder seine Wurzeldatei eine
/// `.. module::`-Zeile trägt (so wie `_list_top_level_modules` in der Vorlage).
fn oberste_module_mit_inhalt() -> Vec<String> {
    let mut erste: Vec<&str> = stems()
        .iter()
        .map(|name| name.split('.').next().unwrap_or(name))
        .collect();
    erste.sort_unstable();
    erste.dedup();

    let mut module = Vec::new();
    for erster in erste {
        let praefix = format!("{erster}.");
        // `name.starts_with("bpy.")` trifft auch `bpy.rst`; die Wurzel zählt
        // nicht als Kind.
        if stems()
            .iter()
            .any(|name| name != erster && name.starts_with(&praefix))
        {
            module.push(erster.to_string());
            continue;
        }
        let Some(datei) = super::datei(&format!("api/{erster}{ENDUNG}")) else {
            continue;
        };
        // 4 KB reichen bis zur `.. module::`-Zeile am Dateianfang.
        let kopf: String = datei.inhalt.chars().take(4096).collect();
        if kopf.starts_with(".. module::") || kopf.contains("\n.. module::") {
            module.push(erster.to_string());
        }
    }
    module
}

/// Namen, die `identifier` als ganze Komponente enthalten (`app` → `bpy.app`).
///
/// Tiefer liegende Treffer fallen weg, sobald ein kürzerer sie abdeckt – der
/// Agent kommt von dort weiter.
fn enthaelt_komponente(identifier: &str) -> Vec<String> {
    let mut eimer: Vec<std::collections::BTreeSet<Vec<String>>> = Vec::new();
    for name in stems() {
        let teile: Vec<String> = name.split('.').map(str::to_string).collect();
        if !teile.iter().any(|teil| teil == identifier) {
            continue;
        }
        while eimer.len() <= teile.len() {
            eimer.push(std::collections::BTreeSet::new());
        }
        eimer[teile.len()].insert(teile);
    }

    let mut tiefe = eimer.len();
    while tiefe > 2 {
        tiefe -= 1;
        let kuerzere: Vec<std::collections::BTreeSet<Vec<String>>> = eimer[..tiefe].to_vec();
        let behalten: std::collections::BTreeSet<Vec<String>> = eimer[tiefe]
            .iter()
            .filter(|teile| !(1..tiefe).any(|k| kuerzere[k].contains(&teile[..k])))
            .cloned()
            .collect();
        eimer[tiefe] = behalten;
    }

    let mut namen: Vec<String> = eimer
        .iter()
        .flat_map(|eimer| eimer.iter())
        .map(|teile| teile.join("."))
        .collect();
    namen.sort();
    namen
}

/// Eine Datei, die zu groß ist, als Liste ihrer Definitionen.
fn zusammenfassung(identifier: &str, datei: &Datei) -> String {
    let definitionen = rst::definitionen(&rst::parse(&datei.inhalt));
    let kopf = format!(
        "File too large to inline ({} KB, threshold {} KB); definitions listed below. \
         Query individual members as `{identifier}.<name>`:\n\n",
        datei.inhalt.len() / 1024,
        ZUSAMMENFASSUNG_AB / 1024
    );
    if definitionen.is_empty() {
        return format!("{kopf}(no top-level definitions found)");
    }
    let mut text = kopf;
    text.push_str(
        &definitionen
            .iter()
            .map(|name| format!("- {name}"))
            .collect::<Vec<_>>()
            .join("\n"),
    );
    text
}

/// `.. literalinclude::`-Blöcke einsammeln und ihre Dateien mitliefern.
fn beispiele(inhalt: &str) -> Vec<Value> {
    let mut aus: Vec<Value> = Vec::new();
    let mut gesehen: Vec<(String, Option<String>)> = Vec::new();
    let mut pos = 0;
    while let Some(index) = inhalt[pos..].find(".. literalinclude::") {
        let index = pos + index;
        let (zeilen_anfang, zeilen_ende) = zeilengrenzen(inhalt, index);
        pos = zeilen_ende + 1;
        // Zwischen Zeilenanfang und Anweisung darf nur Leerraum stehen.
        if !inhalt[zeilen_anfang..index].trim().is_empty() {
            continue;
        }
        let rest = &inhalt[index + ".. literalinclude::".len()..zeilen_ende];
        let Some(pfad) = rest.split_whitespace().next() else {
            continue;
        };
        let pfad = pfad.strip_prefix("./").unwrap_or(pfad);
        let zeilen_spec = zeilen_option(inhalt, zeilen_ende + 1);
        if gesehen
            .iter()
            .any(|(vorhanden, spec)| vorhanden == pfad && *spec == zeilen_spec)
        {
            continue;
        }
        gesehen.push((pfad.to_string(), zeilen_spec.clone()));
        let Some(datei) = beispiel_datei(pfad) else {
            continue;
        };
        let mut text = datei.inhalt.clone();
        if let Some(spec) = zeilen_spec {
            text = zeilen_ausschnitt(&text, &spec);
        }
        aus.push(json!({"path": pfad, "content": text}));
    }
    aus
}

/// Eine Beispieldatei unterhalb von `api/` – nur relative Namen.
fn beispiel_datei(pfad: &str) -> Option<&'static Datei> {
    if pfad.starts_with('/') || pfad.contains('\\') || pfad.split('/').any(|teil| teil == "..") {
        return None;
    }
    super::datei(&format!("api/{pfad}"))
}

/// Anfang und Ende der Zeile, in der *index* liegt.
fn zeilengrenzen(inhalt: &str, index: usize) -> (usize, usize) {
    let anfang = inhalt[..index]
        .rfind('\n')
        .map(|stelle| stelle + 1)
        .unwrap_or(0);
    let ende = inhalt[index..]
        .find('\n')
        .map(|stelle| index + stelle)
        .unwrap_or(inhalt.len());
    (anfang, ende)
}

/// Der Wert von `:lines:` im Optionsblock ab *start*.
fn zeilen_option(inhalt: &str, start: usize) -> Option<String> {
    let mut pos = start;
    while pos < inhalt.len() {
        let ende = inhalt[pos..]
            .find('\n')
            .map(|stelle| pos + stelle)
            .unwrap_or(inhalt.len());
        let zeile = inhalt[pos..ende].trim_start();
        if zeile.is_empty() || !zeile.starts_with(':') {
            return None;
        }
        if let Some(wert) = zeile.strip_prefix(":lines:") {
            return Some(wert.trim().to_string());
        }
        pos = ende + 1;
    }
    None
}

/// Einen Text nach einer Sphinx-`:lines:`-Angabe schneiden (`21-`, `1,3-5`).
fn zeilen_ausschnitt(text: &str, spec: &str) -> String {
    let quelle: Vec<&str> = text.split_inclusive('\n').collect();
    let gesamt = quelle.len();
    let mut aus = String::new();
    for teil in spec.split(',') {
        let teil = teil.trim();
        if teil.is_empty() {
            continue;
        }
        let (lo, hat_strich, hi) = match teil.split_once('-') {
            Some((lo, hi)) => (lo, true, hi),
            None => (teil, false, ""),
        };
        let lo: usize = if lo.is_empty() {
            1
        } else {
            match lo.parse() {
                Ok(zahl) => zahl,
                Err(_) => continue,
            }
        };
        let hi: usize = if !hat_strich {
            lo
        } else if hi.is_empty() {
            gesamt
        } else {
            match hi.parse() {
                Ok(zahl) => zahl,
                Err(_) => continue,
            }
        };
        let von = lo.saturating_sub(1);
        for zeile in quelle.iter().skip(von).take(hi.saturating_sub(von)) {
            aus.push_str(zeile);
        }
    }
    aus
}

/// Die Ähnlichkeit zweier Zeichenketten wie `difflib.SequenceMatcher.ratio`.
fn aehnlichkeit(a: &str, b: &str) -> f64 {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let gesamt = a.len() + b.len();
    if gesamt == 0 {
        return 1.0;
    }
    2.0 * uebereinstimmung(&a, &b) as f64 / gesamt as f64
}

/// Die Zahl der übereinstimmenden Zeichen (die Blöcke, die `difflib` findet).
fn uebereinstimmung(a: &[char], b: &[char]) -> usize {
    let mut summe = 0;
    let mut offen = vec![(0usize, a.len(), 0usize, b.len())];
    while let Some((alo, ahi, blo, bhi)) = offen.pop() {
        if alo >= ahi || blo >= bhi {
            continue;
        }
        let (groesse, i, j) = laengster_block(a, b, alo, ahi, blo, bhi);
        if groesse == 0 {
            continue;
        }
        summe += groesse;
        offen.push((alo, i, blo, j));
        offen.push((i + groesse, ahi, j + groesse, bhi));
    }
    summe
}

/// Der längste zusammenpassende Block in `a[alo..ahi]` und `b[blo..bhi]`.
fn laengster_block(
    a: &[char],
    b: &[char],
    alo: usize,
    ahi: usize,
    blo: usize,
    bhi: usize,
) -> (usize, usize, usize) {
    let breite = bhi - blo;
    let mut vorher = vec![0usize; breite + 1];
    let mut bestes = (0usize, alo, blo);
    for (versatz, zeichen) in a[alo..ahi].iter().enumerate() {
        let i = alo + versatz;
        let mut aktuell = vec![0usize; breite + 1];
        for (j, anderes) in b[blo..bhi].iter().enumerate() {
            if *zeichen == *anderes {
                let laenge = vorher[j] + 1;
                aktuell[j + 1] = laenge;
                if laenge > bestes.0 {
                    bestes = (laenge, i + 1 - laenge, blo + j + 1 - laenge);
                }
            }
        }
        vorher = aktuell;
    }
    bestes
}

/// Die Geschwister, deren letzter Teil alle Zeichen von *tail* enthält,
/// ähnlichste zuerst.
fn filtere_nach_tail(module: &[String], tail: &str) -> Vec<String> {
    let zeichen: std::collections::HashSet<char> = tail.chars().collect();
    let mut behalten: Vec<(f64, String)> = module
        .iter()
        .filter(|name| {
            let letzter = name.rsplit('.').next().unwrap_or(name);
            zeichen.iter().all(|zeichen| letzter.contains(*zeichen))
        })
        .map(|name| {
            let letzter = name.rsplit('.').next().unwrap_or(name);
            (-aehnlichkeit(tail, letzter), name.clone())
        })
        .collect();
    behalten.sort_by(|links, rechts| {
        links
            .0
            .partial_cmp(&rechts.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| links.1.cmp(&rechts.1))
    });
    behalten.into_iter().map(|(_, name)| name).collect()
}

/// Die Antwort für `get_python_api_docs`.
pub fn dokumentation(identifier: &str) -> Result<Value, Fehler> {
    // Entdeckungsmuster: `*` und `X.*`.
    if identifier == "*" {
        return Ok(json!({
            "kind": "namespace",
            "found": true,
            "identifier": identifier,
            "submodules": oberste_module_mit_inhalt(),
        }));
    }
    if let Some(basis) = identifier.strip_suffix(".*") {
        return Ok(json!({
            "kind": "namespace",
            "found": true,
            "identifier": identifier,
            "submodules": direkte_kinder(basis),
        }));
    }

    // Genaue Übereinstimmung: `<identifier>.rst` gibt es.
    if let Some(datei) = aufloesen(identifier) {
        if datei.inhalt.len() > ZUSAMMENFASSUNG_AB {
            return Ok(json!({
                "kind": "exact",
                "found": true,
                "identifier": identifier,
                "content": zusammenfassung(identifier, datei),
                "examples": [],
            }));
        }
        return Ok(json!({
            "kind": "exact",
            "found": true,
            "identifier": identifier,
            "content": datei.inhalt,
            "examples": beispiele(&datei.inhalt),
        }));
    }

    // Kein eigenes RST, aber Kinder.
    let kinder = direkte_kinder(identifier);
    if !kinder.is_empty() {
        return Ok(json!({
            "kind": "namespace",
            "found": true,
            "identifier": identifier,
            "submodules": kinder,
        }));
    }

    // Im Eltern-RST nachgeschlagen (`bpy.props.IntProperty`).
    let teile: Vec<&str> = identifier.split('.').collect();
    for abzug in 1..teile.len() {
        let eltern = teile[..teile.len() - abzug].join(".");
        let tail = teile[teile.len() - abzug..].join(".");
        let Some(datei) = aufloesen(&eltern) else {
            continue;
        };
        let knoten = rst::parse(&datei.inhalt);
        if let Some(block) = rst::finde_definition(&knoten, &tail) {
            return Ok(json!({
                "kind": "definition",
                "found": true,
                "identifier": identifier,
                "content": block,
                "examples": beispiele(&block),
            }));
        }
        // Eltern-RST gefunden, der letzte Teil steht nicht darin: nicht weiter
        // oben suchen, das träfe fremde Dateien.
        return Ok(json!({
            "kind": "partial",
            "found": false,
            "identifier": identifier,
            "parent": eltern,
            "available": rst::definitionen(&knoten),
            "submodules": filtere_nach_tail(&direkte_kinder(&eltern), &tail),
        }));
    }

    // „Meinten Sie …“: der Name kommt als Teil anderer Dateien vor.
    let vorschlaege = enthaelt_komponente(identifier);
    if !vorschlaege.is_empty() {
        return Ok(json!({
            "kind": "suggestions",
            "found": false,
            "identifier": identifier,
            "suggestions": vorschlaege,
        }));
    }

    Ok(json!({"kind": "missing", "found": false, "identifier": identifier}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ein_stern_listet_die_module() {
        let antwort = dokumentation("*").unwrap();
        let module: Vec<&str> = antwort["submodules"]
            .as_array()
            .unwrap()
            .iter()
            .map(|wert| wert.as_str().unwrap())
            .collect();
        assert_eq!(antwort["kind"], "namespace");
        assert!(module.contains(&"bpy"), "{module:?}");
        assert!(module.contains(&"bmesh"), "{module:?}");
        assert!(module.contains(&"mathutils"), "{module:?}");
        assert!(module.contains(&"gpu"), "{module:?}");
        // Dokumentationsseiten ohne Modul gehören nicht dazu.
        assert!(!module.contains(&"index"), "{module:?}");
        assert!(!module.contains(&"change_log"), "{module:?}");
    }

    #[test]
    fn ein_punkt_stern_listet_die_kinder() {
        let antwort = dokumentation("bpy.*").unwrap();
        let kinder = antwort["submodules"].as_array().unwrap();
        let namen: Vec<&str> = kinder.iter().map(|wert| wert.as_str().unwrap()).collect();
        assert!(namen.contains(&"bpy.app"), "{namen:?}");
        assert!(namen.contains(&"bpy.context"), "{namen:?}");
        // Nur eine Ebene tiefer.
        assert!(
            !namen.iter().any(|name| name.matches('.').count() > 1),
            "{namen:?}"
        );
    }

    #[test]
    fn eine_datei_kommt_ganz_und_mit_beispielen() {
        let antwort = dokumentation("bpy.msgbus").unwrap();
        assert_eq!(antwort["kind"], "exact");
        assert_eq!(antwort["found"], true);
        assert!(antwort["content"]
            .as_str()
            .unwrap()
            .contains("Message Bus (bpy.msgbus)"));
        let beispiele = antwort["examples"].as_array().unwrap();
        assert!(!beispiele.is_empty(), "bpy.msgbus hat Beispiele");
        // Die Vorlage legt den Pfad ohne fuehrendes `./` ab.
        assert!(
            beispiele[0]["path"]
                .as_str()
                .unwrap()
                .starts_with("examples/"),
            "{}",
            beispiele[0]
        );
        assert!(!beispiele[0]["content"].as_str().unwrap().is_empty());
    }

    #[test]
    fn eine_definition_im_eltern_dokument_wird_gefunden() {
        let antwort = dokumentation("bpy.props.IntProperty").unwrap();
        assert_eq!(antwort["kind"], "definition", "{antwort}");
        assert_eq!(antwort["found"], true);
        assert!(antwort["content"]
            .as_str()
            .unwrap()
            .contains(".. function:: IntProperty"));
    }

    #[test]
    fn ein_namensraum_ohne_eigene_datei() {
        // `bpy` hat kein `bpy.rst`, aber viele Kinder.
        let antwort = dokumentation("bpy").unwrap();
        assert_eq!(antwort["kind"], "namespace");
        assert!(antwort["submodules"].as_array().unwrap().len() > 5);
    }

    #[test]
    fn ein_unbekannter_name_wird_zu_vorschlaegen() {
        let antwort = dokumentation("app").unwrap();
        assert_eq!(antwort["kind"], "suggestions", "{antwort}");
        let vorschlaege: Vec<&str> = antwort["suggestions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|wert| wert.as_str().unwrap())
            .collect();
        assert!(vorschlaege.contains(&"bpy.app"), "{vorschlaege:?}");
    }

    #[test]
    fn ein_fehlender_letzter_teil_ist_partial() {
        let antwort = dokumentation("bpy.props.GibtsNichtWirklich").unwrap();
        assert_eq!(antwort["kind"], "partial", "{antwort}");
        assert_eq!(antwort["parent"], "bpy.props");
        let verfuegbar = antwort["available"].as_array().unwrap();
        assert!(verfuegbar
            .iter()
            .any(|wert| wert.as_str() == Some("IntProperty")));
    }

    #[test]
    fn nichts_ist_missing() {
        let antwort = dokumentation("zzz.gibtsnicht").unwrap();
        assert_eq!(antwort["kind"], "missing");
        assert_eq!(antwort["found"], false);
    }

    #[test]
    fn pfade_aus_dem_verzeichnis_werden_abgelehnt() {
        assert!(aufloesen("../etc/passwd").is_none());
        assert!(aufloesen("/etc/passwd").is_none());
        assert!(aufloesen("..").is_none());
        assert!(aufloesen("bpy.props").is_some());
    }

    #[test]
    fn zu_grosse_dateien_werden_zusammengefasst() {
        let datei = aufloesen("bpy.ops.object").expect("bpy.ops.object");
        assert!(datei.inhalt.len() > ZUSAMMENFASSUNG_AB);
        let antwort = dokumentation("bpy.ops.object").unwrap();
        assert_eq!(antwort["kind"], "exact");
        let content = antwort["content"].as_str().unwrap();
        assert!(content.starts_with("File too large to inline"), "{content}");
        assert!(content.contains("`bpy.ops.object.<name>`"), "{content}");
        assert_eq!(antwort["examples"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn eine_zeilenangabe_schneidet() {
        assert_eq!(zeilen_ausschnitt("a\nb\nc\nd\n", "2-3"), "b\nc\n");
        assert_eq!(zeilen_ausschnitt("a\nb\nc\n", "2-"), "b\nc\n");
        assert_eq!(zeilen_ausschnitt("a\nb\nc\n", "-2"), "a\nb\n");
        assert_eq!(zeilen_ausschnitt("a\nb\nc\n", "2"), "b\n");
        // Unsinn wird still übergangen.
        assert_eq!(zeilen_ausschnitt("a\n", "quatsch"), "");
    }

    #[test]
    fn die_aehnlichkeit_ist_die_von_difflib() {
        // `difflib.SequenceMatcher(a="abcd", b="bcde").ratio()` ist 0.75.
        let wert = aehnlichkeit("abcd", "bcde");
        assert!((wert - 0.75).abs() < 1e-9, "{wert}");
        assert_eq!(aehnlichkeit("", ""), 1.0);
        assert_eq!(aehnlichkeit("a", "b"), 0.0);
        assert_eq!(aehnlichkeit("ab", "ab"), 1.0);
    }

    #[test]
    fn die_tail_filterung_sortiert_die_naechsten_zuerst() {
        let module = vec![
            "bpy.types.Scene".to_string(),
            "bpy.types.Screen".to_string(),
            "bpy.types.Xyz".to_string(),
        ];
        let gefiltert = filtere_nach_tail(&module, "Scne");
        assert_eq!(
            gefiltert.first(),
            Some(&"bpy.types.Scene".to_string()),
            "{gefiltert:?}"
        );
        assert!(!gefiltert.contains(&"bpy.types.Xyz".to_string()));
    }
}
