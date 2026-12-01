// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Ghidra und das JDK auf Abruf (Aufgabe 21).
//!
//! Ghidra ist rund 543 MB groß, das JDK 200 MB — beides kommt nicht ins Paket
//! (ADR 0016). `quiver-rea` kann es statt dessen **geprüft nachladen**, immer an
//! denselben Ort im Datenordner des Eintrags:
//!
//! ```text
//! <basis>/ghidra/<version>/   Ghidra (GHIDRA_INSTALL_DIR zeigt hierher)
//! <basis>/jdk/<version>/      Eclipse Temurin 21 (JAVA_HOME zeigt hierher)
//! ```
//!
//! Der Ablauf ist derselbe wie bei den Programmen im Client: **nie halb
//! installiert**. Erst in einen temporären Ordner laden, gegen die SHA-256 aus
//! [`sperre`] prüfen, entpacken, prüfen, umbenennen — und erst dann die alte
//! Fassung entfernen. Ein Abbruch lässt liegen, was vorher da war.
//!
//! rea findet beides über `GHIDRA_INSTALL_DIR` und `JAVA_HOME` (im rea-Code:
//! `dist/config/environment.js`, `dist/ghidra/GhidraInstallation.js`). Beide
//! Variablen setzt [`crate::umgebung`] beim Start des Kindes — eine frisch
//! installierte Fassung gilt also ab dem **nächsten** Start.

pub mod abholen;
pub mod entpacken;
pub mod sperre;

pub use sperre::{feste_fassung, ziel};

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use serde_json::Value;

use crate::ablage::Orte;
use sperre::Sperre;

/// Was gemeldet wird: `(wert, gesamt, text)`.
pub type Melden<'a> = dyn Fn(f64, f64, &str) + 'a;

/// Der Auftrag: welche Lock-Datei, welches Ziel.
///
/// Tests geben hier eine eigene Lock-Datei mit Adressen eines lokalen Servers
/// hinein; im Betrieb sind es [`sperre::sperre`] und [`sperre::ziel`].
pub struct Auftrag<'a> {
    pub sperre: &'a Sperre,
    pub ziel: &'a str,
}

/// Der Stand im Datenordner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stand {
    pub ghidra_version: String,
    pub ghidra_pfad: PathBuf,
    pub ghidra_vollstaendig: bool,
    pub jdk_version: String,
    pub jdk_pfad: PathBuf,
    pub jdk_vollstaendig: bool,
    /// Wird beides beim nächsten Start an rea übergeben?
    pub von_rea_genutzt: bool,
    pub ghidra_bytes: u64,
    pub jdk_bytes: u64,
}

/// `<basis>/ghidra/<version>`, wenn der Ordner existiert.
pub fn ghidra_home(orte: &Orte) -> Option<PathBuf> {
    let pfad = orte.ghidra().join(&feste_fassung().ghidra.version);
    pfad.is_dir().then_some(pfad)
}

/// `<basis>/jdk/<version>`, wenn der Ordner existiert — auf macOS mit
/// `Contents/Home`, weil dort `JAVA_HOME` dorthin zeigt.
pub fn jdk_home(orte: &Orte) -> Option<PathBuf> {
    for version in &feste_fassung().jdk.fassungen {
        let pfad = orte.jdk().join(version);
        if let Some(home) = java_home_im_ordner(&pfad) {
            return Some(home);
        }
    }
    None
}

/// Der Ordner, den `JAVA_HOME` nennen muss.
pub fn java_home_im_ordner(ordner: &Path) -> Option<PathBuf> {
    let java = if cfg!(windows) { "java.exe" } else { "java" };
    let direkt = ordner.join("bin").join(java);
    if direkt.is_file() {
        return Some(ordner.to_path_buf());
    }
    // macOS: das JDK liegt unter Contents/Home.
    let macos = ordner.join("Contents").join("Home");
    if macos.join("bin").join(java).is_file() {
        return Some(macos);
    }
    None
}

/// Ist die Ghidra-Installation vollständig?
///
/// Der Brücken-Einstieg `support/analyzeHeadless` ist das, was rea aufruft.
pub fn ghidra_vollstaendig(pfad: &Path) -> bool {
    let headless = pfad.join("support").join(if cfg!(windows) {
        "analyzeHeadless.bat"
    } else {
        "analyzeHeadless"
    });
    headless.is_file() && pfad.join("Ghidra").join("application.properties").is_file()
}

/// Ist das JDK vollständig?
pub fn jdk_vollstaendig(pfad: &Path) -> bool {
    java_home_im_ordner(pfad).is_some()
}

/// Was im Datenordner liegt.
pub fn stand(orte: &Orte) -> Stand {
    let sperre = feste_fassung();
    let ghidra_pfad = orte.ghidra().join(&sperre.ghidra.version);
    let ghidra_da = ghidra_vollstaendig(&ghidra_pfad);
    let jdk_pfad = jdk_home(orte).unwrap_or_else(|| orte.jdk().join(&sperre.jdk.fassungen[0]));
    let jdk_da = jdk_vollstaendig(&jdk_pfad);

    Stand {
        ghidra_version: sperre.ghidra.version.clone(),
        ghidra_pfad: ghidra_pfad.clone(),
        ghidra_vollstaendig: ghidra_da,
        jdk_version: sperre.jdk.fassungen.first().cloned().unwrap_or_default(),
        jdk_pfad,
        jdk_vollstaendig: jdk_da,
        von_rea_genutzt: ghidra_da && jdk_da,
        ghidra_bytes: groesse(&ghidra_pfad),
        jdk_bytes: groesse(&orte.jdk()),
    }
}

/// Was ein `ghidra_install` täte — ohne zu laden.
pub fn plan(orte: &Orte, auftrag: &Auftrag) -> Result<String, String> {
    let jdk = auftrag
        .sperre
        .jdk
        .datei_fuer(auftrag.ziel)
        .ok_or_else(|| format!("für {} gibt es kein JDK-Paket", auftrag.ziel))?;
    Ok(format!(
        "Geplant ist:\n\
         \n\
         Ghidra {gversion} (freigegeben {gfrei}) — {gmb} MB\n\
           {gurl}\n\
           SHA-256 {gsha}\n\
         \n\
         Eclipse Temurin {jversion} für {ziel} — {jmb} MB\n\
           {jurl}\n\
           SHA-256 {jsha}\n\
         \n\
         Ablage: Ghidra nach {gbasis}, JDK nach {jbasis}.\n\
         Geladen wird erst mit `confirm: true`. Danach benutzt rea beides beim \
         nächsten Start.",
        gversion = auftrag.sperre.ghidra.version,
        gfrei = auftrag.sperre.ghidra.freigabe,
        gmb = auftrag.sperre.ghidra.datei.bytes / (1024 * 1024),
        gurl = auftrag.sperre.ghidra.datei.url,
        gsha = auftrag.sperre.ghidra.datei.sha256,
        jversion = jdk.version,
        ziel = auftrag.ziel,
        jmb = jdk.bytes / (1024 * 1024),
        jurl = jdk.url,
        jsha = jdk.sha256,
        gbasis = orte.ghidra().join(&auftrag.sperre.ghidra.version).display(),
        jbasis = orte.jdk().join(&jdk.version).display(),
    ))
}

/// Ghidra und das JDK prüfen, laden, entpacken und einsetzen.
pub fn installieren(
    orte: &Orte,
    auftrag: &Auftrag,
    abbruch: &AtomicBool,
    melden: &Melden<'_>,
) -> Result<String, String> {
    let jdk = auftrag
        .sperre
        .jdk
        .datei_fuer(auftrag.ziel)
        .ok_or_else(|| format!("für {} gibt es kein JDK-Paket", auftrag.ziel))?
        .clone();

    melden(0.0, 100.0, "bereite den Datenordner vor");
    Orte::anlegen(&orte.abholung()).map_err(|fehler| fehler.to_string())?;
    Orte::anlegen(&orte.ghidra()).map_err(|fehler| fehler.to_string())?;
    Orte::anlegen(&orte.jdk()).map_err(|fehler| fehler.to_string())?;

    let zwischen = orte.abholung().join(format!(
        "sitzung-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|dauer| dauer.as_millis())
            .unwrap_or_default()
    ));
    std::fs::create_dir_all(&zwischen).map_err(|fehler| fehler.to_string())?;

    let ergebnis = (|| -> Result<(PathBuf, PathBuf), String> {
        let ghidra_ziel = orte.ghidra().join(&auftrag.sperre.ghidra.version);
        let jdk_ziel = orte.jdk().join(&jdk.version);

        // Ghidra: 5–45 % laden, 45–70 % entpacken.
        if !ghidra_vollstaendig(&ghidra_ziel) {
            let datei = zwischen.join(&auftrag.sperre.ghidra.datei.name);
            abholen::holen(
                &auftrag.sperre.ghidra.datei.url,
                &datei,
                &auftrag.sperre.ghidra.datei.sha256,
                abbruch,
                melden,
                5.0,
                45.0,
                "Ghidra",
            )?;
            melden(45.0, 100.0, "Ghidra entpacken");
            entpacken::zip_auspacken(&datei, &zwischen.join("ghidra-entpackt"), abbruch)?;
            let wurzel = einziger_ordner(&zwischen.join("ghidra-entpackt"))?;
            if !ghidra_vollstaendig(&wurzel) {
                return Err(format!(
                    "Ghidra entpackt, aber {} fehlt",
                    wurzel.join("support").display()
                ));
            }
            einsetzen(&wurzel, &ghidra_ziel)?;
            let _ = std::fs::remove_file(&datei);
        }

        // JDK: 50–90 % laden, 90–99 % entpacken.
        if !jdk_vollstaendig(&jdk_ziel) {
            let datei = zwischen.join(&jdk.name);
            abholen::holen(
                &jdk.url,
                &datei,
                &jdk.sha256,
                abbruch,
                melden,
                50.0,
                90.0,
                "JDK",
            )?;
            melden(90.0, 100.0, "JDK entpacken");
            let entpackt = zwischen.join("jdk-entpackt");
            if jdk.name.ends_with(".zip") {
                entpacken::zip_auspacken(&datei, &entpackt, abbruch)?;
            } else {
                entpacken::tar_gz_auspacken(&datei, &entpackt)?;
            }
            let wurzel = einziger_ordner(&entpackt)?;
            if !jdk_vollstaendig(&wurzel) {
                return Err(format!(
                    "JDK entpackt, aber {} fehlt",
                    wurzel.join("bin").display()
                ));
            }
            einsetzen(&wurzel, &jdk_ziel)?;
            let _ = std::fs::remove_file(&datei);
        }

        Ok((ghidra_ziel, jdk_ziel))
    })();

    let _ = std::fs::remove_dir_all(&zwischen);

    let (ghidra_ziel, jdk_ziel) = ergebnis?;

    // Alte Fassungen erst nach erfolgreichem Wechsel wegräumen.
    alte_fassungen_entfernen(&orte.ghidra(), &auftrag.sperre.ghidra.version);
    alte_fassungen_entfernen(&orte.jdk(), &jdk.version);

    melden(100.0, 100.0, "fertig");
    let java_home = java_home_im_ordner(&jdk_ziel).unwrap_or(jdk_ziel.clone());
    Ok(format!(
        "Ghidra {gversion} liegt in {ghidra}.\n\
         Eclipse Temurin {jversion} liegt in {jdk} (JAVA_HOME).\n\
         Beides ist geprüft (SHA-256 gegen rea/ghidra.lock.json) und vollständig.\n\
         rea benutzt es beim nächsten Start: quiver-rea übergibt GHIDRA_INSTALL_DIR und \
         JAVA_HOME dann an rea.",
        gversion = auftrag.sperre.ghidra.version,
        ghidra = ghidra_ziel.display(),
        jversion = jdk.version,
        jdk = java_home.display(),
    ))
}

/// Entfernt Ghidra und das JDK aus dem Datenordner.
pub fn deinstallieren(orte: &Orte) -> String {
    let mut entfernt = Vec::new();
    for (name, pfad) in [("Ghidra", orte.ghidra()), ("JDK", orte.jdk())] {
        if pfad.exists() {
            match std::fs::remove_dir_all(&pfad) {
                Ok(()) => entfernt.push(format!("{name} ({}) entfernt", pfad.display())),
                Err(fehler) => entfernt.push(format!(
                    "{name} ({}) ließ sich nicht entfernen: {fehler}",
                    pfad.display()
                )),
            }
        } else {
            entfernt.push(format!("{name}: war nicht installiert"));
        }
    }
    format!(
        "{}\nrea findet beides beim nächsten Start nicht mehr und meldet die betroffenen \
         Werkzeuge als nicht verfügbar.",
        entfernt.join("\n")
    )
}

/// Was auf einen Werkzeugaufruf hin geschieht.
pub fn ausfuehren(
    name: &str,
    argumente: &Value,
    orte: &Orte,
    abbruch: &AtomicBool,
    melden: &Melden<'_>,
) -> Result<String, String> {
    let auftrag = Auftrag {
        sperre: feste_fassung(),
        ziel: ziel()?,
    };
    ausfuehren_mit(name, argumente, orte, &auftrag, abbruch, melden)
}

/// Wie [`ausfuehren`], mit übergebenem Auftrag — für Tests mit einem lokalen
/// Server statt der echten Quellen.
pub fn ausfuehren_mit(
    name: &str,
    argumente: &Value,
    orte: &Orte,
    auftrag: &Auftrag<'_>,
    abbruch: &AtomicBool,
    melden: &Melden<'_>,
) -> Result<String, String> {
    let bestaetigt = argumente
        .get("confirm")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    match name {
        "ghidra_status" => Ok(status_text(orte, auftrag)),
        "ghidra_install" if !bestaetigt => Ok(format!(
            "{}\n\nNichts geladen: für den Download `confirm: true` mitgeben.",
            plan(orte, auftrag)?
        )),
        "ghidra_install" => installieren(orte, auftrag, abbruch, melden),
        "ghidra_uninstall" if !bestaetigt => Ok(format!(
            "{}\n\nNichts entfernt: für das Entfernen `confirm: true` mitgeben.",
            deinstallieren_trocken(orte)
        )),
        "ghidra_uninstall" => Ok(deinstallieren(orte)),
        andere => Err(format!("{andere} ist kein Ghidra-Werkzeug")),
    }
}

/// Was `ghidra_uninstall` entfernen würde.
fn deinstallieren_trocken(orte: &Orte) -> String {
    let vorhanden: Vec<String> = [orte.ghidra(), orte.jdk()]
        .iter()
        .filter(|pfad| pfad.exists())
        .map(|pfad| pfad.display().to_string())
        .collect();
    if vorhanden.is_empty() {
        "Ghidra und das JDK liegen nicht im Datenordner.".to_string()
    } else {
        format!("Entfernt würde:\n  {}", vorhanden.join("\n  "))
    }
}

/// Der Text von `ghidra_status`.
pub fn status_text(orte: &Orte, auftrag: &Auftrag) -> String {
    let stand = stand(orte);
    let jdk = auftrag.sperre.jdk.datei_fuer(auftrag.ziel);
    let mut text = String::new();

    text.push_str(&format!("Datenordner: {}\n\n", orte.basis().display()));

    text.push_str(&format!(
        "Ghidra {}: {}\n  {}\n  {}\n",
        stand.ghidra_version,
        if stand.ghidra_vollstaendig {
            "installiert"
        } else if stand.ghidra_pfad.exists() {
            "unvollständig"
        } else {
            "nicht installiert"
        },
        stand.ghidra_pfad.display(),
        if stand.ghidra_bytes > 0 {
            format!("{} MB", stand.ghidra_bytes / (1024 * 1024))
        } else {
            "0 MB".to_string()
        },
    ));

    text.push_str(&format!(
        "\nEclipse Temurin {}: {}\n  {}\n  {} MB\n",
        stand.jdk_version,
        if stand.jdk_vollstaendig {
            "installiert"
        } else if stand.jdk_pfad.exists() {
            "unvollständig"
        } else {
            "nicht installiert"
        },
        stand.jdk_pfad.display(),
        stand.jdk_bytes / (1024 * 1024),
    ));

    text.push_str(&format!(
        "\nrea benutzt beides: {}.\n",
        if stand.von_rea_genutzt {
            "ja (GHIDRA_INSTALL_DIR und JAVA_HOME sind gesetzt)"
        } else {
            "nein — es fehlt mindestens eines; rea sucht dann selbst und meldet, was fehlt"
        }
    ));

    text.push_str(&format!(
        "Feste Fassung: Ghidra {} ({}), Temurin {} für {}.\n",
        auftrag.sperre.ghidra.version,
        auftrag.sperre.ghidra.freigabe,
        jdk.map(|datei| datei.version.as_str()).unwrap_or("?"),
        auftrag.ziel,
    ));

    if !(stand.ghidra_vollstaendig && stand.jdk_vollstaendig) {
        text.push_str(
            "\nFehlt etwas: `ghidra_install` zeigt ohne `confirm` erst den Plan (Quellen, \
             Größen, Prüfsummen) und lädt mit `confirm: true`.",
        );
    }
    text
}

/// Die Größe eines Baums in Bytes (0, wenn es ihn nicht gibt).
fn groesse(pfad: &Path) -> u64 {
    let Ok(eintraege) = std::fs::read_dir(pfad) else {
        return 0;
    };
    let mut summe = 0;
    for eintrag in eintraege.flatten() {
        let pfad = eintrag.path();
        match eintrag.file_type() {
            Ok(art) if art.is_dir() => summe += groesse(&pfad),
            Ok(art) if art.is_file() => summe += eintrag.metadata().map(|m| m.len()).unwrap_or(0),
            _ => {}
        }
    }
    summe
}

/// Der eine Ordner in einem Entpack-Ordner (Archive haben einen Wurzelordner).
fn einziger_ordner(ordner: &Path) -> Result<PathBuf, String> {
    let eintraege: Vec<PathBuf> = std::fs::read_dir(ordner)
        .map_err(|fehler| format!("{}: {fehler}", ordner.display()))?
        .flatten()
        .map(|eintrag| eintrag.path())
        .collect();
    match eintraege.len() {
        1 if eintraege[0].is_dir() => Ok(eintraege[0].clone()),
        _ => Ok(ordner.to_path_buf()),
    }
}

/// Den entpackten Ordner an seinen Platz bringen — umbenennen, nie mischen.
fn einsetzen(quelle: &Path, ziel: &Path) -> Result<(), String> {
    if ziel.exists() {
        // Unvollständiges darf weg; vollständig wäre oben schon übersprungen.
        std::fs::remove_dir_all(ziel).map_err(|fehler| format!("{}: {fehler}", ziel.display()))?;
    }
    std::fs::rename(quelle, ziel).map_err(|fehler| {
        format!(
            "{} nach {} umbenennen: {fehler}",
            quelle.display(),
            ziel.display()
        )
    })
}

/// Alte Fassungen wegwerfen, nur die genannte bleibt.
fn alte_fassungen_entfernen(ordner: &Path, behalten: &str) {
    let Ok(eintraege) = std::fs::read_dir(ordner) else {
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
