// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Die feste Fassung von Ghidra und dem JDK (`rea/ghidra.lock.json`).
//!
//! Die Lock-Datei liegt im Repo und wird bei `cargo build` in das Programm
//! eingebettet. Sie ist die einzige Quelle für Version, Quelle und SHA-256 —
//! keine Prüfsumme kommt beim Installieren vom Server. Anheben:
//! `rea/ghidra-anheben.sh`.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use serde::Deserialize;

/// Eine Datei mit Quelle, Größe und Prüfsumme.
#[derive(Debug, Clone, Deserialize)]
pub struct Datei {
    pub name: String,
    pub url: String,
    pub bytes: u64,
    pub sha256: String,
}

/// Ghidra: ein ZIP für alle Ziele.
#[derive(Debug, Clone, Deserialize)]
pub struct Ghidra {
    pub version: String,
    pub tag: String,
    pub freigabe: String,
    pub datei: Datei,
}

/// Eine JDK-Datei eines Ziels.
#[derive(Debug, Clone, Deserialize)]
pub struct JdkDatei {
    pub version: String,
    pub name: String,
    pub url: String,
    pub bytes: u64,
    pub sha256: String,
}

/// Eclipse Temurin 21: je Ziel eine eigene Datei.
#[derive(Debug, Clone, Deserialize)]
pub struct Jdk {
    pub major: u32,
    pub fassungen: Vec<String>,
    pub dateien: BTreeMap<String, JdkDatei>,
}

impl Jdk {
    /// Die Datei für dieses Ziel.
    pub fn datei_fuer(&self, ziel: &str) -> Option<&JdkDatei> {
        self.dateien.get(ziel)
    }
}

/// Die Lock-Datei als Ganzes.
#[derive(Debug, Clone, Deserialize)]
pub struct Sperre {
    #[serde(default)]
    pub hinweis: String,
    pub ghidra: Ghidra,
    pub jdk: Jdk,
}

impl Sperre {
    pub fn aus_json(text: &str) -> Result<Sperre, String> {
        serde_json::from_str(text).map_err(|fehler| format!("ghidra.lock.json: {fehler}"))
    }
}

/// Die eingebettete Lock-Datei.
pub fn feste_fassung() -> &'static Sperre {
    static SPERRE: LazyLock<Sperre> = LazyLock::new(|| {
        Sperre::aus_json(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../rea/ghidra.lock.json"
        )))
        .expect("rea/ghidra.lock.json ist eingebettet und gültig")
    });
    &SPERRE
}

/// Das Ziel dieses Programms, wie die Lock-Datei es nennt.
pub fn ziel() -> Result<&'static str, String> {
    let system = if cfg!(target_os = "macos") {
        "darwin"
    } else if cfg!(target_os = "linux") {
        "linux"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else {
        return Err(format!(
            "für {} gibt es kein Ghidra-Paket",
            std::env::consts::OS
        ));
    };
    let architektur = if cfg!(target_arch = "aarch64") {
        "aarch64"
    } else if cfg!(target_arch = "x86_64") {
        "x86_64"
    } else {
        return Err(format!(
            "für {} gibt es kein Ghidra-Paket",
            std::env::consts::ARCH
        ));
    };
    let ziel = match (system, architektur) {
        ("darwin", "aarch64") => "darwin-aarch64",
        ("darwin", "x86_64") => "darwin-x86_64",
        ("linux", "aarch64") => "linux-aarch64",
        ("linux", "x86_64") => "linux-x86_64",
        ("windows", "x86_64") => "windows-x86_64",
        (system, architektur) => {
            return Err(format!(
                "für {system}/{architektur} gibt es kein Ghidra-Paket"
            ));
        }
    };
    Ok(ziel)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn die_lock_datei_ist_gueltig_und_hat_summen() {
        let sperre = feste_fassung();
        assert!(!sperre.ghidra.version.is_empty());
        assert_eq!(sperre.ghidra.datei.sha256.len(), 64);
        assert!(sperre.ghidra.datei.bytes > 0);
        assert_eq!(sperre.jdk.major, 21);
        assert!(!sperre.jdk.dateien.is_empty());
        for (ziel, datei) in &sperre.jdk.dateien {
            assert_eq!(datei.sha256.len(), 64, "{ziel}");
            assert!(datei.bytes > 0, "{ziel}");
            assert!(datei.url.starts_with("https://"), "{ziel}");
            assert!(
                datei
                    .sha256
                    .chars()
                    .all(|zeichen| zeichen.is_ascii_hexdigit()),
                "{ziel}"
            );
        }
        // Die Ghidra-Quelle ist das offizielle Release-Projekt.
        assert!(sperre
            .ghidra
            .datei
            .url
            .starts_with("https://github.com/NationalSecurityAgency/ghidra/releases/download/"));
    }

    #[test]
    fn jedes_ausgelieferte_ziel_hat_ein_jdk() {
        for ziel in [
            "darwin-aarch64",
            "darwin-x86_64",
            "linux-aarch64",
            "linux-x86_64",
            "windows-x86_64",
        ] {
            assert!(
                feste_fassung().jdk.datei_fuer(ziel).is_some(),
                "{ziel} fehlt"
            );
        }
    }

    #[test]
    fn das_ziel_dieses_programs_steht_in_der_lock_datei() {
        if let Ok(ziel) = ziel() {
            assert!(feste_fassung().jdk.datei_fuer(ziel).is_some());
        }
    }

    #[test]
    fn eine_kaputte_lock_datei_wird_gemeldet() {
        assert!(Sperre::aus_json("{").is_err());
        assert!(Sperre::aus_json(r#"{"ghidra":{}}"#).is_err());
    }
}
