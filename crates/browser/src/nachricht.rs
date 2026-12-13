// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Native Messaging: jede Nachricht ist eine 32-Bit-Länge in der
//! Byte-Reihenfolge der Maschine, danach UTF-8-JSON.
//!
//! Der Browser schickt höchstens 64 MiB, an den Browser gehen höchstens
//! 1 MiB (Chrome-Grenze). Beides prüft dieses Modul, bevor gelesen oder
//! geschrieben wird – ein kaputter Strom führt so nicht zu einer riesigen
//! Zuteilung.

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// Größte Nachricht vom Browser.
pub const MAX_VOM_BROWSER: usize = 64 * 1024 * 1024;
/// Größte Nachricht an den Browser.
pub const MAX_AN_BROWSER: usize = 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum Fehler {
    #[error("Nachricht zu groß ({0} Byte)")]
    ZuGross(usize),
    #[error("Nachricht ist kein JSON: {0}")]
    KeinJson(#[from] serde_json::Error),
    #[error("Ein-/Ausgabe: {0}")]
    Io(#[from] std::io::Error),
}

/// Eine Nachricht lesen. `Ok(None)` heißt: der Browser hat geschlossen.
pub async fn lesen<R: AsyncRead + Unpin>(
    eingang: &mut R,
) -> Result<Option<serde_json::Value>, Fehler> {
    let mut laenge = [0u8; 4];
    match eingang.read_exact(&mut laenge).await {
        Ok(_) => {}
        Err(fehler) if fehler.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(fehler) => return Err(fehler.into()),
    }
    let laenge = u32::from_ne_bytes(laenge) as usize;
    if laenge > MAX_VOM_BROWSER {
        return Err(Fehler::ZuGross(laenge));
    }
    let mut daten = vec![0u8; laenge];
    eingang.read_exact(&mut daten).await?;
    Ok(Some(serde_json::from_slice(&daten)?))
}

/// Eine Nachricht schreiben.
pub async fn schreiben<W: AsyncWrite + Unpin>(
    ausgang: &mut W,
    nachricht: &serde_json::Value,
) -> Result<(), Fehler> {
    let daten = serde_json::to_vec(nachricht)?;
    if daten.len() > MAX_AN_BROWSER {
        return Err(Fehler::ZuGross(daten.len()));
    }
    ausgang
        .write_all(&(daten.len() as u32).to_ne_bytes())
        .await?;
    ausgang.write_all(&daten).await?;
    ausgang.flush().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[tokio::test]
    async fn hin_und_zurueck() {
        let mut puffer = Vec::new();
        schreiben(&mut puffer, &json!({"id": 1, "befehl": "hallo"}))
            .await
            .unwrap();
        schreiben(&mut puffer, &json!("zwei")).await.unwrap();
        let mut lesbar = puffer.as_slice();
        assert_eq!(
            lesen(&mut lesbar).await.unwrap(),
            Some(json!({"id": 1, "befehl": "hallo"}))
        );
        assert_eq!(lesen(&mut lesbar).await.unwrap(), Some(json!("zwei")));
        assert_eq!(
            lesen(&mut lesbar).await.unwrap(),
            None,
            "Ende = geschlossen"
        );
    }

    #[tokio::test]
    async fn eine_riesige_laenge_wird_abgelehnt_ohne_zu_lesen() {
        let mut daten = (u32::MAX).to_ne_bytes().to_vec();
        daten.extend_from_slice(b"{}");
        assert!(matches!(
            lesen(&mut daten.as_slice()).await,
            Err(Fehler::ZuGross(_))
        ));
    }

    #[tokio::test]
    async fn an_den_browser_hoechstens_ein_mebibyte() {
        let gross = json!("x".repeat(MAX_AN_BROWSER));
        let mut puffer = Vec::new();
        assert!(matches!(
            schreiben(&mut puffer, &gross).await,
            Err(Fehler::ZuGross(_))
        ));
        assert!(puffer.is_empty());
    }
}
