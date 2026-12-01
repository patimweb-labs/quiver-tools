// SPDX-License-Identifier: GPL-3.0-or-later
//
// Portierung von Blender Lab `blender_mcp` (Blender Authors), GPL-3.0-or-later.

//! Python-Schreibweise für die Werte, die in den Code wandern.
//!
//! Die Vorlage setzt die Parameter mit `repr()` in das Tool-Skript ein
//! (`toolcode_format_call`). Damit dasselbe Skript herauskommt, muss hier
//! dieselbe Schreibweise entstehen:
//!
//! ```text
//! Params(name='Cube')
//! Params(area_ui_type='VIEW_3D', size_limit_in_bytes=0)
//! Params(space_type='VIEW_3D', allow_edits=False)
//! None
//! ```
//!
//! `repr` einer Zeichenkette nimmt einfache Anführungszeichen und wechselt nur
//! dann auf doppelte, wenn die Zeichenkette ein `'` und kein `"` enthält –
//! genau wie CPython (`unicode_repr`).

/// Ein Parameterwert, wie ihn ein Tool-Skript erwartet.
#[derive(Debug, Clone, PartialEq)]
pub enum Wert {
    Text(String),
    Ganz(i64),
    Wahr(bool),
}

/// `repr()` einer Zeichenkette, wie CPython sie schreibt.
pub fn text_repr(text: &str) -> String {
    let hat_einfach = text.contains('\'');
    let hat_doppelt = text.contains('"');
    let quote = if hat_einfach && !hat_doppelt {
        '"'
    } else {
        '\''
    };

    let mut aus = String::with_capacity(text.len() + 2);
    aus.push(quote);
    for zeichen in text.chars() {
        if zeichen == quote || zeichen == '\\' {
            aus.push('\\');
            aus.push(zeichen);
        } else if zeichen == '\n' {
            aus.push_str("\\n");
        } else if zeichen == '\r' {
            aus.push_str("\\r");
        } else if zeichen == '\t' {
            aus.push_str("\\t");
        } else if (zeichen as u32) < 0x20 || zeichen as u32 == 0x7f {
            aus.push_str(&format!("\\x{:02x}", zeichen as u32));
        } else if zeichen.is_ascii() || !zeichen.is_control() {
            aus.push(zeichen);
        } else {
            let code = zeichen as u32;
            if code <= 0xff {
                aus.push_str(&format!("\\x{code:02x}"));
            } else if code <= 0xffff {
                aus.push_str(&format!("\\u{code:04x}"));
            } else {
                aus.push_str(&format!("\\U{code:08x}"));
            }
        }
    }
    aus.push(quote);
    aus
}

impl Wert {
    fn als_repr(&self) -> String {
        match self {
            Wert::Text(text) => text_repr(text),
            Wert::Ganz(zahl) => zahl.to_string(),
            Wert::Wahr(wahr) => {
                if *wahr {
                    "True".to_string()
                } else {
                    "False".to_string()
                }
            }
        }
    }
}

/// `Params(name='Cube', allow_edits=False)`
pub fn params(werte: &[(&str, Wert)]) -> String {
    let innen: Vec<String> = werte
        .iter()
        .map(|(name, wert)| format!("{name}={}", wert.als_repr()))
        .collect();
    format!("Params({})", innen.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn einfache_zeichenketten_stehen_in_einfachen_anfuehrungszeichen() {
        assert_eq!(text_repr("Cube"), "'Cube'");
        assert_eq!(text_repr(""), "''");
        assert_eq!(
            text_repr("Pfad/mit Leerzeichen.png"),
            "'Pfad/mit Leerzeichen.png'"
        );
    }

    /// Ein `'` in der Zeichenkette erzwingt die doppelten Anführungszeichen –
    /// wie bei CPython.
    #[test]
    fn ein_apostroph_wechselt_auf_doppelte_anfuehrungszeichen() {
        assert_eq!(text_repr("O'Brien"), "\"O'Brien\"");
        // Enthält sie beides, bleibt es beim einfachen Zeichen und wird maskiert.
        assert_eq!(text_repr("a'b\"c"), "'a\\'b\"c'");
    }

    #[test]
    fn steuerzeichen_und_umgekehrte_schraegstriche_werden_maskiert() {
        assert_eq!(text_repr("a\\b"), "'a\\\\b'");
        assert_eq!(text_repr("a\nb"), "'a\\nb'");
        assert_eq!(text_repr("a\tb"), "'a\\tb'");
        assert_eq!(text_repr("\u{1}"), "'\\x01'");
        // Umlaute bleiben stehen, so wie CPython sie schreibt.
        assert_eq!(text_repr("Grüße"), "'Grüße'");
    }

    #[test]
    fn die_params_schreibweise_ist_die_der_vorlage() {
        assert_eq!(
            params(&[("name", Wert::Text("Cube".into()))]),
            "Params(name='Cube')"
        );
        assert_eq!(
            params(&[
                ("area_ui_type", Wert::Text("VIEW_3D".into())),
                ("size_limit_in_bytes", Wert::Ganz(0)),
            ]),
            "Params(area_ui_type='VIEW_3D', size_limit_in_bytes=0)"
        );
        assert_eq!(
            params(&[
                ("space_type", Wert::Text("VIEW_3D".into())),
                ("allow_edits", Wert::Wahr(false)),
            ]),
            "Params(space_type='VIEW_3D', allow_edits=False)"
        );
        assert_eq!(
            params(&[("allow_edits", Wert::Wahr(true))]),
            "Params(allow_edits=True)"
        );
    }
}
