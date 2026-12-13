// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Wo was liegt – als **Daten**, nicht als verstreute `cfg` (AGENTS.md §2.10).
//!
//! Die Plattform ist ein Wert ([`Plattform`]); jede Funktion hier nimmt sie als
//! Argument. Damit prüfen die Tests unter Linux auch die Pfade für macOS und
//! Windows, und der einzige Ort, der die laufende Plattform kennt, ist
//! [`Plattform::jetzt`].

use std::path::{Path, PathBuf};

/// Name des Native-Messaging-Hosts (Kleinbuchstaben, Ziffern, `_`, `.`).
pub const HOST_NAME: &str = "quiver_browser";

/// Die feste ID der Erweiterung (aus dem `key` im Manifest, ADR 0021 §2).
pub const ERWEITERUNGS_ID: &str = "jjcmogaljhnjddncdnkgdmimkejdffeh";

/// Das Betriebssystem, als Wert.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plattform {
    Linux,
    Mac,
    Windows,
}

impl Plattform {
    /// Die Plattform dieses Prozesses.
    pub fn jetzt() -> Plattform {
        match std::env::consts::OS {
            "macos" => Plattform::Mac,
            "windows" => Plattform::Windows,
            _ => Plattform::Linux,
        }
    }
}

/// Die unterstützten Browser.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Browser {
    Chrome,
    Edge,
    Brave,
    Chromium,
    Vivaldi,
}

/// Was je Browser und Plattform gilt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserOrt {
    /// Ordner der Native-Messaging-Manifeste, relativ zum Basisordner
    /// (Linux: `~/.config`, macOS: `~/Library/Application Support`).
    /// Unter Windows `None`: dort zählt der Registry-Schlüssel.
    pub manifest_ordner: Option<&'static str>,
    /// Registry-Schlüssel unter `HKCU` (nur Windows), ohne den Host-Namen.
    pub registry: Option<&'static str>,
    /// Programme, die den Browser starten – das erste vorhandene gewinnt.
    pub programme: &'static [&'static str],
}

/// Der Name für Meldungen – bei „Automatisch“ einfach „Browser“.
pub fn anzeige_von(wahl: Option<Browser>) -> &'static str {
    wahl.map_or("Browser", Browser::anzeige)
}

impl Browser {
    pub const ALLE: [Browser; 5] = [
        Browser::Chrome,
        Browser::Edge,
        Browser::Brave,
        Browser::Chromium,
        Browser::Vivaldi,
    ];

    pub fn kennung(self) -> &'static str {
        match self {
            Browser::Chrome => "chrome",
            Browser::Edge => "edge",
            Browser::Brave => "brave",
            Browser::Chromium => "chromium",
            Browser::Vivaldi => "vivaldi",
        }
    }

    pub fn anzeige(self) -> &'static str {
        match self {
            Browser::Chrome => "Google Chrome",
            Browser::Edge => "Microsoft Edge",
            Browser::Brave => "Brave",
            Browser::Chromium => "Chromium",
            Browser::Vivaldi => "Vivaldi",
        }
    }

    /// `automatisch` und Unbekanntes ergeben `None`.
    pub fn aus_kennung(kennung: &str) -> Option<Browser> {
        let k = kennung.trim().to_ascii_lowercase();
        Browser::ALLE.into_iter().find(|b| b.kennung() == k)
    }

    /// Die Seite mit den Erweiterungen (jeder Chromium versteht `chrome://`,
    /// aber die eigenen Namen sind vertrauter).
    pub fn erweiterungsseite(self) -> &'static str {
        match self {
            Browser::Edge => "edge://extensions",
            Browser::Brave => "brave://extensions",
            Browser::Vivaldi => "vivaldi://extensions",
            Browser::Chrome | Browser::Chromium => "chrome://extensions",
        }
    }

    /// Die Flatpak-Kennung (nur Linux).
    pub fn flatpak_id(self) -> &'static str {
        match self {
            Browser::Chrome => "com.google.Chrome",
            Browser::Edge => "com.microsoft.Edge",
            Browser::Brave => "com.brave.Browser",
            Browser::Chromium => "org.chromium.Chromium",
            Browser::Vivaldi => "com.vivaldi.Vivaldi",
        }
    }

    /// Wo der Browser in seinem Flatpak die Manifeste liest, relativ zu
    /// `~/.var/app/<flatpak_id>/config`.
    pub fn flatpak_manifest_ordner(self) -> &'static str {
        match self {
            Browser::Chrome => "google-chrome/NativeMessagingHosts",
            Browser::Edge => "microsoft-edge/NativeMessagingHosts",
            Browser::Brave => "BraveSoftware/Brave-Browser/NativeMessagingHosts",
            Browser::Chromium => "chromium/NativeMessagingHosts",
            Browser::Vivaldi => "vivaldi/NativeMessagingHosts",
        }
    }

    /// Die Tabelle: was gilt für diesen Browser auf dieser Plattform.
    pub fn ort(self, plattform: Plattform) -> BrowserOrt {
        use Browser::*;
        use Plattform::*;
        match (plattform, self) {
            (Linux, Chrome) => BrowserOrt {
                manifest_ordner: Some("google-chrome/NativeMessagingHosts"),
                registry: None,
                programme: &["google-chrome-stable", "google-chrome"],
            },
            (Linux, Edge) => BrowserOrt {
                manifest_ordner: Some("microsoft-edge/NativeMessagingHosts"),
                registry: None,
                programme: &["microsoft-edge-stable", "microsoft-edge"],
            },
            (Linux, Brave) => BrowserOrt {
                manifest_ordner: Some("BraveSoftware/Brave-Browser/NativeMessagingHosts"),
                registry: None,
                programme: &["brave-browser", "brave"],
            },
            (Linux, Chromium) => BrowserOrt {
                manifest_ordner: Some("chromium/NativeMessagingHosts"),
                registry: None,
                programme: &["chromium-browser", "chromium"],
            },
            (Linux, Vivaldi) => BrowserOrt {
                manifest_ordner: Some("vivaldi/NativeMessagingHosts"),
                registry: None,
                programme: &["vivaldi-stable", "vivaldi"],
            },
            (Mac, Chrome) => BrowserOrt {
                manifest_ordner: Some("Google/Chrome/NativeMessagingHosts"),
                registry: None,
                programme: &["/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"],
            },
            (Mac, Edge) => BrowserOrt {
                manifest_ordner: Some("Microsoft Edge/NativeMessagingHosts"),
                registry: None,
                programme: &["/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge"],
            },
            (Mac, Brave) => BrowserOrt {
                manifest_ordner: Some("BraveSoftware/Brave-Browser/NativeMessagingHosts"),
                registry: None,
                programme: &["/Applications/Brave Browser.app/Contents/MacOS/Brave Browser"],
            },
            (Mac, Chromium) => BrowserOrt {
                manifest_ordner: Some("Chromium/NativeMessagingHosts"),
                registry: None,
                programme: &["/Applications/Chromium.app/Contents/MacOS/Chromium"],
            },
            (Mac, Vivaldi) => BrowserOrt {
                manifest_ordner: Some("Vivaldi/NativeMessagingHosts"),
                registry: None,
                programme: &["/Applications/Vivaldi.app/Contents/MacOS/Vivaldi"],
            },
            // Windows: der Registry-Schlüssel nennt die Manifest-Datei. Brave
            // und Vivaldi lesen nach eigener Doku ihren Schlüssel und den von
            // Chrome; geschrieben werden darum ihr eigener **und** der von
            // Chrome (siehe `registry_schluessel`).
            (Windows, Chrome) => BrowserOrt {
                manifest_ordner: None,
                registry: Some(r"Software\Google\Chrome\NativeMessagingHosts"),
                programme: &[r"Google\Chrome\Application\chrome.exe"],
            },
            (Windows, Edge) => BrowserOrt {
                manifest_ordner: None,
                registry: Some(r"Software\Microsoft\Edge\NativeMessagingHosts"),
                programme: &[r"Microsoft\Edge\Application\msedge.exe"],
            },
            (Windows, Brave) => BrowserOrt {
                manifest_ordner: None,
                registry: Some(r"Software\BraveSoftware\Brave-Browser\NativeMessagingHosts"),
                programme: &[r"BraveSoftware\Brave-Browser\Application\brave.exe"],
            },
            (Windows, Chromium) => BrowserOrt {
                manifest_ordner: None,
                registry: Some(r"Software\Chromium\NativeMessagingHosts"),
                programme: &[r"Chromium\Application\chrome.exe"],
            },
            (Windows, Vivaldi) => BrowserOrt {
                manifest_ordner: None,
                registry: Some(r"Software\Vivaldi\NativeMessagingHosts"),
                programme: &[r"Vivaldi\Application\vivaldi.exe"],
            },
        }
    }

    /// Alle Registry-Schlüssel, die unter Windows für diesen Browser zu
    /// schreiben sind (eigener + Chrome als Rückfall für Brave und Vivaldi).
    pub fn registry_schluessel(self) -> Vec<String> {
        let eigen = self
            .ort(Plattform::Windows)
            .registry
            .map(|r| format!(r"HKCU\{r}\{HOST_NAME}"));
        let chrome = format!(
            r"HKCU\{}\{HOST_NAME}",
            Browser::Chrome
                .ort(Plattform::Windows)
                .registry
                .unwrap_or_default()
        );
        let mut liste: Vec<String> = eigen.into_iter().collect();
        if matches!(self, Browser::Brave | Browser::Vivaldi) {
            liste.push(chrome);
        }
        liste
    }
}

/// Die Basisordner des Users, von außen gegeben (Tests) oder aus der Umgebung.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Basis {
    pub zuhause: PathBuf,
    /// Windows: `%LOCALAPPDATA%`, sonst ungenutzt.
    pub lokal: Option<PathBuf>,
    /// Linux: `$XDG_RUNTIME_DIR`, sonst ungenutzt.
    pub laufzeit: Option<PathBuf>,
    /// Linux: `$XDG_CONFIG_HOME`, sonst ungenutzt.
    pub konfig: Option<PathBuf>,
    /// Windows: `%ProgramFiles%`, `%ProgramFiles(x86)%`, `%ProgramW6432%` –
    /// dort (und unter `lokal`) liegen die Browser. Sonst leer.
    pub programme: Vec<PathBuf>,
}

impl Basis {
    pub fn aus_umgebung() -> anyhow::Result<Basis> {
        let var = |n: &str| {
            std::env::var_os(n)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        };
        let zuhause = var("HOME")
            .or_else(|| var("USERPROFILE"))
            .ok_or_else(|| anyhow::anyhow!("Kein Benutzerordner (HOME/USERPROFILE) gesetzt."))?;
        Ok(Basis {
            zuhause,
            lokal: var("LOCALAPPDATA"),
            laufzeit: var("XDG_RUNTIME_DIR"),
            konfig: var("XDG_CONFIG_HOME"),
            programme: ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"]
                .iter()
                .filter_map(|n| var(n))
                .collect(),
        })
    }

    /// Wo die Konfiguration der Browser liegt.
    fn browser_basis(&self, plattform: Plattform) -> PathBuf {
        match plattform {
            Plattform::Linux => self
                .konfig
                .clone()
                .unwrap_or_else(|| self.zuhause.join(".config")),
            Plattform::Mac => self.zuhause.join("Library/Application Support"),
            Plattform::Windows => self
                .lokal
                .clone()
                .unwrap_or_else(|| self.zuhause.join(r"AppData\Local")),
        }
    }

    /// Der Ordner, in dem das Manifest für diesen Browser liegt.
    ///
    /// Linux/macOS: der Ordner, den der Browser liest. Windows: ein eigener
    /// Ordner unter `%LOCALAPPDATA%\quiver-browser\`, auf den der
    /// Registry-Schlüssel zeigt.
    pub fn manifest_ordner(&self, browser: Browser, plattform: Plattform) -> PathBuf {
        match browser.ort(plattform).manifest_ordner {
            Some(relativ) => self.browser_basis(plattform).join(relativ),
            None => self
                .eigener_ordner(plattform)
                .join("hosts")
                .join(browser.kennung()),
        }
    }

    /// Wie [`Basis::manifest_ordner`], aber im Ordner des Flatpaks.
    pub fn flatpak_manifest_ordner(&self, browser: Browser) -> PathBuf {
        self.zuhause
            .join(".var/app")
            .join(browser.flatpak_id())
            .join("config")
            .join(browser.flatpak_manifest_ordner())
    }

    /// Der eigene Ordner von quiver-browser außerhalb von quiver: Erweiterung,
    /// Startskript, Treffpunkt. Bleibt über Updates gleich, damit „Neu laden“
    /// im Browser genügt.
    pub fn eigener_ordner(&self, plattform: Plattform) -> PathBuf {
        match plattform {
            Plattform::Linux => self.zuhause.join(".local/share/quiver-browser"),
            Plattform::Mac => self
                .zuhause
                .join("Library/Application Support/quiver-browser"),
            Plattform::Windows => self
                .lokal
                .clone()
                .unwrap_or_else(|| self.zuhause.join(r"AppData\Local"))
                .join("quiver-browser"),
        }
    }

    /// Der Ordner der entpackten Erweiterung (den der User im Browser lädt).
    pub fn erweiterung(&self, plattform: Plattform) -> PathBuf {
        self.eigener_ordner(plattform).join("erweiterung")
    }

    /// Der Treffpunkt von Native Host und MCP-Prozess.
    pub fn treffpunkt(&self, plattform: Plattform, benutzer: &str) -> Treffpunkt {
        match plattform {
            Plattform::Windows => Treffpunkt {
                socket: Socket::Pipe(format!("quiver-browser-{}", pipe_teil(benutzer))),
                info: self.eigener_ordner(plattform).join("bruecke.json"),
            },
            Plattform::Linux => {
                // Laufzeitordner, wenn es einen gibt (tmpfs, nur für den User);
                // sonst der eigene Ordner.
                let ordner = self
                    .laufzeit
                    .as_ref()
                    .map(|l| l.join("quiver-browser"))
                    .unwrap_or_else(|| self.eigener_ordner(plattform).join("lauf"));
                Treffpunkt {
                    socket: Socket::Datei(ordner.join("bruecke.sock")),
                    info: ordner.join("bruecke.json"),
                }
            }
            Plattform::Mac => {
                // Unix-Sockets dürfen unter macOS höchstens 104 Byte lang sein;
                // `~/Library/Caches/quiver-browser/b.sock` passt.
                let ordner = self.zuhause.join("Library/Caches/quiver-browser");
                Treffpunkt {
                    socket: Socket::Datei(ordner.join("b.sock")),
                    info: ordner.join("bruecke.json"),
                }
            }
        }
    }
}

/// Nur Zeichen, die in einem Pipe-Namen sicher sind.
fn pipe_teil(benutzer: &str) -> String {
    let teil: String = benutzer
        .chars()
        .map(|z| {
            if z.is_ascii_alphanumeric() {
                z.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    if teil.is_empty() {
        "user".into()
    } else {
        teil
    }
}

/// Wie sich Host und MCP-Prozess finden.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Socket {
    /// Unix-Socket als Datei (Linux, macOS).
    Datei(PathBuf),
    /// Named Pipe (Windows), Name ohne `\\.\pipe\`.
    Pipe(String),
}

/// Socket und die Datei mit Version und Token daneben.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Treffpunkt {
    pub socket: Socket,
    pub info: PathBuf,
}

/// Umgebungsvariable, die den Treffpunkt-Ordner überschreibt (nur Tests).
pub const TREFFPUNKT_TEST: &str = "QUIVER_BROWSER_MEETING_DIR";

impl Treffpunkt {
    /// Der Treffpunkt dieses Users auf dieser Plattform.
    pub fn aus_umgebung() -> anyhow::Result<Treffpunkt> {
        if let Some(ordner) = std::env::var_os(TREFFPUNKT_TEST).filter(|v| !v.is_empty()) {
            return Ok(Treffpunkt::im_ordner(Path::new(&ordner)));
        }
        let benutzer = std::env::var("USERNAME")
            .or_else(|_| std::env::var("USER"))
            .unwrap_or_default();
        Ok(Basis::aus_umgebung()?.treffpunkt(Plattform::jetzt(), &benutzer))
    }

    /// Ein Treffpunkt in einem gegebenen Ordner (Tests). Unter Windows eine
    /// Pipe mit einem Namen aus dem Ordner, sonst ein Socket darin.
    pub fn im_ordner(ordner: &Path) -> Treffpunkt {
        let socket = match Plattform::jetzt() {
            Plattform::Windows => {
                use sha2::Digest;
                let summe = sha2::Sha256::digest(ordner.to_string_lossy().as_bytes());
                let kurz: String = summe.iter().take(6).map(|b| format!("{b:02x}")).collect();
                Socket::Pipe(format!("quiver-browser-test-{kurz}"))
            }
            _ => Socket::Datei(ordner.join("b.sock")),
        };
        Treffpunkt {
            socket,
            info: ordner.join("bruecke.json"),
        }
    }

    /// Der Ordner, der angelegt werden muss (0700).
    pub fn ordner(&self) -> Option<&Path> {
        self.info.parent()
    }
}

/// Das Native-Messaging-Manifest (JSON).
pub fn host_manifest(programm: &Path) -> serde_json::Value {
    serde_json::json!({
        "name": HOST_NAME,
        "description": "quiver – Brücke zwischen Browser-Erweiterung und quiver-browser",
        "path": programm.to_string_lossy(),
        "type": "stdio",
        "allowed_origins": [format!("chrome-extension://{ERWEITERUNGS_ID}/")],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn basis() -> Basis {
        Basis {
            zuhause: PathBuf::from("/home/kim"),
            lokal: Some(PathBuf::from(r"C:\Users\kim\AppData\Local")),
            laufzeit: Some(PathBuf::from("/run/user/1000")),
            konfig: None,
            programme: Vec::new(),
        }
    }

    #[test]
    fn jede_kombination_ist_beschrieben() {
        for plattform in [Plattform::Linux, Plattform::Mac, Plattform::Windows] {
            for browser in Browser::ALLE {
                let ort = browser.ort(plattform);
                assert!(!ort.programme.is_empty(), "{browser:?} {plattform:?}");
                match plattform {
                    Plattform::Windows => assert!(ort.registry.is_some()),
                    _ => assert!(ort.manifest_ordner.is_some()),
                }
            }
        }
    }

    #[test]
    fn manifest_ordner_je_plattform() {
        let b = basis();
        assert_eq!(
            b.manifest_ordner(Browser::Chrome, Plattform::Linux),
            PathBuf::from("/home/kim/.config/google-chrome/NativeMessagingHosts")
        );
        assert_eq!(
            b.manifest_ordner(Browser::Edge, Plattform::Mac),
            PathBuf::from(
                "/home/kim/Library/Application Support/Microsoft Edge/NativeMessagingHosts"
            )
        );
        let windows = b.manifest_ordner(Browser::Brave, Plattform::Windows);
        assert!(windows.ends_with("brave"), "{windows:?}");
        assert_eq!(
            b.flatpak_manifest_ordner(Browser::Chrome),
            PathBuf::from(
                "/home/kim/.var/app/com.google.Chrome/config/google-chrome/NativeMessagingHosts"
            )
        );
    }

    #[test]
    fn brave_und_vivaldi_bekommen_unter_windows_auch_den_chrome_schluessel() {
        assert_eq!(
            Browser::Edge.registry_schluessel(),
            vec![r"HKCU\Software\Microsoft\Edge\NativeMessagingHosts\quiver_browser"]
        );
        let brave = Browser::Brave.registry_schluessel();
        assert_eq!(brave.len(), 2);
        assert!(brave[1].contains(r"Google\Chrome"));
    }

    #[test]
    fn treffpunkt_je_plattform() {
        let b = basis();
        assert_eq!(
            b.treffpunkt(Plattform::Linux, "kim").socket,
            Socket::Datei("/run/user/1000/quiver-browser/bruecke.sock".into())
        );
        let mac = b.treffpunkt(Plattform::Mac, "kim");
        match &mac.socket {
            Socket::Datei(pfad) => assert!(pfad.to_string_lossy().len() < 104),
            andere => panic!("{andere:?}"),
        }
        assert_eq!(
            b.treffpunkt(Plattform::Windows, "Kim Berger").socket,
            Socket::Pipe("quiver-browser-kim_berger".into())
        );
        let ohne_laufzeit = Basis {
            laufzeit: None,
            ..basis()
        };
        assert_eq!(
            ohne_laufzeit.treffpunkt(Plattform::Linux, "kim").info,
            PathBuf::from("/home/kim/.local/share/quiver-browser/lauf/bruecke.json")
        );
    }

    #[test]
    fn das_manifest_nennt_genau_unsere_erweiterung() {
        let m = host_manifest(Path::new("/opt/q/quiver-browser"));
        assert_eq!(m["name"], HOST_NAME);
        assert_eq!(m["type"], "stdio");
        assert_eq!(
            m["allowed_origins"],
            serde_json::json!([format!("chrome-extension://{ERWEITERUNGS_ID}/")])
        );
    }

    /// Die ID im Code passt zum Schlüssel im Manifest der Erweiterung.
    #[test]
    fn die_id_passt_zum_schluessel() {
        use sha2::Digest;
        let manifest: serde_json::Value =
            serde_json::from_str(include_str!("../erweiterung/manifest.json")).expect("JSON");
        let key = manifest["key"].as_str().expect("key");
        use base64::Engine as _;
        let der = base64::engine::general_purpose::STANDARD
            .decode(key)
            .expect("base64");
        let summe = sha2::Sha256::digest(&der);
        let id: String = summe
            .iter()
            .take(16)
            .flat_map(|b| [b >> 4, b & 0x0f])
            .map(|n| (b'a' + n) as char)
            .collect();
        assert_eq!(id, ERWEITERUNGS_ID);
    }

    #[test]
    fn browser_aus_kennung() {
        assert_eq!(Browser::aus_kennung(" Edge "), Some(Browser::Edge));
        assert_eq!(Browser::aus_kennung("firefox"), None);
    }
}
