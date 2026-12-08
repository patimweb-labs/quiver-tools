// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Pakete anlegen (Paket B, Vorgabe 10).
//!
//! Ein Paket ist kein Quelltext-Objekt, sondern ein Knoten im
//! Paketbaum (`DEVC/K`). ADT legt es als XML an:
//!
//! ```text
//! POST /sap/bc/adt/packages?corrNr=<tr>
//! Content-Type/Accept: application/vnd.sap.adt.packages.v2+xml
//! ```
//!
//! Drei Regeln der Vorgabe stehen hier, weil sie **vor** der Anfrage gelten:
//!
//! - **Nur Kundenpakete** (`$…`, `Z*`, `Y*`, `/ns/…`). Ein Paket im
//!   SAP-Standard legt dieses Werkzeug nicht an.
//! - **Lokale Pakete** (`$…`, und alles unter einem lokalen Paket) tragen die
//!   Softwarekomponente `LOCAL`, keine Transportschicht und
//!   `recordChanges="false"` – sie werden nicht transportiert, also gibt es auch
//!   keinen Auftrag (`corrNr`).
//! - **Transportierbare Pakete brauchen `recordChanges="true"`**, sonst
//!   antwortet SAP „Change recording must be activated“. Komponente und
//!   Transportschicht kommen aus dem Oberpaket (`TDEVC-DLVUNIT`,
//!   `TDEVC-PDEVCLASS`), wenn sie nicht übergeben wurden ([`aus_tdevc`]).
//!
//! Kein Netz, kein Zustand: nur Text zu Text (unit-getestet).

use crate::adt::daten::{abfrage, Abfrage};
use crate::adt::xml::attribut_wert;
use crate::adt::AdtFehler;
use crate::schreiben::{im_kundennamensraum, url_name};

/// Der Medientyp, den ADT für Pakete liest und schreibt (v2).
pub const MEDIENTYP: &str = "application/vnd.sap.adt.packages.v2+xml";

/// Der Anlegepfad (`POST`).
pub const PFAD: &str = "/sap/bc/adt/packages";

/// Die Softwarekomponente eines lokalen Pakets.
pub const LOKAL: &str = "LOCAL";

/// Ist das ein lokales Paket (`$TMP`, `$FOO`)?
pub fn ist_lokal(name: &str) -> bool {
    let name = name.trim();
    name.len() > 1 && name.starts_with('$')
}

/// Ein Paket, das dieses Werkzeug anlegen darf: `$…`, `Z*`, `Y*` oder `/ns/…`.
pub fn name_erlaubt(name: &str) -> bool {
    ist_lokal(name) || im_kundennamensraum(name)
}

/// Die Art eines Pakets: `development` (Objekte erlaubt) oder `main` (nur
/// Unterpakete).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Art {
    Entwicklung,
    Haupt,
}

impl Art {
    /// Die Art aus dem Parameter `packageType`; ohne Angabe `development`.
    pub fn aus_text(wert: Option<&str>) -> Result<Art, String> {
        let wert = wert.map(str::trim).unwrap_or_default();
        if wert.is_empty() || wert.eq_ignore_ascii_case("development") {
            return Ok(Art::Entwicklung);
        }
        if wert.eq_ignore_ascii_case("main") {
            return Ok(Art::Haupt);
        }
        Err(format!(
            "`packageType` muss `development` oder `main` sein, nicht „{wert}“."
        ))
    }

    /// Der Wert, den SAP im Rumpf erwartet.
    pub fn name(&self) -> &'static str {
        match self {
            Art::Entwicklung => "development",
            Art::Haupt => "main",
        }
    }
}

/// Was in den Rumpf geht.
#[derive(Debug, Clone)]
pub struct Angaben<'a> {
    /// Paketname, z. B. `ZDEMO`.
    pub name: &'a str,
    pub beschreibung: &'a str,
    /// Das Oberpaket, z. B. `$TMP` oder `ZDEMO_OBEN`.
    pub oberpaket: &'a str,
    pub art: Art,
    /// Softwarekomponente (`HOME`, `LOCAL`, …); leer heißt „nicht gesetzt“.
    pub komponente: &'a str,
    /// Transportschicht (`ZA4H`, …); leer heißt „keine“.
    pub schicht: &'a str,
    /// Originalsprache, zweistellig.
    pub sprache: &'a str,
    /// Der verantwortliche Benutzer.
    pub verantwortlich: &'a str,
    /// Wird der Inhalt des Pakets aufgezeichnet? Bei lokalen Paketen nicht.
    pub aenderungen_aufzeichnen: bool,
}

/// Der Rumpf für `abap_package_create` (Vorgabe 10).
pub fn rumpf(angaben: &Angaben<'_>) -> String {
    let art = attribut_wert(angaben.art.name());
    let schicht = match angaben.schicht.trim() {
        "" => "<pak:transportLayer/>".to_string(),
        schicht => format!(
            "<pak:transportLayer pak:name=\"{}\"/>",
            attribut_wert(schicht)
        ),
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<pak:package xmlns:pak=\"http://www.sap.com/adt/packages\" xmlns:adtcore=\"http://www.sap.com/adt/core\"
  adtcore:name=\"{name}\" adtcore:type=\"DEVC/K\" adtcore:description=\"{beschreibung}\"
  adtcore:language=\"{sprache}\" adtcore:masterLanguage=\"{sprache}\"
  adtcore:responsible=\"{verantwortlich}\">
  <adtcore:packageRef adtcore:name=\"{name}\"/>
  <pak:attributes pak:packageType=\"{art}\" pak:recordChanges=\"{aufzeichnen}\"/>
  <pak:superPackage adtcore:name=\"{oberpaket}\"/>
  <pak:applicationComponent/>
  <pak:transport><pak:softwareComponent pak:name=\"{komponente}\"/>{schicht}</pak:transport>
  <pak:translation/><pak:useAccesses/><pak:packageInterfaces/><pak:subPackages/>
</pak:package>",
        name = attribut_wert(angaben.name.trim()),
        beschreibung = attribut_wert(angaben.beschreibung),
        sprache = attribut_wert(angaben.sprache),
        verantwortlich = attribut_wert(angaben.verantwortlich),
        aufzeichnen = if angaben.aenderungen_aufzeichnen {
            "true"
        } else {
            "false"
        },
        oberpaket = attribut_wert(angaben.oberpaket),
        komponente = attribut_wert(angaben.komponente.trim()),
    )
}

/// Die Adresse eines Pakets.
pub fn url(name: &str) -> String {
    format!("{PFAD}/{}", url_name(name))
}

/// Softwarekomponente und Transportschicht aus der `TDEVC`-Zeile des
/// Oberpakets (`DLVUNIT`, `PDEVCLASS`).
///
/// Gelesen wird über die Datenvorschau; fehlen die Spalten, ist das Ergebnis
/// leer – dann muss der Agent die Werte übergeben.
pub fn aus_tdevc(xml: &str) -> Result<(String, String), AdtFehler> {
    Ok(werte(&abfrage(xml)?))
}

/// Dieselben Werte aus einer schon gelesenen Abfrage.
pub fn werte(abfrage: &Abfrage) -> (String, String) {
    let spalte = |name: &str| {
        abfrage
            .spalten
            .iter()
            .position(|spalte| spalte.eq_ignore_ascii_case(name))
    };
    let wert = |stelle: usize| {
        abfrage
            .zeilen
            .first()
            .and_then(|zeile| zeile.get(stelle))
            .map(|wert| wert.trim().to_string())
            .unwrap_or_default()
    };
    match (spalte("DLVUNIT"), spalte("PDEVCLASS")) {
        (Some(komponente), Some(schicht)) => (wert(komponente), wert(schicht)),
        _ => (String::new(), String::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn angaben<'a>(name: &'a str, oberpaket: &'a str) -> Angaben<'a> {
        Angaben {
            name,
            beschreibung: "Demo & Paket",
            oberpaket,
            art: Art::Entwicklung,
            komponente: "HOME",
            schicht: "ZA4H",
            sprache: "DE",
            verantwortlich: "DEVELOPER",
            aenderungen_aufzeichnen: true,
        }
    }

    #[test]
    fn nur_kundenpakete_und_lokale_pakete_gehen() {
        assert!(name_erlaubt("$TMP"));
        assert!(name_erlaubt("$FOO"));
        assert!(name_erlaubt("ZDEMO"));
        assert!(name_erlaubt("y_demo"));
        assert!(name_erlaubt("/FOO/BAR"));
        assert!(!name_erlaubt("SAPBC"));
        assert!(!name_erlaubt("$"));
        assert!(!name_erlaubt(""));
        // `$TMP` ist ein Paket, aber kein Kunden-Namensraum.
        assert!(!im_kundennamensraum("$TMP"));
        assert!(ist_lokal(" $demo "));
        assert!(!ist_lokal("ZDEMO"));
    }

    #[test]
    fn der_rumpf_hat_die_form_der_vorgabe() {
        let text = rumpf(&angaben("ZDEMO", "$TMP"));
        assert!(text.contains("<pak:package"), "{text}");
        assert!(
            text.contains("xmlns:pak=\"http://www.sap.com/adt/packages\""),
            "{text}"
        );
        assert!(text.contains("adtcore:name=\"ZDEMO\""), "{text}");
        assert!(text.contains("adtcore:type=\"DEVC/K\""), "{text}");
        assert!(
            text.contains("adtcore:description=\"Demo &amp; Paket\""),
            "{text}"
        );
        assert!(text.contains("adtcore:language=\"DE\""), "{text}");
        assert!(text.contains("adtcore:masterLanguage=\"DE\""), "{text}");
        assert!(text.contains("adtcore:responsible=\"DEVELOPER\""), "{text}");
        assert!(
            text.contains("<adtcore:packageRef adtcore:name=\"ZDEMO\"/>"),
            "{text}"
        );
        // Ohne `recordChanges="true"` antwortet SAP „Change recording must be
        // activated“.
        assert!(
            text.contains("pak:packageType=\"development\" pak:recordChanges=\"true\""),
            "{text}"
        );
        assert!(
            text.contains("<pak:superPackage adtcore:name=\"$TMP\"/>"),
            "{text}"
        );
        assert!(
            text.contains("<pak:softwareComponent pak:name=\"HOME\"/>"),
            "{text}"
        );
        assert!(
            text.contains("<pak:transportLayer pak:name=\"ZA4H\"/>"),
            "{text}"
        );
        assert!(text.contains("<pak:translation/>"), "{text}");
        assert!(text.contains("<pak:subPackages/>"), "{text}");
        assert!(text.trim_end().ends_with("</pak:package>"));
    }

    #[test]
    fn ein_lokales_paket_hat_weder_schicht_noch_aufzeichnung() {
        let text = rumpf(&Angaben {
            komponente: LOKAL,
            schicht: "",
            aenderungen_aufzeichnen: false,
            ..angaben("$DEMO", "$TMP")
        });
        assert!(
            text.contains("pak:packageType=\"development\" pak:recordChanges=\"false\""),
            "{text}"
        );
        assert!(
            text.contains("<pak:softwareComponent pak:name=\"LOCAL\"/>"),
            "{text}"
        );
        assert!(text.contains("<pak:transportLayer/>"), "{text}");
        assert!(!text.contains("pak:name=\"\""), "{text}");
    }

    #[test]
    fn ein_hauptpaket_traegt_nur_unterpakete() {
        let text = rumpf(&Angaben {
            art: Art::Haupt,
            ..angaben("ZDEMO_OBEN", "ZDEMO")
        });
        assert!(text.contains("pak:packageType=\"main\""), "{text}");
        // Dieselbe Transportregel wie bei einem Entwicklungspaket: aufzeichnen.
        assert!(text.contains("pak:recordChanges=\"true\""), "{text}");
        assert_eq!(Art::Haupt.name(), "main");
    }

    #[test]
    fn die_art_kommt_aus_dem_parameter() {
        assert_eq!(Art::aus_text(None), Ok(Art::Entwicklung));
        assert_eq!(Art::aus_text(Some("")), Ok(Art::Entwicklung));
        assert_eq!(Art::aus_text(Some(" development ")), Ok(Art::Entwicklung));
        assert_eq!(Art::aus_text(Some("MAIN")), Ok(Art::Haupt));
        let fehler = Art::aus_text(Some("transport")).unwrap_err();
        assert!(fehler.contains("development"), "{fehler}");
        assert!(fehler.contains("transport"), "{fehler}");
    }

    #[test]
    fn die_adresse_ist_klein_und_kodiert_namensraeume() {
        assert_eq!(url("ZDEMO"), "/sap/bc/adt/packages/zdemo");
        assert_eq!(url("/FOO/BAR"), "/sap/bc/adt/packages/%2Ffoo%2Fbar");
        assert_eq!(url(" $TMP "), "/sap/bc/adt/packages/$tmp");
    }

    #[test]
    fn komponente_und_schicht_kommen_aus_tdevc() {
        let xml = TDEVC;
        let (komponente, schicht) = aus_tdevc(xml).unwrap();
        assert_eq!(komponente, "HOME");
        assert_eq!(schicht, "ZA4H");
        // Ohne die Spalten bleibt es leer – dann muss der Agent sie übergeben.
        let (komponente, schicht) = aus_tdevc(TDEVC_OHNE_SPALTEN).unwrap();
        assert!(komponente.is_empty());
        assert!(schicht.is_empty());
    }

    /// So antwortet die Datenvorschau auf `TDEVC` (gekürzt).
    const TDEVC: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<dataPreview:tableData xmlns:dataPreview="http://www.sap.com/adt/dataPreview">
  <dataPreview:columns>
    <dataPreview:metadata dataPreview:name="DEVCLASS" dataPreview:type="C"/>
    <dataPreview:dataSet><dataPreview:data>ZDEMO_OBEN</dataPreview:data></dataPreview:dataSet>
  </dataPreview:columns>
  <dataPreview:columns>
    <dataPreview:metadata dataPreview:name="DLVUNIT" dataPreview:type="C"/>
    <dataPreview:dataSet><dataPreview:data>HOME </dataPreview:data></dataPreview:dataSet>
  </dataPreview:columns>
  <dataPreview:columns>
    <dataPreview:metadata dataPreview:name="PDEVCLASS" dataPreview:type="C"/>
    <dataPreview:dataSet><dataPreview:data>ZA4H</dataPreview:data></dataPreview:dataSet>
  </dataPreview:columns>
</dataPreview:tableData>"#;

    const TDEVC_OHNE_SPALTEN: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<dataPreview:tableData xmlns:dataPreview="http://www.sap.com/adt/dataPreview">
  <dataPreview:columns>
    <dataPreview:metadata dataPreview:name="DEVCLASS" dataPreview:type="C"/>
    <dataPreview:dataSet><dataPreview:data>ZDEMO_OBEN</dataPreview:data></dataPreview:dataSet>
  </dataPreview:columns>
</dataPreview:tableData>"#;
}
