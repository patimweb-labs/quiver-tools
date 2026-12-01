// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Die Umgebung des rea-Kindprozesses (Aufgabe 20, Teil B).
//!
//! rea legt seine eigenen Daten dort ab, wo HOME, die `XDG_*`-Variablen und
//! `TMPDIR` hinzeigen. Im Einzelnen (im rea-Code nachgesehen, 6.9.0):
//!
//! - `dist/config/homeDirectory.js`: `HOME` (POSIX) bzw. `USERPROFILE`,
//!   `HOMEDRIVE`+`HOMEPATH` (Windows); `os.homedir()` fällt darauf zurück.
//! - `dist/config/kunaCacheDirectory.js`: `$HOME/Library/Caches/rea/<name>` auf
//!   macOS, sonst `$XDG_CACHE_HOME/rea/<name>`; überschreibbar mit
//!   `REA_KUNA_CACHE_DIR`.
//! - Playwright (in `playwright-core`) nimmt `$HOME/Library/Caches/ms-playwright`,
//!   `$XDG_CACHE_HOME/ms-playwright` bzw. `%LOCALAPPDATA%`.
//! - `tmpdir()` für alle Zwischenstände (asar, DMG, pyz, native-ui …).
//! - `ENGINES`/`rea.json` liegen im Home bzw. in der Konfiguration des Users.
//!
//! Darum zeigt hier **alles** auf `<basis>/rea/…`: HOME, USERPROFILE,
//! HOMEDRIVE/HOMEPATH werden entfernt, die `XDG_*`- und `TMP*`-Variablen
//! gesetzt, `REA_KUNA_CACHE_DIR` festgenagelt. Was der Benutzer ausdrücklich
//! anfordert (eine Datei, die ein Werkzeug schreibt), bleibt davon unberührt.

use std::ffi::{OsStr, OsString};
use std::path::Path;

use crate::ablage::Orte;

/// Eine Änderung an der Umgebung: setzen (`Some`) oder entfernen (`None`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Aenderung {
    pub name: &'static str,
    pub wert: Option<OsString>,
}

/// Alle Änderungen, die rea in `<basis>/rea/` einsperren.
///
/// `ghidra` und `jdk` sind die Pfade einer **vollständigen** Installation; sind
/// sie `None`, bleiben `GHIDRA_INSTALL_DIR` und `JAVA_HOME` unangetastet (rea
/// sucht dann selbst und meldet, was fehlt).
pub fn aenderungen(orte: &Orte, ghidra: Option<&Path>, jdk: Option<&Path>) -> Vec<Aenderung> {
    let daten = orte.rea_daten();
    let pfad = |teil: &str| Some(daten.join(teil).into_os_string());

    let mut liste = vec![
        Aenderung {
            name: "HOME",
            wert: pfad("home"),
        },
        Aenderung {
            name: "USERPROFILE",
            wert: pfad("home"),
        },
        // Windows: rea nimmt USERPROFILE, dann HOMEDRIVE+HOMEPATH, dann HOME.
        // Ein stehengebliebenes Laufwerks-Home zeigte aus dem Datenordner heraus.
        Aenderung {
            name: "HOMEDRIVE",
            wert: None,
        },
        Aenderung {
            name: "HOMEPATH",
            wert: None,
        },
        Aenderung {
            name: "XDG_CACHE_HOME",
            wert: pfad("cache"),
        },
        Aenderung {
            name: "XDG_CONFIG_HOME",
            wert: pfad("config"),
        },
        Aenderung {
            name: "XDG_DATA_HOME",
            wert: pfad("data"),
        },
        Aenderung {
            name: "XDG_STATE_HOME",
            wert: pfad("state"),
        },
        Aenderung {
            name: "APPDATA",
            wert: pfad("appdata"),
        },
        Aenderung {
            name: "LOCALAPPDATA",
            wert: pfad("localappdata"),
        },
        Aenderung {
            name: "TMPDIR",
            wert: pfad("tmp"),
        },
        Aenderung {
            name: "TMP",
            wert: pfad("tmp"),
        },
        Aenderung {
            name: "TEMP",
            wert: pfad("tmp"),
        },
        // reas Kuna-Cache: die Vorgabe wäre schon unter XDG_CACHE_HOME, aber ein
        // vom User gesetzter Wert zeigte aus dem Datenordner heraus.
        Aenderung {
            name: "REA_KUNA_CACHE_DIR",
            wert: Some(
                daten
                    .join("cache")
                    .join("rea")
                    .join("kuna")
                    .into_os_string(),
            ),
        },
    ];

    if let Some(ghidra) = ghidra {
        liste.push(Aenderung {
            name: "GHIDRA_INSTALL_DIR",
            wert: Some(ghidra.as_os_str().to_os_string()),
        });
    }
    if let Some(jdk) = jdk {
        liste.push(Aenderung {
            name: "JAVA_HOME",
            wert: Some(jdk.as_os_str().to_os_string()),
        });
    }
    liste
}

/// Die fertige Umgebung: geerbte Werte, darauf die Änderungen.
///
/// `REA_MCP_TOOL_FAMILIES` fliegt raus, wenn es leer ist: rea besteht auf einer
/// nicht leeren Liste, und ein leeres Feld im quiver-Fenster bedeutet „alle“.
pub fn bauen(
    geerbt: impl IntoIterator<Item = (OsString, OsString)>,
    aenderungen: &[Aenderung],
) -> Vec<(OsString, OsString)> {
    let weg: Vec<&str> = aenderungen
        .iter()
        .filter(|aenderung| aenderung.wert.is_none())
        .map(|aenderung| aenderung.name)
        .collect();

    let mut umgebung: Vec<(OsString, OsString)> = geerbt
        .into_iter()
        .filter(|(name, _)| !weg.iter().any(|weg| name.as_os_str() == OsStr::new(weg)))
        .filter(|(name, wert)| {
            !(name == "REA_MCP_TOOL_FAMILIES" && wert.to_string_lossy().trim().is_empty())
        })
        .collect();

    for aenderung in aenderungen {
        let Some(wert) = aenderung.wert.clone() else {
            continue;
        };
        umgebung.retain(|(name, _)| name.as_os_str() != OsStr::new(aenderung.name));
        umgebung.push((OsString::from(aenderung.name), wert));
    }
    umgebung
}

/// Die Ordner, die rea braucht, bevor es startet.
pub fn ordner_anlegen(orte: &Orte) -> Result<(), crate::ablage::Fehler> {
    let daten = orte.rea_daten();
    for teil in [
        "home",
        "cache",
        "config",
        "data",
        "state",
        "tmp",
        "appdata",
        "localappdata",
    ] {
        Orte::anlegen(&daten.join(teil))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// Ein absoluter Datenordner auf jedem System (Windows braucht ein Laufwerk).
    #[cfg(windows)]
    const BASIS: &str = r"C:\daten\7";
    #[cfg(not(windows))]
    const BASIS: &str = "/daten/7";

    /// `BASIS` plus Teilpfad, mit dem Trenner des Systems.
    fn unter(teil: &str) -> PathBuf {
        teil.split('/')
            .fold(PathBuf::from(BASIS), |pfad, stueck| pfad.join(stueck))
    }

    /// Der Wert als Pfad – so vergleicht der Test unabhängig vom Trenner.
    fn pfad(umgebung: &[(OsString, OsString)], name: &str) -> PathBuf {
        PathBuf::from(wert(umgebung, name).unwrap())
    }

    fn orte() -> Orte {
        Orte::aus_werten(Some(BASIS.into()), None, None, None).unwrap()
    }

    fn wert(umgebung: &[(OsString, OsString)], name: &str) -> Option<String> {
        umgebung
            .iter()
            .find(|(schluessel, _)| schluessel == name)
            .map(|(_, wert)| wert.to_string_lossy().to_string())
    }

    #[test]
    fn alles_zeigt_in_den_datenordner() {
        let umgebung = bauen(
            Vec::<(OsString, OsString)>::new(),
            &aenderungen(&orte(), None, None),
        );
        assert_eq!(pfad(&umgebung, "HOME"), unter("rea/home"));
        assert_eq!(pfad(&umgebung, "USERPROFILE"), unter("rea/home"));
        assert_eq!(pfad(&umgebung, "XDG_CACHE_HOME"), unter("rea/cache"));
        assert_eq!(pfad(&umgebung, "TMPDIR"), unter("rea/tmp"));
        assert_eq!(
            pfad(&umgebung, "REA_KUNA_CACHE_DIR"),
            unter("rea/cache/rea/kuna")
        );
    }

    #[test]
    fn das_geerbte_home_wird_ersetzt_nicht_verdoppelt() {
        let geerbt = vec![
            (OsString::from("HOME"), OsString::from("/home/p")),
            (OsString::from("PATH"), OsString::from("/usr/bin")),
            (OsString::from("HOMEDRIVE"), OsString::from("C:")),
        ];
        let umgebung = bauen(geerbt, &aenderungen(&orte(), None, None));
        let homes: Vec<_> = umgebung.iter().filter(|(name, _)| name == "HOME").collect();
        assert_eq!(homes.len(), 1);
        assert_eq!(PathBuf::from(&homes[0].1), unter("rea/home"));
        assert_eq!(wert(&umgebung, "PATH").unwrap(), "/usr/bin");
        assert!(wert(&umgebung, "HOMEDRIVE").is_none());
    }

    #[test]
    fn ein_leeres_werkzeugfeld_wird_entfernt() {
        let geerbt = vec![
            (OsString::from("REA_MCP_TOOL_FAMILIES"), OsString::from("")),
            (OsString::from("REA_LOG_LEVEL"), OsString::from("debug")),
        ];
        let umgebung = bauen(geerbt.clone(), &aenderungen(&orte(), None, None));
        assert!(wert(&umgebung, "REA_MCP_TOOL_FAMILIES").is_none());

        // Eine gefüllte Auswahl bleibt unangetastet.
        let geerbt = vec![(
            OsString::from("REA_MCP_TOOL_FAMILIES"),
            OsString::from("native,direct"),
        )];
        let umgebung = bauen(geerbt, &aenderungen(&orte(), None, None));
        assert_eq!(
            wert(&umgebung, "REA_MCP_TOOL_FAMILIES").unwrap(),
            "native,direct"
        );
    }

    #[test]
    fn ghidra_und_jdk_kommen_nur_dazu_wenn_sie_da_sind() {
        let umgebung = bauen(
            Vec::<(OsString, OsString)>::new(),
            &aenderungen(&orte(), None, None),
        );
        assert!(wert(&umgebung, "GHIDRA_INSTALL_DIR").is_none());
        assert!(wert(&umgebung, "JAVA_HOME").is_none());

        let umgebung = bauen(
            Vec::<(OsString, OsString)>::new(),
            &aenderungen(
                &orte(),
                Some(&unter("ghidra/12.1.4")),
                Some(&unter("jdk/21.0.13+9")),
            ),
        );
        assert_eq!(
            pfad(&umgebung, "GHIDRA_INSTALL_DIR"),
            unter("ghidra/12.1.4")
        );
        assert_eq!(pfad(&umgebung, "JAVA_HOME"), unter("jdk/21.0.13+9"));
    }
}
