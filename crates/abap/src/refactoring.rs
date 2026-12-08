// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Ein Objekt in ein anderes Paket verschieben (Paket B, Vorgabe 11).
//!
//! ADT kann das als **Refactoring** – in drei Schritten in **einer** stateful
//! Sitzung, jeder ein `POST` auf `/sap/bc/adt/refactorings`:
//!
//! | Schritt | Fragezeichen | Rumpf |
//! |---|---|---|
//! | `evaluate` | `step=evaluate&rel=…&uri=<objekt-url>` | [`rumpf`] (Objekt und altes Paket) |
//! | `preview` | `step=preview` | die Antwort von `evaluate`, mit Ziel und Auftrag |
//! | `execute` | `step=execute` | die Antwort von `preview` |
//!
//! Das Zielpaket steht in der Antwort als `newPackage` – **zweimal** (Vorgabe
//! 11); der Auftrag als `transport`. SAP gibt diese Antwort zurück, sie ist
//! also der Entwurf für den nächsten Schritt: [`umhaengen`] setzt die Werte
//! hinein, statt ein neues XML zu bauen. Findet es kein `newPackage`, bricht es
//! ab – ein geratener Entwurf würde am Objekt vorbeischreiben.
//!
//! Nicht jedes Objekt lässt sich so verschieben: für `FUGR`, `SHLP`,
//! Pflegeviews und `TOBJ` gibt es keinen Refactoring-Weg, dort bleibt nur der
//! Objektkatalogeintrag in der SE03 ([`umhaengbar`]).
//!
//! Kein Netz, kein Zustand: nur Text zu Text (unit-getestet).

use crate::adt::xml::attribut_wert;

/// Der Endpunkt der Refactorings.
pub const PFAD: &str = "/sap/bc/adt/refactorings";

/// Die Relation, die das Paket wechselt.
pub const RELATION: &str = "http://www.sap.com/adt/relations/refactoring/changepackage";

/// Die Kennungen, für die das Verschieben erprobt ist (Vorgabe 11).
pub const UMHAENGBAR: [&str; 5] = ["CLAS", "INTF", "TABL", "DOMA", "DTEL"];

/// Lässt sich ein Objekt dieser Art per Refactoring verschieben?
///
/// Geprüft wird der erste Teil der Kennung: `CLAS/OC` → `CLAS`.
pub fn umhaengbar(typ: &str) -> bool {
    let art = typ.trim().split('/').next().unwrap_or_default();
    UMHAENGBAR
        .iter()
        .any(|erlaubt| erlaubt.eq_ignore_ascii_case(art))
}

/// Die Meldung zu einer Objektart, die sich nicht verschieben lässt.
pub fn nicht_umhaengbar(typ: &str) -> String {
    format!(
        "Ein Objekt der Art „{}“ verschiebt dieses Werkzeug nicht: das ADT-Refactoring \
         `changepackage` ist für {} erprobt. Für Funktionsgruppen (FUGR), Suchhilfen (SHLP), \
         Pflegeviews und Objektkatalogeinträge (TOBJ) gibt es keinen Weg über ADT – dort bleibt \
         der Eintrag in der SE03. Es wurde nichts geändert.",
        typ.trim(),
        UMHAENGBAR.join(", ")
    )
}

/// Der Rumpf für den Schritt `evaluate`.
///
/// Das alte Paket gehört mit hinein: SAP vergleicht damit und lehnt sonst ab.
pub fn rumpf(name: &str, typ: &str, objekt_url: &str, altes_paket: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<generic:genericRefactoring xmlns:generic=\"http://www.sap.com/adt/generic/refactoring\"
  xmlns:adtcore=\"http://www.sap.com/adt/core\">
  <adtcore:objectReference adtcore:uri=\"{uri}\" adtcore:type=\"{typ}\" adtcore:name=\"{name}\"
    adtcore:packageName=\"{altes_paket}\"/>
</generic:genericRefactoring>",
        uri = attribut_wert(objekt_url),
        typ = attribut_wert(typ.trim()),
        name = attribut_wert(name.trim()),
        altes_paket = attribut_wert(altes_paket.trim()),
    )
}

/// Was beim Umbauen des Entwurfs herauskam.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entwurf {
    /// Das XML für den nächsten Schritt.
    pub xml: String,
    /// Wie viele `newPackage`-Werte gesetzt wurden.
    pub pakete: usize,
    /// Wurde ein Platz für den Auftrag gefunden und gesetzt?
    pub transport_gesetzt: bool,
}

/// Den Entwurf von SAP auf das Zielpaket (und den Auftrag) umschreiben.
///
/// Gesetzt werden **alle** Werte, die `newPackage` heißen – als Attribut
/// (`…:newPackage="…"`) oder als Element (`<…:newPackage>…</…:newPackage>`);
/// ebenso `transport` und `corrNr` für den Auftrag. Alles andere bleibt
/// unangetastet: SAP hat den Entwurf gebaut, nicht wir.
pub fn umhaengen(antwort: &str, ziel: &str, transport: Option<&str>) -> Result<Entwurf, String> {
    let ziel = ziel.trim();
    if ziel.is_empty() {
        return Err("Es wurde kein Zielpaket übergeben (`newPackage`).".to_string());
    }
    let (xml, pakete) = ersetze(antwort, "newPackage", ziel);
    if pakete == 0 {
        return Err(
            "Die Antwort von SAP enthält kein `newPackage` – ohne diesen Entwurf lässt sich der \
             nächste Schritt nicht bauen. Es wurde nichts geändert."
                .to_string(),
        );
    }
    let mut xml = xml;
    let mut transport_gesetzt = false;
    if let Some(transport) = transport.map(str::trim).filter(|t| !t.is_empty()) {
        for name in ["transport", "corrNr"] {
            let (neu, anzahl) = ersetze(&xml, name, transport);
            if anzahl > 0 {
                xml = neu;
                transport_gesetzt = true;
            }
        }
    }
    Ok(Entwurf {
        xml,
        pakete,
        transport_gesetzt,
    })
}

/// Alle Werte mit diesem Namen ersetzen – als Attribut und als Element.
///
/// Gibt das neue XML und die Zahl der Ersetzungen zurück. Ein Name, der nur
/// **anfängt** wie der gesuchte (`newPackageName`), bleibt stehen; ebenso ein
/// Schlusstag (`</…:newPackage>`), hinter dem kein Inhalt mehr steht.
fn ersetze(text: &str, name: &str, wert: &str) -> (String, usize) {
    let mut ergebnis = String::with_capacity(text.len() + 32);
    let mut anzahl = 0;
    // Ab hier ist `text` noch nicht übernommen.
    let mut stelle = 0;
    while let Some(fund) = text[stelle..].find(name) {
        let fund = stelle + fund;
        let nach = &text[fund + name.len()..];
        // Attribut: `name="alter Wert"` oder `name='alter Wert'`.
        if let Some(nach_gleich) = nach.strip_prefix('=') {
            let quote = nach_gleich
                .chars()
                .next()
                .filter(|zeichen| *zeichen == '"' || *zeichen == '\'');
            if let Some(quote) = quote {
                if let Some(inhalt) = nach_gleich.strip_prefix(quote) {
                    if let Some(ende) = inhalt.find(quote) {
                        ergebnis.push_str(&text[stelle..fund + name.len()]);
                        ergebnis.push('=');
                        ergebnis.push(quote);
                        ergebnis.push_str(wert);
                        ergebnis.push(quote);
                        stelle = fund + name.len() + 3 + ende;
                        anzahl += 1;
                        continue;
                    }
                }
            }
        }
        // Element: `<…:name>alter Wert</…:name>` – aber nicht dessen Ende.
        if let Some(inhalt) = nach
            .strip_prefix('>')
            .filter(|_| !ist_schlusstag(&text[..fund]))
        {
            if let Some(ende) = inhalt.find('<') {
                ergebnis.push_str(&text[stelle..fund + name.len()]);
                ergebnis.push('>');
                ergebnis.push_str(wert);
                stelle = fund + name.len() + 1 + ende;
                anzahl += 1;
                continue;
            }
        }
        // Nichts zu ersetzen: den Namen übernehmen und weitersuchen.
        ergebnis.push_str(&text[stelle..fund + name.len()]);
        stelle = fund + name.len();
    }
    ergebnis.push_str(&text[stelle..]);
    (ergebnis, anzahl)
}

/// Steht der Name (mit Präfix) in einem Schlusstag, also hinter `</`?
fn ist_schlusstag(davor: &str) -> bool {
    let rest = davor.trim_end_matches(|zeichen: char| {
        zeichen.is_alphanumeric() || zeichen == '-' || zeichen == '_' || zeichen == ':'
    });
    rest.ends_with("</")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// So sieht der Entwurf aus, den SAP auf `evaluate` zurückgibt: zwei
    /// `newPackage`-Werte, ein leerer Auftrag, das alte Paket.
    const ENTWURF: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<generic:genericRefactoring xmlns:generic="http://www.sap.com/adt/generic/refactoring"
  xmlns:adtcore="http://www.sap.com/adt/core"
  generic:newPackage="">
  <generic:transport generic:transport=""/>
  <adtcore:objectReference adtcore:uri="/sap/bc/adt/oo/classes/zcl_demo" adtcore:type="CLAS/OC"
    adtcore:name="ZCL_DEMO" adtcore:packageName="$TMP" generic:newPackage=""/>
</generic:genericRefactoring>"#;

    #[test]
    fn der_rumpf_nennt_objekt_und_altes_paket() {
        let text = rumpf(
            "ZCL_DEMO",
            "CLAS/OC",
            "/sap/bc/adt/oo/classes/zcl_demo",
            "$TMP",
        );
        assert!(text.contains("<generic:genericRefactoring"), "{text}");
        assert!(
            text.contains("xmlns:generic=\"http://www.sap.com/adt/generic/refactoring\""),
            "{text}"
        );
        assert!(
            text.contains("adtcore:uri=\"/sap/bc/adt/oo/classes/zcl_demo\""),
            "{text}"
        );
        assert!(text.contains("adtcore:type=\"CLAS/OC\""), "{text}");
        assert!(text.contains("adtcore:name=\"ZCL_DEMO\""), "{text}");
        assert!(text.contains("adtcore:packageName=\"$TMP\""), "{text}");
        assert!(text.trim_end().ends_with("</generic:genericRefactoring>"));
    }

    #[test]
    fn der_entwurf_bekommt_zwei_mal_das_ziel_und_den_auftrag() {
        let umgebaut = umhaengen(ENTWURF, "ZDEMO", Some("DEVK900123")).unwrap();
        assert_eq!(umgebaut.pakete, 2, "{}", umgebaut.xml);
        assert!(umgebaut.transport_gesetzt);
        assert_eq!(umgebaut.xml.matches("newPackage=\"ZDEMO\"").count(), 2);
        assert!(
            umgebaut.xml.contains("generic:transport=\"DEVK900123\""),
            "{}",
            umgebaut.xml
        );
        // Alles andere bleibt, wie SAP es geschickt hat.
        assert!(umgebaut.xml.contains("adtcore:packageName=\"$TMP\""));
        assert!(umgebaut.xml.contains("adtcore:name=\"ZCL_DEMO\""));
        assert!(umgebaut.xml.ends_with("</generic:genericRefactoring>"));
    }

    #[test]
    fn ohne_auftrag_bleibt_der_platz_leer() {
        let umgebaut = umhaengen(ENTWURF, "ZDEMO", None).unwrap();
        assert!(!umgebaut.transport_gesetzt);
        assert!(umgebaut.xml.contains("generic:transport=\"\""));
    }

    #[test]
    fn ein_attribut_das_nur_so_anfaengt_bleibt_stehen() {
        let text = "<x newPackageName=\"ZALT\" newPackage=\"ZALT\"/>";
        let (neu, anzahl) = ersetze(text, "newPackage", "ZNEU");
        assert_eq!(anzahl, 1);
        assert_eq!(neu, "<x newPackageName=\"ZALT\" newPackage=\"ZNEU\"/>");
    }

    #[test]
    fn auch_elemente_werden_gesetzt() {
        let text = "<x><generic:newPackage>ZALT</generic:newPackage></x>";
        let (neu, anzahl) = ersetze(text, "newPackage", "ZNEU");
        assert_eq!(anzahl, 1);
        assert_eq!(neu, "<x><generic:newPackage>ZNEU</generic:newPackage></x>");
    }

    #[test]
    fn eine_antwort_ohne_newpackage_wird_abgelehnt() {
        let fehler = umhaengen("<generic:genericRefactoring/>", "ZNEU", None).unwrap_err();
        assert!(fehler.contains("kein `newPackage`"), "{fehler}");
        assert!(fehler.contains("nichts geändert"), "{fehler}");
        // Ein leeres Ziel auch.
        assert!(umhaengen(ENTWURF, "  ", None)
            .unwrap_err()
            .contains("Zielpaket"));
    }

    #[test]
    fn nur_erprobte_arten_lassen_sich_verschieben() {
        for typ in [
            "CLAS/OC", "intf/oi", "TABL/DT", "TABL/DS", "DOMA/DD", "DTEL/DE",
        ] {
            assert!(umhaengbar(typ), "{typ}");
        }
        for typ in ["FUGR/F", "FUGR/FF", "SHLP/", "TOBJ/", "PROG/P", ""] {
            assert!(!umhaengbar(typ), "{typ}");
        }
        let text = nicht_umhaengbar("FUGR/F");
        assert!(text.contains("SE03"), "{text}");
        assert!(text.contains("CLAS"), "{text}");
        assert!(text.contains("nichts geändert"), "{text}");
    }
}
