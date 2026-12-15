// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Aus einer Antwort wird Text für ein Modell (ADR 0022 §2) – reine
//! Funktionen, ohne Netz.
//!
//! | Inhaltsart | Ergebnis |
//! |---|---|
//! | HTML | Modus `article`: Hauptinhalt (Readability) als Markdown; findet Readability nichts Brauchbares, die ganze Seite. Modus `page`: die ganze Seite ohne Skripte und Stile. Modus `raw`: das HTML selbst |
//! | PDF | der Text aller Seiten |
//! | Text, JSON, XML, Markdown, CSV | unverändert |
//! | alles andere | Fehler (Bilder, Archive …) |
//!
//! Links werden vorher absolut gemacht, damit ein Agent ihnen folgen kann.

use dom_query::Document;
use url::Url;

use crate::abruf::Geladen;
use crate::fehler::Fehler;

/// Wie eine HTML-Seite gelesen wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Modus {
    /// Nur der Hauptinhalt (Artikel, Doku-Seite).
    #[default]
    Artikel,
    /// Die ganze Seite mit Navigation, ohne Skripte und Stile.
    Seite,
    /// Der Inhalt, wie er kam.
    Roh,
}

impl Modus {
    pub fn name(self) -> &'static str {
        match self {
            Modus::Artikel => "article",
            Modus::Seite => "page",
            Modus::Roh => "raw",
        }
    }
}

/// Ein gelesenes Dokument.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dokument {
    pub url: Url,
    pub titel: Option<String>,
    /// Was es war: `HTML (article)`, `PDF`, `text/plain` …
    pub art: String,
    pub text: String,
}

/// Ab so vielen Zeichen gilt das, was Readability findet, als Hauptinhalt.
const MIN_ARTIKEL: usize = 200;

/// Eine geladene Antwort lesen.
pub fn dokument(geladen: &Geladen, modus: Modus) -> Result<Dokument, Fehler> {
    let art = geladen.art.as_str();
    if art == "application/pdf" || (art.is_empty() && geladen.inhalt.starts_with(b"%PDF-")) {
        return Ok(Dokument {
            url: geladen.url.clone(),
            titel: None,
            art: "PDF".into(),
            text: pdf_text(&geladen.inhalt)?,
        });
    }
    let text = dekodieren(
        &geladen.inhalt,
        geladen.zeichensatz.as_deref(),
        ist_html(art),
    );
    if ist_html(art) || (art.is_empty() && sieht_aus_wie_html(&text)) {
        if modus == Modus::Roh {
            return Ok(Dokument {
                url: geladen.url.clone(),
                titel: None,
                art: "HTML (raw)".into(),
                text,
            });
        }
        let (titel, markdown, genommen) = html_lesen(&text, &geladen.url, modus);
        return Ok(Dokument {
            url: geladen.url.clone(),
            titel,
            art: format!("HTML ({})", genommen.name()),
            text: markdown,
        });
    }
    if ist_text(art) || art.is_empty() {
        return Ok(Dokument {
            url: geladen.url.clone(),
            titel: None,
            art: if art.is_empty() {
                "text".into()
            } else {
                art.into()
            },
            text,
        });
    }
    Err(Fehler::Binaer(art.to_string()))
}

fn ist_html(art: &str) -> bool {
    art == "text/html" || art == "application/xhtml+xml"
}

fn ist_text(art: &str) -> bool {
    art.starts_with("text/")
        || art.ends_with("+json")
        || art.ends_with("+xml")
        || matches!(
            art,
            "application/json"
                | "application/xml"
                | "application/javascript"
                | "application/x-yaml"
                | "application/yaml"
                | "application/toml"
                | "application/rss+xml"
                | "application/atom+xml"
        )
}

fn sieht_aus_wie_html(text: &str) -> bool {
    let anfang: String = text.trim_start().chars().take(200).collect();
    let anfang = anfang.to_ascii_lowercase();
    anfang.starts_with("<!doctype html") || anfang.starts_with("<html")
}

/// Bytes in Text: Zeichensatz aus der Kopfzeile, bei HTML sonst aus
/// `<meta charset>`, sonst UTF-8 (fehlerhafte Bytes werden ersetzt).
pub fn dekodieren(bytes: &[u8], zeichensatz: Option<&str>, html: bool) -> String {
    let aus_meta = || {
        if !html {
            return None;
        }
        let kopf = String::from_utf8_lossy(&bytes[..bytes.len().min(2048)]).to_ascii_lowercase();
        let stelle = kopf.find("charset=")? + "charset=".len();
        let rest = kopf[stelle..].trim_start_matches(['"', '\'']);
        let ende = rest
            .find(|zeichen: char| {
                !(zeichen.is_ascii_alphanumeric() || zeichen == '-' || zeichen == '_')
            })
            .unwrap_or(rest.len());
        Some(rest[..ende].to_string())
    };
    let kodierung = zeichensatz
        .map(str::to_string)
        .or_else(aus_meta)
        .and_then(|name| encoding_rs::Encoding::for_label(name.as_bytes()))
        .unwrap_or(encoding_rs::UTF_8);
    let (text, _, _) = kodierung.decode(bytes);
    text.into_owned()
}

/// HTML lesen: Titel, Markdown und welcher Modus es am Ende war.
pub fn html_lesen(html: &str, url: &Url, modus: Modus) -> (Option<String>, String, Modus) {
    let absolut = links_absolut(html, url);
    if modus == Modus::Artikel {
        if let Some((titel, markdown)) = artikel(&absolut, url) {
            return (titel, markdown, Modus::Artikel);
        }
    }
    let dokument = Document::from(absolut.as_str());
    let titel = Some(dokument.select("title").text().trim().to_string()).filter(|t| !t.is_empty());
    let markdown = markdown(&absolut, true);
    (titel, markdown, Modus::Seite)
}

fn artikel(html: &str, url: &Url) -> Option<(Option<String>, String)> {
    let mut leser = dom_smoothie::Readability::new(html, Some(url.as_str()), None).ok()?;
    let artikel = leser.parse().ok()?;
    if artikel.text_content.trim().chars().count() < MIN_ARTIKEL {
        return None;
    }
    let titel = Some(artikel.title.trim().to_string()).filter(|titel| !titel.is_empty());
    let mut text = markdown(&artikel.content, false);
    let mut kopf = Vec::new();
    if let Some(autor) = artikel.byline.filter(|autor| !autor.trim().is_empty()) {
        kopf.push(format!("By: {}", autor.trim()));
    }
    if let Some(datum) = artikel
        .published_time
        .filter(|datum| !datum.trim().is_empty())
    {
        kopf.push(format!("Published: {}", datum.trim()));
    }
    if !kopf.is_empty() {
        text = format!("{}\n\n{text}", kopf.join(" · "));
    }
    Some((titel, text))
}

fn markdown(html: &str, ganze_seite: bool) -> String {
    let mut weglassen = vec![
        "script", "style", "noscript", "template", "svg", "canvas", "iframe", "object", "embed",
        "head",
    ];
    if ganze_seite {
        weglassen.extend(["form", "button", "select", "input", "dialog"]);
    }
    let wandler = htmd::HtmlToMarkdown::builder().skip_tags(weglassen).build();
    let roh = wandler.convert(html).unwrap_or_default();
    leerzeilen_zusammenfassen(&roh)
}

/// Höchstens eine Leerzeile am Stück, keine Leerzeichen am Zeilenende.
fn leerzeilen_zusammenfassen(text: &str) -> String {
    let mut aus = String::with_capacity(text.len());
    let mut leer = 0;
    for zeile in text.lines() {
        let zeile = zeile.trim_end();
        if zeile.is_empty() {
            leer += 1;
            if leer > 1 {
                continue;
            }
        } else {
            leer = 0;
        }
        aus.push_str(zeile);
        aus.push('\n');
    }
    aus.trim().to_string()
}

/// `href` und `src` relativ zur Seite auflösen (auch über `<base href>`).
fn links_absolut(html: &str, url: &Url) -> String {
    let dokument = Document::from(html);
    let basis = dokument
        .select("base[href]")
        .attr("href")
        .and_then(|href| url.join(href.as_ref()).ok())
        .unwrap_or_else(|| url.clone());
    for (auswahl, attribut) in [("a[href]", "href"), ("img[src]", "src")] {
        for knoten in dokument.select(auswahl).nodes() {
            if let Some(wert) = knoten.attr(attribut) {
                if let Ok(absolut) = basis.join(wert.trim()) {
                    knoten.set_attr(attribut, absolut.as_str());
                }
            }
        }
    }
    dokument.html().to_string()
}

/// Ein Link einer Seite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub text: String,
    pub url: Url,
}

/// Alle Links einer Seite, absolut, ohne Fragment, ohne Dubletten, in der
/// Reihenfolge der Seite. Nur `http` und `https`.
pub fn links(html: &str, url: &Url) -> Vec<Link> {
    let dokument = Document::from(html);
    let basis = dokument
        .select("base[href]")
        .attr("href")
        .and_then(|href| url.join(href.as_ref()).ok())
        .unwrap_or_else(|| url.clone());
    let mut gesehen = std::collections::HashSet::new();
    let mut liste = Vec::new();
    for knoten in dokument.select("a[href]").nodes() {
        let Some(href) = knoten.attr("href") else {
            continue;
        };
        let Ok(mut ziel) = basis.join(href.trim()) else {
            continue;
        };
        if !matches!(ziel.scheme(), "http" | "https") {
            continue;
        }
        ziel.set_fragment(None);
        if !gesehen.insert(ziel.to_string()) {
            continue;
        }
        let text = knoten
            .text()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let text = if text.is_empty() {
            knoten
                .attr("title")
                .or_else(|| knoten.attr("aria-label"))
                .map(|t| t.trim().to_string())
                .unwrap_or_default()
        } else {
            text
        };
        liste.push(Link { text, url: ziel });
    }
    liste
}

/// Der Text eines PDF. `pdf-extract` kann an kaputten Dateien in Panik
/// geraten; das wird zu einem Fehler statt zum Absturz.
pub fn pdf_text(bytes: &[u8]) -> Result<String, Fehler> {
    let ergebnis = std::panic::catch_unwind(|| pdf_extract::extract_text_from_mem(bytes));
    match ergebnis {
        Ok(Ok(text)) => {
            let text = leerzeilen_zusammenfassen(&text);
            if text.is_empty() {
                Err(Fehler::Pdf(
                    "it contains no text layer (probably scanned images)".into(),
                ))
            } else {
                Ok(text)
            }
        }
        Ok(Err(fehler)) => Err(Fehler::Pdf(fehler.to_string())),
        Err(_) => Err(Fehler::Pdf(
            "the file is damaged or uses an unsupported feature".into(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url() -> Url {
        Url::parse("https://example.com/blog/beitrag").unwrap()
    }

    fn geladen(art: &str, inhalt: &str) -> Geladen {
        Geladen {
            url: url(),
            art: art.into(),
            zeichensatz: None,
            inhalt: inhalt.as_bytes().to_vec(),
        }
    }

    const ARTIKEL: &str = r#"<!doctype html><html><head><title>Ein Beitrag – Blog</title>
<script>var geheim = 1;</script><style>body{}</style></head><body>
<nav><a href="/">Start</a> <a href="/kontakt">Kontakt</a></nav>
<article><h1>Ein Beitrag</h1>
<p>Dies ist der erste Absatz des Beitrags mit genug Text, damit die Leseansicht ihn als Hauptinhalt erkennt. Er erzählt von Rust, MCP und quiver.</p>
<p>Der zweite Absatz verweist auf <a href="../doku/start.html">die Dokumentation</a> und hat ebenfalls ausreichend viel Text, um gezählt zu werden, und noch ein paar Wörter mehr.</p>
<p>Ein dritter Absatz rundet das Ganze ab, damit wirklich genug Inhalt für Readability vorhanden ist, auch mit strengen Grenzen.</p>
</article>
<footer>Impressum · Datenschutz</footer></body></html>"#;

    #[test]
    fn artikel_wird_markdown_ohne_skript_mit_absoluten_links() {
        let dok = dokument(&geladen("text/html", ARTIKEL), Modus::Artikel).unwrap();
        assert_eq!(dok.art, "HTML (article)");
        assert!(dok.titel.as_deref().unwrap().contains("Ein Beitrag"));
        assert!(dok.text.contains("erste Absatz"), "{}", dok.text);
        assert!(
            dok.text.contains("(https://example.com/doku/start.html)"),
            "{}",
            dok.text
        );
        assert!(!dok.text.contains("geheim"));
        assert!(!dok.text.contains("Impressum"), "{}", dok.text);
    }

    #[test]
    fn seite_behaelt_navigation_und_wirft_skripte_weg() {
        let dok = dokument(&geladen("text/html", ARTIKEL), Modus::Seite).unwrap();
        assert_eq!(dok.art, "HTML (page)");
        assert_eq!(dok.titel.as_deref(), Some("Ein Beitrag – Blog"));
        assert!(
            dok.text.contains("[Kontakt](https://example.com/kontakt)"),
            "{}",
            dok.text
        );
        assert!(dok.text.contains("Impressum"));
        assert!(!dok.text.contains("geheim"));
        assert!(!dok.text.contains("body{}"));
    }

    #[test]
    fn kurze_seite_faellt_auf_die_ganze_seite_zurueck() {
        let html = "<html><head><title>Kurz</title></head><body><p>Hallo</p></body></html>";
        let dok = dokument(&geladen("text/html", html), Modus::Artikel).unwrap();
        assert_eq!(dok.art, "HTML (page)");
        assert_eq!(dok.text, "Hallo");
    }

    #[test]
    fn roh_gibt_das_html() {
        let dok = dokument(&geladen("text/html", ARTIKEL), Modus::Roh).unwrap();
        assert_eq!(dok.text, ARTIKEL);
    }

    #[test]
    fn text_und_json_bleiben_unveraendert_binaeres_nicht() {
        let dok = dokument(&geladen("application/json", "{\"a\":1}"), Modus::Artikel).unwrap();
        assert_eq!(dok.text, "{\"a\":1}");
        assert_eq!(dok.art, "application/json");
        assert!(matches!(
            dokument(&geladen("image/png", "x"), Modus::Artikel),
            Err(Fehler::Binaer(_))
        ));
    }

    #[test]
    fn zeichensatz_aus_kopf_oder_meta() {
        let latin = [b'M', 0xfc, b'n', b'z', b'e'];
        assert_eq!(dekodieren(&latin, Some("iso-8859-1"), false), "Münze");
        let mut html = b"<html><head><meta charset=\"windows-1252\"></head><body>".to_vec();
        html.extend_from_slice(&latin);
        assert!(dekodieren(&html, None, true).contains("Münze"));
        assert_eq!(dekodieren("Grüße".as_bytes(), None, false), "Grüße");
    }

    #[test]
    fn links_sind_absolut_eindeutig_und_nur_http() {
        let html = r##"<html><body>
<a href="/a">A</a> <a href="/a#oben">A nochmal</a> <a href="https://andere.de/x"> X  Y </a>
<a href="mailto:a@b.de">Mail</a> <a href="javascript:void(0)">JS</a>
<a href="b" title="Bee"></a></body></html>"##;
        let liste = links(html, &url());
        let paare: Vec<(String, String)> = liste
            .iter()
            .map(|link| (link.text.clone(), link.url.to_string()))
            .collect();
        assert_eq!(
            paare,
            vec![
                ("A".into(), "https://example.com/a".into()),
                ("X Y".into(), "https://andere.de/x".into()),
                ("Bee".into(), "https://example.com/blog/b".into()),
            ]
        );
    }

    #[test]
    fn kaputtes_pdf_ist_ein_fehler_kein_absturz() {
        assert!(matches!(pdf_text(b"%PDF-1.4 kaputt"), Err(Fehler::Pdf(_))));
    }
}
