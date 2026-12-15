// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! „Einrichten“, „Status“ und „Entfernen“ (ADR 0021 §5).
//!
//! Einrichten legt die Erweiterung in den eigenen Ordner, trägt den Native
//! Host für den gewählten Browser ein (Manifest-Datei unter Linux/macOS,
//! Registry-Schlüssel plus Datei unter Windows, auf Wunsch das Flatpak) und
//! öffnet die Erweiterungsseite des Browsers. Laden muss der Mensch die
//! Erweiterung einmal selbst – das lässt kein Chromium anders zu.
//!
//! Alles, was das System berührt (Registry, Programme starten, Flatpak),
//! geht über [`Umfeld`]; die Tests setzen eine Attrappe ein und prüfen so
//! Linux, macOS und Windows auf jedem Rechner.

use std::path::{Path, PathBuf};

use crate::orte::{host_manifest, Basis, Browser, Plattform, HOST_NAME};

/// Die Dateien der Erweiterung, fest im Programm.
pub const DATEIEN: &[(&str, &[u8])] = &[
    (
        "manifest.json",
        include_bytes!("../erweiterung/manifest.json"),
    ),
    (
        "hintergrund.js",
        include_bytes!("../erweiterung/hintergrund.js"),
    ),
    ("inhalt.js", include_bytes!("../erweiterung/inhalt.js")),
    ("overlay.js", include_bytes!("../erweiterung/overlay.js")),
    ("popup.html", include_bytes!("../erweiterung/popup.html")),
    ("popup.css", include_bytes!("../erweiterung/popup.css")),
    ("popup.js", include_bytes!("../erweiterung/popup.js")),
    (
        "lib/thema.js",
        include_bytes!("../erweiterung/lib/thema.js"),
    ),
    (
        "lib/bewegung.js",
        include_bytes!("../erweiterung/lib/bewegung.js"),
    ),
    (
        "lib/seitenleser.js",
        include_bytes!("../erweiterung/lib/seitenleser.js"),
    ),
    (
        "lib/selektor.js",
        include_bytes!("../erweiterung/lib/selektor.js"),
    ),
    (
        "lib/eingabe.js",
        include_bytes!("../erweiterung/lib/eingabe.js"),
    ),
    (
        "lib/verbindung.js",
        include_bytes!("../erweiterung/lib/verbindung.js"),
    ),
];

/// Was das System tun soll – echt ([`System`]) oder in Tests eine Attrappe.
pub trait Umfeld {
    /// `HKCU\…` auf einen Wert (Standardwert) setzen – nur Windows.
    fn registry_setzen(&self, schluessel: &str, wert: &Path) -> std::io::Result<()>;
    fn registry_loeschen(&self, schluessel: &str) -> std::io::Result<()>;
    /// Ein Programm im Hintergrund starten.
    fn starten(&self, befehl: &[String]) -> std::io::Result<()>;
    /// Ein Programm im PATH (oder ein absoluter Pfad, der existiert).
    fn programm_finden(&self, name: &str) -> Option<PathBuf>;
    /// Ist dieses Flatpak installiert?
    fn flatpak_da(&self, id: &str) -> bool;
    /// Dem Flatpak erlauben (`an`) oder verbieten, Programme auf dem Host zu starten.
    fn flatpak_freigeben(&self, id: &str, an: bool) -> std::io::Result<()>;
}

/// Was getan wurde – für die Ausgabe an quiver.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Ergebnis {
    pub zeilen: Vec<String>,
    /// Gab es etwas, das den Erfolg verhindert?
    pub fehler: Option<String>,
}

impl Ergebnis {
    fn und(&mut self, zeile: impl Into<String>) {
        self.zeilen.push(zeile.into());
    }
}

/// Wo der Browser läuft: nativ oder als Flatpak.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Installation {
    Nativ(PathBuf),
    Flatpak(String),
    Fehlt,
}

/// Den Browser auf dieser Plattform finden.
pub fn installation(
    umfeld: &dyn Umfeld,
    basis: &Basis,
    browser: Browser,
    plattform: Plattform,
) -> Vec<Installation> {
    let mut gefunden = Vec::new();
    let ort = browser.ort(plattform);
    let nativ = match plattform {
        Plattform::Windows => windows_programm(basis, ort.programme),
        // macOS: `/Applications` und das eigene `~/Applications`.
        Plattform::Mac => ort
            .programme
            .iter()
            .flat_map(|p| {
                [
                    PathBuf::from(p),
                    basis.zuhause.join(p.trim_start_matches('/')),
                ]
            })
            .find_map(|p| umfeld.programm_finden(&p.to_string_lossy())),
        Plattform::Linux => ort.programme.iter().find_map(|p| umfeld.programm_finden(p)),
    };
    if let Some(pfad) = nativ {
        gefunden.push(Installation::Nativ(pfad));
    }
    if plattform == Plattform::Linux && umfeld.flatpak_da(browser.flatpak_id()) {
        gefunden.push(Installation::Flatpak(browser.flatpak_id().to_string()));
    }
    if gefunden.is_empty() {
        gefunden.push(Installation::Fehlt);
    }
    gefunden
}

/// Windows: Programme liegen unter `%ProgramFiles%`, `%ProgramFiles(x86)%`
/// oder `%LOCALAPPDATA%`.
fn windows_programm(basis: &Basis, relativ: &[&str]) -> Option<PathBuf> {
    let mut wurzeln = basis.programme.clone();
    if let Some(lokal) = &basis.lokal {
        wurzeln.push(lokal.clone());
    }
    wurzeln
        .iter()
        .flat_map(|w| relativ.iter().map(move |r| w.join(r)))
        .find(|p| p.is_file())
}

/// Die Erweiterung in ihren Ordner schreiben (alte Dateien weg).
pub fn erweiterung_schreiben(ziel: &Path) -> std::io::Result<()> {
    if ziel.exists() {
        std::fs::remove_dir_all(ziel)?;
    }
    for (name, inhalt) in DATEIEN {
        let pfad = ziel.join(name);
        if let Some(ordner) = pfad.parent() {
            std::fs::create_dir_all(ordner)?;
        }
        std::fs::write(pfad, inhalt)?;
    }
    Ok(())
}

/// Ist die abgelegte Erweiterung auf dem Stand dieses Programms?
pub fn erweiterung_aktuell(ziel: &Path) -> bool {
    DATEIEN
        .iter()
        .all(|(name, inhalt)| std::fs::read(ziel.join(name)).is_ok_and(|da| da == *inhalt))
}

/// Ein Manifest schreiben.
fn manifest_schreiben(ordner: &Path, programm: &Path) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(ordner)?;
    let datei = ordner.join(format!("{HOST_NAME}.json"));
    let text = serde_json::to_string_pretty(&host_manifest(programm))?;
    std::fs::write(&datei, text)?;
    Ok(datei)
}

/// Das Startskript im Flatpak: startet das echte Programm auf dem Host.
fn flatpak_skript(basis: &Basis, browser: Browser, programm: &Path) -> std::io::Result<PathBuf> {
    let ordner = basis
        .zuhause
        .join(".var/app")
        .join(browser.flatpak_id())
        .join("config/quiver-browser");
    std::fs::create_dir_all(&ordner)?;
    let skript = ordner.join("host.sh");
    let pfad = programm.to_string_lossy().replace('\'', "'\\''");
    std::fs::write(
        &skript,
        format!("#!/bin/sh\n# quiver-browser: aus dem Flatpak auf dem Host starten.\nexec flatpak-spawn --host '{pfad}' \"$@\"\n"),
    )?;
    quiver_tools_kern::rechte::setzen(&skript, 0o755)?;
    Ok(skript)
}

/// Die installierten Chromium-Browser dieses Geräts, in der Reihenfolge von
/// [`Browser::ALLE`], jeder mit seinen Installationen (nativ, Flatpak).
pub fn gefundene(
    umfeld: &dyn Umfeld,
    basis: &Basis,
    plattform: Plattform,
) -> Vec<(Browser, Vec<Installation>)> {
    Browser::ALLE
        .into_iter()
        .filter_map(|b| {
            let da: Vec<Installation> = installation(umfeld, basis, b, plattform)
                .into_iter()
                .filter(|i| *i != Installation::Fehlt)
                .collect();
            (!da.is_empty()).then_some((b, da))
        })
        .collect()
}

/// Welcher Browser geöffnet wird. Gewählt und installiert: dieser. Gewählt,
/// aber nicht installiert: ein Fehler, der die gefundenen nennt.
/// Automatisch: der erste, der sich starten lässt (nativ, oder Flatpak mit
/// Freigabe); sonst der erste gefundene.
pub fn waehlen(
    wahl: Option<Browser>,
    funde: &[(Browser, Vec<Installation>)],
    flatpak_erlaubt: bool,
) -> Result<Browser, String> {
    let namen = || {
        funde
            .iter()
            .map(|(b, _)| b.anzeige())
            .collect::<Vec<_>>()
            .join(", ")
    };
    if funde.is_empty() {
        return Err(
            "Kein Chromium-Browser gefunden (Google Chrome, Microsoft Edge, Brave, \
                    Chromium, Vivaldi). Einen installieren und noch einmal „Anmelden“."
                .into(),
        );
    }
    match wahl {
        Some(b) if funde.iter().any(|(f, _)| *f == b) => Ok(b),
        Some(b) => Err(format!(
            "{} ist auf diesem Gerät nicht installiert. Gefunden: {} – im quiver-Fenster \
             einen davon wählen oder „Automatisch“.",
            b.anzeige(),
            namen()
        )),
        None => Ok(funde
            .iter()
            .find(|(_, da)| {
                da.iter().any(|i| match i {
                    Installation::Nativ(_) => true,
                    Installation::Flatpak(_) => flatpak_erlaubt,
                    Installation::Fehlt => false,
                })
            })
            .unwrap_or(&funde[0])
            .0),
    }
}

/// Einrichten: Erweiterung ablegen, quiver in **jeden** installierten
/// Chromium-Browser eintragen, den gewählten öffnen.
pub fn einrichten(
    umfeld: &dyn Umfeld,
    basis: &Basis,
    plattform: Plattform,
    wahl: Option<Browser>,
    flatpak_erlaubt: bool,
    programm: &Path,
    oeffnen: bool,
) -> Ergebnis {
    let mut e = Ergebnis::default();
    let funde = gefundene(umfeld, basis, plattform);
    let browser = match waehlen(wahl, &funde, flatpak_erlaubt) {
        Ok(b) => b,
        Err(text) => {
            e.fehler = Some(text);
            return e;
        }
    };
    let erweiterung = basis.erweiterung(plattform);
    if let Err(fehler) = erweiterung_schreiben(&erweiterung) {
        e.fehler = Some(format!("Erweiterung nicht abgelegt: {fehler}"));
        return e;
    }

    let mut eingetragen_in: Vec<&'static str> = Vec::new();
    let mut starten: Option<Vec<String>> = None;
    for (b, installationen) in &funde {
        let b = *b;
        let mut drin = false;
        for inst in installationen {
            match inst {
                Installation::Nativ(pfad) => {
                    match host_eintragen(umfeld, basis, plattform, b, programm) {
                        Ok(()) => drin = true,
                        Err(fehler) => {
                            e.fehler =
                                Some(format!("{}: Host nicht eingetragen: {fehler}", b.anzeige()))
                        }
                    }
                    if b == browser {
                        starten.get_or_insert_with(|| {
                            vec![
                                pfad.to_string_lossy().into_owned(),
                                b.erweiterungsseite().into(),
                            ]
                        });
                    }
                }
                Installation::Flatpak(id) if flatpak_erlaubt => {
                    let geklappt = flatpak_skript(basis, b, programm)
                        .and_then(|skript| {
                            manifest_schreiben(&basis.flatpak_manifest_ordner(b), &skript)
                        })
                        .and_then(|_| umfeld.flatpak_freigeben(id, true));
                    match geklappt {
                        Ok(_) => {
                            drin = true;
                            e.und(format!("Flatpak {id}: freigegeben (flatpak-spawn --host)."));
                        }
                        Err(fehler) => e.fehler = Some(format!("Flatpak {id}: {fehler}")),
                    }
                    if b == browser {
                        starten.get_or_insert_with(|| {
                            vec![
                                "flatpak".into(),
                                "run".into(),
                                id.clone(),
                                b.erweiterungsseite().into(),
                            ]
                        });
                    }
                }
                Installation::Flatpak(id) => {
                    e.und(format!(
                        "{} ist als Flatpak ({id}) installiert. Dafür im quiver-Fenster \
                         „Flatpak-Browser freigeben“ einschalten und noch einmal „Anmelden“.",
                        b.anzeige()
                    ));
                }
                Installation::Fehlt => {}
            }
        }
        if drin {
            eingetragen_in.push(b.anzeige());
        }
    }
    if e.fehler.is_none() && !eingetragen_in.contains(&browser.anzeige()) {
        e.fehler = Some(format!(
            "{} ist nur als Flatpak installiert – im quiver-Fenster „Flatpak-Browser freigeben“ \
             einschalten und noch einmal „Anmelden“.",
            browser.anzeige()
        ));
    }
    if e.fehler.is_some() {
        return e;
    }
    e.und(format!("Eingetragen in: {}.", eingetragen_in.join(", ")));

    // quiver zeigt die Ausgabe eines erfolgreichen Befehls nicht an – darum
    // öffnet der Browser neben der Erweiterungsseite eine Anleitung mit dem
    // Ordner, der beim Laden zu wählen ist.
    let anleitung = basis.eigener_ordner(plattform).join("anleitung.html");
    let anleitung_url =
        std::fs::write(&anleitung, anleitung_html(browser, plattform, &erweiterung))
            .ok()
            .and_then(|_| url::Url::from_file_path(&anleitung).ok())
            .map(String::from);
    if let (Some(url), Some(befehl)) = (&anleitung_url, starten.as_mut()) {
        befehl.push(url.clone());
    }

    let mut zeilen = vec![
        format!(
            "Eingerichtet für {} – jetzt die Erweiterung einmal laden:",
            browser.anzeige()
        ),
        format!(
            "  1. {} öffnen (geht gleich auf).",
            browser.erweiterungsseite()
        ),
        "  2. Oben rechts „Entwicklermodus“ einschalten.".to_string(),
        "  3. „Entpackte Erweiterung laden“ und diesen Ordner wählen:".to_string(),
        format!("     {}", erweiterung.display()),
    ];
    if let Some(hinweis) = ordner_hinweis(plattform) {
        zeilen.push(format!("     {hinweis}"));
    }
    zeilen.push(
        "  Danach zeigt „Status“ hier „verbunden“. Nach einem Update von quiver-tools genügt bei der \
         Erweiterung „Neu laden“."
            .to_string(),
    );
    zeilen.append(&mut e.zeilen);
    e.zeilen = zeilen;
    if oeffnen {
        if let Some(befehl) = starten {
            if let Err(fehler) = umfeld.starten(&befehl) {
                // Ein Fehler, damit die Karte in quiver etwas zeigt: die Dateien
                // liegen, nur das Öffnen ging nicht.
                e.fehler = Some(format!(
                    "{} ließ sich nicht öffnen ({fehler}). Bitte selbst öffnen: {}{}",
                    browser.anzeige(),
                    browser.erweiterungsseite(),
                    anleitung_url
                        .map(|u| format!(" – Anleitung: {u}"))
                        .unwrap_or_default()
                ));
            }
        }
    }
    e
}

/// Hinweis zum Auswahlfenster: macOS blendet `~/Library` dort aus, der
/// Ordner der Erweiterung ist ohne diesen Griff nicht zu sehen.
pub fn ordner_hinweis(plattform: Plattform) -> Option<&'static str> {
    (plattform == Plattform::Mac).then_some(
        "macOS blendet „Library“ im Auswahlfenster aus: dort ⌘ + ⇧ + . drücken, dann sind \
         versteckte Ordner zu sehen – oder ⌘ + ⇧ + G drücken und den Pfad einfügen.",
    )
}

/// Die Anleitungsseite, die `einrichten` neben der Erweiterungsseite öffnet.
pub fn anleitung_html(browser: Browser, plattform: Plattform, erweiterung: &Path) -> String {
    let maskieren = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    };
    let ordner = maskieren(&erweiterung.display().to_string());
    let seite = browser.erweiterungsseite();
    let hinweis = ordner_hinweis(plattform)
        .map(|h| format!("<br><small>{}</small>", maskieren(h)))
        .unwrap_or_default();
    format!(
        r#"<!doctype html>
<html lang="de"><head><meta charset="utf-8"><title>quiver – Erweiterung laden</title>
<style>
:root {{ color-scheme: light dark; font-family: system-ui, sans-serif; }}
body {{ max-width: 44rem; margin: 3rem auto; padding: 0 1.5rem; line-height: 1.6; }}
code {{ font-size: 1.05em; padding: .15em .4em; border: 1px solid #8884; user-select: all; word-break: break-all; }}
li {{ margin: .6em 0; }}
</style></head><body>
<h1>quiver-Erweiterung laden</h1>
<p>Einmal je Browser – danach steuert quiver {anzeige} über die Tab-Gruppe „quiver“.</p>
<ol>
<li>Den Tab <code>{seite}</code> öffnen (liegt daneben).</li>
<li>Oben rechts <b>Entwicklermodus</b> einschalten.</li>
<li><b>Entpackte Erweiterung laden</b> und diesen Ordner wählen:<br><code>{ordner}</code>{hinweis}</li>
<li>In quiver beim Browser auf „Erneut prüfen“ – dann steht dort „angemeldet“.</li>
</ol>
<p>Nach einem Update von quiver-tools genügt bei der Erweiterung „quiver“ ein Klick auf <b>Neu laden</b>.</p>
</body></html>
"#,
        anzeige = maskieren(browser.anzeige()),
    )
}

/// Wie der Browser gestartet wird. Unter Linux gibt quiver einem Werkzeug
/// weder `DISPLAY` noch `WAYLAND_DISPLAY` mit (Umgebung als Whitelist); ein
/// Browser ohne beides beendet sich sofort. Dann übernimmt `systemd-run
/// --user`: der Dienst läuft mit der Umgebung der Sitzung.
pub fn startbefehl(
    befehl: &[String],
    plattform: Plattform,
    hat_anzeige: bool,
    systemd_run: Option<&Path>,
) -> Vec<String> {
    match (plattform, hat_anzeige, systemd_run) {
        (Plattform::Linux, false, Some(run)) => {
            let mut neu = vec![
                run.to_string_lossy().into_owned(),
                "--user".into(),
                "--quiet".into(),
                "--collect".into(),
                "--".into(),
            ];
            neu.extend(befehl.iter().cloned());
            neu
        }
        _ => befehl.to_vec(),
    }
}

/// Den Host für einen nativen Browser eintragen.
fn host_eintragen(
    umfeld: &dyn Umfeld,
    basis: &Basis,
    plattform: Plattform,
    browser: Browser,
    programm: &Path,
) -> std::io::Result<()> {
    let datei = manifest_schreiben(&basis.manifest_ordner(browser, plattform), programm)?;
    if plattform == Plattform::Windows {
        for schluessel in browser.registry_schluessel() {
            umfeld.registry_setzen(&schluessel, &datei)?;
        }
    }
    Ok(())
}

/// Bei jedem Start: zeigen die Manifeste noch auf dieses Programm, ist die
/// Erweiterung aktuell? Ein Update von quiver-tools ändert den Pfad.
pub fn auffrischen(basis: &Basis, plattform: Plattform, programm: &Path) -> Vec<String> {
    let mut getan = Vec::new();
    for browser in Browser::ALLE {
        let datei = basis
            .manifest_ordner(browser, plattform)
            .join(format!("{HOST_NAME}.json"));
        let Ok(text) = std::fs::read_to_string(&datei) else {
            continue;
        };
        let alt = serde_json::from_str::<serde_json::Value>(&text)
            .ok()
            .and_then(|w| w.get("path").and_then(|p| p.as_str()).map(PathBuf::from));
        if alt.as_deref() != Some(programm)
            && manifest_schreiben(datei.parent().unwrap_or(Path::new(".")), programm).is_ok()
        {
            getan.push(format!(
                "Manifest für {} auf das neue Programm gesetzt.",
                browser.anzeige()
            ));
        }
    }
    // Flatpak-Startskripte zeigen ebenfalls auf das Programm.
    if plattform == Plattform::Linux {
        for browser in Browser::ALLE {
            let skript = basis
                .zuhause
                .join(".var/app")
                .join(browser.flatpak_id())
                .join("config/quiver-browser/host.sh");
            if skript.is_file()
                && !std::fs::read_to_string(&skript)
                    .is_ok_and(|t| t.contains(&*programm.to_string_lossy()))
                && flatpak_skript(basis, browser, programm).is_ok()
            {
                getan.push(format!(
                    "Flatpak-Start für {} aktualisiert.",
                    browser.anzeige()
                ));
            }
        }
    }
    let erweiterung = basis.erweiterung(plattform);
    if erweiterung.join("manifest.json").is_file()
        && !erweiterung_aktuell(&erweiterung)
        && erweiterung_schreiben(&erweiterung).is_ok()
    {
        getan.push(
            "Erweiterung aktualisiert – im Browser bei „quiver“ auf „Neu laden“ klicken.".into(),
        );
    }
    getan
}

/// Was „Status“ prüft – ohne Verbindung (die prüft der Aufrufer).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stand {
    pub erweiterung_da: bool,
    pub erweiterung_aktuell: bool,
    pub host_eingetragen: bool,
}

/// Bei `None` (automatisch) zählt jeder Browser, in dem quiver eingetragen ist.
pub fn stand(basis: &Basis, plattform: Plattform, wahl: Option<Browser>) -> Stand {
    let erweiterung = basis.erweiterung(plattform);
    let manifest = |ordner: PathBuf| ordner.join(format!("{HOST_NAME}.json")).is_file();
    let eingetragen = |browser: Browser| {
        manifest(basis.manifest_ordner(browser, plattform))
            || (plattform == Plattform::Linux && manifest(basis.flatpak_manifest_ordner(browser)))
    };
    Stand {
        erweiterung_da: erweiterung.join("manifest.json").is_file(),
        erweiterung_aktuell: erweiterung_aktuell(&erweiterung),
        host_eingetragen: match wahl {
            Some(browser) => eingetragen(browser),
            None => Browser::ALLE.into_iter().any(eingetragen),
        },
    }
}

/// Entfernen: Manifeste, Registry, Flatpak-Freigabe, Erweiterungsordner.
pub fn entfernen(umfeld: &dyn Umfeld, basis: &Basis, plattform: Plattform) -> Ergebnis {
    let mut e = Ergebnis::default();
    for browser in Browser::ALLE {
        let datei = basis
            .manifest_ordner(browser, plattform)
            .join(format!("{HOST_NAME}.json"));
        if std::fs::remove_file(&datei).is_ok() {
            e.und(format!("{}: Host ausgetragen.", browser.anzeige()));
        }
        if plattform == Plattform::Windows {
            for schluessel in browser.registry_schluessel() {
                let _ = umfeld.registry_loeschen(&schluessel);
            }
        }
        if plattform == Plattform::Linux {
            let manifest = basis
                .flatpak_manifest_ordner(browser)
                .join(format!("{HOST_NAME}.json"));
            let ordner = basis
                .zuhause
                .join(".var/app")
                .join(browser.flatpak_id())
                .join("config/quiver-browser");
            let hatte = manifest.is_file() || ordner.is_dir();
            let _ = std::fs::remove_file(&manifest);
            let _ = std::fs::remove_dir_all(&ordner);
            if hatte {
                let _ = umfeld.flatpak_freigeben(browser.flatpak_id(), false);
                e.und(format!(
                    "Flatpak {}: Freigabe zurückgenommen.",
                    browser.flatpak_id()
                ));
            }
        }
    }
    let eigen = basis.eigener_ordner(plattform);
    if eigen.exists() {
        match std::fs::remove_dir_all(&eigen) {
            Ok(()) => e.und(format!("Ordner {} entfernt.", eigen.display())),
            Err(fehler) => e.fehler = Some(format!("{} nicht entfernt: {fehler}", eigen.display())),
        }
    }
    e.und("Die Erweiterung „quiver“ bitte im Browser unter Erweiterungen entfernen.");
    e
}

/// Das echte System.
pub struct System;

impl Umfeld for System {
    fn registry_setzen(&self, schluessel: &str, wert: &Path) -> std::io::Result<()> {
        befehl_ok(
            std::process::Command::new("reg")
                .args(["add", schluessel, "/ve", "/t", "REG_SZ", "/d"])
                .arg(wert)
                .arg("/f"),
        )
    }

    fn registry_loeschen(&self, schluessel: &str) -> std::io::Result<()> {
        befehl_ok(std::process::Command::new("reg").args(["delete", schluessel, "/f"]))
    }

    fn starten(&self, befehl: &[String]) -> std::io::Result<()> {
        let hat_anzeige = ["DISPLAY", "WAYLAND_DISPLAY"]
            .iter()
            .any(|n| std::env::var_os(n).is_some_and(|w| !w.is_empty()));
        let befehl = startbefehl(
            befehl,
            Plattform::jetzt(),
            hat_anzeige,
            self.programm_finden("systemd-run").as_deref(),
        );
        let (programm, args) = befehl
            .split_first()
            .ok_or_else(|| std::io::Error::other("leerer Befehl"))?;
        let mut kind = std::process::Command::new(programm)
            .args(args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()?;
        // Ein Browser, der nicht starten kann, endet sofort; einer, der läuft
        // oder an ein offenes Fenster übergibt, endet nicht oder mit 0.
        let ende = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while std::time::Instant::now() < ende {
            if let Some(status) = kind.try_wait()? {
                return if status.success() {
                    Ok(())
                } else {
                    Err(std::io::Error::other(format!("endete sofort, {status}")))
                };
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        Ok(())
    }

    fn programm_finden(&self, name: &str) -> Option<PathBuf> {
        let pfad = Path::new(name);
        if pfad.is_absolute() {
            return pfad.is_file().then(|| pfad.to_path_buf());
        }
        let endungen: &[&str] = if Plattform::jetzt() == Plattform::Windows {
            &["", ".exe"]
        } else {
            &[""]
        };
        std::env::split_paths(&std::env::var_os("PATH")?)
            .flat_map(|ordner| {
                endungen
                    .iter()
                    .map(move |e| ordner.join(format!("{name}{e}")))
            })
            .find(|p| p.is_file())
    }

    fn flatpak_da(&self, id: &str) -> bool {
        std::process::Command::new("flatpak")
            .args(["info", id])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    fn flatpak_freigeben(&self, id: &str, an: bool) -> std::io::Result<()> {
        let recht = if an {
            "--talk-name=org.freedesktop.Flatpak"
        } else {
            "--no-talk-name=org.freedesktop.Flatpak"
        };
        befehl_ok(std::process::Command::new("flatpak").args(["override", "--user", recht, id]))
    }
}

fn befehl_ok(befehl: &mut std::process::Command) -> std::io::Result<()> {
    let ausgabe = befehl.output()?;
    if ausgabe.status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other(
            String::from_utf8_lossy(&ausgabe.stderr).trim().to_string(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct Attrappe {
        programme: Vec<(String, PathBuf)>,
        flatpaks: Vec<String>,
        aufrufe: RefCell<Vec<String>>,
        start_scheitert: bool,
    }

    impl Umfeld for Attrappe {
        fn registry_setzen(&self, schluessel: &str, wert: &Path) -> std::io::Result<()> {
            self.aufrufe
                .borrow_mut()
                .push(format!("reg+ {schluessel} = {}", wert.display()));
            Ok(())
        }
        fn registry_loeschen(&self, schluessel: &str) -> std::io::Result<()> {
            self.aufrufe.borrow_mut().push(format!("reg- {schluessel}"));
            Ok(())
        }
        fn starten(&self, befehl: &[String]) -> std::io::Result<()> {
            self.aufrufe
                .borrow_mut()
                .push(format!("start {}", befehl.join(" ")));
            if self.start_scheitert {
                return Err(std::io::Error::other("endete sofort, exit status: 1"));
            }
            Ok(())
        }
        fn programm_finden(&self, name: &str) -> Option<PathBuf> {
            self.programme
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, p)| p.clone())
        }
        fn flatpak_da(&self, id: &str) -> bool {
            self.flatpaks.iter().any(|f| f == id)
        }
        fn flatpak_freigeben(&self, id: &str, an: bool) -> std::io::Result<()> {
            self.aufrufe.borrow_mut().push(format!("flatpak {id} {an}"));
            Ok(())
        }
    }

    fn basis(ordner: &Path) -> Basis {
        Basis {
            zuhause: ordner.to_path_buf(),
            lokal: Some(ordner.join("Local")),
            laufzeit: None,
            konfig: None,
            programme: Vec::new(),
        }
    }

    #[test]
    fn linux_nativ_einrichten_und_entfernen() {
        let tmp = tempfile::tempdir().unwrap();
        let b = basis(tmp.path());
        let umfeld = Attrappe {
            programme: vec![(
                "chromium-browser".into(),
                "/usr/bin/chromium-browser".into(),
            )],
            ..Attrappe::default()
        };
        let programm = Path::new("/opt/quiver/quiver-browser");
        let e = einrichten(
            &umfeld,
            &b,
            Plattform::Linux,
            Some(Browser::Chromium),
            false,
            programm,
            true,
        );
        assert_eq!(e.fehler, None, "{:?}", e.zeilen);
        let manifest = tmp
            .path()
            .join(".config/chromium/NativeMessagingHosts/quiver_browser.json");
        let wert: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&manifest).unwrap()).unwrap();
        assert_eq!(wert["path"], "/opt/quiver/quiver-browser");
        assert!(erweiterung_aktuell(&b.erweiterung(Plattform::Linux)));
        let anleitung = b.eigener_ordner(Plattform::Linux).join("anleitung.html");
        let url = url::Url::from_file_path(&anleitung).unwrap();
        assert_eq!(
            umfeld.aufrufe.borrow().as_slice(),
            [format!(
                "start /usr/bin/chromium-browser chrome://extensions {url}"
            )]
        );
        let seite = std::fs::read_to_string(&anleitung).unwrap();
        let ordner = b.erweiterung(Plattform::Linux).display().to_string();
        assert!(seite.contains(&ordner), "Anleitung nennt den Ordner");
        assert!(stand(&b, Plattform::Linux, Some(Browser::Chromium)).host_eingetragen);

        let e = entfernen(&umfeld, &b, Plattform::Linux);
        assert_eq!(e.fehler, None);
        assert!(!manifest.exists());
        assert!(!b.eigener_ordner(Plattform::Linux).exists());
    }

    #[test]
    fn flatpak_nur_mit_schalter() {
        let tmp = tempfile::tempdir().unwrap();
        let b = basis(tmp.path());
        let umfeld = Attrappe {
            flatpaks: vec!["com.brave.Browser".into()],
            ..Attrappe::default()
        };
        let programm = Path::new("/opt/quiver/quiver-browser");
        let ohne = einrichten(
            &umfeld,
            &b,
            Plattform::Linux,
            Some(Browser::Brave),
            false,
            programm,
            false,
        );
        assert!(ohne.fehler.is_some(), "ohne Schalter nichts eingetragen");
        assert!(ohne.zeilen.iter().any(|z| z.contains("Flatpak-Browser")));

        let mit = einrichten(
            &umfeld,
            &b,
            Plattform::Linux,
            Some(Browser::Brave),
            true,
            programm,
            true,
        );
        assert_eq!(mit.fehler, None);
        let skript = tmp
            .path()
            .join(".var/app/com.brave.Browser/config/quiver-browser/host.sh");
        assert!(std::fs::read_to_string(&skript)
            .unwrap()
            .contains("flatpak-spawn --host '/opt/quiver/quiver-browser'"));
        let manifest = b
            .flatpak_manifest_ordner(Browser::Brave)
            .join("quiver_browser.json");
        assert!(std::fs::read_to_string(manifest)
            .unwrap()
            .contains("host.sh"));
        let aufrufe = umfeld.aufrufe.borrow().clone();
        assert!(aufrufe.contains(&"flatpak com.brave.Browser true".to_string()));
        assert!(aufrufe
            .iter()
            .any(|a| a.starts_with("start flatpak run com.brave.Browser")));

        entfernen(&umfeld, &b, Plattform::Linux);
        assert!(umfeld
            .aufrufe
            .borrow()
            .contains(&"flatpak com.brave.Browser false".to_string()));
    }

    #[test]
    fn windows_traegt_die_registry_ein() {
        let tmp = tempfile::tempdir().unwrap();
        let b = basis(tmp.path());
        // Brave liegt unter %LOCALAPPDATA% (die Attrappe: `Local`).
        let brave = tmp
            .path()
            .join("Local")
            .join(Browser::Brave.ort(Plattform::Windows).programme[0]);
        std::fs::create_dir_all(brave.parent().unwrap()).unwrap();
        std::fs::write(&brave, "").unwrap();
        let umfeld = Attrappe::default();
        let e = einrichten(
            &umfeld,
            &b,
            Plattform::Windows,
            Some(Browser::Brave),
            false,
            Path::new(r"C:\q\quiver-browser.exe"),
            false,
        );
        assert_eq!(e.fehler, None, "{:?}", e.zeilen);
        let aufrufe = umfeld.aufrufe.borrow().clone();
        assert_eq!(aufrufe.len(), 2, "{aufrufe:?}");
        assert!(aufrufe[0].starts_with(
            r"reg+ HKCU\Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\quiver_browser = "
        ));
        assert!(aufrufe[1].contains(r"Google\Chrome"));
        entfernen(&umfeld, &b, Plattform::Windows);
        assert!(umfeld
            .aufrufe
            .borrow()
            .iter()
            .any(|a| a.starts_with("reg- ")));
    }

    #[test]
    fn mac_legt_das_manifest_in_application_support() {
        let tmp = tempfile::tempdir().unwrap();
        let b = basis(tmp.path());
        // Chrome im eigenen ~/Applications.
        let chrome = tmp
            .path()
            .join("Applications/Google Chrome.app/Contents/MacOS/Google Chrome");
        let umfeld = Attrappe {
            programme: vec![(chrome.to_string_lossy().into_owned(), chrome.clone())],
            ..Attrappe::default()
        };
        let e = einrichten(
            &umfeld,
            &b,
            Plattform::Mac,
            Some(Browser::Chrome),
            false,
            Path::new("/Applications/quiver/quiver-browser"),
            false,
        );
        assert_eq!(e.fehler, None, "{:?}", e.zeilen);
        assert!(tmp
            .path()
            .join("Library/Application Support/Google/Chrome/NativeMessagingHosts/quiver_browser.json")
            .is_file());
    }

    #[test]
    fn auffrischen_zieht_den_pfad_nach() {
        let tmp = tempfile::tempdir().unwrap();
        let b = basis(tmp.path());
        let umfeld = Attrappe {
            programme: vec![("microsoft-edge".into(), "/usr/bin/microsoft-edge".into())],
            ..Attrappe::default()
        };
        einrichten(
            &umfeld,
            &b,
            Plattform::Linux,
            Some(Browser::Edge),
            false,
            Path::new("/alt/quiver-browser"),
            false,
        );
        assert!(auffrischen(&b, Plattform::Linux, Path::new("/alt/quiver-browser")).is_empty());
        let getan = auffrischen(&b, Plattform::Linux, Path::new("/neu/quiver-browser"));
        assert_eq!(getan.len(), 1, "{getan:?}");
        let text = std::fs::read_to_string(
            b.manifest_ordner(Browser::Edge, Plattform::Linux)
                .join("quiver_browser.json"),
        )
        .unwrap();
        assert!(text.contains("/neu/quiver-browser"));

        std::fs::write(b.erweiterung(Plattform::Linux).join("inhalt.js"), "alt").unwrap();
        let getan = auffrischen(&b, Plattform::Linux, Path::new("/neu/quiver-browser"));
        assert!(getan.iter().any(|z| z.contains("Neu laden")));
    }

    /// Alles, was das Manifest und das Popup laden, ist eingebettet.
    #[test]
    fn alle_dateien_der_erweiterung_sind_eingebettet() {
        let namen: Vec<&str> = DATEIEN.iter().map(|(n, _)| *n).collect();
        let manifest: serde_json::Value =
            serde_json::from_slice(DATEIEN[0].1).expect("manifest.json");
        let mut gebraucht: Vec<String> = vec![
            manifest["background"]["service_worker"]
                .as_str()
                .unwrap()
                .into(),
            manifest["action"]["default_popup"].as_str().unwrap().into(),
        ];
        for skript in manifest["content_scripts"][0]["js"].as_array().unwrap() {
            gebraucht.push(skript.as_str().unwrap().into());
        }
        let popup =
            String::from_utf8_lossy(DATEIEN.iter().find(|(n, _)| *n == "popup.html").unwrap().1);
        for teil in popup
            .split("src=\"")
            .skip(1)
            .chain(popup.split("href=\"").skip(1))
        {
            gebraucht.push(teil.split('"').next().unwrap().into());
        }
        let hintergrund = String::from_utf8_lossy(
            DATEIEN
                .iter()
                .find(|(n, _)| *n == "hintergrund.js")
                .unwrap()
                .1,
        );
        for teil in hintergrund.split("importScripts(\"").skip(1) {
            gebraucht.push(teil.split('"').next().unwrap().into());
        }
        for name in gebraucht {
            assert!(namen.contains(&name.as_str()), "{name} fehlt in DATEIEN");
        }
        // Und umgekehrt: jede .js-Datei der Erweiterung (ohne Vorführung, Tests) ist dabei.
        let wurzel = Path::new(env!("CARGO_MANIFEST_DIR")).join("erweiterung");
        for ordner in [wurzel.clone(), wurzel.join("lib")] {
            for eintrag in std::fs::read_dir(&ordner).unwrap() {
                let pfad = eintrag.unwrap().path();
                if pfad
                    .extension()
                    .is_some_and(|e| e == "js" || e == "html" || e == "css" || e == "json")
                {
                    let relativ = pfad
                        .strip_prefix(&wurzel)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/");
                    assert!(
                        namen.contains(&relativ.as_str()),
                        "{relativ} ist nicht eingebettet"
                    );
                }
            }
        }
    }

    #[test]
    fn ohne_anzeige_startet_linux_ueber_systemd_run() {
        let befehl = vec![
            "/usr/bin/chromium-browser".to_string(),
            "chrome://extensions".into(),
        ];
        let run = Path::new("/usr/bin/systemd-run");
        assert_eq!(
            startbefehl(&befehl, Plattform::Linux, false, Some(run)).join(" "),
            "/usr/bin/systemd-run --user --quiet --collect -- /usr/bin/chromium-browser chrome://extensions"
        );
        // Mit Anzeige, ohne systemd-run oder auf anderen Systemen: unverändert.
        assert_eq!(
            startbefehl(&befehl, Plattform::Linux, true, Some(run)),
            befehl
        );
        assert_eq!(startbefehl(&befehl, Plattform::Linux, false, None), befehl);
        assert_eq!(
            startbefehl(&befehl, Plattform::Mac, false, Some(run)),
            befehl
        );
        assert_eq!(
            startbefehl(&befehl, Plattform::Windows, false, Some(run)),
            befehl
        );
    }

    #[test]
    fn anleitung_maskiert_den_pfad() {
        let seite = anleitung_html(
            Browser::Edge,
            Plattform::Linux,
            Path::new("/tmp/<a&b>/erweiterung"),
        );
        assert!(seite.contains("/tmp/&lt;a&amp;b&gt;/erweiterung"));
        assert!(seite.contains("edge://extensions") && seite.contains("Microsoft Edge"));
        assert!(!seite.contains("<a&b>"));
    }

    #[test]
    fn anleitung_nennt_versteckte_ordner_nur_unter_macos() {
        let ordner = Path::new("/Users/x/Library/Application Support/quiver-browser/erweiterung");
        let mac = anleitung_html(Browser::Brave, Plattform::Mac, ordner);
        assert!(mac.contains("⌘ + ⇧ + .") && mac.contains("⌘ + ⇧ + G"));
        for plattform in [Plattform::Linux, Plattform::Windows] {
            assert!(!anleitung_html(Browser::Brave, plattform, ordner).contains("⌘"));
            assert!(ordner_hinweis(plattform).is_none());
        }
    }

    #[test]
    fn scheitert_der_start_meldet_einrichten_einen_fehler() {
        let tmp = tempfile::tempdir().unwrap();
        let b = basis(tmp.path());
        let umfeld = Attrappe {
            programme: vec![(
                "chromium-browser".into(),
                "/usr/bin/chromium-browser".into(),
            )],
            start_scheitert: true,
            ..Attrappe::default()
        };
        let e = einrichten(
            &umfeld,
            &b,
            Plattform::Linux,
            Some(Browser::Chromium),
            false,
            Path::new("/opt/quiver/quiver-browser"),
            true,
        );
        let text = e.fehler.expect("Fehler, damit quiver etwas zeigt");
        assert!(
            text.contains("chrome://extensions") && text.contains("anleitung.html"),
            "{text}"
        );
        // Die Dateien liegen trotzdem.
        assert!(erweiterung_aktuell(&b.erweiterung(Plattform::Linux)));
    }

    fn zwei_browser() -> Attrappe {
        Attrappe {
            programme: vec![
                ("microsoft-edge".into(), "/usr/bin/microsoft-edge".into()),
                ("chromium".into(), "/usr/bin/chromium".into()),
            ],
            ..Attrappe::default()
        }
    }

    #[test]
    fn automatisch_traegt_alle_ein_und_oeffnet_den_ersten() {
        let tmp = tempfile::tempdir().unwrap();
        let b = basis(tmp.path());
        let umfeld = zwei_browser();
        let p = Path::new("/opt/quiver/quiver-browser");
        let e = einrichten(&umfeld, &b, Plattform::Linux, None, false, p, true);
        assert_eq!(e.fehler, None, "{:?}", e.zeilen);
        for browser in [Browser::Edge, Browser::Chromium] {
            assert!(
                stand(&b, Plattform::Linux, Some(browser)).host_eingetragen,
                "{browser:?}"
            );
        }
        assert!(!stand(&b, Plattform::Linux, Some(Browser::Chrome)).host_eingetragen);
        assert!(stand(&b, Plattform::Linux, None).host_eingetragen);
        let aufrufe = umfeld.aufrufe.borrow();
        assert!(
            aufrufe[0].starts_with("start /usr/bin/microsoft-edge edge://extensions"),
            "{aufrufe:?}"
        );
        assert!(
            e.zeilen
                .iter()
                .any(|z| z == "Eingetragen in: Microsoft Edge, Chromium."),
            "{:?}",
            e.zeilen
        );
    }

    #[test]
    fn gewaehlt_wird_der_gewaehlte_geoeffnet() {
        let tmp = tempfile::tempdir().unwrap();
        let b = basis(tmp.path());
        let umfeld = zwei_browser();
        let p = Path::new("/opt/quiver/quiver-browser");
        let e = einrichten(
            &umfeld,
            &b,
            Plattform::Linux,
            Some(Browser::Chromium),
            false,
            p,
            true,
        );
        assert_eq!(e.fehler, None);
        assert!(
            umfeld.aufrufe.borrow()[0].starts_with("start /usr/bin/chromium chrome://extensions")
        );
    }

    #[test]
    fn ein_nicht_installierter_browser_wird_gemeldet() {
        let tmp = tempfile::tempdir().unwrap();
        let b = basis(tmp.path());
        let umfeld = zwei_browser();
        let p = Path::new("/opt/quiver/quiver-browser");
        let e = einrichten(
            &umfeld,
            &b,
            Plattform::Linux,
            Some(Browser::Brave),
            false,
            p,
            true,
        );
        let text = e.fehler.unwrap();
        assert!(
            text.starts_with("Brave ist auf diesem Gerät nicht installiert"),
            "{text}"
        );
        assert!(
            text.contains("Gefunden: Microsoft Edge, Chromium"),
            "{text}"
        );
        assert!(umfeld.aufrufe.borrow().is_empty(), "nichts gestartet");
        assert!(
            !stand(&b, Plattform::Linux, None).host_eingetragen,
            "nichts eingetragen"
        );

        let leer = Attrappe::default();
        let e = einrichten(&leer, &b, Plattform::Linux, None, false, p, true);
        assert!(e
            .fehler
            .unwrap()
            .starts_with("Kein Chromium-Browser gefunden"));
    }

    #[test]
    fn automatisch_ueberspringt_ein_flatpak_ohne_freigabe() {
        let funde = vec![
            (
                Browser::Chrome,
                vec![Installation::Flatpak("com.google.Chrome".into())],
            ),
            (
                Browser::Chromium,
                vec![Installation::Nativ("/usr/bin/chromium".into())],
            ),
        ];
        assert_eq!(waehlen(None, &funde, false), Ok(Browser::Chromium));
        assert_eq!(waehlen(None, &funde, true), Ok(Browser::Chrome));
    }
}

#[cfg(test)]
mod version {
    /// Die Erweiterung trägt die Version des Arbeitsbereichs (release-please
    /// setzt beide); `status` erkennt daran eine veraltete Erweiterung.
    #[test]
    fn die_erweiterung_hat_die_version_des_arbeitsbereichs() {
        let manifest: serde_json::Value =
            serde_json::from_slice(super::DATEIEN[0].1).expect("manifest.json");
        assert_eq!(manifest["version"], env!("CARGO_PKG_VERSION"));
    }
}
