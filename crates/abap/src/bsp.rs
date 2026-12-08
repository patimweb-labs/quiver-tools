// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! BSP-/UI5-Dateien lesen (Paket C, Punkt 17).
//!
//! Die Dateien einer UI5-App liegen im ADT-Ablagedienst
//! (`/sap/bc/adt/filestore/ui5-bsp/objects`). Ein Eintrag wird über seinen
//! **einen** Objektpfad angesprochen: `<app>%2f<pfad>`. Der Schrägstrich
//! innerhalb des App-Namens (Namensräume wie `/abc/zapp`) und zwischen App und
//! Datei wird darum zu `%2f`; die Schrägstriche **im** Dateipfad bleiben
//! Trennzeichen.
//!
//! Dieses Modul ist rein: Text hinein, Adresse heraus. Kein Netz, kein Zustand.

/// Die Wurzel des Ablagedienstes.
pub const WURZEL: &str = "/sap/bc/adt/filestore/ui5-bsp/objects";

/// Die Adresse einer Ordnerliste oder einer Datei.
///
/// `datei` = `None` ist die Ordnerliste der App. `app` und `datei` dürfen
/// Schrägstriche enthalten; sie werden nach den Regeln oben kodiert.
pub fn adresse(app: &str, datei: Option<&str>) -> Result<String, String> {
    let (namensraum, app) = teile(app, "app")?;
    let mut objekt = String::new();
    if namensraum {
        objekt.push_str("%2f");
    }
    objekt.push_str(
        &app.iter()
            .map(|teil| kodiere(teil))
            .collect::<Vec<_>>()
            .join("%2f"),
    );
    if let Some(datei) = datei {
        let (_, datei) = teile(datei, "path")?;
        objekt.push_str("%2f");
        objekt.push_str(
            &datei
                .iter()
                .map(|teil| kodiere(teil))
                .collect::<Vec<_>>()
                .join("/"),
        );
    }
    Ok(format!("{WURZEL}/{objekt}/content"))
}

/// Die Segmente eines Pfads, geprüft – und ob ein Namensraum davor steht.
///
/// Abgelehnt werden ein leerer Pfad, Steuerzeichen, NUL, ein Segment `..` oder
/// `.` und ein leerer Abschnitt. Ein **führender** Schrägstrich ist kein
/// Fehler: er gehört zum Namensraum (`/abc/zapp`).
fn teile(wert: &str, feld: &str) -> Result<(bool, Vec<String>), String> {
    let wert = wert.trim();
    if wert.is_empty() {
        return Err(format!("`{feld}` darf nicht leer sein."));
    }
    if wert.chars().any(|zeichen| zeichen.is_control()) {
        return Err(format!(
            "`{feld}` enthält ein Steuerzeichen – das ist in einer Adresse nicht zulässig."
        ));
    }
    let mut namensraum = false;
    let mut teile = Vec::new();
    for (stelle, teil) in wert.split('/').enumerate() {
        if teil.is_empty() {
            if stelle == 0 {
                namensraum = true;
                continue;
            }
            return Err(format!(
                "`{feld}` enthält einen leeren Abschnitt – ein Schrägstrich am Ende oder zwei \
                 hintereinander ergeben keine Adresse."
            ));
        }
        if teil == "." || teil == ".." {
            return Err(format!(
                "`{feld}` enthält „{teil}“ – ein Pfad mit „..“ verlässt die App."
            ));
        }
        teile.push(teil.to_string());
    }
    Ok((namensraum, teile))
}

/// Ein Segment prozent-kodieren; nur `/` bleibt frei (es ist schon zerlegt).
///
/// Kodiert werden die Bytes der UTF-8-Darstellung, nicht die Zeichen: ein
/// Umlaut wird zu `%c3%a4`.
fn kodiere(teil: &str) -> String {
    let mut ergebnis = String::with_capacity(teil.len());
    for byte in teil.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                ergebnis.push(byte as char)
            }
            sonst => ergebnis.push_str(&format!("%{sonst:02x}")),
        }
    }
    ergebnis
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eine_app_ohne_datei_hat_nur_den_app_pfad() {
        assert_eq!(
            adresse("ZAPP", None).unwrap(),
            "/sap/bc/adt/filestore/ui5-bsp/objects/ZAPP/content"
        );
        // Ein Namensraum ist Teil des App-Namens: seine Schrägstriche werden
        // kodiert, damit der Objektpfad ein Segment bleibt.
        assert_eq!(
            adresse("/abc/zapp", None).unwrap(),
            "/sap/bc/adt/filestore/ui5-bsp/objects/%2fabc%2fzapp/content"
        );
        // Ein Schrägstrich am Ende ist ein leerer Abschnitt und damit ein Fehler.
        assert!(adresse("zapp/", None).is_err());
    }

    #[test]
    fn eine_datei_haengt_mit_prozent_schraegstrich_am_app_pfad() {
        assert_eq!(
            adresse("zapp", Some("webapp/Component.js")).unwrap(),
            "/sap/bc/adt/filestore/ui5-bsp/objects/zapp%2fwebapp/Component.js/content"
        );
        // Die Schrägstriche **im** Dateipfad bleiben Trennzeichen, die im
        // App-Namen nicht – so unterscheidet ADT App und Ordner.
        assert_eq!(
            adresse("/abc/zapp", Some("webapp/view/App.view.xml")).unwrap(),
            "/sap/bc/adt/filestore/ui5-bsp/objects/%2fabc%2fzapp%2fwebapp/view/App.view.xml/content"
        );
        // Ein Leerzeichen und ein Umlaut werden kodiert, nicht roh geschickt.
        assert_eq!(
            adresse("zapp", Some("webapp/Meine Seite.xml")).unwrap(),
            "/sap/bc/adt/filestore/ui5-bsp/objects/zapp%2fwebapp/Meine%20Seite.xml/content"
        );
        assert_eq!(
            adresse("zapp", Some("webapp/Gr\u{00fc}\u{00df}e.js")).unwrap(),
            "/sap/bc/adt/filestore/ui5-bsp/objects/zapp%2fwebapp/Gr%c3%bc%c3%9fe.js/content"
        );
    }

    #[test]
    fn ein_pfad_nach_aussen_wird_abgelehnt() {
        for (app, datei) in [
            ("", None),
            ("   ", None),
            ("zapp", Some("")),
            ("zapp", Some("   ")),
            ("../zapp", None),
            ("zapp", Some("../geheim.abap")),
            ("zapp", Some("webapp/../../raus.js")),
            ("zapp", Some("./webapp/x.js")),
            ("zapp//x", None),
            ("zapp", Some("a\r\nb")),
            ("zapp", Some("a\u{0}b")),
        ] {
            assert!(adresse(app, datei).is_err(), "{app:?} / {datei:?}");
        }
    }
}
