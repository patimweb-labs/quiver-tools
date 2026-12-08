// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! HTML zu Text (Kurzspeicherauszüge).
//!
//! Die Dump-Liste und die Zusammenfassung eines Dumps (`…/dump/<id>/summary`)
//! antworten mit HTML. Ein Agent kann damit nichts anfangen: er braucht den
//! Text. Dieses Modul macht aus HTML reinen Text – ohne Abhängigkeit, ohne
//! Zustand, unit-getestet.
//!
//! Regeln:
//!
//! - `script` und `style` verschwinden samt Inhalt.
//! - Zellen (`td`, `th`) werden zu einem Leerzeichen, Zeilen und Absätze
//!   (`br`, `p`, `div`, `tr`, `li`, Überschriften) zu einem Zeilenumbruch.
//! - Entities (`&amp;`, `&lt;`, `&nbsp;`, `&#38;`, `&#x26;`) werden aufgelöst.
//! - Mehrfacher Leerraum wird zu einem Leerzeichen, leere Zeilen fallen weg.

/// Wie viele Zeichen eine Entity höchstens lang ist (`&#x1F600;`).
const ENTITY_MAX: usize = 10;

/// Sieht die Antwort wie eine HTML-Seite aus?
///
/// Nur dann wird sie in Text gewandelt: eine XML-Antwort enthält `<` als
/// Struktur, und ein Quelltext darf nicht angefasst werden. Geprüft wird der
/// **Anfang** des Rumpfes, denn `<html>` steht bei einer Seite vorn (davor
/// höchstens ein Dokumenttyp).
pub fn ist_html(text: &str) -> bool {
    let anfang: String = text.chars().take(200).collect::<String>().to_lowercase();
    anfang.contains("<!doctype html") || anfang.contains("<html")
}

/// HTML zu Text.
pub fn text(html: &str) -> String {
    let zeichen: Vec<char> = html.chars().collect();
    let mut roh = String::with_capacity(html.len());
    let mut stelle = 0;

    while stelle < zeichen.len() {
        match zeichen[stelle] {
            '<' => {
                let Some((name, nach)) = element_bis(&zeichen, stelle + 1) else {
                    // Ein `<` ohne `>` ist Text, kein Element.
                    roh.push_str(&zeichen[stelle..].iter().collect::<String>());
                    break;
                };
                stelle = nach;
                if ist_versteckt(&name) {
                    stelle = nach_verstecktem_inhalt(&zeichen, stelle, &element_name(&name));
                    continue;
                }
                match umbruch(&name) {
                    Umbruch::Zeile => roh.push('\n'),
                    Umbruch::Zelle => roh.push(' '),
                    Umbruch::Nichts => {}
                }
            }
            '&' => match entity_bis(&zeichen, stelle + 1) {
                Some((name, nach)) => {
                    roh.push_str(&entity(&name));
                    stelle = nach;
                }
                None => {
                    roh.push('&');
                    stelle += 1;
                }
            },
            sonst => {
                roh.push(sonst);
                stelle += 1;
            }
        }
    }

    // Zeilenweise: Leerraum zusammenfassen und leere Zeilen weglassen.
    let mut zeilen = Vec::new();
    for zeile in roh.lines() {
        let sauber = zeile.split_whitespace().collect::<Vec<_>>().join(" ");
        if !sauber.is_empty() {
            zeilen.push(sauber);
        }
    }
    zeilen.join("\n")
}

/// Liest bis zum `>` und liefert den Inhalt dazwischen und die Stelle danach.
fn element_bis(zeichen: &[char], ab: usize) -> Option<(String, usize)> {
    let mut name = String::new();
    for (versatz, zeichen) in zeichen.iter().enumerate().skip(ab) {
        if *zeichen == '>' {
            return Some((name, versatz + 1));
        }
        name.push(*zeichen);
    }
    None
}

/// Liest bis zum `;` und liefert den Inhalt dazwischen und die Stelle danach.
fn entity_bis(zeichen: &[char], ab: usize) -> Option<(String, usize)> {
    let mut name = String::new();
    for (versatz, zeichen) in zeichen.iter().enumerate().skip(ab) {
        if *zeichen == ';' {
            return Some((name, versatz + 1));
        }
        if versatz - ab >= ENTITY_MAX || zeichen.is_whitespace() || *zeichen == '<' {
            return None;
        }
        name.push(*zeichen);
    }
    None
}

/// Hinter `script`/`style` springen: bis zum schließenden Element und darüber
/// hinaus.
fn nach_verstecktem_inhalt(zeichen: &[char], ab: usize, element: &str) -> usize {
    let ende: Vec<char> = format!("</{element}").chars().collect();
    let mut stelle = ab;
    while stelle + ende.len() <= zeichen.len() {
        let passt = zeichen[stelle..stelle + ende.len()]
            .iter()
            .zip(&ende)
            .all(|(a, b)| a.eq_ignore_ascii_case(b));
        if passt {
            // Über das `>` des schließenden Elements hinaus.
            return match zeichen[stelle..].iter().position(|zeichen| *zeichen == '>') {
                Some(versatz) => stelle + versatz + 1,
                None => zeichen.len(),
            };
        }
        stelle += 1;
    }
    zeichen.len()
}

/// Was ein Element im Text hinterlässt.
enum Umbruch {
    Zeile,
    Zelle,
    Nichts,
}

/// Der Elementname ohne Schrägstrich und ohne Attribute, klein.
fn element_name(name: &str) -> String {
    name.trim_start_matches('/')
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim_end_matches('/')
        .to_lowercase()
}

/// `script` und `style` tragen nur Code – ihr Inhalt wird nicht gelesen.
fn ist_versteckt(name: &str) -> bool {
    // Nur das öffnende Element schaltet den Inhalt ab.
    if name.trim_start().starts_with('/') {
        return false;
    }
    let element = element_name(name);
    element == "script" || element == "style"
}

/// Der Umbruch zu einem Element.
fn umbruch(name: &str) -> Umbruch {
    let element = element_name(name);
    if element.is_empty() {
        return Umbruch::Nichts;
    }
    match element.as_str() {
        "br" | "p" | "div" | "tr" | "li" | "ul" | "ol" | "table" | "pre" | "hr" => Umbruch::Zeile,
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "blockquote" => Umbruch::Zeile,
        "td" | "th" => Umbruch::Zelle,
        _ => Umbruch::Nichts,
    }
}

/// Eine Entity auflösen; Unbekanntes bleibt stehen.
fn entity(name: &str) -> String {
    let klein = name.to_ascii_lowercase();
    match klein.as_str() {
        "amp" => "&".to_string(),
        "lt" => "<".to_string(),
        "gt" => ">".to_string(),
        "quot" => "\"".to_string(),
        "apos" => "'".to_string(),
        "nbsp" => " ".to_string(),
        "ndash" => "–".to_string(),
        "mdash" => "—".to_string(),
        "hellip" => "…".to_string(),
        "auml" => "ä".to_string(),
        "ouml" => "ö".to_string(),
        "uuml" => "ü".to_string(),
        "szlig" => "ß".to_string(),
        zahl => {
            let zeichen = if let Some(hex) = zahl.strip_prefix("#x") {
                u32::from_str_radix(hex, 16).ok()
            } else if let Some(dezimal) = zahl.strip_prefix('#') {
                dezimal.parse::<u32>().ok()
            } else {
                None
            };
            match zeichen.and_then(char::from_u32) {
                Some(zeichen) => zeichen.to_string(),
                None => format!("&{name};"),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reiner_text_bleibt_wie_er_ist() {
        assert_eq!(text("MESSAGE_TYPE_UNKNOWN"), "MESSAGE_TYPE_UNKNOWN");
        assert_eq!(text(""), "");
    }

    #[test]
    fn elemente_verschwinden_und_zellen_trennen() {
        let html = "<table><tr><td>Laufzeitfehler</td><td>PERFORM_NOT_FOUND</td></tr>\
                    <tr><td>Benutzer</td><td>DEVELOPER</td></tr></table>";
        assert_eq!(
            text(html),
            "Laufzeitfehler PERFORM_NOT_FOUND\nBenutzer DEVELOPER"
        );
        // Absätze und Umbrüche werden zu Zeilen.
        assert_eq!(text("<p>eins</p><p>zwei<br/>drei</p>"), "eins\nzwei\ndrei");
    }

    #[test]
    fn entities_werden_aufgeloest() {
        assert_eq!(text("a &amp; b &lt;x&gt; &nbsp;y"), "a & b <x> y");
        assert_eq!(text("Gr&#252;&#xDF;e"), "Grüße");
        // Unbekanntes bleibt stehen, ein nacktes `&` auch.
        assert_eq!(text("A & B"), "A & B");
        assert_eq!(text("&gibtsnicht;"), "&gibtsnicht;");
    }

    #[test]
    fn skripte_und_stile_verschwinden_mit_ihrem_inhalt() {
        let html = "<style>td { color: red }</style><p>Text</p><script>alert(1)</script>";
        assert_eq!(text(html), "Text");
        // Auch mit Attributen und in Großschreibung.
        assert_eq!(
            text("<STYLE type=\"text/css\">.a{}</STYLE>innen<Script>x</Script>"),
            "innen"
        );
    }

    #[test]
    fn ein_abgebrochenes_element_wirft_den_rest_nicht_weg() {
        assert_eq!(text("vorher <b"), "vorher <b");
    }

    #[test]
    fn leerer_zeilen_bleiben_weg() {
        assert_eq!(
            text("<p></p>\n\n<p>eins</p>\n\n\n<p>zwei</p>"),
            "eins\nzwei"
        );
    }
}
