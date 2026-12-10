// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Datensätze → Text für den Agenten.
//!
//! Reine Funktionen ohne Netz: dieselbe Antwort ergibt immer denselben Text.
//! Die Feldnamen sind die logischen Namen von Dataverse (`name`,
//! `estimatedclosedate`, `_customerid_value`); angezeigt wird der formatierte
//! Wert, also das, was der User in Dynamics sieht.
//!
//! Zwei Grundsätze:
//!
//! - **Keine Ids als Rauschen**: ein Datensatz wird mit Name und Nummer
//!   gezeigt; die Id nur dort, wo ein Werkzeug sie wieder braucht.
//! - **Nichts erfinden**: fehlt ein Feld, fällt das Stück weg, statt „None“ zu
//!   drucken.

use serde_json::Value;

use crate::daten;

/// Die Teile einer Zeile mit ` · ` verbinden; leere Teile fallen weg.
pub fn zeile(teile: impl IntoIterator<Item = Option<String>>) -> String {
    let teile: Vec<String> = teile
        .into_iter()
        .flatten()
        .map(|teil| teil.trim().to_string())
        .filter(|teil| !teil.is_empty())
        .collect();
    teile.join(" · ")
}

/// Eine Liste als Text mit Überschrift und Anzahl.
pub fn liste(
    titel: &str,
    eintraege: &[Value],
    eine: impl Fn(&Value) -> String,
    leer: &str,
) -> String {
    if eintraege.is_empty() {
        return leer.to_string();
    }
    let mut text = format!("{titel} ({}):", eintraege.len());
    for eintrag in eintraege {
        let zeile = eine(eintrag);
        if !zeile.is_empty() {
            text.push_str(&format!("\n- {zeile}"));
        }
    }
    text
}

/// Ein Kunde (Tabelle `account`).
pub fn kunde(datensatz: &Value) -> String {
    zeile([
        daten::anzeige(datensatz, "name"),
        daten::anzeige(datensatz, "accountnumber"),
        daten::anzeige(datensatz, "telephone1"),
        daten::anzeige(datensatz, "websiteurl"),
        daten::anzeige(datensatz, "address1_city"),
        id_hinweis(datensatz),
    ])
}

/// Ein Kontakt (Tabelle `contact`).
pub fn kontakt(datensatz: &Value) -> String {
    zeile([
        daten::anzeige(datensatz, "fullname"),
        daten::anzeige(datensatz, "jobtitle"),
        daten::anzeige(datensatz, "emailaddress1"),
        daten::anzeige(datensatz, "telephone1"),
        // Der Kunde des Kontakts steht als formatierter Lookup-Wert daneben.
        daten::anzeige(datensatz, "_parentcustomerid_value").map(|kunde| format!("bei {kunde}")),
        id_hinweis(datensatz),
    ])
}

/// Eine Verkaufschance (Tabelle `opportunity`).
pub fn verkaufschance(datensatz: &Value) -> String {
    zeile([
        daten::anzeige(datensatz, "name"),
        daten::anzeige(datensatz, "_customerid_value"),
        daten::anzeige(datensatz, "estimatedvalue"),
        daten::anzeige(datensatz, "estimatedclosedate").map(|datum| format!("zum {datum}")),
        daten::anzeige(datensatz, "stepname"),
        daten::anzeige(datensatz, "statecode"),
        id_hinweis(datensatz),
    ])
}

/// Ein Lead (Tabelle `lead`).
pub fn lead(datensatz: &Value) -> String {
    zeile([
        daten::anzeige(datensatz, "fullname"),
        daten::anzeige(datensatz, "companyname"),
        daten::anzeige(datensatz, "jobtitle"),
        daten::anzeige(datensatz, "emailaddress1"),
        daten::anzeige(datensatz, "telephone1"),
        daten::anzeige(datensatz, "statuscode"),
        id_hinweis(datensatz),
    ])
}

/// Ein Eintrag aus dem Verlauf (Tabelle `activitypointer`).
pub fn aktivitaet(datensatz: &Value) -> String {
    let termin = daten::anzeige(datensatz, "scheduledend")
        .or_else(|| daten::anzeige(datensatz, "actualend"))
        .or_else(|| daten::anzeige(datensatz, "createdon"));
    zeile([
        daten::anzeige(datensatz, "activitytypecode"),
        daten::anzeige(datensatz, "subject"),
        termin,
        daten::anzeige(datensatz, "statecode"),
        daten::anzeige(datensatz, "_regardingobjectid_value"),
    ])
}

/// Ein einzelner Datensatz mit allen gezeigten Feldern, mehrzeilig.
pub fn datensatz(titel: &str, datensatz: &Value, felder: &[(&str, &str)]) -> String {
    let mut text = titel.to_string();
    for (schluessel, beschriftung) in felder {
        if let Some(wert) = daten::anzeige(datensatz, schluessel) {
            text.push_str(&format!("\n{beschriftung}: {wert}"));
        }
    }
    text
}

/// Die Id am Ende einer Zeile, damit ein Werkzeug sie wieder finden kann.
fn id_hinweis(datensatz: &Value) -> Option<String> {
    daten::anzeige(datensatz, "accountid")
        .or_else(|| daten::anzeige(datensatz, "contactid"))
        .or_else(|| daten::anzeige(datensatz, "opportunityid"))
        .or_else(|| daten::anzeige(datensatz, "leadid"))
        .map(|id| format!("Id {id}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn leere_teile_fallen_weg() {
        assert_eq!(
            zeile([
                Some("a".to_string()),
                None,
                Some("  ".to_string()),
                Some(" b ".to_string())
            ]),
            "a · b"
        );
        assert_eq!(zeile(Vec::new()), "");
    }

    #[test]
    fn ein_kunde_zeigt_was_der_user_sieht() {
        let eintrag = json!({
            "name": "Contoso GmbH",
            "accountnumber": "K-1001",
            "telephone1": "+49 89 1234",
            "address1_city": "München",
            "accountid": "9d5f0b0a-1111-2222-3333-444455556666"
        });
        assert_eq!(
            kunde(&eintrag),
            "Contoso GmbH · K-1001 · +49 89 1234 · München · Id 9d5f0b0a-1111-2222-3333-444455556666"
        );
    }

    #[test]
    fn eine_verkaufschance_nimmt_den_formatierten_wert() {
        let chance = json!({
            "name": "Neue Anlage Contoso",
            "_customerid_value@OData.Community.Display.V1.FormattedValue": "Contoso GmbH",
            "estimatedvalue": 12500.0,
            "estimatedvalue@OData.Community.Display.V1.FormattedValue": "12.500,00 €",
            "estimatedclosedate@OData.Community.Display.V1.FormattedValue": "31.12.2026",
            "stepname": "Vorschlag",
            "statecode@OData.Community.Display.V1.FormattedValue": "Offen"
        });
        let text = verkaufschance(&chance);
        assert!(text.contains("Neue Anlage Contoso"), "{text}");
        assert!(text.contains("Contoso GmbH"), "{text}");
        assert!(text.contains("12.500,00 €"), "{text}");
        assert!(text.contains("zum 31.12.2026"), "{text}");
        assert!(text.contains("Offen"), "{text}");
        // Rohwerte tauchen nicht auf.
        assert!(!text.contains("12500"), "{text}");
    }

    #[test]
    fn eine_liste_zaehlt_und_bleibt_bei_leer_deutlich() {
        let eintraege = vec![json!({ "name": "A" }), json!({ "name": "B" })];
        let text = liste("Kunden", &eintraege, kunde, "Keine Kunden gefunden.");
        assert_eq!(text, "Kunden (2):\n- A\n- B");
        assert_eq!(
            liste("Kunden", &[], kunde, "Keine Kunden gefunden."),
            "Keine Kunden gefunden."
        );
    }

    #[test]
    fn ein_einzelner_datensatz_ist_mehrzeilig() {
        let kunde = json!({ "name": "Contoso GmbH", "accountnumber": "K-1001" });
        let text = datensatz(
            "Kunde Contoso GmbH",
            &kunde,
            &[("accountnumber", "Nummer"), ("websiteurl", "Web")],
        );
        assert_eq!(text, "Kunde Contoso GmbH\nNummer: K-1001");
    }

    #[test]
    fn ein_kontakt_nennt_seinen_kunden() {
        let eintrag = json!({
            "fullname": "Anna Muster",
            "emailaddress1": "anna@contoso.test",
            "_parentcustomerid_value@OData.Community.Display.V1.FormattedValue": "Contoso GmbH"
        });
        let text = kontakt(&eintrag);
        assert!(text.contains("Anna Muster"), "{text}");
        assert!(text.contains("bei Contoso GmbH"), "{text}");
    }
}
