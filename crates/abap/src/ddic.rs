// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! DDIC-Objekte als XML: Domänen und Datenelemente (Paket A3, Vorgabe 6).
//!
//! Die Quelltext-Werkzeuge helfen hier nicht: eine Domäne und ein Datenelement
//! sind keine Quelltext-Objekte, `abap_write` bekommt auf ihrer Adresse ein
//! `404`. ADT spricht sie als **XML** an:
//!
//! | Art | Adresse | Medientyp |
//! |---|---|---|
//! | `DOMA/DD` | `/sap/bc/adt/ddic/domains/<n>` | `application/vnd.sap.adt.domains.v2+xml` |
//! | `DTEL/DE` | `/sap/bc/adt/ddic/dataelements/<n>` | `application/vnd.sap.adt.dataelements.v2+xml` |
//! | `TTYP/DA` | `/sap/bc/adt/ddic/tabletypes/<n>` | **ungeprüft** – darum nicht im Angebot |
//!
//! Tabellentypen (`TTYP/DA`) bleiben offen: ihren Medientyp konnte die Vorgabe
//! nicht sicher bestimmen („per GET eines Standardobjekts ermitteln,
//! ungeprüft“). Ein geratener Medientyp schreibt im Zweifel am Objekt vorbei,
//! statt es zu ändern – darum lehnt dieses Modul die Art mit Begründung ab,
//! statt zu raten ([`unbekannte_art`]).
//!
//! Zwei Prüfungen laufen **vor** dem `PUT`, weil SAP sonst still abschneidet
//! (Vorgabe 6): Festwerte höchstens 10 Zeichen, Feldbezeichner 10/20/40/55.
//! Geprüft wird am übergebenen XML, nicht am Namen des Objekts – die Grenzen
//! hängen am Inhalt.
//!
//! Kein Netz, kein Zustand: nur Text zu Text, unit-getestet.

use crate::adt::xml::Knoten;

/// So viele Zeichen nimmt SAP für einen Festwert (`low` und `high`).
pub const MAX_FESTWERT: usize = 10;

/// Die Feldbezeichner eines Datenelements und ihre Grenzen in Zeichen.
///
/// Kurz, mittel, lang und Überschrift – in dieser Reihenfolge (Vorgabe 6).
pub const BEZEICHNER: [(&str, usize); 4] = [
    ("shortFieldLabel", 10),
    ("mediumFieldLabel", 20),
    ("longFieldLabel", 40),
    ("headingFieldLabel", 55),
];

/// Eine DDIC-Art, die dieses Werkzeug als XML lesen und schreiben kann.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Art {
    /// Eine Domäne (`DOMA/DD`).
    Domaene,
    /// Ein Datenelement (`DTEL/DE`).
    Datenelement,
}

/// Die Arten mit ihrer ADT-Kennung – mehr kann dieses Werkzeug nicht.
pub const ARTEN: [(&str, Art); 2] = [("DOMA/DD", Art::Domaene), ("DTEL/DE", Art::Datenelement)];

impl Art {
    /// Die Art aus dem Parameter `objectType` (`DOMA/DD`, auch `doma/dd`).
    pub fn aus_text(wert: &str) -> Option<Art> {
        let wert = wert.trim();
        ARTEN
            .iter()
            .find(|(typ, _)| typ.eq_ignore_ascii_case(wert))
            .map(|(_, art)| *art)
    }

    /// Die ADT-Kennung, z. B. `DOMA/DD`.
    pub fn typ(&self) -> &'static str {
        ARTEN
            .iter()
            .find(|(_, art)| art == self)
            .map(|(typ, _)| *typ)
            .unwrap_or("DOMA/DD")
    }

    /// Der Pfad unter `/sap/bc/adt/`.
    pub fn pfad(&self) -> &'static str {
        match self {
            Art::Domaene => "ddic/domains",
            Art::Datenelement => "ddic/dataelements",
        }
    }

    /// Der Medientyp, den ADT für diese Art liest **und** schreibt (v2).
    pub fn medientyp(&self) -> &'static str {
        match self {
            Art::Domaene => "application/vnd.sap.adt.domains.v2+xml",
            Art::Datenelement => "application/vnd.sap.adt.dataelements.v2+xml",
        }
    }

    /// Die Adresse des Objekts – Name klein, `/` als `%2F` (Regel 4).
    pub fn url(&self, name: &str) -> String {
        format!(
            "/sap/bc/adt/{}/{}",
            self.pfad(),
            crate::schreiben::url_name(name)
        )
    }
}

/// Die Arten als Aufzählung für eine Meldung.
pub fn arten() -> String {
    ARTEN
        .iter()
        .map(|(typ, _)| *typ)
        .collect::<Vec<_>>()
        .join(", ")
}

/// Die Meldung zu einer Art, die dieses Werkzeug nicht anfasst.
///
/// Tabellentypen bekommen einen eigenen Satz: sie sind nicht „unbekannt“,
/// sondern **offen** – der Medientyp ist ungeprüft.
pub fn unbekannte_art(typ: &str) -> String {
    if typ.trim().to_ascii_uppercase().starts_with("TTYP") {
        return format!(
            "Tabellentypen (TTYP/DA) bleiben offen: ihr Medientyp ließ sich nicht sicher \
             bestimmen (die Vorgabe nennt nur „per GET eines Standardobjekts ermitteln, \
             ungeprüft“). Ein geratener Medientyp schreibt im Zweifel am Objekt vorbei, darum \
             wurde nichts geschrieben. Möglich sind {}.",
            arten()
        );
    }
    format!(
        "Die Art „{typ}“ liest und schreibt dieses Werkzeug nicht; möglich sind {}.",
        arten()
    )
}

/// Das XML vor dem Schreiben prüfen (Vorgabe 6).
///
/// Gibt bei einem Verstoß den Grund zurück – dann geht **keine** Anfrage
/// hinaus. SAP würde den Wert sonst still abschneiden, und niemand sähe, dass
/// Festwert oder Bezeichner gekürzt im System stehen.
pub fn pruefen(xml: &str) -> Result<(), String> {
    if xml.trim().is_empty() {
        return Err(
            "Es wurde kein `xml` übergeben. `abap_ddic_get` liefert das XML eines vorhandenen \
             Objekts als Vorlage."
                .to_string(),
        );
    }
    let baum = Knoten::parse(xml)
        .map_err(|fehler| format!("Das übergebene `xml` ist nicht lesbar: {fehler}"))?;

    // Festwerte: `low` und `high` stehen je nach Release als Attribut oder als
    // Kindelement – beides wird gelesen.
    for festwert in baum.alle("fixValue") {
        let position = wert(festwert, "position");
        for seite in ["low", "high"] {
            let inhalt = wert(festwert, seite);
            let laenge = inhalt.chars().count();
            if laenge > MAX_FESTWERT {
                let wo = if position.is_empty() {
                    String::new()
                } else {
                    format!(" (Eintrag {position})")
                };
                return Err(format!(
                    "Der Festwert „{seite}“{wo} ist {laenge} Zeichen lang: „{inhalt}“. SAP nimmt \
                     höchstens {MAX_FESTWERT} Zeichen und schneidet sonst still ab – es wurde \
                     nichts geschrieben."
                ));
            }
        }
    }

    // Feldbezeichner: kurz, mittel, lang und Überschrift.
    for (element, grenze) in BEZEICHNER {
        for knoten in baum.alle(element) {
            let inhalt = knoten.text.trim();
            let laenge = inhalt.chars().count();
            if laenge > grenze {
                return Err(format!(
                    "Der Feldbezeichner „{}“ ist {laenge} Zeichen lang, erlaubt sind {grenze}: \
                     „{inhalt}“. SAP schneidet sonst still ab – es wurde nichts geschrieben.",
                    deutsch(element)
                ));
            }
        }
    }
    Ok(())
}

/// Ein Feld eines Knotens: erst als Attribut, sonst als Kindtext.
fn wert(knoten: &Knoten, name: &str) -> String {
    knoten
        .attr_gefuellt(name)
        .map(str::to_string)
        .or_else(|| knoten.kind_text(name).map(str::to_string))
        .unwrap_or_default()
}

/// Der deutsche Name eines Bezeichnerfeldes – für die Fehlermeldung.
fn deutsch(element: &str) -> &'static str {
    match element {
        "shortFieldLabel" => "kurz",
        "mediumFieldLabel" => "mittel",
        "longFieldLabel" => "lang",
        _ => "Überschrift",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Eine Domäne, wie ADT sie liefert: Festwerte als Kindelemente.
    const DOMAENE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<doma:domain xmlns:doma="http://www.sap.com/dictionary/domain"
  xmlns:adtcore="http://www.sap.com/adt/core"
  adtcore:name="ZDEMO_DOM" adtcore:type="DOMA/DD" adtcore:description="Demo-Domäne"
  adtcore:language="DE" adtcore:masterLanguage="DE">
  <adtcore:packageRef adtcore:name="$TMP"/>
  <doma:content>
    <doma:typeInformation>
      <doma:datatype>CHAR</doma:datatype>
      <doma:length>000002</doma:length>
      <doma:decimals>000000</doma:decimals>
    </doma:typeInformation>
    <doma:outputInformation>
      <doma:length>000002</doma:length>
      <doma:outputStyle>Normal</doma:outputStyle>
    </doma:outputInformation>
    <doma:valueInformation>
      <doma:fixValues>
        <doma:fixValue>
          <doma:position>0001</doma:position>
          <doma:low>AA</doma:low>
          <doma:high>AA</doma:high>
          <doma:text>Erster Wert</doma:text>
        </doma:fixValue>
        <doma:fixValue>
          <doma:position>0002</doma:position>
          <doma:low>BB</doma:low>
          <doma:text>Zweiter Wert</doma:text>
        </doma:fixValue>
      </doma:fixValues>
    </doma:valueInformation>
  </doma:content>
</doma:domain>"#;

    /// Ein Datenelement mit allen vier Bezeichnern.
    const DATENELEMENT: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<blue:wbobj xmlns:blue="http://www.sap.com/wbobj/dictionary/dtel"
  xmlns:adtcore="http://www.sap.com/adt/core"
  xmlns:dtel="http://www.sap.com/adt/dictionary/dataelements"
  adtcore:name="ZDEMO_DTEL" adtcore:type="DTEL/DE" adtcore:description="Demo-Datenelement"
  adtcore:language="DE" adtcore:masterLanguage="DE">
  <adtcore:packageRef adtcore:name="$TMP"/>
  <dtel:dataElement>
    <dtel:typeKind>domain</dtel:typeKind>
    <dtel:typeName>ZDEMO_DOM</dtel:typeName>
    <dtel:predefinedAbapType/>
    <dtel:shortFieldLabel>Art</dtel:shortFieldLabel>
    <dtel:mediumFieldLabel>Flugart</dtel:mediumFieldLabel>
    <dtel:longFieldLabel>Art des Fluges</dtel:longFieldLabel>
    <dtel:headingFieldLabel>Art</dtel:headingFieldLabel>
  </dtel:dataElement>
</blue:wbobj>"#;

    #[test]
    fn nur_domaene_und_datenelement_gehen() {
        assert_eq!(Art::aus_text("DOMA/DD"), Some(Art::Domaene));
        assert_eq!(Art::aus_text("doma/dd"), Some(Art::Domaene));
        assert_eq!(Art::aus_text(" DTEL/DE "), Some(Art::Datenelement));
        assert_eq!(Art::aus_text("dtel/de"), Some(Art::Datenelement));
        // Tabellentypen sind offen, alles andere unbekannt.
        assert_eq!(Art::aus_text("TTYP/DA"), None);
        assert_eq!(Art::aus_text("TABL/DT"), None);
        assert_eq!(Art::aus_text(""), None);
        assert_eq!(Art::Domaene.typ(), "DOMA/DD");
        assert_eq!(Art::Datenelement.typ(), "DTEL/DE");
        assert_eq!(arten(), "DOMA/DD, DTEL/DE");
        assert!(unbekannte_art("TABL/DT").contains("DOMA/DD"));
        // Eine offene Art wird als offen gemeldet, nicht als „unbekannt“.
        let offen = unbekannte_art("TTYP/DA");
        assert!(offen.contains("bleiben offen"), "{offen}");
        assert!(offen.contains("Medientyp"), "{offen}");
        assert!(offen.contains("DOMA/DD"), "{offen}");
        assert!(!unbekannte_art("TABL/DT").contains("bleiben offen"));
    }

    #[test]
    fn die_adresse_ist_klein_und_kodiert_namensraeume() {
        assert_eq!(
            Art::Domaene.url("ZDEMO_DOM"),
            "/sap/bc/adt/ddic/domains/zdemo_dom"
        );
        assert_eq!(
            Art::Datenelement.url("/FOO/DE"),
            "/sap/bc/adt/ddic/dataelements/%2Ffoo%2Fde"
        );
        assert_eq!(Art::Domaene.pfad(), "ddic/domains");
        assert_eq!(
            Art::Domaene.medientyp(),
            "application/vnd.sap.adt.domains.v2+xml"
        );
        assert_eq!(
            Art::Datenelement.medientyp(),
            "application/vnd.sap.adt.dataelements.v2+xml"
        );
    }

    #[test]
    fn ein_gueltiges_xml_geht_durch() {
        assert_eq!(pruefen(DOMAENE), Ok(()));
        assert_eq!(pruefen(DATENELEMENT), Ok(()));
    }

    #[test]
    fn ein_zu_langer_festwert_wird_vor_der_anfrage_abgelehnt() {
        let zu_lang = DOMAENE.replace(
            "<doma:low>AA</doma:low>",
            "<doma:low>ABCDEFGHIJK</doma:low>",
        );
        let fehler = pruefen(&zu_lang).unwrap_err();
        assert!(fehler.contains("Festwert"), "{fehler}");
        assert!(fehler.contains("0001"), "{fehler}");
        assert!(fehler.contains("11 Zeichen"), "{fehler}");
        // Genau zehn Zeichen sind erlaubt.
        let gerade = DOMAENE.replace("<doma:low>AA</doma:low>", "<doma:low>ABCDEFGHIJ</doma:low>");
        assert_eq!(pruefen(&gerade), Ok(()));
        // `high` wird genauso geprüft – und die Werte dürfen auch als Attribut
        // stehen, wie es andere Releases schreiben.
        let attribut = "<wurzel><fixValue low=\"AA\" high=\"ABCDEFGHIJK\"/></wurzel>";
        let fehler = pruefen(attribut).unwrap_err();
        assert!(fehler.contains("high"), "{fehler}");
        let gerade = "<wurzel><fixValue low=\"AA\" high=\"ABCDEFGHIJ\"/></wurzel>";
        assert_eq!(pruefen(gerade), Ok(()));
    }

    #[test]
    fn ein_zu_langer_bezeichner_wird_abgelehnt() {
        let kurz = DATENELEMENT.replace(
            "<dtel:shortFieldLabel>Art</dtel:shortFieldLabel>",
            "<dtel:shortFieldLabel>Elf Zeichen</dtel:shortFieldLabel>",
        );
        let fehler = pruefen(&kurz).unwrap_err();
        assert!(fehler.contains("kurz"), "{fehler}");
        assert!(fehler.contains("10"), "{fehler}");
        assert!(fehler.contains("11 Zeichen"), "{fehler}");

        // Mittel: 20, lang: 40, Überschrift: 55.
        let mittel = DATENELEMENT.replace(
            "<dtel:mediumFieldLabel>Flugart</dtel:mediumFieldLabel>",
            &format!(
                "<dtel:mediumFieldLabel>{}</dtel:mediumFieldLabel>",
                "m".repeat(21)
            ),
        );
        assert!(pruefen(&mittel).unwrap_err().contains("mittel"));
        let lang = DATENELEMENT.replace(
            "<dtel:longFieldLabel>Art des Fluges</dtel:longFieldLabel>",
            &format!(
                "<dtel:longFieldLabel>{}</dtel:longFieldLabel>",
                "l".repeat(41)
            ),
        );
        assert!(pruefen(&lang).unwrap_err().contains("lang"));
        // 55 Zeichen in der Überschrift sind noch in Ordnung, 56 nicht.
        let grenze = DATENELEMENT.replace(
            "<dtel:headingFieldLabel>Art</dtel:headingFieldLabel>",
            &format!(
                "<dtel:headingFieldLabel>{}</dtel:headingFieldLabel>",
                "ü".repeat(55)
            ),
        );
        assert_eq!(pruefen(&grenze), Ok(()));
        let zu_lang = DATENELEMENT.replace(
            "<dtel:headingFieldLabel>Art</dtel:headingFieldLabel>",
            &format!(
                "<dtel:headingFieldLabel>{}</dtel:headingFieldLabel>",
                "ü".repeat(56)
            ),
        );
        assert!(pruefen(&zu_lang).unwrap_err().contains("Überschrift"));
    }

    #[test]
    fn ein_leeres_oder_kaputtes_xml_wird_abgelehnt() {
        assert!(pruefen("").unwrap_err().contains("kein `xml`"));
        assert!(pruefen("   ").unwrap_err().contains("kein `xml`"));
        let fehler = pruefen("<doma:domain>").unwrap_err();
        assert!(fehler.contains("nicht lesbar"), "{fehler}");
    }
}
