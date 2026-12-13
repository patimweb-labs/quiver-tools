// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! rea starten: Baum entpacken, `node` als **Kindprozess** starten, MCP
//! durchreichen (Aufgabe 20).
//!
//! Der Ablauf eines normalen Starts:
//!
//! 1. Das eingebettete Archiv nach `<basis>/runtime/<version>-<summe>/` entpacken
//!    (nur beim ersten Start).
//! 2. Die Umgebung des Kindes so setzen, dass rea nichts außerhalb von `<basis>`
//!    anlegt ([`crate::umgebung`]).
//! 3. `node <runtime>/rea/node_modules/rea-agents/scripts/rea.mjs mcp` starten —
//!    genau der Einstieg, den rea für MCP vorsieht — mit stdin/stdout als Rohre.
//! 4. MCP durchreichen und dabei drei Werkzeuge ergänzen ([`crate::mcp`]).
//! 5. Signale an das Kind weitergeben, seinen Status übernehmen und alte
//!    `runtime`-Stände entfernen, sobald der neue läuft.
//!
//! Warum ein Kindprozess und nicht reas JS in dieses Programm hineinkompiliert:
//! rea löst Katalogdateien, Brücken-Skripte, Worker und `.node`-Dateien über
//! `import.meta.url` und `process.execPath` auf und braucht dafür echte Pfade.
//! Der entpackte Baum liefert sie. Siehe `docs/adr/0016-rea.md`.

use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use quiver_tools_kern::Bericht;

use serde_json::Value;

use crate::ablage::Orte;
use crate::ghidra;
use crate::mcp;
use crate::{eingebettet, entpacken, umgebung};

/// Fehler beim Start.
#[derive(Debug, thiserror::Error)]
pub enum Fehler {
    #[error(transparent)]
    Entpacken(#[from] entpacken::Fehler),
    #[error(transparent)]
    Ablage(#[from] crate::ablage::Fehler),
    #[error("rea startet nicht: {0}")]
    Kind(std::io::Error),
    #[error("die Standardausgabe ließ sich nicht abgreifen")]
    Rohr,
}

/// Wie lange nach dem Start gewartet wird, bevor alte Stände wegfliegen.
///
/// Der neue Stand muss sich erst als lauffähig erweisen; ein Programm, das
/// sofort wieder aussteigt, darf den vorigen Stand nicht mitnehmen.
const BEWAEHRUNG: std::time::Duration = std::time::Duration::from_secs(3);

/// Den entpackten Baum bereitstellen und `node` ausführbar halten.
///
/// Das x-Bit wird bei **jedem** Start geprüft, nicht nur nach dem Entpacken:
/// Der quiver-Client hat es früher beim Härten des Datenordners entfernt
/// (mcp-quiver #97), und ein solcher Baum soll sich selbst heilen.
fn laufzeit_bereitstellen(orte: &Orte, kennung: &str) -> Result<PathBuf, entpacken::Fehler> {
    let laufzeit = entpacken::bereitstellen(eingebettet::ARCHIV, &orte.laufzeit(kennung))?;
    entpacken::ausfuehrbar_halten(&laufzeit.join(eingebettet::node_name()))?;
    Ok(laufzeit)
}

/// `quiver-rea` ohne Argumente: MCP über stdio.
pub fn starten() -> Result<i32, Fehler> {
    let orte = Orte::aus_umgebung()?;
    if !eingebettet::eingebettet() {
        return Err(Fehler::Entpacken(entpacken::Fehler::KeinArchiv));
    }
    let kennung = eingebettet::kennung();
    let laufzeit = laufzeit_bereitstellen(&orte, &kennung)?;
    umgebung::ordner_anlegen(&orte)?;

    // Nur eine vollständige Installation wird rea genannt; sonst sucht rea
    // selbst und meldet, was fehlt.
    let ghidra_ort = ghidra::ghidra_home(&orte).filter(|pfad| ghidra::ghidra_vollstaendig(pfad));
    let jdk_ort = ghidra::jdk_home(&orte);

    let aenderungen = umgebung::aenderungen(&orte, ghidra_ort.as_deref(), jdk_ort.as_deref());
    let kind_umgebung = umgebung::bauen(std::env::vars_os(), &aenderungen);

    let start = Kind {
        programm: laufzeit.join(eingebettet::node_name()),
        argumente: vec![
            rea_einstieg(&laufzeit).to_string_lossy().to_string(),
            "mcp".to_string(),
        ],
        umgebung: kind_umgebung,
        arbeitsordner: laufzeit.join("rea"),
    };
    weiterreichen(start, &orte, &kennung)
}

/// Der Einstieg, den rea für `mcp` vorsieht.
pub fn rea_einstieg(laufzeit: &Path) -> PathBuf {
    laufzeit.join("rea/node_modules/rea-agents/scripts/rea.mjs")
}

/// Alles, was zum Start des Kindes nötig ist.
pub struct Kind {
    pub programm: PathBuf,
    pub argumente: Vec<String>,
    pub umgebung: Vec<(std::ffi::OsString, std::ffi::OsString)>,
    pub arbeitsordner: PathBuf,
}

/// Kind starten, MCP durchreichen, Status übernehmen.
///
/// Ein- und Ausgang sind Parameter, nicht `stdin()`/`stdout()`: so lässt sich
/// der Weg mit Rohren prüfen (Tests), ohne einen Prozess zu brauchen.
pub fn weiterreichen(start: Kind, orte: &Orte, kennung: &str) -> Result<i32, Fehler> {
    weiterreichen_mit(
        start,
        orte,
        kennung,
        std::io::BufReader::new(std::io::stdin()),
        std::io::stdout(),
    )
}

/// Wie [`weiterreichen`], mit übergebenem Ein- und Ausgang.
pub fn weiterreichen_mit<R, W>(
    start: Kind,
    orte: &Orte,
    kennung: &str,
    eingang: R,
    ausgang: W,
) -> Result<i32, Fehler>
where
    R: BufRead + Send + 'static,
    W: Write + Send + 'static,
{
    let mut kind = Command::new(&start.programm)
        .args(&start.argumente)
        .env_clear()
        .envs(start.umgebung.iter().map(|(a, b)| (a, b)))
        .current_dir(&start.arbeitsordner)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        // stderr bleibt beim Elternprozess: Meldungen von rea gehören dorthin,
        // wo quiver sie liest, und stdout gehört dem Protokoll.
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(Fehler::Kind)?;

    let stdin = kind.stdin.take().ok_or(Fehler::Rohr)?;
    let stdout = kind.stdout.take().ok_or(Fehler::Rohr)?;

    #[cfg(unix)]
    weiterleiten::signale_abfangen(kind.id());

    let ausgang = Arc::new(Ausgang {
        senke: Mutex::new(ausgang),
    });
    let teiler = Arc::new(Teiler {
        stdin: Mutex::new(Some(stdin)),
        ausgang: Arc::clone(&ausgang),
        offene_listen: Mutex::new(HashSet::new()),
        abbrueche: Mutex::new(HashMap::new()),
        orte: orte.clone(),
        laeuft: Arc::new(AtomicBool::new(true)),
        ghidra_faeden: Mutex::new(Vec::new()),
    });

    // 1. Was hereinkommt, geht an rea — bis auf die drei Ghidra-Werkzeuge.
    let hinein = {
        let teiler = Arc::clone(&teiler);
        std::thread::spawn(move || teiler.von_aussen(eingang))
    };

    // 2. Was rea sagt, geht hinaus — bei `tools/list` ergänzt.
    let hinaus = {
        let teiler = Arc::clone(&teiler);
        std::thread::spawn(move || teiler.von_innen(stdout))
    };

    // 3. Alte Stände erst wegräumen, wenn der neue sich bewährt hat.
    {
        let laeuft = Arc::clone(&teiler.laeuft);
        let orte = orte.clone();
        let kennung = kennung.to_string();
        std::thread::spawn(move || {
            std::thread::sleep(BEWAEHRUNG);
            if laeuft.load(Ordering::Relaxed) {
                alte_staende_entfernen(&orte, &kennung);
            }
        });
    }

    let status = kind.wait().map_err(Fehler::Kind)?;
    teiler.laeuft.store(false, Ordering::Relaxed);
    // Die Leser enden mit dem Kind; ein hängendes Ende darf den Status nicht
    // verschlucken.
    let _ = hinein.join();
    let _ = hinaus.join();
    // Erst wenn kein Eingang mehr kommt, ist die Liste vollständig.
    let faeden = teiler
        .ghidra_faeden
        .lock()
        .map(|mut faeden| std::mem::take(&mut *faeden))
        .unwrap_or_default();
    for faden in faeden {
        let _ = faden.join();
    }

    Ok(status.code().unwrap_or(1))
}

/// Was zwischen hereinkommendem und hinausgehendem MCP-Verkehr vermittelt.
struct Teiler<W: Write> {
    /// `None` heißt: der Eingang ist zu. Dann sieht rea das Dateiende und
    /// beendet sich — das ist der normale Weg, quiver sagt so „fertig“.
    stdin: Mutex<Option<ChildStdin>>,
    /// Anfragen `tools/list`, deren Antwort noch ergänzt werden muss.
    offene_listen: Mutex<HashSet<String>>,
    /// Laufende Ghidra-Aufrufe, abbrechbar über `notifications/cancelled`.
    abbrueche: Mutex<HashMap<String, Arc<AtomicBool>>>,
    orte: Orte,
    laeuft: Arc<AtomicBool>,
    ausgang: Arc<Ausgang<W>>,
    /// Die Fäden der Ghidra-Aufrufe. Am Ende wird auf sie gewartet: sonst
    /// ginge eine Antwort verloren, wenn der Eingang schließt, bevor sie
    /// geschrieben ist.
    ghidra_faeden: Mutex<Vec<std::thread::JoinHandle<()>>>,
}

/// Der eine Ausgang: MCP-Antworten und Fortschrittsmeldungen aus mehreren
/// Fäden, deshalb hinter einem Verschluss.
struct Ausgang<W: Write> {
    senke: Mutex<W>,
}

impl<W: Write> Ausgang<W> {
    fn schreiben(&self, wert: &Value) {
        if let Ok(mut senke) = self.senke.lock() {
            let _ = writeln!(*senke, "{wert}");
            let _ = senke.flush();
        }
    }

    fn zeile(&self, roh: &str) {
        if let Ok(mut senke) = self.senke.lock() {
            let _ = writeln!(*senke, "{roh}");
            let _ = senke.flush();
        }
    }
}

impl<W: Write + Send + 'static> Teiler<W> {
    /// Eine Zeile an rea weitergeben.
    fn an_rea(&self, text: &str) {
        if let Ok(mut stdin) = self.stdin.lock() {
            let Some(rohr) = stdin.as_mut() else {
                return;
            };
            if writeln!(*rohr, "{text}").is_err() {
                return;
            }
            let _ = rohr.flush();
        }
    }

    /// Den Eingang schließen: rea sieht das Dateiende.
    fn eingang_schliessen(&self) {
        if let Ok(mut stdin) = self.stdin.lock() {
            // Das Rohr fällt hier aus der Halterung und wird geschlossen.
            stdin.take();
        }
    }

    /// Eine Zeile an den Aufrufer schreiben.
    fn nach_aussen(&self, wert: &Value) {
        self.ausgang.schreiben(wert);
    }

    /// Zeilen von außen lesen und verteilen.
    fn von_aussen(&self, eingang: impl BufRead) {
        for zeile in eingang.lines() {
            let Ok(zeile) = zeile else { break };
            if zeile.trim().is_empty() {
                continue;
            }
            match serde_json::from_str::<Value>(&zeile) {
                Err(_) => self.an_rea(&zeile),
                Ok(nachricht) => self.verteilen(nachricht, &zeile),
            }
        }
        // Dateiende heißt: quiver ist fertig. rea sieht das Ende seines
        // stdin und beendet sich — das ist der normale Weg.
        self.eingang_schliessen();
    }

    fn verteilen(&self, nachricht: Value, roh: &str) {
        let methode = nachricht
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or_default();

        match methode {
            "tools/list" => {
                if let Some(id) = nachricht.get("id") {
                    if let Ok(mut offen) = self.offene_listen.lock() {
                        offen.insert(mcp::id_schluessel(id));
                    }
                }
                self.an_rea(roh);
            }
            "tools/call" => {
                let name = nachricht
                    .pointer("/params/name")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                if mcp::ist_ghidra(name) {
                    self.ghidra_aufruf(nachricht);
                } else {
                    self.an_rea(roh);
                }
            }
            "notifications/cancelled" => {
                if let Some(id) = nachricht.pointer("/params/requestId") {
                    if let Ok(abbrueche) = self.abbrueche.lock() {
                        if let Some(flagge) = abbrueche.get(&mcp::id_schluessel(id)) {
                            flagge.store(true, Ordering::Relaxed);
                        }
                    }
                }
                self.an_rea(roh);
            }
            _ => self.an_rea(roh),
        }
    }

    /// Einen der drei Ghidra-Aufrufe beantworten — in einem eigenen Faden, weil
    /// ein Download Minuten dauern darf, ohne den MCP-Verkehr anzuhalten.
    fn ghidra_aufruf(&self, nachricht: Value) {
        let id = nachricht.get("id").cloned().unwrap_or(Value::Null);
        let argumente = nachricht
            .pointer("/params/arguments")
            .cloned()
            .unwrap_or(Value::Object(Default::default()));
        let token = nachricht.pointer("/params/_meta/progressToken").cloned();
        let name = nachricht
            .pointer("/params/name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();

        let flagge = Arc::new(AtomicBool::new(false));
        if let Ok(mut abbrueche) = self.abbrueche.lock() {
            abbrueche.insert(mcp::id_schluessel(&id), Arc::clone(&flagge));
        }

        let orte = self.orte.clone();
        let ausgang = Arc::clone(&self.ausgang);
        let faden = std::thread::spawn(move || {
            let melden = |wert: f64, gesamt: f64, text: &str| {
                if let Some(token) = token.as_ref() {
                    ausgang.schreiben(&mcp::fortschritt(token, wert, gesamt, text));
                }
            };
            let ergebnis = ghidra::ausfuehren(&name, &argumente, &orte, &flagge, &melden);
            match ergebnis {
                Ok(text) => ausgang.schreiben(&mcp::inhalt(&id, &text, false)),
                Err(fehler) => ausgang.schreiben(&mcp::inhalt(&id, &fehler, true)),
            }
        });
        if let Ok(mut faeden) = self.ghidra_faeden.lock() {
            // Fertige Fäden räumen, damit die Liste nicht wächst.
            faeden.retain(|faden| !faden.is_finished());
            faeden.push(faden);
        }
    }

    /// Zeilen von rea lesen; `tools/list`-Antworten ergänzen.
    fn von_innen(&self, stdout: std::process::ChildStdout) {
        for zeile in BufReader::new(stdout).lines() {
            let Ok(zeile) = zeile else { break };
            if zeile.trim().is_empty() {
                continue;
            }
            let Ok(mut nachricht) = serde_json::from_str::<Value>(&zeile) else {
                // Keine Auslegung ohne Grund: unbekannte Zeilen gehen weiter.
                self.ausgang.zeile(&zeile);
                continue;
            };
            if let Some(id) = nachricht.get("id").cloned() {
                let schluessel = mcp::id_schluessel(&id);
                let offen = self
                    .offene_listen
                    .lock()
                    .map(|mut offen| offen.remove(&schluessel))
                    .unwrap_or(false);
                if offen {
                    ergaenzen(&mut nachricht);
                }
            }
            self.nach_aussen(&nachricht);
        }
    }
}

/// Die drei Ghidra-Werkzeuge an eine `tools/list`-Antwort hängen.
fn ergaenzen(nachricht: &mut Value) {
    let sperre = ghidra::feste_fassung();
    let Ok(ziel) = ghidra::ziel() else {
        return;
    };
    // Ohne Eintrag für dieses Ziel bleibt es bei reas Katalog; ein Werkzeug,
    // das nichts laden kann, wäre eine leere Zusage.
    let Some(jdk) = sperre.jdk.datei_fuer(ziel) else {
        return;
    };
    let jdk_bytes = jdk.bytes;
    let neu = mcp::ghidra_beschreibungen(
        &sperre.ghidra.version,
        &jdk.version,
        ziel,
        sperre.ghidra.datei.bytes,
        jdk_bytes,
    );
    let Some(liste) = nachricht
        .pointer_mut("/result/tools")
        .and_then(Value::as_array_mut)
    else {
        return;
    };
    for werkzeug in neu {
        // Ein Name doppelt wäre ein Protokollfehler; rea kennt diese drei nicht.
        let name = werkzeug["name"].clone();
        if liste.iter().any(|vorhanden| vorhanden["name"] == name) {
            continue;
        }
        liste.push(werkzeug);
    }
}

/// Alte `runtime`-Stände entfernen — nur den aktuellen behalten.
fn alte_staende_entfernen(orte: &Orte, behalten: &str) {
    let Ok(eintraege) = std::fs::read_dir(orte.runtime()) else {
        return;
    };
    for eintrag in eintraege.flatten() {
        let name = eintrag.file_name().to_string_lossy().to_string();
        if name == behalten {
            continue;
        }
        if eintrag.path().is_dir() {
            let _ = std::fs::remove_dir_all(eintrag.path());
        }
    }
}

/// `quiver-rea testen`: Baum entpacken und die eingebettete Laufzeit fragen.
///
/// Die erste Zeile ist die Zusammenfassung für das quiver-Fenster, z. B.
/// `OK · rea 1.5.0 · Node v22.9.0 · 4200 ms`. Der Knopf „Verbindung testen“
/// erscheint bei diesem Werkzeug nicht (`verbindungstest` = `false`); der
/// Aufruf bleibt für die Kommandozeile da.
pub fn testen() -> anyhow::Result<String> {
    let mut bericht = Bericht::neu();
    if !eingebettet::eingebettet() {
        anyhow::bail!("kein Archiv eingebettet — quiver-rea mit verteilung/rea-bauen.sh bauen");
    }
    let orte = Orte::aus_umgebung()?;
    let kennung = eingebettet::kennung();
    let laufzeit = laufzeit_bereitstellen(&orte, &kennung)?;

    let einstieg = rea_einstieg(&laufzeit);
    if !einstieg.is_file() {
        anyhow::bail!("{} fehlt im entpackten Baum", einstieg.display());
    }

    let ausgabe = Command::new(laufzeit.join(eingebettet::node_name()))
        .arg("--version")
        .env_clear()
        .env("HOME", orte.rea_daten().join("home"))
        .output()?;
    if !ausgabe.status.success() {
        anyhow::bail!("die eingebettete Node-Laufzeit startet nicht");
    }
    let node = String::from_utf8_lossy(&ausgabe.stdout).trim().to_string();
    bericht.ok(
        format!("rea {}", eingebettet::rea_version()),
        format!("Node {node}"),
    );

    Ok(format!(
        "{}\n- Kein Zugang nötig: rea arbeitet nur auf Dateien dieses Geräts (entpackt in {}).",
        bericht.text(),
        laufzeit.display()
    ))
}

/// Signale des Elternprozesses an das Kind weitergeben (nur Unix; auf Windows
/// beendet quiver den Prozessbaum selbst).
#[cfg(unix)]
mod weiterleiten {
    use std::sync::atomic::{AtomicI32, Ordering};

    static KIND: AtomicI32 = AtomicI32::new(0);

    /// Handler setzen, die das Signal an das Kind weiterreichen und dann wie
    /// gewohnt beenden.
    pub fn signale_abfangen(pid: u32) {
        KIND.store(pid as i32, Ordering::SeqCst);
        for signal in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
            // Sicher: der Handler ruft nur `kill`, `signal` und `raise`.
            unsafe {
                libc::signal(signal, weitergeben as *const () as libc::sighandler_t);
            }
        }
    }

    extern "C" fn weitergeben(signal: libc::c_int) {
        let pid = KIND.load(Ordering::SeqCst);
        if pid > 0 {
            unsafe {
                libc::kill(pid, signal);
                libc::signal(signal, libc::SIG_DFL);
                libc::raise(signal);
            }
        }
    }
}
