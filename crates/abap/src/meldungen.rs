// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Nachrichtenklassen: anlegen und Nachrichten setzen (Paket A3, Vorgabe 9).
//!
//! Eine Nachrichtenklasse spricht ADT als **XML** an:
//! `GET`/`PUT`/`POST /sap/bc/adt/messageclass/<n>` mit
//! `application/vnd.sap.adt.mc.messageclass+xml`. Jede Nachricht ist ein
//! Element `<mc:messages …/>` mit den Attributen `msgno`, `msgtext`,
//! `selfexplainatory` (SAP schreibt es so, nicht „selfExplanatory“) und
//! `documented`:
//!
//! ```xml
//! <mc:messages mc:msgno="012" mc:msgtext="Text &amp;1"
//!   mc:selfexplainatory="true" mc:documented="false" adtcore:name=""/>
//! ```
//!
//! `PUT` **ändert und ergänzt, löscht aber nie**: eine Nachricht, die im XML
//! fehlt, bleibt im System stehen. Einzelnes Löschen
//! (`DELETE …/messages/<nr>`) scheitert in A4H mit „invalid lock handle“ –
//! darum bietet das Werkzeug kein Löschen an, und die Antwort sagt es.
//!
//! Dieser Baustein ist **rein**: Text zu Text, kein Netz, kein Zustand. Er
//! prüft die Grenzen (dreistellige Nummer, Text höchstens 73 Zeichen), baut den
//! Rumpf zum Anlegen und fügt Nachrichten in das gelesene XML ein. Eingefügt
//! wird im **rohen** Text: der kleine XML-Baum aus [`crate::adt::xml`] gibt
//! Namensraum-Präfixe auf und taugt nicht als Vorlage zum Zurückschreiben.

use crate::adt::daten::Nachricht;
use crate::adt::xml::{attribut_wert, Knoten};

/// So viele Zeichen nimmt SAP für einen Nachrichtentext (`T100-TEXT`).
pub const MAX_TEXT: usize = 73;

/// Der Medientyp einer Nachrichtenklasse – zum Lesen **und** Schreiben.
pub const MEDIENTYP: &str = "application/vnd.sap.adt.mc.messageclass+xml";

/// Die Adresse der Liste; die Klasse selbst steht dahinter.
pub const PFAD: &str = "/sap/bc/adt/messageclass";

/// Die Adresse einer Nachrichtenklasse: Name klein, `/` als `%2F` (Regel 4).
pub fn url(name: &str) -> String {
    format!("{PFAD}/{}", crate::schreiben::url_name(name))
}

/// Die Nummer einer Nachricht: Ziffern, aufgefüllt auf drei Stellen.
///
/// SAP nummeriert dreistellig mit Nullen (`001`). `1` und `01` werden
/// angenommen und zu `001`; alles andere wird abgelehnt, statt es SAP zu
/// überlassen.
pub fn nummer(wert: &str) -> Result<String, String> {
    let roh = wert.trim();
    if roh.is_empty() {
        return Err("Eine Nachricht hat keine Nummer (`number`).".to_string());
    }
    if !roh.chars().all(|zeichen| zeichen.is_ascii_digit()) {
        return Err(format!(
            "Die Nummer „{roh}“ besteht nicht nur aus Ziffern – SAP-Nummern sind dreistellig, \
             z. B. 001."
        ));
    }
    if roh.chars().count() > 3 {
        return Err(format!(
            "Die Nummer „{roh}“ ist länger als drei Stellen – SAP-Nummern sind dreistellig, \
             z. B. 001."
        ));
    }
    Ok(format!("{roh:0>3}"))
}

/// Der Text einer Nachricht, auf 73 Zeichen geprüft (Regel: Vorgabe 9).
///
/// Zeilenumbrüche und mehrfacher Leerraum werden zu einem Leerzeichen: der
/// Text steht in einem XML-Attribut, und SAP normalisiert ihn dort ohnehin.
pub fn text(wert: &str) -> Result<String, String> {
    let sauber = wert.split_whitespace().collect::<Vec<_>>().join(" ");
    if sauber.is_empty() {
        return Err(
            "Eine Nachricht hat keinen Text (`text`) – ADT legt sie dann leer an.".to_string(),
        );
    }
    let laenge = sauber.chars().count();
    if laenge > MAX_TEXT {
        return Err(format!(
            "Der Nachrichtentext ist {laenge} Zeichen lang, erlaubt sind {MAX_TEXT}: „{sauber}“. \
             Es wurde nichts geschrieben."
        ));
    }
    Ok(sauber)
}

/// Der Rumpf für `abap_messageclass_create` (`POST /sap/bc/adt/messageclass`).
pub fn anlege_rumpf(name: &str, paket: &str, beschreibung: &str, sprache: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<mc:messageClass xmlns:mc=\"http://www.sap.com/adt/MessageClass\" \
xmlns:adtcore=\"http://www.sap.com/adt/core\"\n\
  adtcore:name=\"{name}\" adtcore:type=\"MSAG/N\" adtcore:description=\"{beschreibung}\"\n\
  adtcore:language=\"{sprache}\" adtcore:masterLanguage=\"{sprache}\">\n\
  <adtcore:packageRef adtcore:name=\"{paket}\"/>\n\
</mc:messageClass>",
        name = attribut_wert(name),
        beschreibung = attribut_wert(beschreibung),
        sprache = attribut_wert(sprache),
        paket = attribut_wert(paket),
    )
}

/// Die Nachrichten in das gelesene XML einsetzen oder ergänzen.
///
/// Eine vorhandene Nummer wird **ersetzt**, eine fehlende vor dem schließenden
/// Wurzelelement **ergänzt**. Nachrichten, die nicht genannt sind, bleiben
/// unangetastet stehen – `PUT` löscht nicht (Vorgabe 9).
pub fn setzen(xml: &str, aenderungen: &[Nachricht]) -> Result<String, String> {
    if aenderungen.is_empty() {
        return Err("Es wurde keine Nachricht übergeben (`messages` ist leer).".to_string());
    }
    Knoten::parse(xml)
        .map_err(|fehler| format!("Das XML der Nachrichtenklasse ist nicht lesbar: {fehler}"))?;

    let vorhandene = stellen(xml);
    let praefix = vorhandene
        .first()
        .map(|stelle| praefix_von(&stelle.name))
        .unwrap_or_else(|| wurzel_praefix(xml));
    // `adtcore:name=""` steht in der Vorgabe an jeder Nachricht; ohne
    // Namensraum-Deklaration im Dokument wäre es kein gültiges XML.
    let adtcore = if xml.contains("xmlns:adtcore=") {
        " adtcore:name=\"\""
    } else {
        ""
    };

    let mut ausgabe = String::with_capacity(xml.len() + aenderungen.len() * 120);
    let mut position = 0;
    for stelle in &vorhandene {
        ausgabe.push_str(&xml[position..stelle.start]);
        match aenderungen
            .iter()
            .find(|nachricht| nachricht.nummer == stelle.nummer)
        {
            Some(nachricht) => ausgabe.push_str(&element(&praefix, nachricht, adtcore)),
            None => ausgabe.push_str(&xml[stelle.start..stelle.ende]),
        }
        position = stelle.ende;
    }

    // Neue Nachrichten kommen vor das schließende Wurzelelement.
    let rest = &xml[position..];
    let Some(schluss) = rest.rfind("</") else {
        return Err(
            "Im XML fehlt das schließende Wurzelelement – ohne das lässt sich keine Nachricht \
             einsetzen."
                .to_string(),
        );
    };
    ausgabe.push_str(&rest[..schluss]);
    for nachricht in aenderungen.iter().filter(|nachricht| {
        !vorhandene
            .iter()
            .any(|stelle| stelle.nummer == nachricht.nummer)
    }) {
        ausgabe.push_str(&element(&praefix, nachricht, adtcore));
        ausgabe.push('\n');
    }
    ausgabe.push_str(&rest[schluss..]);
    Ok(ausgabe)
}

/// Ein Nachrichten-Element, wie SAP es in der Vorgabe schreibt.
fn element(praefix: &str, nachricht: &Nachricht, adtcore: &str) -> String {
    format!(
        "<{p}messages {p}msgno=\"{nummer}\" {p}msgtext=\"{text}\" {p}selfexplainatory=\"{selbst}\" \
{p}documented=\"false\"{adtcore}/>",
        p = praefix,
        nummer = attribut_wert(&nachricht.nummer),
        text = attribut_wert(&nachricht.text),
        selbst = if nachricht.selbsterklaerend {
            "true"
        } else {
            "false"
        },
    )
}

/// Eine Nachricht im **rohen** XML: wo sie steht und welche Nummer sie trägt.
struct Stelle {
    start: usize,
    ende: usize,
    /// Der vollständige Elementname mit Präfix, z. B. `mc:messages`.
    name: String,
    nummer: String,
}

/// Alle Nachrichten-Elemente eines Dokuments, in Dokumentreihenfolge.
///
/// Gelesen wird der rohe Text, weil nur er Präfixe und Reihenfolge erhält.
/// Ein Nachrichten-Element ist bei SAP immer leer (`…/>`); ein Element mit
/// Inhalt wird bis zu seinem Endtag gelesen.
fn stellen(xml: &str) -> Vec<Stelle> {
    let mut treffer: Vec<Stelle> = Vec::new();
    let mut ab = 0;
    while let Some(fund) = xml[ab..].find('<') {
        let start = ab + fund;
        let rest = &xml[start + 1..];
        ab = start + 1;
        if rest.starts_with('/') || rest.starts_with('!') || rest.starts_with('?') {
            continue;
        }
        let name_ende = rest
            .find(|zeichen: char| zeichen.is_whitespace() || zeichen == '>' || zeichen == '/')
            .unwrap_or(rest.len());
        let name = &rest[..name_ende];
        if name.rsplit(':').next() != Some("messages") {
            continue;
        }
        let selbst = xml[start..].find("/>").map(|stelle| start + stelle + 2);
        let paar = xml[start..]
            .find(&format!("</{name}>"))
            .map(|stelle| start + stelle + name.len() + 3);
        let ende = match (selbst, paar) {
            (Some(a), Some(b)) => a.min(b),
            (Some(a), None) => a,
            (None, Some(b)) => b,
            (None, None) => continue,
        };
        let nummer = attribut(&xml[start..ende], "msgno").unwrap_or_default();
        treffer.push(Stelle {
            start,
            ende,
            name: name.to_string(),
            nummer,
        });
        ab = ende;
    }
    treffer
}

/// Der Wert eines Attributs im rohen Text – `msgno="012"` findet auch
/// `mc:msgno="012"`.
fn attribut(roh: &str, name: &str) -> Option<String> {
    let suche = format!("{name}=\"");
    let rest = roh.split(&suche).nth(1)?;
    rest.split('"').next().map(str::to_string)
}

/// Das Präfix eines Elementnamens mit Doppelpunkt (`mc:messages` → `mc:`).
fn praefix_von(name: &str) -> String {
    match name.rsplit_once(':') {
        Some((praefix, _)) => format!("{praefix}:"),
        None => String::new(),
    }
}

/// Das Präfix des Wurzelelements – die Rückfallebene, wenn das Dokument noch
/// keine Nachricht enthält.
fn wurzel_praefix(xml: &str) -> String {
    let mut ab = 0;
    while let Some(fund) = xml[ab..].find('<') {
        let start = ab + fund;
        let rest = &xml[start + 1..];
        ab = start + 1;
        if rest.starts_with('?') || rest.starts_with('!') || rest.starts_with('/') {
            continue;
        }
        let ende = rest
            .find(|zeichen: char| zeichen.is_whitespace() || zeichen == '>' || zeichen == '/')
            .unwrap_or(rest.len());
        return praefix_von(&rest[..ende]);
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Eine Nachrichtenklasse, wie ADT sie liefert: zwei Nachrichten, eine mit
    /// Entity und Platzhalter.
    const KLASSE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<mc:messageClass xmlns:mc="http://www.sap.com/adt/MessageClass" xmlns:adtcore="http://www.sap.com/adt/core"
  adtcore:name="ZMSG" adtcore:type="MSAG/N" adtcore:description="Demo-Nachrichten"
  adtcore:language="DE" adtcore:masterLanguage="DE">
  <adtcore:packageRef adtcore:name="$TMP"/>
  <mc:messages mc:msgno="001" mc:msgtext="Erster Text" mc:selfexplainatory="true" mc:documented="false" adtcore:name=""/>
  <mc:messages mc:msgno="002" mc:msgtext="Mit &amp;1 und &lt;spitz&gt;" mc:selfexplainatory="false" mc:documented="false" adtcore:name=""/>
</mc:messageClass>"#;

    fn nachricht(nummer: &str, text: &str) -> Nachricht {
        Nachricht {
            nummer: nummer.to_string(),
            text: text.to_string(),
            selbsterklaerend: true,
        }
    }

    #[test]
    fn die_nummer_wird_dreistellig_und_sonst_abgelehnt() {
        assert_eq!(nummer("1"), Ok("001".to_string()));
        assert_eq!(nummer("01"), Ok("001".to_string()));
        assert_eq!(nummer(" 012 "), Ok("012".to_string()));
        assert!(nummer("1234").unwrap_err().contains("drei Stellen"));
        assert!(nummer("A01").unwrap_err().contains("Ziffern"));
        assert!(nummer("").unwrap_err().contains("keine Nummer"));
        assert!(nummer("0012").is_err());
    }

    #[test]
    fn der_text_haelt_die_grenze_von_73_zeichen_ein() {
        assert_eq!(text("Kurz"), Ok("Kurz".to_string()));
        // Zeilenumbrüche und doppelter Leerraum werden zu einem Leerzeichen.
        assert_eq!(text("zwei\n  Worte"), Ok("zwei Worte".to_string()));
        assert_eq!(text(&"x".repeat(MAX_TEXT)), Ok("x".repeat(MAX_TEXT)));
        let fehler = text(&"x".repeat(MAX_TEXT + 1)).unwrap_err();
        assert!(fehler.contains("74 Zeichen"), "{fehler}");
        assert!(fehler.contains("73"), "{fehler}");
        assert!(text("   ").unwrap_err().contains("keinen Text"));
    }

    #[test]
    fn der_anlege_rumpf_hat_wurzel_namensraum_und_paket() {
        let rumpf = anlege_rumpf("ZMSG", "$TMP", "Demo & Co", "DE");
        assert!(rumpf.contains("<mc:messageClass"), "{rumpf}");
        assert!(
            rumpf.contains("xmlns:mc=\"http://www.sap.com/adt/MessageClass\""),
            "{rumpf}"
        );
        assert!(rumpf.contains("adtcore:name=\"ZMSG\""), "{rumpf}");
        assert!(rumpf.contains("adtcore:type=\"MSAG/N\""), "{rumpf}");
        assert!(
            rumpf.contains("adtcore:description=\"Demo &amp; Co\""),
            "{rumpf}"
        );
        assert!(rumpf.contains("adtcore:language=\"DE\""), "{rumpf}");
        assert!(rumpf.contains("adtcore:masterLanguage=\"DE\""), "{rumpf}");
        assert!(
            rumpf.contains("<adtcore:packageRef adtcore:name=\"$TMP\"/>"),
            "{rumpf}"
        );
        assert!(rumpf.ends_with("</mc:messageClass>"), "{rumpf}");
    }

    #[test]
    fn eine_vorhandene_nachricht_wird_ersetzt_und_eine_neue_ergaenzt() {
        let neu = setzen(
            KLASSE,
            &[
                nachricht("001", "Neuer Text & mehr"),
                nachricht("003", "Dritter <Text>"),
            ],
        )
        .unwrap();
        // 001 ist ersetzt, mit Fluchtzeichen im Attribut.
        assert!(neu.contains("mc:msgno=\"001\""), "{neu}");
        assert!(
            neu.contains("mc:msgtext=\"Neuer Text &amp; mehr\""),
            "{neu}"
        );
        assert!(!neu.contains("Erster Text"), "{neu}");
        // 002 bleibt unangetastet, obwohl sie nicht übergeben wurde.
        assert!(neu.contains("Mit &amp;1 und &lt;spitz&gt;"), "{neu}");
        // 003 ist neu und steht vor dem schließenden Wurzelelement.
        assert!(neu.contains("mc:msgno=\"003\""), "{neu}");
        assert!(
            neu.find("003").unwrap() < neu.find("</mc:messageClass>").unwrap(),
            "{neu}"
        );
        assert!(neu.contains("mc:selfexplainatory=\"true\""), "{neu}");
        assert!(neu.contains("mc:documented=\"false\""), "{neu}");
        assert!(neu.contains("adtcore:name=\"\""), "{neu}");
        // Das Dokument bleibt lesbar und behält seinen Kopf.
        assert!(neu.contains("adtcore:description=\"Demo-Nachrichten\""));
        Knoten::parse(&neu).expect("das Ergebnis ist kein XML");
        // Zwei Nachrichten bleiben zwei Nachrichten.
        assert_eq!(neu.matches("mc:msgno=").count(), 3);
    }

    #[test]
    fn eine_klasse_ohne_nachrichten_bekommt_die_erste() {
        let leer = r#"<?xml version="1.0" encoding="utf-8"?>
<mc:messageClass xmlns:mc="http://www.sap.com/adt/MessageClass" xmlns:adtcore="http://www.sap.com/adt/core"
  adtcore:name="ZNEU" adtcore:type="MSAG/N" adtcore:description="Neu">
  <adtcore:packageRef adtcore:name="$TMP"/>
</mc:messageClass>"#;
        let neu = setzen(leer, &[nachricht("001", "Hallo")]).unwrap();
        assert!(neu.contains("<mc:messages mc:msgno=\"001\""), "{neu}");
        assert!(
            neu.find("<mc:messages").unwrap() < neu.find("</mc:messageClass>").unwrap(),
            "{neu}"
        );
        Knoten::parse(&neu).expect("das Ergebnis ist kein XML");
    }

    #[test]
    fn kaputtes_xml_und_leere_eingaben_werden_abgelehnt() {
        assert!(setzen(KLASSE, &[]).unwrap_err().contains("keine Nachricht"));
        assert!(setzen("<mc:messageClass>", &[nachricht("001", "x")])
            .unwrap_err()
            .contains("nicht lesbar"));
        // Ohne schließendes Wurzelelement gibt es keinen Platz zum Einsetzen.
        let ohne_schluss = r#"<mc:messageClass xmlns:adtcore="x" adtcore:name="Z"/>"#;
        let fehler = setzen(ohne_schluss, &[nachricht("001", "x")]).unwrap_err();
        assert!(fehler.contains("Wurzelelement"), "{fehler}");
    }

    #[test]
    fn das_praefix_kommt_aus_dem_dokument() {
        assert_eq!(praefix_von("mc:messages"), "mc:");
        assert_eq!(praefix_von("messages"), "");
        // Ein Dokument mit anderem Präfix behält es.
        let anders = KLASSE.replace("mc:", "mcg:");
        let neu = setzen(&anders, &[nachricht("003", "Drei")]).unwrap();
        assert!(neu.contains("<mcg:messages mcg:msgno=\"003\""), "{neu}");
        // Ohne Nachricht im Dokument gilt das Präfix der Wurzel.
        let leer =
            r#"<mcg:messageClass xmlns:adtcore="x"><adtcore:packageRef/></mcg:messageClass>"#;
        let neu = setzen(leer, &[nachricht("001", "Eins")]).unwrap();
        assert!(neu.contains("<mcg:messages"), "{neu}");
        assert_eq!(wurzel_praefix(leer), "mcg:");
        assert_eq!(wurzel_praefix("<?xml version=\"1.0\"?><x/>"), "");
    }

    #[test]
    fn die_adresse_ist_klein_und_kodiert_namensraeume() {
        assert_eq!(url("ZMSG"), "/sap/bc/adt/messageclass/zmsg");
        assert_eq!(url("/FOO/MSG"), "/sap/bc/adt/messageclass/%2Ffoo%2Fmsg");
        assert_eq!(PFAD, "/sap/bc/adt/messageclass");
        assert_eq!(MEDIENTYP, "application/vnd.sap.adt.mc.messageclass+xml");
    }
}
