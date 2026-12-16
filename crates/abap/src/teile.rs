// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Die Teile eines Objekts: Klassen-Includes (Paket A1, Vorgabe 2, 3, 5, B2).
//!
//! Eine Klasse hat neben dem Hauptquelltext weitere Includes. ADT spricht sie
//! über `<klassen-url>/includes/<art>` an:
//!
//! | Art | lesen | schreiben |
//! |---|---|---|
//! | `main` | Objektstruktur (`sourceUri`, oft `…/includes/implementations`) | dieselbe Adresse |
//! | `testclasses` | `…/includes/testclasses` | `…/includes/testclasses` |
//! | `definitions` | `…/includes/definitions` | `…/includes/definitions` |
//! | `implementations` | `…/includes/implementations` | `…/includes/implementations` |
//! | `macros` | `…/includes/macros` | `…/includes/macros` |
//!
//! **Ein Klassen-Include wird ohne `/source/main` geschrieben** (Abnahme am
//! echten System, F2): ein `PUT` auf `…/includes/<art>/source/main` antwortet
//! dort mit `404 No suitable resource found`, ein `PUT` auf `…/includes/<art>`
//! mit `lockHandle` und optional `corrNr` nimmt den Quelltext an. Nur `main`
//! behält seine Adresse aus der Objektstruktur (bei Klassen ist das
//! `…/includes/implementations`, bei einem Programm `…/programs/…/source/main`).
//! Die Sperre liegt in beiden Fällen auf dem Objekt, nicht auf dem Include.
//!
//! Zwei Regeln der Vorgabe stehen hier, weil sie **vor** jeder Anfrage gelten:
//!
//! - **Zeilenenden** werden auf genau ein `\r\n` gebracht
//!   ([`zeilenenden`]). Verdoppelte Zeilenenden im System entstehen sonst.
//! - **Ein Quelltext wird nicht versehentlich geleert** ([`zu_kurz`]): wer eine
//!   gekürzte Quelle zurückschreibt, verliert Code. `abap_write` lehnt das ab,
//!   solange der Agent nicht ausdrücklich `allow_shrink` setzt.
//!
//! Das Test-Include ist das einzige, das sich anlegen lässt (`POST
//! <klassen-url>/includes`); ein zweiter Anlauf auf ein vorhandenes Include
//! scheitert bei SAP mit „could not be successfully created“. Deshalb wird
//! vorher gelesen. Löschen kann ADT ein Include nicht – leerer Quelltext ist
//! der Weg, und die Antwort sagt das.

/// Ein Klassen-Include.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Art {
    /// Der Hauptquelltext (Standard).
    Main,
    /// Die lokalen Testklassen (`ltc_*`).
    Testclasses,
    /// Lokale Typen, Konstanten und Hilfsroutinen.
    Definitions,
    /// Lokale Klassen (Implementierungen zu [`Art::Definitions`]).
    Implementations,
    /// Makros, die die Klasse selbst definiert.
    Macros,
}

/// Alle Arten mit ihrem ADT-Namen – in der Reihenfolge der Vorgabe.
pub const ARTEN: [(&str, Art); 5] = [
    ("main", Art::Main),
    ("testclasses", Art::Testclasses),
    ("definitions", Art::Definitions),
    ("implementations", Art::Implementations),
    ("macros", Art::Macros),
];

impl Art {
    /// Die Art aus dem Parameter `include`; ohne Angabe `main`.
    pub fn aus_text(wert: Option<&str>) -> Result<Art, String> {
        let wert = wert.map(str::trim).unwrap_or("");
        if wert.is_empty() {
            return Ok(Art::Main);
        }
        ARTEN
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(wert))
            .map(|(_, art)| *art)
            .ok_or_else(|| format!("`include` muss {} sein, nicht „{wert}“.", namen()))
    }

    /// Der Name, den ADT im Pfad führt.
    pub fn name(&self) -> &'static str {
        ARTEN
            .iter()
            .find(|(_, art)| art == self)
            .map(|(name, _)| *name)
            .unwrap_or("main")
    }

    /// Ist das der Hauptquelltext?
    pub fn ist_haupt(&self) -> bool {
        *self == Art::Main
    }

    /// Die Adresse zum **Lesen** (`GET … ` mit `Accept: text/plain`).
    ///
    /// `haupt_url` ist die Adresse der Hauptquelle aus der Objektstruktur; sie
    /// gilt für [`Art::Main`], weil ADT sie je System anders nennt.
    pub fn lese_url(&self, objekt_url: &str, haupt_url: &str) -> String {
        if self.ist_haupt() {
            return haupt_url.to_string();
        }
        format!("{}/includes/{}", basis(objekt_url), self.name())
    }

    /// Die Adresse zum **Schreiben** (`PUT …?lockHandle=…&corrNr=…`).
    ///
    /// Ein Klassen-Include nimmt den Quelltext **ohne** `/source/main` an –
    /// mit dem Zusatz antwortet SAP mit `404 No suitable resource found`
    /// (Abnahme F2). `main` bleibt bei der Adresse aus der Objektstruktur.
    pub fn schreib_url(&self, objekt_url: &str, haupt_url: &str) -> String {
        if self.ist_haupt() {
            return haupt_url.to_string();
        }
        format!("{}/includes/{}", basis(objekt_url), self.name())
    }
}

/// Die Arten als Aufzählung für eine Meldung.
pub fn namen() -> String {
    ARTEN
        .iter()
        .map(|(name, _)| *name)
        .collect::<Vec<_>>()
        .join(", ")
}

/// Die Namen der Klassen-Includes – nur sie werden aus einer Adresse entfernt.
///
/// Ein Programm-Include (`/sap/bc/adt/programs/includes/lzreport_top`) hat
/// ebenfalls ein `/includes/` in der Adresse, aber dahinter steht das Include
/// **selbst**; wer das abschneidet, landet bei `/sap/bc/adt/programs`.
pub const KLASSEN_INCLUDES: [&str; 5] = [
    "main",
    "testclasses",
    "definitions",
    "implementations",
    "macros",
];

/// Ist das der Name eines Klassen-Includes?
fn ist_klassen_include(name: &str) -> bool {
    KLASSEN_INCLUDES
        .iter()
        .any(|art| art.eq_ignore_ascii_case(name.trim()))
}

/// Das Include, das eine Objekt-URL nennt – falls sie eines nennt.
///
/// `…/includes/testclasses`, `…/includes/definitions` und `…/includes/macros`
/// sind eindeutig **nicht** die Hauptquelle; eine solche Adresse darf nicht
/// unbemerkt den Hauptquelltext überschreiben. `…/includes/main` heißt `main`,
/// und was die Objektstruktur als Hauptquelle meldet (bei Klassen oft
/// `…/includes/implementations`), bleibt der Hauptquelle überlassen.
pub fn aus_url(url: &str) -> Option<Art> {
    let pfad = url.trim().split(['?', '#']).next().unwrap_or_default();
    let art = pfad.split("/includes/").nth(1)?.split('/').next()?;
    match art.to_ascii_lowercase().as_str() {
        "main" | "testclasses" | "definitions" | "macros" => Art::aus_text(Some(art)).ok(),
        // `implementations` bleibt der Hauptquelle überlassen (siehe oben).
        _ => None,
    }
}

/// Die Objekt-URL ohne Quelltext- und Include-Zusatz.
///
/// `/sap/bc/adt/oo/classes/zcl_demo/includes/testclasses/source/main`
/// → `/sap/bc/adt/oo/classes/zcl_demo`. Damit gilt die Namensraum-Regel auch
/// dann, wenn der Agent die Adresse eines Includes übergibt.
pub fn objekt_url(url: &str) -> String {
    basis(url).to_string()
}

/// Der Kern der Adresse, ohne Abfrage und ohne `/source/main`/`/includes/<art>`.
fn basis(url: &str) -> &str {
    let mut pfad = url
        .trim()
        .split(['?', '#'])
        .next()
        .unwrap_or_default()
        .trim_end_matches('/');
    if let Some(rest) = pfad.strip_suffix("/source/main") {
        pfad = rest.trim_end_matches('/');
    }
    if let Some((vorne, hinten)) = pfad.rsplit_once("/includes/") {
        if !vorne.is_empty() && !hinten.contains('/') && ist_klassen_include(hinten) {
            pfad = vorne;
        }
    }
    pfad
}

/// Die Adresse, unter der ein Include **angelegt** wird (`POST`).
pub fn anlege_url(objekt_url: &str) -> String {
    format!("{}/includes", basis(objekt_url))
}

/// Der Rumpf für ein neues Klassen-Include (Vorgabe 2, Schritt 3).
///
/// Der Name `dummy` ist der der Vorlage: ADT vergibt den Namen des Includes
/// aus `includeType`, nicht aus `adtcore:name`.
pub fn anlege_rumpf(art: Art) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<class:abapClassInclude xmlns:class=\"http://www.sap.com/adt/oo/classes\"
    xmlns:adtcore=\"http://www.sap.com/adt/core\"
    adtcore:name=\"dummy\" class:includeType=\"{}\"/>",
        art.name()
    )
}

/// Ein Quelltext mit genau einem `\r\n` je Zeilenende (Vorgabe, Regel 5).
///
/// Der Weg ist `\r\n` → `\n` → `\r\n`: bereits richtige Quellen bleiben damit
/// unverändert, und aus `\r\n` wird nie `\r\r\n`.
pub fn zeilenenden(quelle: &str) -> String {
    quelle
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\n', "\r\n")
}

/// Ist der neue Quelltext so viel kürzer, dass es ein Unfall ist? (Vorgabe B3)
///
/// Gezählt werden Code-Zeichen ([`code_zeichen`]) – Kommentare und Leerraum
/// sagen nichts über verlorenen Code. Der Schutz greift erst ab einer
/// gespeicherten Quelle von 200 Code-Zeichen: ein frisch angelegter
/// Funktionsbaustein besteht aus SAPs kommentarreichem Rumpf, und das erste
/// kurze Schreiben darf nicht wie ein Unfall aussehen. Weniger als die Hälfte
/// gilt als Unfall.
pub fn zu_kurz(neu: &str, gespeichert: &str) -> bool {
    let alt = code_zeichen(gespeichert);
    let neu = code_zeichen(neu);
    alt >= 200 && neu * 2 < alt
}

/// Die Zeichen eines Quelltexts ohne Leerraum – die Größe, die zählt.
pub fn ohne_leerraum(text: &str) -> usize {
    text.chars()
        .filter(|zeichen| !zeichen.is_whitespace())
        .count()
}

/// Die Code-Zeichen eines Quelltexts: ohne Leerraum, ohne Kommentare.
///
/// Kommentarzeilen (`*` in Spalte 1) fallen ganz weg, Zeilenkommentare (`"`)
/// werden ab dem Anführungszeichen abgeschnitten. So zählt der von SAP
/// erzeugte, kommentarreiche Rumpf eines frisch angelegten Funktionsbausteins
/// nicht als Code.
pub fn code_zeichen(text: &str) -> usize {
    text.lines()
        .filter(|zeile| !zeile.starts_with('*'))
        .map(|zeile| zeile.split('"').next().unwrap_or(""))
        .flat_map(str::chars)
        .filter(|zeichen| !zeichen.is_whitespace())
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    const KLASSE: &str = "/sap/bc/adt/oo/classes/zcl_demo";

    #[test]
    fn die_art_kommt_aus_dem_parameter() {
        assert_eq!(Art::aus_text(None), Ok(Art::Main));
        assert_eq!(Art::aus_text(Some("")), Ok(Art::Main));
        assert_eq!(Art::aus_text(Some(" main ")), Ok(Art::Main));
        assert_eq!(Art::aus_text(Some("TestClasses")), Ok(Art::Testclasses));
        assert_eq!(Art::aus_text(Some("definitions")), Ok(Art::Definitions));
        assert_eq!(
            Art::aus_text(Some("implementations")),
            Ok(Art::Implementations)
        );
        assert_eq!(Art::aus_text(Some("macros")), Ok(Art::Macros));
        let fehler = Art::aus_text(Some("localtypes")).unwrap_err();
        assert!(fehler.contains("main"), "{fehler}");
        assert!(fehler.contains("testclasses"), "{fehler}");
        assert!(fehler.contains("localtypes"), "{fehler}");
        assert!(namen().contains("macros"));
        assert_eq!(Art::Testclasses.name(), "testclasses");
        assert!(Art::Main.ist_haupt());
        assert!(!Art::Macros.ist_haupt());
    }

    #[test]
    fn lesen_und_schreiben_haben_die_adressen_der_vorgabe() {
        // `main` bleibt bei der Adresse aus der Objektstruktur.
        let haupt = "/sap/bc/adt/oo/classes/zcl_demo/includes/main";
        assert_eq!(Art::Main.lese_url(KLASSE, haupt), haupt);
        assert_eq!(Art::Main.schreib_url(KLASSE, haupt), haupt);
        assert_eq!(
            Art::Testclasses.lese_url(KLASSE, "egal"),
            "/sap/bc/adt/oo/classes/zcl_demo/includes/testclasses"
        );
        // Geschrieben wird **ohne** `/source/main`: mit dem Zusatz antwortet
        // SAP mit 404 „No suitable resource found“ (Abnahme F2).
        assert_eq!(
            Art::Testclasses.schreib_url(KLASSE, "egal"),
            "/sap/bc/adt/oo/classes/zcl_demo/includes/testclasses"
        );
        assert_eq!(
            Art::Definitions.schreib_url("/sap/bc/adt/oo/classes/zcl_demo/", "egal"),
            "/sap/bc/adt/oo/classes/zcl_demo/includes/definitions"
        );
        assert_eq!(
            Art::Implementations.schreib_url(KLASSE, "egal"),
            "/sap/bc/adt/oo/classes/zcl_demo/includes/implementations"
        );
        assert_eq!(
            Art::Macros.lese_url(KLASSE, "egal"),
            "/sap/bc/adt/oo/classes/zcl_demo/includes/macros"
        );
        // Eine Include-Adresse wird nicht doppelt angehängt.
        assert_eq!(
            Art::Testclasses.schreib_url(
                "/sap/bc/adt/oo/classes/zcl_demo/includes/testclasses",
                "egal"
            ),
            "/sap/bc/adt/oo/classes/zcl_demo/includes/testclasses"
        );
        // Lesen und Schreiben sind für ein Include dieselbe Adresse.
        assert_eq!(
            Art::Macros.schreib_url(KLASSE, "egal"),
            Art::Macros.lese_url(KLASSE, "egal")
        );
        assert_eq!(
            anlege_url(KLASSE),
            "/sap/bc/adt/oo/classes/zcl_demo/includes"
        );
    }

    #[test]
    fn eine_include_adresse_verraet_ihr_include() {
        assert_eq!(
            aus_url("/sap/bc/adt/oo/classes/zcl_demo/includes/testclasses"),
            Some(Art::Testclasses)
        );
        assert_eq!(
            aus_url("/sap/bc/adt/oo/classes/zcl_demo/includes/macros?version=active"),
            Some(Art::Macros)
        );
        assert_eq!(
            aus_url("/sap/bc/adt/oo/classes/zcl_demo/includes/definitions/source/main"),
            Some(Art::Definitions)
        );
        assert_eq!(
            aus_url("/sap/bc/adt/oo/classes/zcl_demo/includes/main"),
            Some(Art::Main)
        );
        // Die Hauptquelle einer Klasse meldet ADT als `implementations`; sie
        // bleibt der Hauptquelle überlassen.
        assert_eq!(
            aus_url("/sap/bc/adt/oo/classes/zcl_demo/includes/implementations"),
            None
        );
        assert_eq!(aus_url("/sap/bc/adt/oo/classes/zcl_demo"), None);
        assert_eq!(aus_url(""), None);
    }

    #[test]
    fn die_objekt_url_laesst_include_und_quelltext_weg() {
        assert_eq!(objekt_url(KLASSE), KLASSE);
        assert_eq!(objekt_url(&format!("{KLASSE}/")), KLASSE);
        assert_eq!(objekt_url(&format!("{KLASSE}?version=active")), KLASSE);
        assert_eq!(objekt_url(&format!("{KLASSE}/source/main")), KLASSE);
        assert_eq!(
            objekt_url(&format!("{KLASSE}/includes/testclasses")),
            KLASSE
        );
        assert_eq!(
            objekt_url(&format!(
                "{KLASSE}/includes/testclasses/source/main?lockHandle=LH1"
            )),
            KLASSE
        );
        // Andere Objekte bleiben, wie sie sind.
        assert_eq!(
            objekt_url("/sap/bc/adt/ddic/tables/ztable/source/main"),
            "/sap/bc/adt/ddic/tables/ztable"
        );
        // Ein Programm-Include trägt sein `/includes/` selbst; das wird nicht
        // abgeschnitten, sonst bliebe `/sap/bc/adt/programs` übrig.
        assert_eq!(
            objekt_url("/sap/bc/adt/programs/includes/lzreport_top"),
            "/sap/bc/adt/programs/includes/lzreport_top"
        );
        assert_eq!(
            objekt_url("/sap/bc/adt/programs/includes/lzreport_top/source/main"),
            "/sap/bc/adt/programs/includes/lzreport_top"
        );
        assert_eq!(
            objekt_url("/sap/bc/adt/functions/groups/zfug/includes/lzfugf01/source/main"),
            "/sap/bc/adt/functions/groups/zfug/includes/lzfugf01"
        );
    }

    #[test]
    fn zeilenenden_werden_auf_genau_ein_crlf_gebracht() {
        assert_eq!(zeilenenden("a\nb"), "a\r\nb");
        assert_eq!(zeilenenden("a\r\nb"), "a\r\nb");
        assert_eq!(zeilenenden("a\rb"), "a\r\nb");
        // Kein Verdoppeln: der zweite Durchlauf ändert nichts.
        assert_eq!(zeilenenden(&zeilenenden("a\nb\nc")), "a\r\nb\r\nc");
        assert_eq!(zeilenenden(""), "");
        assert_eq!(zeilenenden("ohne Zeilenende"), "ohne Zeilenende");
    }

    #[test]
    fn ein_versehentlich_geleerter_quelltext_faellt_auf() {
        // Über 200 Code-Zeichen, damit der Schutz greift.
        let gespeichert = "CLASS zcl_demo IMPLEMENTATION.\n\
  METHOD run.\n\
    DATA ausgabe TYPE string.\n\
    ausgabe = 'Ein langer Quelltext, der deutlich mehr als zweihundert Zeichen Code hat,\
\
      damit die Kürzungsprüfung greift und ein Unfall auffällt: Hallo Welt, hallo Attrappe, \
      dies ist der Rest des Textes.'\n\
    WRITE ausgabe.\n\
  ENDMETHOD.\n\
ENDCLASS.\n";
        assert!(
            code_zeichen(gespeichert) >= 200,
            "{}",
            code_zeichen(gespeichert)
        );
        // Unverändert und Ergänzungen sind kein Unfall.
        assert!(!zu_kurz(gespeichert, gespeichert));
        assert!(!zu_kurz(&format!("{gespeichert}\n\" neu"), gespeichert));
        // Etwas mehr als die Hälfte bleibt – noch erlaubt.
        let haelfte = gespeichert
            .chars()
            .take(gespeichert.len() * 3 / 5)
            .collect::<String>();
        assert!(!zu_kurz(&haelfte, gespeichert));
        // Deutlich weniger ist einer.
        assert!(zu_kurz("ENDCLASS.", gespeichert));
        assert!(zu_kurz("", gespeichert));
        // Leerraum zählt nicht mit: Zeilenenden allein sind kein Verlust.
        assert!(!zu_kurz(&gespeichert.replace('\n', "\r\n"), gespeichert));
        // Ohne gespeicherte Quelle gibt es nichts zu verlieren.
        assert!(!zu_kurz("", ""));
        assert!(!zu_kurz("", "   \n\t"));
    }

    #[test]
    fn ein_kurzer_quelltext_und_kommentare_loesen_den_schutz_nicht_aus() {
        let baustein = "FUNCTION ztest.\n*\"----------------------------------------------------------------------\n\"*\"Lokale Schnittstelle:\n\"*\"  IMPORTING\n\"*\"    VALUE(IWERT) TYPE I\n*\"----------------------------------------------------------------------\n  PERFORM test.\nENDFUNCTION.\n";
        // Der kommentarreiche Rumpf hat weniger als 200 Code-Zeichen.
        assert!(code_zeichen(baustein) < 200, "{}", code_zeichen(baustein));
        assert!(!zu_kurz(
            "FUNCTION ztest.\n  PERFORM qv_test.\nENDFUNCTION.\n",
            baustein
        ));
        // Kommentarzeilen und Zeilenkommentare zählen gar nicht mit.
        assert_eq!(code_zeichen("* nur Kommentar\n\" auch\nDATA x."), 6);
        assert_eq!(code_zeichen("DATA x. \" Rest\n"), 6);
        assert_eq!(code_zeichen("DATA x."), 6);
    }

    #[test]
    fn ein_test_include_hat_den_rumpf_der_vorgabe() {
        let rumpf = anlege_rumpf(Art::Testclasses);
        assert!(
            rumpf.contains("xmlns:class=\"http://www.sap.com/adt/oo/classes\""),
            "{rumpf}"
        );
        assert!(
            rumpf.contains("xmlns:adtcore=\"http://www.sap.com/adt/core\""),
            "{rumpf}"
        );
        assert!(rumpf.contains("adtcore:name=\"dummy\""), "{rumpf}");
        assert!(
            rumpf.contains("class:includeType=\"testclasses\""),
            "{rumpf}"
        );
        assert!(rumpf.trim_end().ends_with("/>"), "{rumpf}");
    }
}
