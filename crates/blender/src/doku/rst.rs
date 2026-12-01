// SPDX-License-Identifier: GPL-3.0-or-later
//
// Portierung von Blender Lab `blender_mcp` (Blender Authors), GPL-3.0-or-later.

//! Ein kleiner RST-Leser für die mitgelieferte Blender-Dokumentation
//! (`tools_helpers/rst_parse_docs.py`).
//!
//! Die Vorlage parst mit **docutils** und läuft den Baum danach ab: je
//! Blockknoten entsteht ein Absatz, Abschnittstitel wandern in den nächsten
//! Absatz, und die Anweisungen der Blender-Doku (`.. function::`, `.. class::`,
//! `.. literalinclude::`, `.. note::`, `.. toctree::`, …) werden vorher durch
//! Platzhalter ersetzt. Dieser Leser bildet genau diese Sicht nach – ohne
//! docutils, weil wir kein Python ausliefern (ADR 0015).
//!
//! **Was übernommen ist:**
//!
//! - Abschnitte über- und unterstrichen, verschachtelt nach der Reihenfolge, in
//!   der die Schmuckzeichen zum ersten Mal auftauchen (docutils-Regel).
//! - Absätze, Aufzählungen, Feldlisten, Tabellen und Kommentare als je **ein**
//!   Absatz; `::`-Blöcke werden wie in docutils verworfen.
//! - Die drei Gruppen von Anweisungen der Vorlage: *behalten* (`attribute`,
//!   `class`, `function`, …, `literalinclude`), *Inhalt behalten* (`note`,
//!   `warning`, `code-block`, …) und *ganz verwerfen* (`toctree`, `raw`,
//!   `include`, …). Unbekannte Anweisungen behalten ihren Quelltext – docutils
//!   würde sie als Knoten mit eben diesem Quelltext weiterreichen.
//! - `find_definition_in_doctree` und `list_doctree_definitions` für
//!   `get_python_api_docs`.
//!
//! **Was abweicht:** docutils rendert Inline-Auszeichnung (`*kursiv*`,
//! ```literal```) weg, bevor es manche Knoten als Text ausgibt. Hier steht der
//! Quelltext des Blocks. Für die Suche ist das der Unterschied zwischen
//! „`*Principled*`“ und „Principled“ – die Wörter sind dieselben, die Treffer
//! (Datei, Abschnitt) also auch.

/// Ein Knoten des Dokuments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Knoten {
    /// Ein Absatz, so wie er im Suchergebnis steht.
    Text(String),
    /// Ein Abschnitt mit Titel und Inhalt.
    Abschnitt { titel: String, kinder: Vec<Knoten> },
    /// Eine behaltene Anweisung (`.. class:: Scene`).
    Block {
        name: String,
        signatur: String,
        /// Der Name aus der Signatur, z. B. `Scene` oder `IntProperty`.
        signatur_name: Option<String>,
        kinder: Vec<Knoten>,
    },
}

/// Anweisungen, deren Signatur die Dokumentation *ist*: sie werden behalten,
/// und ihr Inhalt wird weiter geparst.
const BEHALTEN: &[&str] = &[
    "attribute",
    "class",
    "classmethod",
    "currentmodule",
    "data",
    "decorator",
    "exception",
    "function",
    "method",
    "module",
    "property",
    "staticmethod",
];

/// Anweisungen, deren **Inhalt** als ein Absatz erscheint (die Zeile dahinter
/// fällt weg – so wie `_directive_ignore` in der Vorlage).
const INHALT_BEHALTEN: &[&str] = &[
    "admonition",
    "attention",
    "caution",
    "code-block",
    "danger",
    "deprecated",
    "error",
    "hint",
    "important",
    "note",
    "reference",
    "seealso",
    "tip",
    "versionadded",
    "versionchanged",
    "warning",
];

/// Anweisungen, die samt Inhalt verschwinden.
const VERWERFEN: &[&str] = &[
    "autoclass",
    "automodule",
    "autosummary",
    "contents",
    "glossary",
    "highlight",
    "hlist",
    "include",
    "index",
    "only",
    "parsed-literal",
    "peertube",
    "raw",
    "sectionauthor",
    "toctree",
    "todo",
    "todolist",
    "vimeo",
    "youtube",
];

/// Die Anweisungen, die eine Definition im Sinne von
/// `get_python_api_docs` aufstellen.
pub const DEFINITIONEN: &[&str] = &[
    "attribute",
    "class",
    "classmethod",
    "data",
    "decorator",
    "exception",
    "function",
    "method",
    "property",
    "staticmethod",
];

/// Ein Dokument parsen.
pub fn parse(text: &str) -> Vec<Knoten> {
    let zeilen: Vec<&str> = text.lines().collect();
    let mut styles: Vec<String> = Vec::new();
    let mut posten: Vec<Posten> = Vec::new();
    let mut i = 0;
    while i < zeilen.len() {
        if zeilen[i].trim().is_empty() {
            i += 1;
            continue;
        }
        if let Some((titel, stil, verbraucht)) = titel_bei(&zeilen, i) {
            let stufe = stufe_fuer(&mut styles, &stil);
            posten.push(Posten::Titel { stufe, text: titel });
            i += verbraucht;
            continue;
        }
        let (knoten, verbraucht) = block_bei(&zeilen, i);
        if let Some(knoten) = knoten {
            posten.push(Posten::Knoten(knoten));
        }
        i += verbraucht.max(1);
    }
    verschachtele(&posten)
}

// ---------------------------------------------------------------------------
// Abschnitte.

enum Posten {
    Titel { stufe: usize, text: String },
    Knoten(Knoten),
}

/// Die Stufe eines Abschnitts: die Stelle seines Schmuckzeichens in der
/// Reihenfolge, in der die Stile zum ersten Mal auftauchen.
fn stufe_fuer(styles: &mut Vec<String>, stil: &str) -> usize {
    if let Some(stelle) = styles.iter().position(|vorhanden| vorhanden == stil) {
        return stelle;
    }
    styles.push(stil.to_string());
    styles.len() - 1
}

/// Ist die Zeile ein Schmuckstrich (nur ein Zeichen, mindestens zwei)?
fn ist_schmuck(zeile: &str) -> Option<char> {
    let zeichen: Vec<char> = zeile.trim_end().chars().collect();
    let erstes = *zeichen.first()?;
    if !ist_schmuckzeichen(erstes) {
        return None;
    }
    if zeichen.len() < 2 || zeichen.iter().any(|vorhanden| *vorhanden != erstes) {
        return None;
    }
    Some(erstes)
}

/// Die Zeichen, die docutils als Abschnitts-Schmuck zulässt.
fn ist_schmuckzeichen(zeichen: char) -> bool {
    "!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~".contains(zeichen)
}

/// Steht bei *i* ein Abschnittstitel? Liefert Titel, Stil und die Zahl der
/// verbrauchten Zeilen.
fn titel_bei(zeilen: &[&str], i: usize) -> Option<(String, String, usize)> {
    // Überstrichen: Strich, Titel, Strich.
    if ist_schmuck(zeilen[i]).is_some() && i + 2 < zeilen.len() {
        let strich = ist_schmuck(zeilen[i]).unwrap();
        let titel = zeilen[i + 1];
        if !titel.trim().is_empty() && ist_schmuck(zeilen[i + 2]) == Some(strich) {
            let laenge = zeilen[i + 2].trim_end().chars().count();
            if laenge >= titel.trim_end().chars().count() {
                return Some((titel.trim().to_string(), format!("o:{strich}"), 3));
            }
        }
    }
    // Unterstrichen: Titel, Strich.
    let titel = zeilen[i];
    if titel.trim().is_empty() || ist_schmuck(titel).is_some() {
        return None;
    }
    let strich = ist_schmuck(zeilen.get(i + 1).copied().unwrap_or(""))?;
    let laenge = zeilen[i + 1].trim_end().chars().count();
    if laenge < titel.trim_end().chars().count() {
        return None;
    }
    Some((titel.trim().to_string(), format!("u:{strich}"), 2))
}

/// Aus der flachen Folge von Titeln und Blöcken einen Baum machen.
fn verschachtele(posten: &[Posten]) -> Vec<Knoten> {
    let mut i = 0;
    baue(posten, &mut i, 0)
}

fn baue(posten: &[Posten], i: &mut usize, stufe: usize) -> Vec<Knoten> {
    let mut kinder = Vec::new();
    while *i < posten.len() {
        match &posten[*i] {
            Posten::Knoten(knoten) => {
                kinder.push(knoten.clone());
                *i += 1;
            }
            Posten::Titel {
                stufe: eigene,
                text,
            } => {
                if *eigene < stufe {
                    break;
                }
                let eigene = *eigene;
                let text = text.clone();
                *i += 1;
                let inhalt = baue(posten, i, eigene + 1);
                kinder.push(Knoten::Abschnitt {
                    titel: text,
                    kinder: inhalt,
                });
            }
        }
    }
    kinder
}

// ---------------------------------------------------------------------------
// Blöcke.

/// Der Einzug einer Zeile in Leerzeichen.
fn einzug(zeile: &str) -> usize {
    zeile.len() - zeile.trim_start().len()
}

/// Einen Block ab *i* lesen: Knoten und Zahl der verbrauchten Zeilen.
fn block_bei(zeilen: &[&str], i: usize) -> (Option<Knoten>, usize) {
    let zeile = zeilen[i];
    if ist_anweisung(zeile) {
        return anweisung(zeilen, i);
    }
    if ist_aufzaehlung(zeile) {
        let (text, verbraucht) = liste(zeilen, i);
        return (Some(Knoten::Text(text)), verbraucht);
    }
    if ist_feld(zeile) {
        let (text, verbraucht) = feldliste(zeilen, i);
        return (Some(Knoten::Text(text)), verbraucht);
    }
    if ist_tabellenzeile(zeile) {
        let (text, verbraucht) = rohblock(zeilen, i);
        return (Some(Knoten::Text(text)), verbraucht);
    }
    absatz(zeilen, i)
}

/// Beginnt hier eine Anweisung (`.. name::`) oder ein Kommentar (`..`)?
fn ist_anweisung(zeile: &str) -> bool {
    let ohne_einzug = zeile.trim_start();
    ohne_einzug == ".." || ohne_einzug.starts_with(".. ")
}

/// Eine Zeile, die einen Aufzählungspunkt beginnt.
fn ist_aufzaehlung(zeile: &str) -> bool {
    let ohne_einzug = zeile.trim_start();
    if ohne_einzug.len() >= 2 {
        let erstes = ohne_einzug.chars().next().unwrap();
        if "-*+\u{2022}\u{2023}\u{2043}".contains(erstes) && ohne_einzug.chars().nth(1) == Some(' ')
        {
            return true;
        }
    }
    ist_nummerierung(ohne_einzug)
}

/// `1.`, `#.`, `(a)`, `a)` und `i.` – die Aufzählungen von docutils.
fn ist_nummerierung(text: &str) -> bool {
    let mut zeichen = text.chars().peekable();
    if zeichen.peek() == Some(&'(') {
        zeichen.next();
    }
    // `#.` ist die automatische Nummer.
    if zeichen.peek() == Some(&'#') {
        zeichen.next();
        return match zeichen.peek() {
            Some('.') => {
                zeichen.next();
                matches!(zeichen.peek(), Some(' ') | None)
            }
            _ => false,
        };
    }
    let mut ziffern = 0;
    while let Some(nach) = zeichen.peek() {
        if nach.is_alphanumeric() {
            zeichen.next();
            ziffern += 1;
        } else {
            break;
        }
    }
    if ziffern == 0 || ziffern > 4 {
        return false;
    }
    match zeichen.peek() {
        Some(')') => {
            zeichen.next();
            matches!(zeichen.peek(), Some(' ') | None)
        }
        Some('.') => {
            zeichen.next();
            matches!(zeichen.peek(), Some(' ') | None)
        }
        _ => false,
    }
}

/// `:name: wert`
fn ist_feld(zeile: &str) -> bool {
    let ohne_einzug = zeile.trim_start();
    if !ohne_einzug.starts_with(':') {
        return false;
    }
    match ohne_einzug[1..].find(':') {
        Some(stelle) => stelle > 0,
        None => false,
    }
}

/// Eine Zeile, die zu einer Tabelle gehört.
fn ist_tabellenzeile(zeile: &str) -> bool {
    let ohne_einzug = zeile.trim_start();
    ohne_einzug.starts_with("+-")
        || ohne_einzug.starts_with("+=")
        || ohne_einzug.starts_with('|')
        || ohne_einzug.starts_with("==")
}

/// Den rohen Block ab *i* lesen: bis zur ersten Leerzeile.
fn rohblock(zeilen: &[&str], i: usize) -> (String, usize) {
    let basis = einzug(zeilen[i]);
    let mut gesammelt: Vec<String> = Vec::new();
    let mut j = i;
    while j < zeilen.len() {
        if zeilen[j].trim().is_empty() {
            break;
        }
        gesammelt.push(entferne_einzug(zeilen[j], basis));
        j += 1;
    }
    (gesammelt.join("\n"), j - i)
}

/// Eine Aufzählung als **ein** Absatz.
fn liste(zeilen: &[&str], i: usize) -> (String, usize) {
    let basis = einzug(zeilen[i]);
    let mut gesammelt: Vec<String> = Vec::new();
    let mut j = i;
    let mut leerzeilen = 0;
    while j < zeilen.len() {
        let zeile = zeilen[j];
        if zeile.trim().is_empty() {
            leerzeilen += 1;
            j += 1;
            continue;
        }
        let eigener_einzug = einzug(zeile);
        if eigener_einzug <= basis && !ist_aufzaehlung(zeile) {
            break;
        }
        if eigener_einzug <= basis && leerzeilen > 0 && gesammelt.is_empty() {
            break;
        }
        for _ in 0..leerzeilen {
            gesammelt.push(String::new());
        }
        leerzeilen = 0;
        gesammelt.push(entferne_einzug(zeile, basis));
        j += 1;
    }
    let ende = gesammelt
        .iter()
        .rposition(|zeile| !zeile.trim().is_empty())
        .map(|stelle| stelle + 1)
        .unwrap_or(0);
    gesammelt.truncate(ende);
    (gesammelt.join("\n"), j - i)
}

/// Eine Feldliste als `:name: wert`-Zeilen (so gibt die Vorlage sie aus).
fn feldliste(zeilen: &[&str], i: usize) -> (String, usize) {
    let basis = einzug(zeilen[i]);
    let mut felder: Vec<String> = Vec::new();
    let mut j = i;
    while j < zeilen.len() {
        let zeile = zeilen[j];
        if zeile.trim().is_empty() {
            break;
        }
        if einzug(zeile) <= basis && !ist_feld(zeile) {
            break;
        }
        if ist_feld(zeile) {
            let ohne_einzug = zeile.trim_start();
            let rest = &ohne_einzug[1..];
            let (name, wert) = rest.split_once(':').unwrap_or((rest, ""));
            felder.push(format!(":{}: {}", name.trim(), wert.trim()));
        } else if let Some(letztes) = felder.last_mut() {
            let zuwachs = zeile.trim();
            if !zuwachs.is_empty() {
                letztes.push(' ');
                letztes.push_str(zuwachs);
            }
        }
        j += 1;
    }
    (felder.join("\n"), j - i)
}

/// Einen Absatz lesen: bis zur Leerzeile oder bis ein neuer Block beginnt.
fn absatz(zeilen: &[&str], i: usize) -> (Option<Knoten>, usize) {
    let basis = einzug(zeilen[i]);
    let mut gesammelt: Vec<String> = Vec::new();
    let mut j = i;
    while j < zeilen.len() {
        let zeile = zeilen[j];
        if zeile.trim().is_empty() {
            break;
        }
        if j > i
            && einzug(zeile) <= basis
            && (ist_anweisung(zeile)
                || ist_aufzaehlung(zeile)
                || ist_feld(zeile)
                || ist_tabellenzeile(zeile)
                || titel_bei(zeilen, j).is_some())
        {
            break;
        }
        gesammelt.push(entferne_einzug(zeile, basis).trim_end().to_string());
        j += 1;
    }
    if gesammelt.is_empty() {
        return (None, 1);
    }
    let text = gesammelt.join("\n");
    let mut verbraucht = j - i;
    // Ein Absatz, der auf `::` endet, kündigt einen Literalblock an. docutils
    // hängt ihn als Kind an den Absatz; der Quelltext des Absatzes bleibt
    // darum, was er ist, und der eingerückte Block verschwindet.
    if text.trim_end().ends_with("::") {
        while j < zeilen.len() && zeilen[j].trim().is_empty() {
            j += 1;
        }
        if j < zeilen.len() && einzug(zeilen[j]) > basis {
            let mut k = j;
            while k < zeilen.len() {
                if zeilen[k].trim().is_empty() {
                    // Nur weiter, wenn danach noch etwas Eingerücktes kommt.
                    let mut l = k;
                    while l < zeilen.len() && zeilen[l].trim().is_empty() {
                        l += 1;
                    }
                    if l < zeilen.len() && einzug(zeilen[l]) > basis {
                        k = l;
                        continue;
                    }
                    break;
                }
                if einzug(zeilen[k]) <= basis {
                    break;
                }
                k += 1;
            }
            verbraucht = k.max(j) - i;
        }
    }
    (Some(Knoten::Text(text)), verbraucht)
}

/// Eine Anweisung lesen.
fn anweisung(zeilen: &[&str], i: usize) -> (Option<Knoten>, usize) {
    let basis = einzug(zeilen[i]);
    let mut block: Vec<&str> = Vec::new();
    let mut j = i;
    while j < zeilen.len() {
        let zeile = zeilen[j];
        if zeile.trim().is_empty() {
            block.push("");
            j += 1;
            continue;
        }
        if j > i && einzug(zeile) <= basis {
            break;
        }
        block.push(zeile);
        j += 1;
    }
    // Leerzeilen am Ende gehören nicht dazu.
    let mut ende = j;
    while ende > i && zeilen[ende - 1].trim().is_empty() {
        ende -= 1;
    }
    let verbraucht = ende - i;

    let kopf = block[0].trim_start();
    let nach_punkten = kopf.strip_prefix(".. ").unwrap_or("");
    let (name, argumente_roh) = match nach_punkten.split_once("::") {
        Some((name, rest)) => (name.trim(), Some(rest.trim_start().to_string())),
        None => (nach_punkten.trim(), None),
    };
    let anweisungsname = if argumente_roh.is_some() {
        name.to_string()
    } else {
        String::new()
    };

    let eingerueckt = eingerueckter_block(&block);
    let ganz = ganzer_quelltext(&block, basis);
    // Ein Kommentar oder ein Ziel (`.. _label:`) behält seinen Quelltext.
    if argumente_roh.is_none() || anweisungsname.is_empty() {
        return (Some(Knoten::Text(ganz)), verbraucht);
    }

    let (argumente, inhalt) =
        teile_argumente_und_inhalt(&eingerueckt, argumente_roh.unwrap_or_default());

    if VERWERFEN.contains(&anweisungsname.as_str()) {
        return (None, verbraucht);
    }
    if INHALT_BEHALTEN.contains(&anweisungsname.as_str()) {
        let text = inhalt.join("\n");
        if text.trim().is_empty() {
            return (None, verbraucht);
        }
        return (Some(Knoten::Text(text)), verbraucht);
    }
    if anweisungsname == "literalinclude" {
        let signatur = signatur_mit_optionen(&anweisungsname, &argumente, &eingerueckt);
        let kinder = parse_blocke(&inhalt);
        return (
            Some(Knoten::Block {
                name: anweisungsname,
                signatur,
                signatur_name: None,
                kinder,
            }),
            verbraucht,
        );
    }
    if BEHALTEN.contains(&anweisungsname.as_str()) {
        let signatur = if argumente.is_empty() {
            format!(".. {anweisungsname}::")
        } else {
            format!(".. {anweisungsname}:: {argumente}")
        };
        let signatur_name = signatur_name(&signatur);
        let kinder = parse_blocke(&inhalt);
        return (
            Some(Knoten::Block {
                name: anweisungsname,
                signatur,
                signatur_name,
                kinder,
            }),
            verbraucht,
        );
    }

    // Unbekannt: docutils würde die Anweisung als Knoten mit diesem Quelltext
    // weiterreichen (`figure`, `image`, `table`, …), also bleibt er stehen.
    (Some(Knoten::Text(ganz)), verbraucht)
}

/// Der ganze Quelltext eines Blocks, um den Grund-Einzug gekürzt.
fn ganzer_quelltext(block: &[&str], basis: usize) -> String {
    let mut zeilen: Vec<String> = block
        .iter()
        .map(|zeile| entferne_einzug(zeile, basis).trim_end().to_string())
        .collect();
    while zeilen.last().map(String::as_str) == Some("") {
        zeilen.pop();
    }
    zeilen.join("\n")
}

/// Der Inhalt einer Anweisung ohne ihren Einzug, ohne die erste Zeile.
fn eingerueckter_block(block: &[&str]) -> Vec<String> {
    let basis = block
        .iter()
        .skip(1)
        .filter(|zeile| !zeile.trim().is_empty())
        .map(|zeile| einzug(zeile))
        .min()
        .unwrap_or(0);
    block
        .iter()
        .skip(1)
        .map(|zeile| {
            if zeile.trim().is_empty() {
                String::new()
            } else {
                entferne_einzug(zeile, basis)
            }
        })
        .collect()
}

/// Argumente und Inhalt trennen: die erste Leerzeile scheidet sie.
fn teile_argumente_und_inhalt(block: &[String], erste_zeile: String) -> (String, Vec<String>) {
    let mut argumente: Vec<String> = Vec::new();
    if !erste_zeile.trim().is_empty() {
        argumente.push(erste_zeile.trim().to_string());
    }
    let mut i = 0;
    while i < block.len() {
        let zeile = &block[i];
        if zeile.trim().is_empty() {
            i += 1;
            return (argumente.join(" "), block[i..].to_vec());
        }
        if ist_option(zeile) {
            break;
        }
        argumente.push(zeile.trim().to_string());
        i += 1;
    }
    // Nur Optionen (oder nichts) dahinter: kein Inhalt.
    let inhalt = if i < block.len() {
        let rest = &block[i..];
        let mut k = 0;
        while k < rest.len() && (rest[k].trim().is_empty() || ist_option(&rest[k])) {
            k += 1;
        }
        if k < rest.len() {
            rest[k..].to_vec()
        } else {
            Vec::new()
        }
    } else {
        Vec::new()
    };
    (argumente.join(" "), inhalt)
}

/// `:lines: 21-`
fn ist_option(zeile: &str) -> bool {
    let ohne_einzug = zeile.trim_start();
    if !ohne_einzug.starts_with(':') {
        return false;
    }
    ohne_einzug[1..].find(':').is_some()
}

/// Die Signatur einer `literalinclude`-Anweisung samt sortierter Optionen –
/// so gibt die Vorlage sie aus, damit `:lines:` erhalten bleibt.
fn signatur_mit_optionen(name: &str, argumente: &str, block: &[String]) -> String {
    let mut zeilen = vec![if argumente.is_empty() {
        format!(".. {name}::")
    } else {
        format!(".. {name}:: {argumente}")
    }];
    let mut optionen: Vec<(String, String)> = Vec::new();
    for zeile in block {
        let ohne_einzug = zeile.trim_start();
        if !ist_option(ohne_einzug) {
            continue;
        }
        let rest = &ohne_einzug[1..];
        if let Some((schluessel, wert)) = rest.split_once(':') {
            optionen.push((schluessel.trim().to_string(), wert.trim().to_string()));
        }
    }
    optionen.sort();
    for (schluessel, wert) in optionen {
        if wert.is_empty() {
            zeilen.push(format!("   :{schluessel}:"));
        } else {
            zeilen.push(format!("   :{schluessel}: {wert}"));
        }
    }
    zeilen.join("\n")
}

/// Den Namen aus einer Signatur lesen (`.. class:: Scene` → `Scene`).
fn signatur_name(signatur: &str) -> Option<String> {
    let stelle = signatur.find(":: ")?;
    let name = signatur[stelle + 3..]
        .split('(')
        .next()
        .unwrap_or("")
        .trim();
    if name.is_empty() {
        None
    } else {
        Some(name.to_string())
    }
}

/// Den Inhalt einer Anweisung als eigene Blöcke parsen (ohne Abschnitte).
fn parse_blocke(zeilen: &[String]) -> Vec<Knoten> {
    let als_str: Vec<&str> = zeilen.iter().map(String::as_str).collect();
    let mut kinder = Vec::new();
    let mut i = 0;
    while i < als_str.len() {
        if als_str[i].trim().is_empty() {
            i += 1;
            continue;
        }
        let (knoten, verbraucht) = block_bei(&als_str, i);
        if let Some(knoten) = knoten {
            kinder.push(knoten);
        }
        i += verbraucht.max(1);
    }
    kinder
}

/// Eine Zeile um *basis* Leerzeichen kürzen.
fn entferne_einzug(zeile: &str, basis: usize) -> String {
    let mut weg = 0;
    let mut aus = zeile;
    while weg < basis {
        match aus.strip_prefix(' ') {
            Some(rest) => {
                aus = rest;
                weg += 1;
            }
            None => break,
        }
    }
    aus.to_string()
}

// ---------------------------------------------------------------------------
// Absätze.

/// Alle Absätze eines Dokuments, in der Reihenfolge der Vorlage.
pub fn absaetze(knoten: &[Knoten]) -> Vec<String> {
    absaetze_mit_abschnitten(knoten)
        .into_iter()
        .map(|(text, _)| text)
        .collect()
}

/// Alle Absätze mit dem Pfad ihrer Abschnitte (`Section > Sub-section`).
pub fn absaetze_mit_abschnitten(knoten: &[Knoten]) -> Vec<(String, Vec<String>)> {
    let mut aus = Vec::new();
    let mut abschnitte = Vec::new();
    let mut offene_titel = Vec::new();
    gehe(knoten, &mut abschnitte, &mut offene_titel, &mut aus);
    if !offene_titel.is_empty() {
        aus.push((offene_titel.join("\n\n"), abschnitte));
    }
    aus
}

fn gehe(
    knoten: &[Knoten],
    abschnitte: &mut Vec<String>,
    offene_titel: &mut Vec<String>,
    aus: &mut Vec<(String, Vec<String>)>,
) {
    for eintrag in knoten {
        match eintrag {
            Knoten::Text(text) => {
                if text.trim().is_empty() {
                    continue;
                }
                aus.push((mit_titeln(offene_titel, text), abschnitte.clone()));
            }
            Knoten::Abschnitt { titel, kinder } => {
                abschnitte.push(titel.clone());
                offene_titel.push(titel.clone());
                gehe(kinder, abschnitte, offene_titel, aus);
                abschnitte.pop();
            }
            Knoten::Block {
                signatur, kinder, ..
            } => {
                let mut teile = vec![signatur.clone()];
                for kind in kinder {
                    if let Knoten::Text(text) = kind {
                        if !text.trim().is_empty() {
                            teile.push(text.clone());
                        }
                    }
                }
                aus.push((
                    mit_titeln(offene_titel, &teile.join("\n\n")),
                    abschnitte.clone(),
                ));
                for kind in kinder {
                    if matches!(kind, Knoten::Block { .. }) {
                        gehe(std::slice::from_ref(kind), abschnitte, offene_titel, aus);
                    }
                }
            }
        }
    }
}

/// Offene Abschnittstitel vor den Absatz setzen (docutils-Regel).
fn mit_titeln(offene_titel: &mut Vec<String>, text: &str) -> String {
    if offene_titel.is_empty() {
        return text.to_string();
    }
    let mut alle = std::mem::take(offene_titel);
    alle.push(text.to_string());
    alle.join("\n\n")
}

// ---------------------------------------------------------------------------
// Definitionen (`get_python_api_docs`).

/// Ist das ein Block, der eine Definition aufstellt?
fn ist_definitionsblock(knoten: &Knoten) -> Option<(&str, Option<&str>)> {
    match knoten {
        Knoten::Block {
            name,
            signatur_name,
            ..
        } if DEFINITIONEN.contains(&name.as_str()) => Some((name, signatur_name.as_deref())),
        _ => None,
    }
}

/// Die obersten Definitionen eines Dokuments, sortiert und ohne Doppelte.
pub fn definitionen(knoten: &[Knoten]) -> Vec<String> {
    let mut namen: Vec<String> = Vec::new();
    sammle_definitionen(knoten, &mut namen);
    namen.sort();
    namen.dedup();
    namen
}

fn sammle_definitionen(knoten: &[Knoten], namen: &mut Vec<String>) {
    for eintrag in knoten {
        match eintrag {
            Knoten::Block { .. } => {
                if let Some((_, Some(name))) = ist_definitionsblock(eintrag) {
                    namen.push(name.to_string());
                }
                // Nicht absteigen: nur die obersten Definitionen zählen.
            }
            Knoten::Abschnitt { kinder, .. } => sammle_definitionen(kinder, namen),
            Knoten::Text(_) => {}
        }
    }
}

/// Eine Definition im Dokument finden und als RST-Block ausgeben.
///
/// *name* darf punktiert sein (`Scene.frame_current`): dann werden die Blöcke
/// geschachtelt gesucht, so wie `find_definition_in_doctree`.
pub fn finde_definition(knoten: &[Knoten], name: &str) -> Option<String> {
    let teile: Vec<&str> = name.split('.').collect();
    finde(knoten, &teile)
}

fn finde(knoten: &[Knoten], teile: &[&str]) -> Option<String> {
    let (kopf, rest) = teile.split_first()?;
    for eintrag in knoten {
        if let Knoten::Block {
            signatur_name,
            kinder,
            ..
        } = eintrag
        {
            if signatur_name.as_deref() != Some(*kopf) {
                continue;
            }
            if rest.is_empty() {
                return Some(absaetze(knoten_einzeln(eintrag)).join("\n\n"));
            }
            // Im Block weiter nach dem Rest suchen; ein gleichnamiger Bruder
            // weiter unten darf danach noch greifen.
            if let Some(gefunden) = finde(kinder, rest) {
                return Some(gefunden);
            }
            continue;
        }
        // Alles andere (Abschnitt, Text) transparent durchsuchen.
        if let Knoten::Abschnitt { kinder, .. } = eintrag {
            if let Some(gefunden) = finde(kinder, teile) {
                return Some(gefunden);
            }
        }
    }
    None
}

fn knoten_einzeln(knoten: &Knoten) -> &[Knoten] {
    std::slice::from_ref(knoten)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ein_absatz_ist_ein_absatz() {
        let knoten = parse("Ein Satz.\nNoch einer.\n\nZweiter Absatz.\n");
        assert_eq!(
            absaetze(&knoten),
            vec!["Ein Satz.\nNoch einer.", "Zweiter Absatz."]
        );
    }

    #[test]
    fn der_titel_wandert_in_den_naechsten_absatz() {
        let text = "Kapitel\n=======\n\nDer Text.\n\nUnterkapitel\n------------\n\nMehr Text.\n";
        let absaetze = absaetze_mit_abschnitten(&parse(text));
        assert_eq!(absaetze.len(), 2);
        assert_eq!(absaetze[0].0, "Kapitel\n\nDer Text.");
        assert_eq!(absaetze[0].1, vec!["Kapitel"]);
        assert_eq!(absaetze[1].0, "Unterkapitel\n\nMehr Text.");
        assert_eq!(absaetze[1].1, vec!["Kapitel", "Unterkapitel"]);
    }

    #[test]
    fn ein_ueberstrichener_titel_wird_erkannt() {
        let text = "*******\nTitel\n*******\n\nText.\n";
        let absaetze = absaetze_mit_abschnitten(&parse(text));
        assert_eq!(absaetze[0].0, "Titel\n\nText.");
        assert_eq!(absaetze[0].1, vec!["Titel"]);
    }

    #[test]
    fn eine_note_ohne_inhalt_verschwindet_und_mit_inhalt_bleibt_sie() {
        let text = ".. note:: Kurz und ohne Inhalt.\n\n.. warning::\n\n   Der Inhalt.\n";
        let absaetze = absaetze(&parse(text));
        assert_eq!(absaetze, vec!["Der Inhalt."]);
    }

    #[test]
    fn ein_toctree_verschwindet_vollstaendig() {
        let text = ".. toctree::\n   :maxdepth: 2\n\n   kapitel1\n   kapitel2\n\nText.\n";
        assert_eq!(absaetze(&parse(text)), vec!["Text."]);
    }

    #[test]
    fn eine_funktion_wird_ein_block_mit_signatur_und_definition() {
        let text = ".. function:: BoolProperty(name=\"\")\n\n   Gibt eine Definition zurück.\n";
        let knoten = parse(text);
        assert_eq!(knoten.len(), 1);
        match &knoten[0] {
            Knoten::Block {
                signatur,
                signatur_name,
                ..
            } => {
                assert_eq!(signatur, ".. function:: BoolProperty(name=\"\")");
                assert_eq!(signatur_name.as_deref(), Some("BoolProperty"));
            }
            anderes => panic!("unerwartet: {anderes:?}"),
        }
        assert_eq!(
            absaetze(&knoten),
            vec![".. function:: BoolProperty(name=\"\")\n\nGibt eine Definition zurück."]
        );
        assert_eq!(definitionen(&knoten), vec!["BoolProperty"]);
    }

    #[test]
    fn ein_verschachteltes_attribut_wird_gefunden() {
        let text = ".. class:: Scene\n\n   Eine Szene.\n\n   .. attribute:: frame_current\n\n      Das Bild.\n";
        let knoten = parse(text);
        assert_eq!(definitionen(&knoten), vec!["Scene"]);
        let gefunden = finde_definition(&knoten, "Scene.frame_current").expect("Attribut");
        assert_eq!(gefunden, ".. attribute:: frame_current\n\nDas Bild.");
    }

    #[test]
    fn literalinclude_behaelt_seine_optionen_sortiert() {
        let text = ".. literalinclude:: ./examples/x.py\n   :language: python\n   :lines: 21-\n";
        let knoten = parse(text);
        match &knoten[0] {
            Knoten::Block { signatur, .. } => {
                assert_eq!(
                    signatur,
                    ".. literalinclude:: ./examples/x.py\n   :language: python\n   :lines: 21-"
                );
            }
            anderes => panic!("unerwartet: {anderes:?}"),
        }
    }

    #[test]
    fn ein_literalblock_verschwindet() {
        let text = "Ein Beispiel::\n\n   code = 1\n   mehr = 2\n\nDanach.\n";
        assert_eq!(absaetze(&parse(text)), vec!["Ein Beispiel::", "Danach."]);
    }

    #[test]
    fn eine_aufzaehlung_ist_ein_absatz() {
        let text = "- eins\n- zwei\n\nDanach.\n";
        let absaetze = absaetze(&parse(text));
        assert_eq!(absaetze, vec!["- eins\n- zwei", "Danach."]);
    }

    #[test]
    fn eine_feldliste_wird_als_feldliste_ausgegeben() {
        let text = ":Zeile 1: Wert\n:Zeile 2: Noch einer\n\nDanach.\n";
        let absaetze = absaetze(&parse(text));
        assert_eq!(
            absaetze,
            vec![":Zeile 1: Wert\n:Zeile 2: Noch einer", "Danach."]
        );
    }

    #[test]
    fn ein_kommentar_bleibt_als_quelltext_stehen() {
        let text = ".. _ein-ziel:\n\n.. Ein Kommentar.\n\nText.\n";
        let absaetze = absaetze(&parse(text));
        assert_eq!(
            absaetze,
            vec![".. _ein-ziel:", ".. Ein Kommentar.", "Text."]
        );
    }

    #[test]
    fn eine_unbekannte_anweisung_behaelt_ihren_quelltext() {
        let text =
            ".. figure:: /images/x.webp\n   :align: right\n\n   Die Bildunterschrift.\n\nText.\n";
        let absaetze = absaetze(&parse(text));
        assert_eq!(absaetze.len(), 2);
        assert!(
            absaetze[0].starts_with(".. figure:: /images/x.webp"),
            "{}",
            absaetze[0]
        );
        assert_eq!(absaetze[1], "Text.");
    }

    #[test]
    fn die_stufen_folgen_der_reihenfolge_der_schmuckzeichen() {
        // `=` ist die erste Stufe, `-` die zweite, `~` die dritte – egal wie
        // lang die Striche sind.
        let text = "Kapitel A\n=========\n\nIm Kapitel.\n\nTeil B\n------\n\nIm Teil.\n\n\
                    Absatz C\n~~~~~~~~\n\nIm Absatz.\n\nTeil D\n------\n\nWieder im Teil.\n";
        let absaetze = absaetze_mit_abschnitten(&parse(text));
        assert_eq!(absaetze.len(), 4, "{absaetze:?}");
        assert_eq!(absaetze[0].1, vec!["Kapitel A"]);
        assert_eq!(absaetze[1].1, vec!["Kapitel A", "Teil B"]);
        assert_eq!(absaetze[2].1, vec!["Kapitel A", "Teil B", "Absatz C"]);
        // Zurück auf die zweite Stufe: der dritte Abschnitt („Absatz C“)
        // endet, „Teil D“ steht wieder neben „Teil B“.
        assert_eq!(absaetze[3].1, vec!["Kapitel A", "Teil D"]);
        assert_eq!(absaetze[3].0, "Teil D\n\nWieder im Teil.");
    }

    #[test]
    fn ein_zu_kurzer_strich_ist_kein_titel() {
        // docutils verlangt mindestens zwei Zeichen; `A\n=` bleibt Text.
        let absaetze = absaetze_mit_abschnitten(&parse("A\n=\n\nWeiter.\n"));
        assert_eq!(absaetze.len(), 2);
        assert!(absaetze[0].1.is_empty(), "{absaetze:?}");
    }
}
