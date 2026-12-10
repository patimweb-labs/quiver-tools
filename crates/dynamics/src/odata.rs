// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! OData-Abfragen für die Dataverse-Web-API.
//!
//! Nur das, was die Werkzeuge brauchen: `$select`, `$filter`, `$top`,
//! `$orderby`, `$expand`. Alles ist rein und ohne Netz prüfbar.
//!
//! Zwei Regeln, die hier erzwungen werden:
//!
//! - **Text wird escaped**, bevor er in einen Filter geht: ein Hochkomma im
//!   Kundennamen wird verdoppelt (`O'Brien` → `O''Brien`). Sonst könnte ein
//!   Agent mit einem Suchbegriff den Filter umbauen.
//! - **`$top` ist begrenzt**: höchstens [`TOP_HOECHSTENS`] Datensätze je Aufruf,
//!   damit eine Antwort nicht das Kontextfenster des Modells füllt.

use serde_json::Value;

/// Datensätze je Aufruf, wenn nichts angegeben ist.
pub const TOP_STANDARD: u32 = 20;

/// Obergrenze für `$top`.
pub const TOP_HOECHSTENS: u32 = 100;

/// Ein Textwert für einen OData-Filter: Hochkommas verdoppeln.
pub fn text_wert(roh: &str) -> String {
    format!("'{}'", roh.trim().replace('\'', "''"))
}

/// `contains(feld,'text')` – die Suche, die Dataverse auf Textfeldern versteht.
pub fn enthaelt(feld: &str, suche: &str) -> String {
    format!("contains({feld},{})", text_wert(suche))
}

/// `beginnt_mit(feld,'text')`.
pub fn beginnt_mit(feld: &str, suche: &str) -> String {
    format!("startswith({feld},{})", text_wert(suche))
}

/// `feld eq 'text'`.
pub fn gleich(feld: &str, wert: &str) -> String {
    format!("{feld} eq {}", text_wert(wert))
}

/// `_feld_value eq <guid>` – ein Nachschlagefeld (Lookup) gegen eine Id.
///
/// Dataverse vergleicht Lookups als `Edm.Guid`: **ohne** Hochkommas. Mit
/// Hochkommas (`eq '<guid>'`) antwortet es mit `400` („Edm.Guid and
/// Edm.String“). Die Id muss vorher durch [`ist_guid`] gegangen sein – sie
/// steht roh im Filter, ein Escaping gibt es für eine Zahl nicht.
pub fn id_gleich(feld: &str, id: &str) -> String {
    debug_assert!(ist_guid(id), "keine GUID: {id}");
    format!("{feld} eq {}", id.trim())
}

/// Mehrere Bedingungen mit `or` verbinden, geklammert; leere fallen weg.
pub fn oder(teile: impl IntoIterator<Item = String>) -> Option<String> {
    let teile: Vec<String> = teile
        .into_iter()
        .map(|teil| teil.trim().to_string())
        .filter(|teil| !teil.is_empty())
        .collect();
    match teile.len() {
        0 => None,
        1 => teile.into_iter().next(),
        _ => Some(format!("({})", teile.join(" or "))),
    }
}

/// `feld eq 0` (Zahlen und Wahrheitswerte ohne Hochkommas).
pub fn zahl_gleich(feld: &str, wert: i64) -> String {
    format!("{feld} eq {wert}")
}

/// Mehrere Bedingungen mit `and` verbinden; leere Teile fallen weg.
pub fn und(teile: impl IntoIterator<Item = String>) -> Option<String> {
    let teile: Vec<String> = teile
        .into_iter()
        .map(|teil| teil.trim().to_string())
        .filter(|teil| !teil.is_empty())
        .collect();
    (!teile.is_empty()).then(|| teile.join(" and "))
}

/// Eine Datensatz-Id: 8-4-4-4-12 Hexziffern, sonst nichts.
///
/// Dataverse-Ids stehen in Klammern im Pfad (`accounts(<id>)`). Ein Id-Text aus
/// einem Tool-Aufruf geht darum durch diese Prüfung, bevor er in einen Pfad
/// kommt – ein Pfad ist kein Filter, hier gibt es kein Escaping.
pub fn ist_guid(roh: &str) -> bool {
    let roh = roh.trim();
    let teile: Vec<&str> = roh.split('-').collect();
    let laengen = [8, 4, 4, 4, 12];
    teile.len() == laengen.len()
        && teile
            .iter()
            .zip(laengen)
            .all(|(teil, laenge)| teil.len() == laenge)
        && roh
            .chars()
            .all(|zeichen| zeichen.is_ascii_hexdigit() || zeichen == '-')
}

/// Wie viele Datensätze: der Wunsch des Aufrufers, begrenzt.
pub fn top(roh: Option<u32>) -> u32 {
    roh.unwrap_or(TOP_STANDARD).clamp(1, TOP_HOECHSTENS)
}

/// Eine OData-Abfrage, die sich aus Bausteinen zusammensetzt.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Abfrage {
    paare: Vec<(String, String)>,
}

impl Abfrage {
    /// Eine leere Abfrage.
    pub fn neu() -> Self {
        Self::default()
    }

    /// `$select` – nur diese Felder, in dieser Reihenfolge.
    pub fn select(mut self, felder: &[&str]) -> Self {
        if !felder.is_empty() {
            self.paare.push(("$select".to_string(), felder.join(",")));
        }
        self
    }

    /// `$filter` – ein fertiger OData-Ausdruck.
    pub fn filter(mut self, ausdruck: impl Into<String>) -> Self {
        let ausdruck = ausdruck.into();
        if !ausdruck.trim().is_empty() {
            self.paare.push(("$filter".to_string(), ausdruck));
        }
        self
    }

    /// `$top`.
    pub fn top(mut self, anzahl: u32) -> Self {
        self.paare.push(("$top".to_string(), anzahl.to_string()));
        self
    }

    /// `$orderby`.
    pub fn orderby(mut self, ausdruck: impl Into<String>) -> Self {
        self.paare.push(("$orderby".to_string(), ausdruck.into()));
        self
    }

    /// `$expand` – verwandte Datensätze in derselben Antwort.
    pub fn expand(mut self, ausdruck: impl Into<String>) -> Self {
        self.paare.push(("$expand".to_string(), ausdruck.into()));
        self
    }

    /// Die Paare für die Adresse.
    pub fn paare(&self) -> &[(String, String)] {
        &self.paare
    }

    /// Der Wert eines Parameters (Tests).
    pub fn wert(&self, name: &str) -> Option<&str> {
        self.paare
            .iter()
            .find(|(schluessel, _)| schluessel == name)
            .map(|(_, wert)| wert.as_str())
    }
}

/// Der Text eines OData-Fehlers, falls die Antwort einen enthält.
pub fn fehler_text(antwort: &Value) -> Option<String> {
    antwort
        .get("error")?
        .get("message")?
        .as_str()
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn hochkommas_werden_verdoppelt() {
        assert_eq!(text_wert("Contoso"), "'Contoso'");
        assert_eq!(text_wert("O'Brien"), "'O''Brien'");
        assert_eq!(text_wert("  Nordwind  "), "'Nordwind'");
        // Ein Agent kann den Filter nicht mit einem Hochkomma verlassen.
        assert_eq!(
            enthaelt("name", "x' or name ne '"),
            "contains(name,'x'' or name ne ''')"
        );
    }

    #[test]
    fn bedingungen_werden_verbunden_und_leere_fallen_weg() {
        let filter = und([
            enthaelt("name", "Contoso"),
            String::new(),
            zahl_gleich("statecode", 0),
        ])
        .unwrap();
        assert_eq!(filter, "contains(name,'Contoso') and statecode eq 0");
        assert_eq!(und(Vec::new()), None);
        assert_eq!(und([String::new()]), None);
    }

    #[test]
    fn ein_lookup_vergleicht_die_guid_ohne_hochkommas() {
        let id = "9d5f0b0a-1111-2222-3333-444455556666";
        assert_eq!(
            id_gleich("_parentcustomerid_value", id),
            "_parentcustomerid_value eq 9d5f0b0a-1111-2222-3333-444455556666"
        );
        assert!(!id_gleich("_customerid_value", id).contains('\''));
    }

    #[test]
    fn oder_klammert_und_laesst_leere_weg() {
        assert_eq!(oder(Vec::new()), None);
        assert_eq!(
            oder(["a eq 1".to_string(), String::new()]).unwrap(),
            "a eq 1"
        );
        assert_eq!(
            oder(["a eq 1".to_string(), "b eq 2".to_string()]).unwrap(),
            "(a eq 1 or b eq 2)"
        );
    }

    #[test]
    fn top_ist_begrenzt() {
        assert_eq!(top(None), TOP_STANDARD);
        assert_eq!(top(Some(5)), 5);
        assert_eq!(top(Some(0)), 1);
        assert_eq!(top(Some(5000)), TOP_HOECHSTENS);
    }

    #[test]
    fn nur_echte_guids_kommen_in_einen_pfad() {
        assert!(ist_guid("9d5f0b0a-1111-2222-3333-444455556666"));
        assert!(ist_guid("9D5F0B0A-1111-2222-3333-444455556666"));
        assert!(!ist_guid("9d5f0b0a"));
        assert!(!ist_guid("../accounts"));
        assert!(!ist_guid("9d5f0b0a-1111-2222-3333-44445555666g"));
        assert!(!ist_guid(""));
    }

    #[test]
    fn die_abfrage_setzt_die_parameter() {
        let abfrage = Abfrage::neu()
            .select(&["name", "accountnumber"])
            .filter(enthaelt("name", "Contoso"))
            .top(10)
            .orderby("modifiedon desc");
        assert_eq!(abfrage.wert("$select"), Some("name,accountnumber"));
        assert_eq!(abfrage.wert("$filter"), Some("contains(name,'Contoso')"));
        assert_eq!(abfrage.wert("$top"), Some("10"));
        assert_eq!(abfrage.wert("$orderby"), Some("modifiedon desc"));
        assert_eq!(abfrage.wert("$expand"), None);
        // Leere Bausteine verschwinden.
        assert_eq!(Abfrage::neu().select(&[]).filter("  ").paare().len(), 0);
    }

    #[test]
    fn ein_dataverse_fehler_wird_erkannt() {
        let antwort = json!({
            "error": {
                "code": "0x80040217",
                "message": "Der Datensatz wurde nicht gefunden."
            }
        });
        assert_eq!(
            fehler_text(&antwort).as_deref(),
            Some("Der Datensatz wurde nicht gefunden.")
        );
        assert_eq!(fehler_text(&json!({})), None);
    }
}
