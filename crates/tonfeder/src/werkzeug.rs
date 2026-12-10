// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Das Werkzeug „Tonfeder“: zwei Felder und der Verbindungstest.
//!
//! | Feld | Bedeutung |
//! |---|---|
//! | `url` | Adresse des Tonfeder-MCP, vorbelegt mit `http://127.0.0.1:29813/mcp` |
//! | `token` | Token aus Tonfeder (Einstellungen → Daten → MCP-Server) |
//!
//! Einen Schreibschalter gibt es nicht: Tonfeder bietet nur lesende Werkzeuge.

use quiver_tools_kern::{Bericht, Feld, FeldArt, Profil, Werkzeug};

use crate::verbindung::Verbindung;

/// Kurzname: Programm `quiver-tonfeder`, Umgebung `TONFEDER_*`.
pub const NAME: &str = "tonfeder";
/// Anzeigename im quiver-Fenster und in MCP.
pub const TITEL: &str = "Tonfeder";
/// Feld „MCP-Adresse“.
pub const ADRESSE: &str = "url";
/// Feld „Token“ (geheim).
pub const TOKEN: &str = "token";
/// Wo Tonfeder lauscht – fest in Tonfeder (`domain::mcp::PORT`), nur Loopback.
pub const STANDARD_ADRESSE: &str = "http://127.0.0.1:29813/mcp";

/// Das Tonfeder-Werkzeug.
#[derive(Debug, Clone, Copy, Default)]
pub struct Tonfeder;

impl Werkzeug for Tonfeder {
    fn name(&self) -> &'static str {
        NAME
    }

    fn titel(&self) -> &'static str {
        TITEL
    }

    fn beschreibung(&self) -> &'static str {
        "Gespräche aus Tonfeder (lokale Diktat-App) lesen und durchsuchen: Liste, Verlauf mit \
         Sprechern und Zeitmarken, Volltextsuche. Nur lesend; Tonfeder muss auf diesem Gerät \
         laufen."
    }

    fn felder(&self) -> Vec<Feld> {
        vec![
            Feld {
                name: ADRESSE,
                titel: "MCP-Adresse",
                art: FeldArt::Url,
                pflicht: true,
                standard: Some(STANDARD_ADRESSE),
                hilfe: "Der MCP-Server von Tonfeder auf diesem Gerät. Die Vorgabe passt; \
                        Tonfeder zeigt die Adresse unter Einstellungen → Daten → MCP-Server.",
                link: None,
            },
            Feld {
                name: TOKEN,
                titel: "Token",
                art: FeldArt::Passwort,
                pflicht: true,
                standard: None,
                hilfe: "In Tonfeder unter Einstellungen → Daten → MCP-Server „Token kopieren“ \
                        und hier einfügen. Erzeugt Tonfeder ein neues Token, muss es hier neu \
                        eingetragen werden.",
                link: None,
            },
        ]
    }

    /// `quiver-tonfeder testen`: Tonfeder begrüßen und die Werkzeuge zählen.
    async fn testen(&self, profil: &Profil) -> anyhow::Result<String> {
        let verbindung = verbindung_aus(profil)?;
        let (titel, version) = verbindung.begruessen().await?;
        let werkzeuge = verbindung.werkzeuge().await?;
        let mut bericht = Bericht::neu();
        bericht.ok(
            format!("{titel} {version}"),
            format!("{} Werkzeuge", werkzeuge.len()),
        );
        Ok(bericht.text())
    }
}

/// Die Verbindung aus einem Zugang: Adresse geprüft (https oder Loopback),
/// Token aus den geheimen Werten.
pub fn verbindung_aus(profil: &Profil) -> anyhow::Result<Verbindung> {
    let roh = profil
        .werte
        .get(ADRESSE)
        .map(String::as_str)
        .filter(|wert| !wert.trim().is_empty())
        .unwrap_or(STANDARD_ADRESSE);
    let url = quiver_tools_kern::net::adresse_erlaubt(roh, false)?;
    let token = profil
        .geheim
        .get(TOKEN)
        .map(|wert| wert.trim().to_string())
        .unwrap_or_default();
    if token.is_empty() {
        anyhow::bail!("Im Zugang fehlt „Token“.");
    }
    Ok(Verbindung::neu(url, token)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profil(url: Option<&str>, token: Option<&str>) -> Profil {
        let mut profil = Profil::leer();
        if let Some(url) = url {
            profil.werte.insert(ADRESSE.into(), url.into());
        }
        if let Some(token) = token {
            profil.geheim.insert(TOKEN.into(), token.into());
        }
        profil
    }

    #[test]
    fn zwei_felder_adresse_vorbelegt_token_geheim() {
        let felder = Tonfeder.felder();
        assert_eq!(
            felder.iter().map(|feld| feld.name).collect::<Vec<_>>(),
            vec![ADRESSE, TOKEN]
        );
        assert_eq!(felder[0].standard, Some(STANDARD_ADRESSE));
        assert_eq!(felder[1].art, FeldArt::Passwort);
        assert!(felder.iter().all(|feld| feld.pflicht));
    }

    #[test]
    fn adresse_nur_https_oder_loopback() {
        assert!(verbindung_aus(&profil(None, Some("t"))).is_ok());
        assert!(verbindung_aus(&profil(Some("http://localhost:29813/mcp"), Some("t"))).is_ok());
        assert!(verbindung_aus(&profil(Some("http://10.0.0.5:29813/mcp"), Some("t"))).is_err());
        assert!(verbindung_aus(&profil(None, None)).is_err());
        assert!(verbindung_aus(&profil(None, Some("  "))).is_err());
    }
}
