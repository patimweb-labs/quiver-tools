// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Eine Datei laden und **dabei** prüfen (Aufgabe 21).
//!
//! Die Prüfsumme steht in `rea/ghidra.lock.json`; hier wird sie berechnet,
//! während die Bytes auf die Platte gehen. Stimmt sie nicht, verschwindet die
//! Datei wieder — ein halber Download und ein falscher Download hinterlassen
//! beide nichts, was jemand für eine Installation halten könnte.
//!
//! Abbrechbar: der Aufrufer hält eine Flagge, die `notifications/cancelled`
//! setzt. Sie wird zwischen den Blöcken geprüft, damit ein Abbruch nicht auf das
//! Ende eines 543-MB-Downloads warten muss.

use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use futures_util::StreamExt;
use sha2::{Digest, Sha256};

use super::Melden;

/// `url` nach `ziel` laden, die SHA-256 prüfen und den Fortschritt melden.
#[allow(clippy::too_many_arguments)]
pub fn holen(
    url: &str,
    ziel: &Path,
    erwartet: &str,
    abbruch: &AtomicBool,
    melden: &Melden<'_>,
    von: f64,
    bis: f64,
    was: &str,
) -> Result<(), String> {
    let laufzeit = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|fehler| format!("Netz-Laufzeit: {fehler}"))?;

    laufzeit.block_on(async {
        let antwort = reqwest::Client::builder()
            .user_agent(concat!(
                "quiver-rea/",
                env!("CARGO_PKG_VERSION"),
                " (+https://github.com/patimweb-labs/quiver-tools)"
            ))
            .build()
            .map_err(|fehler| format!("HTTP-Client: {fehler}"))?
            .get(url)
            .send()
            .await
            .map_err(|fehler| format!("{was}: {url} nicht erreichbar ({fehler})"))?;

        if !antwort.status().is_success() {
            return Err(format!(
                "{was}: {url} antwortet mit HTTP {}",
                antwort.status()
            ));
        }

        let gesamt = antwort.content_length().unwrap_or(0);
        let mut datei =
            File::create(ziel).map_err(|fehler| format!("{} anlegen: {fehler}", ziel.display()))?;
        let mut summe = Sha256::new();
        let mut geladen: u64 = 0;
        let mut strom = antwort.bytes_stream();

        while let Some(block) = strom.next().await {
            if abbruch.load(Ordering::Relaxed) {
                drop(datei);
                let _ = std::fs::remove_file(ziel);
                return Err(format!("{was}: abgebrochen"));
            }
            let block = block.map_err(|fehler| {
                let _ = std::fs::remove_file(ziel);
                format!("{was}: Verbindung brach ab nach {geladen} Bytes ({fehler})")
            })?;
            summe.update(&block);
            datei
                .write_all(&block)
                .map_err(|fehler| format!("{} schreiben: {fehler}", ziel.display()))?;
            geladen += block.len() as u64;
            if gesamt > 0 {
                let anteil = von + (bis - von) * (geladen as f64 / gesamt as f64);
                melden(
                    anteil,
                    100.0,
                    &format!(
                        "{was} laden: {} von {} MB",
                        geladen / (1024 * 1024),
                        gesamt / (1024 * 1024)
                    ),
                );
            }
        }
        datei
            .flush()
            .map_err(|fehler| format!("{} schreiben: {fehler}", ziel.display()))?;
        drop(datei);

        if abbruch.load(Ordering::Relaxed) {
            let _ = std::fs::remove_file(ziel);
            return Err(format!("{was}: abgebrochen"));
        }

        if gesamt > 0 && geladen != gesamt {
            let _ = std::fs::remove_file(ziel);
            return Err(format!("{was}: nur {geladen} von {gesamt} Bytes geladen"));
        }

        let ist = summe
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        if ist != erwartet {
            let _ = std::fs::remove_file(ziel);
            return Err(format!(
                "{was}: Prüfsumme stimmt nicht.\n  erwartet {erwartet}\n  erhalten {ist}\n\
                 Die Datei wurde verworfen. Wenn das immer passiert, ist entweder die Quelle \
                 ausgetauscht oder rea/ghidra.lock.json veraltet (rea/ghidra-anheben.sh)."
            ));
        }
        melden(bis, 100.0, &format!("{was} geladen und geprüft"));
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    #[test]
    fn eine_unerreichbare_quelle_wird_gemeldet() {
        let ziel = tempfile::tempdir().unwrap();
        let datei = ziel.path().join("x.zip");
        let abbruch = AtomicBool::new(false);
        let melden = |_: f64, _: f64, _: &str| {};
        // Port 9 (discard) nimmt nichts an; ein Fehler muss kommen, keine Panik.
        let ergebnis = holen(
            "http://127.0.0.1:9/gibtsnicht",
            &datei,
            &"0".repeat(64),
            &abbruch,
            &melden,
            0.0,
            100.0,
            "Test",
        );
        assert!(ergebnis.is_err());
        assert!(!datei.exists());
    }
}
