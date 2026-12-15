// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Ein kurzer Zwischenspeicher im Arbeitsspeicher (ADR 0022 §4).
//!
//! Wer eine lange Seite in Stücken liest (`start_index`), soll sie nicht für
//! jedes Stück neu laden. Gespeichert wird das **gelesene** Dokument je
//! Adresse und Modus, höchstens [`DAUER`] lang und höchstens [`PLAETZE`]
//! Stück. Nichts davon landet in einer Datei.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::umwandeln::{Dokument, Modus};

/// So lange gilt ein gespeichertes Dokument.
pub const DAUER: Duration = Duration::from_secs(15 * 60);
/// So viele Dokumente höchstens.
pub const PLAETZE: usize = 32;

type Schluessel = (String, Modus);

/// Der Zwischenspeicher; teilbar zwischen Aufrufen.
#[derive(Debug, Default)]
pub struct Speicher {
    eintraege: Mutex<HashMap<Schluessel, (Instant, Arc<Dokument>)>>,
}

impl Speicher {
    pub fn holen(&self, url: &str, modus: Modus) -> Option<Arc<Dokument>> {
        self.holen_um(url, modus, Instant::now())
    }

    pub fn ablegen(&self, url: &str, modus: Modus, dokument: Arc<Dokument>) {
        self.ablegen_um(url, modus, dokument, Instant::now());
    }

    fn holen_um(&self, url: &str, modus: Modus, jetzt: Instant) -> Option<Arc<Dokument>> {
        let mut eintraege = self.eintraege.lock().ok()?;
        let schluessel = (url.to_string(), modus);
        match eintraege.get(&schluessel) {
            Some((seit, dokument)) if jetzt.duration_since(*seit) < DAUER => Some(dokument.clone()),
            Some(_) => {
                eintraege.remove(&schluessel);
                None
            }
            None => None,
        }
    }

    fn ablegen_um(&self, url: &str, modus: Modus, dokument: Arc<Dokument>, jetzt: Instant) {
        let Ok(mut eintraege) = self.eintraege.lock() else {
            return;
        };
        eintraege.retain(|_, (seit, _)| jetzt.duration_since(*seit) < DAUER);
        while eintraege.len() >= PLAETZE {
            let aeltester = eintraege
                .iter()
                .min_by_key(|(_, (seit, _))| *seit)
                .map(|(schluessel, _)| schluessel.clone());
            match aeltester {
                Some(schluessel) => eintraege.remove(&schluessel),
                None => break,
            };
        }
        eintraege.insert((url.to_string(), modus), (jetzt, dokument));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dok(text: &str) -> Arc<Dokument> {
        Arc::new(Dokument {
            url: url::Url::parse("https://example.com/").unwrap(),
            titel: None,
            art: "text".into(),
            text: text.into(),
        })
    }

    #[test]
    fn haelt_je_modus_und_vergisst_nach_der_dauer() {
        let speicher = Speicher::default();
        let start = Instant::now();
        speicher.ablegen_um("u", Modus::Artikel, dok("a"), start);
        assert_eq!(
            speicher.holen_um("u", Modus::Artikel, start).unwrap().text,
            "a"
        );
        assert!(speicher.holen_um("u", Modus::Seite, start).is_none());
        assert!(speicher
            .holen_um("u", Modus::Artikel, start + DAUER + Duration::from_secs(1))
            .is_none());
    }

    #[test]
    fn wirft_den_aeltesten_hinaus() {
        let speicher = Speicher::default();
        let start = Instant::now();
        for nummer in 0..=PLAETZE {
            speicher.ablegen_um(
                &nummer.to_string(),
                Modus::Artikel,
                dok("x"),
                start + Duration::from_millis(nummer as u64),
            );
        }
        let spaeter = start + Duration::from_secs(1);
        assert!(speicher.holen_um("0", Modus::Artikel, spaeter).is_none());
        assert!(speicher
            .holen_um(&PLAETZE.to_string(), Modus::Artikel, spaeter)
            .is_some());
    }
}
