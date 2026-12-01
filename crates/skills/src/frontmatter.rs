// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Das YAML-Frontmatter einer `SKILL.md` – nur so viel, wie die
//! Agent-Skills-Spezifikation verlangt.
//!
//! Gelesen werden Felder auf oberster Ebene (`schluessel: wert`), Werte in
//! einfachen oder doppelten Anführungszeichen und Blocktexte (`|` und `>`).
//! Verschachtelte Felder (`metadata:` in `skills/engineering/pr`) werden
//! übersprungen: sie sagen nichts über Name und Zweck eines Skills.
//!
//! Die Datei wird **zweimal** benutzt: vom Build-Skript, das damit den
//! eingebetteten Katalog prüft (`build.rs` bindet sie mit `#[path]` ein), und
//! vom Programm selbst. Eine Regel, zwei Benutzer – darum steht hier kein
//! Projektcode.

/// Name und Beschreibung aus dem Frontmatter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frontmatter {
    pub name: String,
    pub description: String,
}

/// Alle Felder auf oberster Ebene, in der Reihenfolge der Datei.
///
/// Leere Werte fehlen in der Liste. Ohne einleitendes `---` ist das Ergebnis
/// leer.
pub fn felder(text: &str) -> Vec<(String, String)> {
    let vereinheitlicht = text.replace("\r\n", "\n");
    let zeilen: Vec<&str> = vereinheitlicht.lines().collect();
    let mut aus = Vec::new();
    if zeilen.first().map(|zeile| zeile.trim_end()) != Some("---") {
        return aus;
    }

    let mut i = 1;
    while i < zeilen.len() {
        let zeile = zeilen[i];
        if zeile.trim_end() == "---" {
            break;
        }
        if zeile.trim().is_empty() || zeile.starts_with(' ') || zeile.starts_with('\t') {
            i += 1;
            continue;
        }
        let Some((schluessel, wert)) = zeile.split_once(':') else {
            i += 1;
            continue;
        };
        let schluessel = schluessel.trim().to_string();
        let wert = wert.trim();

        // Blocktext: die folgenden, eingerückten Zeilen gehören dazu.
        if wert.starts_with('|') || wert.starts_with('>') {
            let literal = wert.starts_with('|');
            let mut gesammelt: Vec<String> = Vec::new();
            i += 1;
            while i < zeilen.len() {
                let folge = zeilen[i];
                if folge.trim_end() == "---" {
                    break;
                }
                let eingerueckt = folge.starts_with(' ') || folge.starts_with('\t');
                if !eingerueckt && !folge.trim().is_empty() {
                    break;
                }
                gesammelt.push(folge.trim_start().to_string());
                i += 1;
            }
            let text = if literal {
                gesammelt.join("\n")
            } else {
                gesammelt.join(" ")
            };
            let text = text.trim().to_string();
            if !text.is_empty() {
                aus.push((schluessel, text));
            }
            continue;
        }

        let wert = entquoten(wert);
        if !wert.is_empty() {
            aus.push((schluessel, wert));
        }
        i += 1;
    }
    aus
}

/// Name und Beschreibung, falls beide da sind.
pub fn lesen(text: &str) -> Option<Frontmatter> {
    let felder = felder(text);
    let wert = |name: &str| {
        felder
            .iter()
            .find(|(schluessel, _)| schluessel == name)
            .map(|(_, wert)| wert.trim().to_string())
            .filter(|wert| !wert.is_empty())
    };
    Some(Frontmatter {
        name: wert("name")?,
        description: wert("description")?,
    })
}

/// Ein Wert ohne umschließende Anführungszeichen, mit aufgelösten Escapes.
fn entquoten(wert: &str) -> String {
    let wert = wert.trim();
    if wert.len() >= 2 && wert.starts_with('"') && wert.ends_with('"') {
        let innen = &wert[1..wert.len() - 1];
        let mut aus = String::with_capacity(innen.len());
        let mut zeichen = innen.chars();
        while let Some(aktuell) = zeichen.next() {
            if aktuell != '\\' {
                aus.push(aktuell);
                continue;
            }
            match zeichen.next() {
                Some('n') => aus.push('\n'),
                Some('t') => aus.push('\t'),
                Some('r') => aus.push('\r'),
                Some(sonst) => aus.push(sonst),
                None => {}
            }
        }
        return aus;
    }
    if wert.len() >= 2 && wert.starts_with('\'') && wert.ends_with('\'') {
        return wert[1..wert.len() - 1].replace("''", "'");
    }
    wert.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const BEISPIEL: &str = "---\nname: implement\ndescription: \"Implement a piece of work\"\n\
                           disable-model-invocation: true\n---\n\n# Implement\n";

    #[test]
    fn name_und_beschreibung_werden_gelesen() {
        let frontmatter = lesen(BEISPIEL).expect("Frontmatter");
        assert_eq!(frontmatter.name, "implement");
        assert_eq!(frontmatter.description, "Implement a piece of work");
    }

    #[test]
    fn einfache_anfuehrungszeichen_und_doppelte_werden_aufgeloest() {
        let text = "---\nname: 'a''b'\ndescription: \"x: \\\"y\\\"\"\n---\n";
        let frontmatter = lesen(text).expect("Frontmatter");
        assert_eq!(frontmatter.name, "a'b");
        assert_eq!(frontmatter.description, "x: \"y\"");
    }

    #[test]
    fn ein_doppelpunkt_im_wert_bleibt_im_wert() {
        let text = "---\nname: pr\ndescription: Use when writing a PR body: short.\n---\n";
        assert_eq!(
            lesen(text).unwrap().description,
            "Use when writing a PR body: short."
        );
    }

    #[test]
    fn blocktexte_werden_zusammengefasst() {
        let gefaltet = "---\nname: a\ndescription: >\n  Erste Zeile\n  zweite Zeile\n---\n";
        assert_eq!(
            lesen(gefaltet).unwrap().description,
            "Erste Zeile zweite Zeile"
        );
        let literal = "---\nname: a\ndescription: |\n  Zeile eins\n  Zeile zwei\n---\n";
        assert_eq!(
            lesen(literal).unwrap().description,
            "Zeile eins\nZeile zwei"
        );
    }

    #[test]
    fn verschachtelte_felder_werden_uebersprungen() {
        let text =
            "---\nname: pr\ndescription: kurz\nmetadata:\n  credits:\n    author: jemand\n---\n";
        let frontmatter = lesen(text).unwrap();
        assert_eq!(frontmatter.name, "pr");
        assert_eq!(frontmatter.description, "kurz");
        let felder = felder(text);
        assert_eq!(
            felder
                .iter()
                .map(|(name, _)| name.as_str())
                .collect::<Vec<_>>(),
            vec!["name", "description"]
        );
    }

    #[test]
    fn ohne_frontmatter_und_ohne_pflichtfelder_gibt_es_nichts() {
        assert!(lesen("# nur Text\n").is_none());
        assert!(lesen("---\nname: a\n---\n").is_none());
        assert!(lesen("---\ndescription: a\n---\n").is_none());
        assert!(lesen("---\nname:\ndescription:\n---\n").is_none());
        // Ein Ende ohne Anfang ist kein Frontmatter.
        assert!(lesen("name: a\n---\n").is_none());
    }
}
