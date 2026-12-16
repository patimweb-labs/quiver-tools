// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Die zustandsbehaftete Sitzung je System (Aufgabe 08).
//!
//! Ein Lock-Handle gilt in SAP **nur** in der Sitzung, die es geholt hat
//! (Cookie `SAP_SESSIONID_*` plus Kopf `X-sap-adt-sessiontype: stateful`).
//! Deshalb hält `quiver-abap` je System **eine** [`Sitzung`] im Speicher:
//!
//! - einen [`Client`] mit `stateful`, also Cookies und CSRF-Token dieser Sitzung,
//! - eine Tabelle `objectUrl → lockHandle` ([`Sitzung::merken`]),
//! - und die Nachricht, dass die Sitzung abgelaufen ist.
//!
//! Lesende Werkzeuge arbeiten weiter zustandslos; sie bekommen nie eine
//! Sitzung zu sehen.
//!
//! Zwei Regeln sind hier zu Hause:
//!
//! 1. **Kein stilles Wiederholen.** Läuft die Sitzung ab (400/401 mit „Session
//!    timed out“), wird sie samt Lock-Tabelle verworfen und der Aufruf endet mit
//!    [`AdtFehler::SitzungAbgelaufen`]. Ein Schreibvorgang wird nie
//!    stillschweigend nachgeschoben.
//! 2. **Keine Sitzung bleibt ohne Grund offen.** SAP hängt eigene Sperren an die
//!    stateful Sitzung (`TRDIR` nach dem Löschen einer Funktionsgruppe,
//!    `E_ABAP_GENPH` nach dem Aktivieren), die kein Lock-Handle haben und nur
//!    mit der Sitzung verschwinden. [`Sitzungen::aufraeumen`] beendet sie
//!    darum nach **jedem** verändernden Aufruf; nur eine Sperre aus `abap_lock`
//!    hält sie offen. Beim Ende des Prozesses schließt [`Sitzung::schliessen`]
//!    den Rest, höchstens 5 s; Fehler gehen nur ins Log.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use crate::adt::client::{Anfrage, Antwort, Client, Methode};
use crate::adt::daten::{self, Sperre};
use crate::adt::fehler::AdtFehler;
use crate::systeme::System;

/// So lange dürfen Locks beim Beenden des Prozesses höchstens freigegeben werden.
pub const FREIGABE_FRIST: Duration = Duration::from_secs(5);

/// Der `Accept`-Kopf, mit dem ADT auf `?_action=LOCK` antwortet.
const SPERR_ANNAHME: &str =
    "application/*,application/vnd.sap.as+xml;charset=UTF-8;dataname=com.sap.adt.lock.result";

fn griff<T>(sperre: &Mutex<T>) -> MutexGuard<'_, T> {
    sperre.lock().unwrap_or_else(|gift| gift.into_inner())
}

/// Ein Sperrvermerk dieser Sitzung.
#[derive(Debug, Clone)]
struct Vermerk {
    handle: String,
    /// Der Objektname, wie SAP ihn nennt (`ZCL_DEMO`) – für die Prüfung eines
    /// Handles, bevor eine Anfrage hinausgeht.
    name: String,
    url: String,
    /// Der Auftrag, in dem das Objekt schon steckt (`CORRNR`), leer bei
    /// lokalen Objekten. Damit schreibt ein zweiter Aufruf mit `lockHandle`
    /// ohne `transport` in denselben Auftrag.
    auftrag: String,
    /// Hält der Agent diese Sperre (`abap_lock`)? Nur dann muss die Sitzung
    /// über den Aufruf hinaus leben.
    vom_agenten: bool,
}

/// Eine stateful Sitzung mit ihren Locks.
pub struct Sitzung {
    system: System,
    client: Client,
    /// `objectUrl → Sperrvermerk` – nur Locks **dieser** Sitzung.
    locks: Mutex<BTreeMap<String, Vermerk>>,
    /// Hat SAP die Sitzung beendet? Dann ist auch die Lock-Tabelle wertlos.
    abgelaufen: Mutex<bool>,
}

impl std::fmt::Debug for Sitzung {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sitzung")
            .field("system", &self.system.name)
            .field("locks", &griff(&self.locks).len())
            .field("abgelaufen", &self.ist_abgelaufen())
            .finish()
    }
}

impl Sitzung {
    /// Eine neue Sitzung für dieses System. Sie meldet sich beim ersten Aufruf an.
    pub fn neu(system: &System) -> Result<Sitzung, AdtFehler> {
        Ok(Sitzung {
            system: system.clone(),
            client: Client::neu_stateful(system)?,
            locks: Mutex::new(BTreeMap::new()),
            abgelaufen: Mutex::new(false),
        })
    }

    pub fn system(&self) -> &System {
        &self.system
    }

    /// Ist die Sitzung abgelaufen (und damit die Lock-Tabelle verloren)?
    pub fn ist_abgelaufen(&self) -> bool {
        *griff(&self.abgelaufen)
    }

    /// Der bekannte Handle zu diesem Objekt, falls diese Sitzung es gesperrt hat.
    ///
    /// Geprüft wird **ohne** Anfrage an SAP – über den Objektnamen (wie der
    /// Agent ihn übergibt) oder über die Objekt-URL. Darum lässt sich ein
    /// fremder Handle ablehnen, bevor irgendetwas hinausgeht.
    pub fn handle_fuer(&self, name: Option<&str>, objekt_url: Option<&str>) -> Option<String> {
        let url = objekt_url.map(str::trim).filter(|url| !url.is_empty());
        let name = name
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_uppercase);
        for vermerk in griff(&self.locks).values() {
            let passt_url = url.is_some_and(|url| vermerk.url == url);
            let passt_name = name
                .as_deref()
                .is_some_and(|name| vermerk.name.eq_ignore_ascii_case(name));
            if passt_url || passt_name {
                return Some(vermerk.handle.clone());
            }
        }
        None
    }

    /// Einen Handle merken, nachdem das Sperren geklappt hat.
    pub fn merken(&self, objekt_url: &str, objekt_name: &str, handle: &str) {
        self.merken_mit_auftrag(objekt_url, objekt_name, handle, "");
    }

    /// Einen Handle samt Transportauftrag merken (`CORRNR` aus der Sperre).
    pub fn merken_mit_auftrag(
        &self,
        objekt_url: &str,
        objekt_name: &str,
        handle: &str,
        auftrag: &str,
    ) {
        griff(&self.locks).insert(
            objekt_url.to_string(),
            Vermerk {
                handle: handle.to_string(),
                name: objekt_name.to_string(),
                url: objekt_url.to_string(),
                auftrag: auftrag.trim().to_string(),
                vom_agenten: false,
            },
        );
    }

    /// Diese Sperre gehört dem Agenten (`abap_lock`): sie und ihre Sitzung
    /// bleiben, bis er sie mit `abap_unlock` zurückgibt.
    pub fn dem_agenten_ueberlassen(&self, objekt_url: &str) {
        if let Some(vermerk) = griff(&self.locks).get_mut(objekt_url) {
            vermerk.vom_agenten = true;
        }
    }

    /// Hält der Agent in dieser Sitzung noch eine Sperre?
    pub fn haelt_der_agent(&self) -> bool {
        griff(&self.locks)
            .values()
            .any(|vermerk| vermerk.vom_agenten)
    }

    /// Kann es diese Sitzung in SAP geben? Ohne Anmeldung war nie eine da.
    fn angemeldet(&self) -> bool {
        self.client.hat_token()
    }

    /// Der Auftrag, den SAP beim Sperren dieses Objekts gemeldet hat.
    pub fn auftrag_fuer(&self, objekt_url: &str) -> Option<String> {
        griff(&self.locks)
            .get(objekt_url)
            .map(|vermerk| vermerk.auftrag.clone())
            .filter(|auftrag| !auftrag.is_empty())
    }

    /// Einen Handle vergessen (nach dem Entsperren).
    pub fn vergessen(&self, objekt_url: &str) {
        griff(&self.locks).remove(objekt_url);
    }

    /// Die Objektadressen aller offenen Locks dieser Sitzung.
    pub fn offene_locks(&self) -> Vec<String> {
        griff(&self.locks).keys().cloned().collect()
    }

    /// Ein Aufruf **in dieser Sitzung**.
    ///
    /// Übersetzt die Antworten, die nur in einer Sitzung vorkommen: ein
    /// abgelaufener Kontext wird zu [`AdtFehler::SitzungAbgelaufen`], ein
    /// gewöhnliches `401` zu [`AdtFehler::Anmeldung`]. Beides wird nie
    /// wiederholt.
    pub async fn anfrage(&self, anfrage: &Anfrage) -> Result<Antwort, AdtFehler> {
        if self.ist_abgelaufen() {
            return Err(self.abgelaufen_fehler());
        }
        let ergebnis = self.client.anfrage(anfrage).await;
        match ergebnis {
            Ok(antwort) => Ok(antwort),
            Err(fehler) => Err(self.deuten(fehler)),
        }
    }

    /// Ein Objekt sperren (`POST <objekt-url>?_action=LOCK`).
    pub async fn sperren(&self, objekt_url: &str, modus: &str) -> Result<Sperre, AdtFehler> {
        let antwort = self
            .anfrage(
                &Anfrage::ohne_inhalt(Methode::Post, objekt_url)
                    .mit_annahme(SPERR_ANNAHME)
                    .mit_abfrage("_action", "LOCK")
                    .mit_abfrage("accessMode", modus),
            )
            .await?;
        daten::sperre(&antwort.text)
    }

    /// Ein Objekt entsperren (`POST <objekt-url>?_action=UNLOCK`).
    pub async fn entsperren(&self, objekt_url: &str, handle: &str) -> Result<(), AdtFehler> {
        self.anfrage(
            &Anfrage::ohne_inhalt(Methode::Post, objekt_url)
                .mit_abfrage("_action", "UNLOCK")
                .mit_abfrage("lockHandle", handle),
        )
        .await?;
        self.vergessen(objekt_url);
        Ok(())
    }

    /// Alle bekannten Locks freigeben (Prozessende). Gibt zurück, wie viele
    /// Freigaben geklappt haben; Fehler gehen **nur** ins Log.
    pub async fn alle_entsperren(&self) -> usize {
        let offene: Vec<(String, String)> = griff(&self.locks)
            .values()
            .map(|vermerk| (vermerk.url.clone(), vermerk.handle.clone()))
            .collect();
        let mut freigegeben = 0;
        for (objekt_url, handle) in offene {
            match self.entsperren(&objekt_url, &handle).await {
                Ok(()) => freigegeben += 1,
                Err(fehler) => tracing::warn!(
                    system = %self.system.name,
                    objekt = %objekt_url,
                    "Lock beim Beenden nicht freigegeben: {fehler}"
                ),
            }
        }
        freigegeben
    }

    /// Alle Locks freigeben und die Sitzung in SAP beenden (Prozessende).
    pub async fn schliessen(&self) {
        self.alle_entsperren().await;
        if !self.angemeldet() {
            return;
        }
        if let Err(fehler) = self.beenden().await {
            tracing::warn!(system = %self.system.name, "Sitzung nicht beendet: {fehler}");
        }
    }

    /// Die Sitzung **serverseitig** beenden (Abnahme F3).
    ///
    /// Ein Anlegen (Objekt, Paket, Nachrichtenklasse) setzt in SAP eine
    /// Bearbeitungssperre, die an die stateful Sitzung gebunden ist, in der
    /// angelegt wurde – nicht an ein Lock-Handle. Solange diese Sitzung offen
    /// bleibt, antwortet SAP jeder anderen Sitzung mit „User … is currently
    /// editing …“. Darum legt jedes anlegende Werkzeug in einer eigenen Sitzung
    /// an und schließt sie danach.
    ///
    /// Der Weg ist der der Vorlage (`AdtHTTP.dropSession` in `abap-adt-api`):
    /// ein Aufruf auf einem ADT-Pfad trägt `X-sap-adt-sessiontype: stateless`
    /// und dieselben Kekse, danach ist der stateful Kontext weg. Der alternative
    /// `/sap/public/bc/icf/logoff` läge außerhalb von `/sap/bc/adt/`; für ihn
    /// müsste die Adressprüfung in [`Client`] aufgeweicht werden – der ist die
    /// Grenze, die jeden Aufruf auf dem eingetragenen System hält.
    ///
    /// Kein Fehler, wenn das Beenden scheitert: der Vorgang, dessentwegen die
    /// Sitzung offen war, ist bereits fertig. Der Grund geht ins Log, und die
    /// Sitzung bleibt in der Tabelle, damit ihre Locks beim Ende des Prozesses
    /// freigegeben werden.
    pub async fn beenden(&self) -> Result<(), AdtFehler> {
        let anfrage = Anfrage::holen("/sap/bc/adt/compatibility/graph").mit_annahme("*/*");
        self.client.zustandslos(&anfrage).await?;
        // Der Kontext ist weg – Lock-Tabelle und Sitzung sind es auch.
        griff(&self.locks).clear();
        *griff(&self.abgelaufen) = true;
        Ok(())
    }

    // --------------------------------------------------------------- innen

    fn abgelaufen_fehler(&self) -> AdtFehler {
        AdtFehler::SitzungAbgelaufen {
            system: self.system.name.clone(),
        }
    }

    /// Eine Antwort so deuten, wie sie in einer Sitzung gilt.
    fn deuten(&self, fehler: AdtFehler) -> AdtFehler {
        match &fehler {
            AdtFehler::Http { status, text } if AdtFehler::ist_sitzungsablauf(*status, text) => {
                *griff(&self.abgelaufen) = true;
                // Die Sitzung ist weg – ihre Lock-Tabelle ist nichts mehr wert.
                griff(&self.locks).clear();
                self.abgelaufen_fehler()
            }
            // In einer Sitzung kann ein `401` auch „Sitzung abgelaufen“ heißen;
            // was übrig bleibt, ist eine abgelehnte Anmeldung.
            AdtFehler::Http { status: 401, .. } => {
                // Mit diesen Daten nicht noch einmal anfragen, auch nicht zum
                // Aufräumen: SAP zählt jeden Fehlversuch.
                self.client.token_vergessen();
                AdtFehler::Anmeldung {
                    system: self.system.name.clone(),
                }
            }
            _ => fehler,
        }
    }
}

/// Die offenen Sitzungen, ein Eintrag je System.
#[derive(Debug, Default)]
pub struct Sitzungen {
    sitzungen: Mutex<BTreeMap<String, Arc<Sitzung>>>,
}

impl Sitzungen {
    /// Die Sitzung dieses Systems – eine vorhandene, sonst eine neue.
    ///
    /// Eine abgelaufene Sitzung wird dabei stillschweigend ersetzt: der Agent
    /// bekommt beim nächsten Schreibversuch „erst abap_lock aufrufen“ und
    /// sperrt neu. Ohne Anfrage an SAP entsteht dabei nichts.
    pub fn hole(&self, system: &System) -> Result<Arc<Sitzung>, AdtFehler> {
        let mut alle = griff(&self.sitzungen);
        if let Some(vorhanden) = alle.get(&system.name) {
            if !vorhanden.ist_abgelaufen() {
                return Ok(vorhanden.clone());
            }
            if let Some(alt) = alle.remove(&system.name) {
                // Auch eine als abgelaufen verworfenene Sitzung kann in SAP
                // noch leben und Sperren halten – vor dem Verwerfen schließen.
                if alt.angemeldet() {
                    if let Ok(laufzeit) = tokio::runtime::Handle::try_current() {
                        laufzeit.spawn(async move {
                            if let Err(fehler) = alt.beenden().await {
                                tracing::warn!(
                                    system = %alt.system().name,
                                    "abgelaufene Sitzung nicht beendet: {fehler}"
                                );
                            }
                        });
                    }
                }
            }
        }
        let sitzung = Arc::new(Sitzung::neu(system)?);
        alle.insert(system.name.clone(), sitzung.clone());
        Ok(sitzung)
    }

    /// Die Sitzung, falls es schon eine gibt (ohne eine anzulegen).
    pub fn vorhandene(&self, system_name: &str) -> Option<Arc<Sitzung>> {
        griff(&self.sitzungen).get(system_name).cloned()
    }

    /// Alle Sitzungen, die in SAP noch etwas halten können: ein Lock oder die
    /// Sitzung selbst mit den Sperren, die SAP ihr angehängt hat.
    pub fn offene(&self) -> Vec<Arc<Sitzung>> {
        griff(&self.sitzungen)
            .values()
            .filter(|sitzung| !sitzung.offene_locks().is_empty() || sitzung.angemeldet())
            .cloned()
            .collect()
    }

    /// Nach einem verändernden Aufruf: jede Sitzung dieses Systems in SAP
    /// beenden, in der der Agent keine Sperre hält.
    ///
    /// Damit fallen auch die Sperren, die SAP selbst an die Sitzung hängt, und
    /// eine Sperre, deren Freigabe gescheitert ist. Eine als abgelaufen
    /// gemeldete Sitzung wird ebenso beendet – lebt sie in SAP doch noch, bliebe
    /// sie sonst mit ihren Sperren verwaist.
    ///
    /// Ein Fehler dabei ist kein Fehler des Werkzeugs. Er geht ins Log; die
    /// Sitzung bleibt in der Tabelle, und der nächste Aufruf versucht es wieder.
    ///
    /// Gibt zurück, ob eine Sitzung beendet oder verworfen wurde.
    pub async fn aufraeumen(&self, system_name: &str) -> bool {
        let fertig: Vec<(String, Arc<Sitzung>)> = griff(&self.sitzungen)
            .iter()
            .filter(|(_, sitzung)| sitzung.system().name == system_name)
            .filter(|(_, sitzung)| !sitzung.haelt_der_agent())
            .map(|(schluessel, sitzung)| (schluessel.clone(), sitzung.clone()))
            .collect();
        let mut etwas_geschlossen = false;
        for (schluessel, sitzung) in fertig {
            if sitzung.angemeldet() {
                let abgelaufen = sitzung.ist_abgelaufen();
                if let Err(fehler) = sitzung.beenden().await {
                    tracing::warn!(
                        system = %system_name,
                        "Schreibsitzung nicht beendet: {fehler}"
                    );
                    if !abgelaufen && !sitzung.ist_abgelaufen() {
                        continue;
                    }
                }
            }
            self.entlassen(&schluessel);
            etwas_geschlossen = true;
        }
        etwas_geschlossen
    }

    /// Diese Sitzung aus der Tabelle nehmen (über ihren Zeiger).
    pub fn entlassen_sitzung(&self, sitzung: &Arc<Sitzung>) {
        griff(&self.sitzungen).retain(|_, vorhanden| !Arc::ptr_eq(vorhanden, sitzung));
    }

    /// Eine Sitzung aus der Tabelle nehmen (nach [`Sitzung::beenden`]).
    pub fn entlassen(&self, schluessel: &str) {
        griff(&self.sitzungen).remove(schluessel);
    }

    /// Eine **frische** Sitzung unter einem Schlüssel, der nur ihr gehört.
    ///
    /// `abap_messages_set` braucht sie: in derselben Sitzung, in der eine
    /// Nachrichtenklasse angelegt wurde, antwortet SAP mit „currently editing“.
    /// Jeder Aufruf bekommt einen eigenen Schlüssel – eine frühere Sitzung
    /// unter demselben Namen gibt es nicht mehr, und die Schreibsitzung des
    /// Systems bleibt unberührt.
    pub async fn frische(&self, praefix: &str, system: &System) -> Result<Arc<Sitzung>, AdtFehler> {
        static NUMMER: AtomicU64 = AtomicU64::new(1);
        let schluessel = format!("{praefix}#{}", NUMMER.fetch_add(1, Ordering::Relaxed));
        let sitzung = Arc::new(Sitzung::neu(system)?);
        griff(&self.sitzungen).insert(schluessel, sitzung.clone());
        Ok(sitzung)
    }
}

/// Diese Sitzungen samt ihren Locks schließen, **höchstens** [`FREIGABE_FRIST`].
///
/// Läuft in einem eigenen Thread mit eigener Laufzeit: der Aufruf kommt aus
/// `Drop` (stdin zu, normales Ende) oder aus dem SIGTERM-Wächter, und in beiden
/// Fällen darf er nicht auf die Laufzeit des Programms angewiesen sein.
pub fn freigeben_mit_frist(sitzungen: Vec<Arc<Sitzung>>) {
    if sitzungen.is_empty() {
        return;
    }
    let (fertig, warten) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        if let Ok(laufzeit) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            laufzeit.block_on(async {
                let _ = tokio::time::timeout(FREIGABE_FRIST, async {
                    for sitzung in &sitzungen {
                        sitzung.schliessen().await;
                    }
                })
                .await;
            });
        }
        let _ = fertig.send(());
    });
    if warten.recv_timeout(FREIGABE_FRIST).is_err() {
        tracing::warn!("Locks konnten nicht rechtzeitig freigegeben werden");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn system() -> System {
        System {
            name: "dev-100".into(),
            benutzer: "DEVELOPER".into(),
            url: "https://sap.example.test:44300".into(),
            mandant: "100".into(),
            sprache: "DE".into(),
            passwort: "geheim-4711".into(),
            zertifikat_pruefen: true,
            zertifikat_warnung: None,
            schreiben: true,
            ausfuehren: true,
            ca_zertifikat: None,
            quellordner: None,
            hindernis: None,
        }
    }

    #[test]
    fn die_lock_tabelle_gehoert_zur_sitzung() {
        let sitzung = Sitzung::neu(&system()).unwrap();
        let url = "/sap/bc/adt/oo/classes/zcl_demo";
        assert_eq!(sitzung.handle_fuer(Some("ZCL_DEMO"), None), None);
        sitzung.merken(url, "ZCL_DEMO", "LH4711");
        // Der Handle gilt für den Namen (auch klein geschrieben) und die URL.
        assert_eq!(
            sitzung.handle_fuer(Some("ZCL_DEMO"), None).as_deref(),
            Some("LH4711")
        );
        assert_eq!(
            sitzung.handle_fuer(Some("zcl_demo"), None).as_deref(),
            Some("LH4711")
        );
        assert_eq!(
            sitzung.handle_fuer(None, Some(url)).as_deref(),
            Some("LH4711")
        );
        // Ein anderes Objekt hat keinen Handle.
        assert_eq!(sitzung.handle_fuer(Some("ZCL_ANDERS"), None), None);
        assert_eq!(sitzung.offene_locks(), vec![url.to_string()]);
        sitzung.vergessen(url);
        assert_eq!(sitzung.handle_fuer(Some("ZCL_DEMO"), None), None);
        assert!(sitzung.offene_locks().is_empty());
        assert!(!sitzung.ist_abgelaufen());
    }

    #[test]
    fn der_debug_zeigt_kein_passwort() {
        let sitzung = Sitzung::neu(&system()).unwrap();
        let text = format!("{sitzung:?}");
        assert!(!text.contains("geheim-4711"), "{text}");
        assert!(text.contains("dev-100"), "{text}");
    }

    #[test]
    fn eine_abgelaufene_sitzung_wird_ersetzt() {
        let sitzungen = Sitzungen::default();
        let erste = sitzungen.hole(&system()).unwrap();
        assert!(Arc::ptr_eq(&erste, &sitzungen.hole(&system()).unwrap()));
        assert!(sitzungen.vorhandene("dev-100").is_some());
        assert!(sitzungen.vorhandene("gibtsnicht").is_none());

        // Abgelaufen: die nächste Anfrage liefert eine neue Sitzung.
        erste.merken("/sap/bc/adt/oo/classes/zcl_demo", "ZCL_DEMO", "LH1");
        *griff(&erste.abgelaufen) = true;
        griff(&erste.locks).clear();
        assert!(erste.ist_abgelaufen());
        assert!(sitzungen.offene().is_empty());
        let zweite = sitzungen.hole(&system()).unwrap();
        assert!(!Arc::ptr_eq(&erste, &zweite));
        assert!(!zweite.ist_abgelaufen());
        assert_eq!(zweite.handle_fuer(Some("ZCL_DEMO"), None), None);
    }

    #[test]
    fn nur_offene_sitzungen_werden_beim_ende_geschlossen() {
        let sitzungen = Sitzungen::default();
        let sitzung = sitzungen.hole(&system()).unwrap();
        assert!(sitzungen.offene().is_empty());
        sitzung.merken("/sap/bc/adt/oo/classes/zcl_demo", "ZCL_DEMO", "LH4711");
        assert_eq!(sitzungen.offene().len(), 1);
    }

    #[tokio::test]
    async fn nur_eine_sperre_des_agenten_haelt_die_sitzung() {
        let sitzungen = Sitzungen::default();
        let url = "/sap/bc/adt/oo/classes/zcl_demo";
        let sitzung = sitzungen.hole(&system()).unwrap();
        sitzung.merken(url, "ZCL_DEMO", "LH1");
        sitzung.dem_agenten_ueberlassen(url);
        sitzungen.aufraeumen("dev-100").await;
        assert!(sitzungen.vorhandene("dev-100").is_some());
        // Ein anderes System geht das nichts an.
        sitzungen.aufraeumen("qas-200").await;
        assert!(sitzungen.vorhandene("dev-100").is_some());
        sitzung.vergessen(url);
        sitzungen.aufraeumen("dev-100").await;
        assert!(sitzungen.vorhandene("dev-100").is_none());
    }

    #[tokio::test]
    async fn jede_frische_sitzung_bekommt_einen_eigenen_schluessel() {
        let sitzungen = Sitzungen::default();
        // Die Schreibsitzung des Systems bleibt unberuehrt.
        let schreiben = sitzungen.hole(&system()).unwrap();
        schreiben.merken("/sap/bc/adt/oo/classes/zcl_demo", "ZCL_DEMO", "LH1");

        let erste = sitzungen
            .frische("dev-100#meldungen", &system())
            .await
            .unwrap();
        let zweite = sitzungen
            .frische("dev-100#meldungen", &system())
            .await
            .unwrap();
        // Zwei eigene Sitzungen, jede ohne die Lock-Tabelle der anderen.
        assert!(!Arc::ptr_eq(&erste, &zweite));
        assert_eq!(zweite.handle_fuer(Some("ZMSG"), None), None);
        // Die Schreibsitzung und ihr Lock sind unveraendert.
        assert!(Arc::ptr_eq(&schreiben, &sitzungen.hole(&system()).unwrap()));
        assert_eq!(
            schreiben.handle_fuer(Some("ZCL_DEMO"), None).as_deref(),
            Some("LH1")
        );
    }

    #[test]
    fn eine_leere_liste_gibt_sofort_frei() {
        // Ohne Sitzung wird kein Thread gestartet.
        freigeben_mit_frist(Vec::new());
    }
}
