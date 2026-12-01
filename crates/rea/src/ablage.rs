// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Wo `quiver-rea` ablegt — nur im Datenordner des Eintrags (Aufgabe 20, Teil B).
//!
//! quiver gibt jedem verteilten Werkzeug einen eigenen Ordner in
//! `QUIVER_TOOL_DATA` (mcp-quiver, `VAR_WERKZEUG_DATEN`). Alles, was
//! `quiver-rea` schreibt, liegt darunter:
//!
//! ```text
//! <basis>/runtime/<version>-<summe>/   der entpackte Baum: Node, rea, Lizenzen
//! <basis>/rea/home/                    HOME des Kindprozesses
//! <basis>/rea/cache/                   XDG_CACHE_HOME (reas Caches, Kuna …)
//! <basis>/rea/config/                  XDG_CONFIG_HOME
//! <basis>/rea/data/                    XDG_DATA_HOME
//! <basis>/rea/state/                   XDG_STATE_HOME
//! <basis>/rea/tmp/                     TMPDIR (reas Zwischenstände)
//! <basis>/ghidra/<version>/            Ghidra auf Abruf
//! <basis>/jdk/<version>/               Eclipse Temurin 21 auf Abruf
//! <basis>/abholung/                    Zwischenordner für Downloads
//! ```
//!
//! Ohne `QUIVER_TOOL_DATA` — beim Start von Hand — ist `<basis>` der Datenordner
//! des Systems: `<data_local>/quiver-tools/rea`. Nie das Arbeitsverzeichnis und
//! nie ein Zwischenspeicher-Ordner: was hier liegt, ist kein Wegwerf-Material.

use std::path::{Path, PathBuf};

/// Fehler beim Bestimmen der Ablage.
#[derive(Debug, thiserror::Error)]
pub enum Fehler {
    #[error("QUIVER_TOOL_DATA ist kein absoluter Pfad: {0}")]
    NichtAbsolut(String),
    #[error("kein Benutzerverzeichnis gefunden (HOME fehlt)")]
    KeinZuhause,
    #[error("{0} ließ sich nicht anlegen: {1}")]
    Ordner(String, String),
}

/// Die Ablage dieses Laufs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Orte {
    basis: PathBuf,
}

impl Orte {
    /// Die Ablage aus der Umgebung: `QUIVER_TOOL_DATA`, sonst der Datenordner
    /// des Systems.
    pub fn aus_umgebung() -> Result<Orte, Fehler> {
        Self::aus_werten(
            std::env::var("QUIVER_TOOL_DATA").ok(),
            std::env::var("HOME").ok(),
            std::env::var("LOCALAPPDATA").ok(),
            std::env::var("XDG_DATA_HOME").ok(),
        )
    }

    /// Dieselbe Entscheidung, aber mit übergebenen Werten — prüfbar ohne
    /// Umgebungsvariablen.
    pub fn aus_werten(
        datenordner: Option<String>,
        home: Option<String>,
        localappdata: Option<String>,
        xdg_data_home: Option<String>,
    ) -> Result<Orte, Fehler> {
        if let Some(roh) = datenordner.map(|wert| wert.trim().to_string()) {
            if !roh.is_empty() {
                let pfad = PathBuf::from(&roh);
                if !pfad.is_absolute() {
                    return Err(Fehler::NichtAbsolut(roh));
                }
                return Ok(Orte { basis: pfad });
            }
        }
        let daten = daten_local(home, localappdata, xdg_data_home)?;
        Ok(Orte {
            basis: daten.join("quiver-tools").join("rea"),
        })
    }

    /// Der Ordner, unter dem alles liegt.
    pub fn basis(&self) -> &Path {
        &self.basis
    }

    /// `<basis>/runtime`: je Fassung ein Ordner.
    pub fn runtime(&self) -> PathBuf {
        self.basis.join("runtime")
    }

    /// `<basis>/runtime/<kennung>`: der entpackte Baum einer Fassung.
    pub fn laufzeit(&self, kennung: &str) -> PathBuf {
        self.runtime().join(kennung)
    }

    /// `<basis>/rea`: reas eigene Daten (HOME, Caches, Einstellungen).
    pub fn rea_daten(&self) -> PathBuf {
        self.basis.join("rea")
    }

    /// `<basis>/ghidra`.
    pub fn ghidra(&self) -> PathBuf {
        self.basis.join("ghidra")
    }

    /// `<basis>/jdk`.
    pub fn jdk(&self) -> PathBuf {
        self.basis.join("jdk")
    }

    /// `<basis>/abholung`: Zwischenordner für Downloads.
    pub fn abholung(&self) -> PathBuf {
        self.basis.join("abholung")
    }

    /// Legt einen Ordner an (und alles darüber) und meldet den Fehler mit Pfad.
    pub fn anlegen(pfad: &Path) -> Result<(), Fehler> {
        std::fs::create_dir_all(pfad)
            .map_err(|fehler| Fehler::Ordner(pfad.display().to_string(), fehler.to_string()))
    }
}

/// `<data_local>` des Systems.
fn daten_local(
    home: Option<String>,
    localappdata: Option<String>,
    xdg_data_home: Option<String>,
) -> Result<PathBuf, Fehler> {
    let nicht_leer = |wert: Option<String>| wert.filter(|text| !text.trim().is_empty());

    if cfg!(windows) {
        if let Some(pfad) = nicht_leer(localappdata) {
            return Ok(PathBuf::from(pfad));
        }
    } else if let Some(pfad) = nicht_leer(xdg_data_home) {
        let pfad = PathBuf::from(pfad);
        if pfad.is_absolute() {
            return Ok(pfad);
        }
    }

    let home = nicht_leer(home).ok_or(Fehler::KeinZuhause)?;
    let home = PathBuf::from(home);
    if cfg!(target_os = "macos") {
        Ok(home.join("Library").join("Application Support"))
    } else {
        Ok(home.join(".local").join("share"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ein absoluter Datenordner auf jedem System (Windows braucht ein Laufwerk).
    #[cfg(windows)]
    const BASIS: &str = r"C:\daten\7";
    #[cfg(not(windows))]
    const BASIS: &str = "/daten/7";

    fn datenordner() -> Option<String> {
        Some(BASIS.to_string())
    }

    #[test]
    fn quiver_tool_data_gewinnt() {
        let orte = Orte::aus_werten(datenordner(), Some("/home/p".into()), None, None).unwrap();
        assert_eq!(orte.basis(), Path::new(BASIS));
        assert_eq!(orte.runtime(), Path::new(BASIS).join("runtime"));
        assert_eq!(
            orte.laufzeit("0.5.1-abc"),
            Path::new(BASIS).join("runtime").join("0.5.1-abc")
        );
        assert_eq!(orte.rea_daten(), Path::new(BASIS).join("rea"));
        assert_eq!(orte.ghidra(), Path::new(BASIS).join("ghidra"));
        assert_eq!(orte.jdk(), Path::new(BASIS).join("jdk"));
        assert_eq!(orte.abholung(), Path::new(BASIS).join("abholung"));
    }

    #[test]
    fn ein_relativer_datenordner_wird_abgelehnt() {
        let fehler = Orte::aus_werten(Some("daten".into()), None, None, None);
        assert!(matches!(fehler, Err(Fehler::NichtAbsolut(_))));
    }

    #[test]
    fn ein_leerer_datenordner_zaehlt_als_nicht_gesetzt() {
        let orte = Orte::aus_werten(Some("  ".into()), Some("/home/p".into()), None, None).unwrap();
        assert_ne!(orte.basis(), Path::new("  "));
        assert!(orte.basis().ends_with("quiver-tools/rea"));
    }

    #[test]
    fn ohne_quiver_tool_data_im_datenordner_des_systems() {
        let orte = Orte::aus_werten(None, Some("/home/p".into()), None, None).unwrap();
        let erwartet = if cfg!(target_os = "macos") {
            "/home/p/Library/Application Support/quiver-tools/rea"
        } else {
            "/home/p/.local/share/quiver-tools/rea"
        };
        assert_eq!(orte.basis(), Path::new(erwartet));
        // Die Vorgabe nennt <data_local>/quiver-tools/rea/runtime/…
        assert_eq!(orte.runtime(), Path::new(erwartet).join("runtime"));
    }

    /// Unter Windows gilt `LOCALAPPDATA`, nicht das umherziehende Profil.
    #[cfg(windows)]
    #[test]
    fn unter_windows_gewinnt_localappdata() {
        let orte = Orte::aus_werten(
            None,
            Some(r"C:\Users\p".into()),
            Some(r"C:\Users\p\AppData\Local".into()),
            Some(r"C:\xdg".into()),
        )
        .unwrap();
        assert_eq!(
            orte.basis(),
            Path::new(r"C:\Users\p\AppData\Local\quiver-tools\rea")
        );
    }

    /// XDG gilt nur unter Linux und macOS; Windows nimmt `LOCALAPPDATA`.
    #[cfg(not(windows))]
    #[test]
    fn ein_gesetztes_xdg_data_home_gewinnt() {
        let orte =
            Orte::aus_werten(None, Some("/home/p".into()), None, Some("/xdg".into())).unwrap();
        assert_eq!(orte.basis(), Path::new("/xdg/quiver-tools/rea"));
    }

    #[test]
    fn ohne_zuhause_kein_ort() {
        let fehler = Orte::aus_werten(None, None, None, None);
        assert!(matches!(fehler, Err(Fehler::KeinZuhause)));
    }
}
