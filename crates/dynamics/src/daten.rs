// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! JSON → Werte (Dataverse-Web-API).
//!
//! Dataverse liefert zu jedem Wert optional einen **formatierten** Wert als
//! Nachbarfeld: `estimatedclosedate` und
//! `estimatedclosedate@OData.Community.Display.V1.FormattedValue` („31.12.2026“).
//! Für ein Modell ist der formatierte Wert meist der brauchbare; Lookups tragen
//! ihren Anzeigenamen ebenfalls dort und ihre Id in `_feld_value`.
//!
//! Rein und ohne Zustand, damit ohne Netz prüfbar.

use serde_json::Value;

/// Das Nachbarfeld mit dem formatierten Wert.
pub fn formatierter_schluessel(feld: &str) -> String {
    format!("{feld}@OData.Community.Display.V1.FormattedValue")
}

/// Der Wert unter einem Punktpfad: `"name"`, `"value.0.id"`.
pub fn wert<'a>(baum: &'a Value, pfad: &str) -> Option<&'a Value> {
    let mut aktuell = baum;
    for teil in pfad.split('.').filter(|teil| !teil.is_empty()) {
        aktuell = match teil.parse::<usize>() {
            Ok(index) => aktuell.get(index)?,
            Err(_) => aktuell.get(teil)?,
        };
    }
    (!aktuell.is_null()).then_some(aktuell)
}

/// Ein Text unter einem Punktpfad.
pub fn text(baum: &Value, pfad: &str) -> Option<String> {
    let wert = match wert(baum, pfad)? {
        Value::String(wert) => wert.trim().to_string(),
        Value::Number(zahl) => zahl.to_string(),
        Value::Bool(wahr) => wahr.to_string(),
        _ => return None,
    };
    (!wert.is_empty()).then_some(wert)
}

/// Wie [`text`], aber mit Vorgabe.
pub fn text_oder(baum: &Value, pfad: &str, vorgabe: &str) -> String {
    text(baum, pfad).unwrap_or_else(|| vorgabe.to_string())
}

/// Eine Zahl unter einem Punktpfad.
pub fn zahl(baum: &Value, pfad: &str) -> Option<f64> {
    match wert(baum, pfad)? {
        Value::Number(zahl) => zahl.as_f64(),
        Value::String(wert) => wert.trim().parse().ok(),
        _ => None,
    }
}

/// Eine Wahrheit unter einem Punktpfad.
pub fn wahr(baum: &Value, pfad: &str) -> bool {
    matches!(wert(baum, pfad), Some(Value::Bool(true)))
}

/// Der formatierte Wert eines Feldes (Datum, Geld, Auswahl, Lookup).
pub fn formatiert(baum: &Value, feld: &str) -> Option<String> {
    let text = baum.get(formatierter_schluessel(feld))?.as_str()?.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// Der brauchbare Wert eines Feldes: formatiert, sonst roh.
///
/// Ein Datum ist roh `2026-12-31T23:59:59Z` und formatiert `31.12.2026`; ein
/// Geldbetrag roh `12500.0000` und formatiert `12.500,00 €`. Der formatierte
/// Wert ist der, den der User in Dynamics sieht.
pub fn anzeige(baum: &Value, feld: &str) -> Option<String> {
    formatiert(baum, feld).or_else(|| text(baum, feld))
}

/// Die Id eines Lookups (`_customerid_value`).
pub fn lookup_id(baum: &Value, feld: &str) -> Option<String> {
    text(baum, &format!("_{feld}_value"))
}

/// Die Liste einer Antwort: Dataverse verpackt sie als `{ "value": [ … ] }`.
pub fn liste(baum: &Value) -> &[Value] {
    const LEER: &[Value] = &[];
    match baum.get("value") {
        Some(Value::Array(eintraege)) => eintraege,
        _ => LEER,
    }
}

/// Ein Datum aus ISO-Text auf `JJJJ-MM-TT` (oder `JJJJ-MM-TT hh:mm`).
pub fn datum(text: Option<String>) -> Option<String> {
    let text = text?;
    let text = text.trim();
    if text.len() < 10 {
        return Some(text.to_string());
    }
    let tag = &text[..10];
    if !tag
        .chars()
        .all(|zeichen| zeichen.is_ascii_digit() || zeichen == '-')
    {
        return Some(text.to_string());
    }
    let zeit = text.get(11..16).unwrap_or_default();
    if zeit.len() == 5 && zeit.as_bytes()[2] == b':' && zeit != "00:00" {
        Some(format!("{tag} {zeit}"))
    } else {
        Some(tag.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn punktpfade_finden_werte() {
        let baum = json!({
            "name": "Contoso GmbH",
            "value": [ { "id": 1 }, { "id": 2 } ],
            "estimatedvalue": 12500.0,
            "statecode": 0
        });
        assert_eq!(text(&baum, "name").as_deref(), Some("Contoso GmbH"));
        assert_eq!(text(&baum, "value.1.id").as_deref(), Some("2"));
        assert_eq!(zahl(&baum, "estimatedvalue"), Some(12500.0));
        assert_eq!(text(&baum, "gibtsnicht"), None);
        assert_eq!(text_oder(&baum, "gibtsnicht", "-"), "-");
        assert!(!wahr(&baum, "name"));
    }

    #[test]
    fn der_formatierte_wert_geht_vor() {
        let opportunity = json!({
            "estimatedvalue": 12500.0,
            "estimatedvalue@OData.Community.Display.V1.FormattedValue": "12.500,00 €",
            "estimatedclosedate": "2026-12-31T23:59:59Z",
            "estimatedclosedate@OData.Community.Display.V1.FormattedValue": "31.12.2026"
        });
        assert_eq!(
            anzeige(&opportunity, "estimatedvalue").as_deref(),
            Some("12.500,00 €")
        );
        assert_eq!(
            anzeige(&opportunity, "estimatedclosedate").as_deref(),
            Some("31.12.2026")
        );
        // Ohne formatierten Wert bleibt der rohe.
        assert_eq!(
            formatiert(&opportunity, "estimatedclosedate"),
            Some("31.12.2026".to_string())
        );
        assert_eq!(
            text(&opportunity, "estimatedclosedate").as_deref(),
            Some("2026-12-31T23:59:59Z")
        );
    }

    #[test]
    fn lookup_anzeige_und_id() {
        let kunde = json!({
            "name": "Contoso GmbH",
            "_customerid_value": "9d5f0b0a-0000-0000-0000-000000000001",
            "_customerid_value@OData.Community.Display.V1.FormattedValue": "Contoso GmbH"
        });
        assert_eq!(
            lookup_id(&kunde, "customerid").as_deref(),
            Some("9d5f0b0a-0000-0000-0000-000000000001")
        );
        assert_eq!(
            anzeige(&kunde, "_customerid_value").as_deref(),
            Some("Contoso GmbH")
        );
    }

    #[test]
    fn listen_kommen_aus_value() {
        let baum = json!({ "value": [1, 2, 3] });
        assert_eq!(liste(&baum).len(), 3);
        assert!(liste(&json!({})).is_empty());
        assert!(liste(&json!({ "value": null })).is_empty());
    }

    #[test]
    fn daten_werden_gekuerzt() {
        assert_eq!(
            datum(Some("2026-11-20T10:15:00Z".into())).as_deref(),
            Some("2026-11-20 10:15")
        );
        assert_eq!(
            datum(Some("2026-11-20".into())).as_deref(),
            Some("2026-11-20")
        );
        assert_eq!(datum(Some("kurz".into())).as_deref(), Some("kurz"));
        assert_eq!(datum(None), None);
    }
}
