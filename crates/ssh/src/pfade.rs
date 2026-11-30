// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Wo quiver-ssh seine Dateien ablegt.
//!
//! Mit dem Vertrag „Schlüssel vom Client“ liegt alles unter
//! `<QUIVER_TOOL_DATA>/ssh/`; die privaten Schlüssel sind dann mit dem
//! Schlüssel des Clients verschlüsselt (`*.enc`), `known_hosts` und `.pub`
//! bleiben offen.
//!
//! Ohne Vertrag (Tool allein gestartet) bleibt es beim bisherigen Ort
//! `<daten>/quiver-tools/ssh/`; `<daten>` ist [`DATEN`] (`QUIVER_SSH_DATA`,
//! Tests setzen das auf einen temp-Ordner) oder `dirs::data_dir()`.
//!
//! ```text
//! <daten>/ssh/keys/web-01_ed25519.enc         (+ .pub)   0600   (mit Vertrag)
//! <daten>/ssh/known_hosts                                0600
//! <daten>/quiver-tools/ssh/…                             wie bisher (ohne Vertrag)
//! ```

use std::path::{Path, PathBuf};

#[cfg(not(test))]
use quiver_tools_kern::schluessel::Vertrag;

use crate::verschluesselt::Schutz;

/// Umgebungsvariable für `<daten>` (Tests, Sonderfälle).
pub const DATEN: &str = "QUIVER_SSH_DATA";

/// Der bisherige Name derselben Variablen; ein älterer Aufruf setzt ihn noch.
pub const DATEN_ALT: &str = "QUIVER_SSH_DATEN";

/// Ordner für Schlüssel innerhalb von `<daten>/quiver-tools/ssh`.
const SCHLUESSEL: &str = "keys";
/// Der bisherige Name desselben Ordners (bis 0.4.0).
const SCHLUESSEL_ALT: &str = "schluessel";

/// Was an den Pfaden fehlt.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PfadFehler {
    #[error(
        "Der Datenordner ist nicht bekannt – bitte QUIVER_SSH_DATA setzen oder ein Home-Verzeichnis anlegen."
    )]
    KeinDatenordner,
    #[error("{0} lässt sich nicht anlegen: {1}")]
    Anlegen(PathBuf, String),
    #[error("{0} lässt sich nicht schreiben: {1}")]
    Schreiben(PathBuf, String),
    #[error("{0} lässt sich nicht umbenennen: {1}")]
    Umbenennen(PathBuf, String),
}

/// Die Dateien eines Werkzeugs: der eigene Datenordner und das Home.
#[derive(Debug, Clone)]
pub struct Pfade {
    /// `<daten>/quiver-tools/ssh`; `None` heißt: kein Datenordner bekannt.
    basis: Option<PathBuf>,
    /// Das Home-Verzeichnis für `~/.ssh/known_hosts`; `None` heißt: unbekannt.
    heim: Option<PathBuf>,
    /// Wie die privaten Schlüssel liegen (offen oder verschlüsselt).
    schutz: Schutz,
}

impl Pfade {
    /// Die Pfade aus der echten Umgebung (so startet quiver das Tool).
    ///
    /// Unter `cfg(test)` liegen sie in einem temporären Ordner je Prozess und
    /// ohne Home: kein Unit-Test kommt so an die echten Schlüssel oder an
    /// `~/.ssh/known_hosts` des Users (Aufgabe 11).
    #[cfg(not(test))]
    pub fn aus_umgebung() -> Pfade {
        match quiver_tools_kern::schluessel::auftrag() {
            Vertrag::Gesetzt { schluessel, daten } => {
                let neu = Pfade {
                    basis: Some(daten.join("ssh")),
                    heim: heim(),
                    schutz: Schutz::Verschluesselt(schluessel),
                };
                if let Some(alt) = bisheriger_ort() {
                    match neu.umzug_aus(&alt) {
                        Ok(true) => tracing::info!(
                            "Die SSH-Schlüssel aus {} wurden übernommen; der alte Ort ist leer.",
                            alt.display()
                        ),
                        Ok(false) => {}
                        Err(fehler) => eprintln!(
                            "Warnung: Die SSH-Schlüssel aus {} ließen sich nicht übernehmen: \
                             {fehler} Der alte Ort bleibt unangetastet.",
                            alt.display()
                        ),
                    }
                }
                // Eine Installation aus 0.4.0 hat den Ordner schon im
                // Datenordner des Clients, aber noch unter dem deutschen Namen.
                neu.namens_umzug();
                neu
            }
            Vertrag::Ungueltig { grund, .. } => {
                let pfade = Pfade {
                    basis: bisheriger_ort(),
                    heim: heim(),
                    schutz: Schutz::Unlesbar(grund.start_text()),
                };
                pfade.namens_umzug();
                pfade
            }
            Vertrag::NichtGesetzt => {
                let pfade = Pfade {
                    basis: bisheriger_ort(),
                    heim: heim(),
                    schutz: Schutz::Offen,
                };
                pfade.namens_umzug();
                pfade
            }
        }
    }

    /// Im Test: ein temporärer Ordner je Prozess, kein Home, offene Schlüssel.
    #[cfg(test)]
    pub fn aus_umgebung() -> Pfade {
        Pfade {
            basis: Some(
                std::env::temp_dir()
                    .join(format!("quiver-ssh-test-{}", std::process::id()))
                    .join("quiver-tools")
                    .join("ssh"),
            ),
            heim: None,
            schutz: Schutz::Offen,
        }
    }

    /// Feste Pfade (Tests). `basis` ist bereits `<daten>/quiver-tools/ssh`.
    pub fn neu(basis: impl Into<PathBuf>, heim: Option<PathBuf>) -> Pfade {
        Pfade {
            basis: Some(basis.into()),
            heim,
            schutz: Schutz::Offen,
        }
    }

    /// Feste Pfade mit einem bestimmten Schutz der privaten Schlüssel.
    pub fn mit_schutz(basis: impl Into<PathBuf>, heim: Option<PathBuf>, schutz: Schutz) -> Pfade {
        Pfade {
            basis: Some(basis.into()),
            heim,
            schutz,
        }
    }

    /// Wie die privaten Schlüssel liegen (offen, verschlüsselt, unlesbar).
    pub fn schutz(&self) -> &Schutz {
        &self.schutz
    }

    /// `<daten>/quiver-tools/ssh`.
    pub fn basis(&self) -> Result<&Path, PfadFehler> {
        self.basis.as_deref().ok_or(PfadFehler::KeinDatenordner)
    }

    /// Der Ordner der Schlüssel: `keys/`, wenn dort ein privater Schlüssel
    /// liegt, sonst `schluessel/`, wenn dort einer liegt. Eine leere neue
    /// Mappe (etwa nach einem gescheiterten Umzug) zählt nicht.
    pub fn schluesselordner(&self) -> Result<PathBuf, PfadFehler> {
        let basis = self.basis()?;
        Ok(quiver_tools_kern::umzug::ordner_mit(
            &basis.join(SCHLUESSEL_ALT),
            &basis.join(SCHLUESSEL),
            hat_privaten_schluessel,
        ))
    }

    /// Der private Schlüssel einer Verbindung: `<name>_ed25519` – mit dem
    /// Vertrag „Schlüssel vom Client“ als `<name>_ed25519.enc`.
    pub fn schluessel(&self, name: &str) -> Result<PathBuf, PfadFehler> {
        Ok(self
            .schluesselordner()?
            .join(format!("{name}_ed25519{}", self.schutz.endung())))
    }

    /// Der vorläufige Schlüssel, solange er noch nicht geprüft ist.
    ///
    /// Er liegt neben dem endgültigen, damit das Übernehmen ein Umbenennen ist
    /// (und damit unteilbar) statt eines Kopierens.
    pub fn vorlaeufig(&self, name: &str) -> Result<PathBuf, PfadFehler> {
        Ok(self
            .schluesselordner()?
            .join(format!("{name}_ed25519.neu{}", self.schutz.endung())))
    }

    /// Die eigene `known_hosts`.
    pub fn bekannte_hosts(&self) -> Result<PathBuf, PfadFehler> {
        Ok(self.basis()?.join("known_hosts"))
    }

    /// Alle Dateien, aus denen Host-Schlüssel gelesen werden: die eigene und
    /// `~/.ssh/known_hosts` (falls ein Home bekannt ist).
    pub fn bekannte_dateien(&self) -> Result<Vec<PathBuf>, PfadFehler> {
        let mut dateien = vec![self.bekannte_hosts()?];
        if let Some(heim) = self.heim.as_ref() {
            dateien.push(heim.join(".ssh").join("known_hosts"));
        }
        Ok(dateien)
    }

    /// Den Ordner der Schlüssel von `schluessel` auf `keys` umbenennen
    /// (beim Start).
    ///
    /// Liegt schon etwas unter dem neuen Namen, wird nichts verschoben, nur
    /// gewarnt; [`Pfade::schluesselordner`] entscheidet bei jedem Zugriff, was
    /// brauchbar ist. Ein Fehler hält den Start nicht auf – dann wird mit dem
    /// alten Ordner weitergearbeitet, und der nächste Start versucht es erneut.
    pub fn namens_umzug(&self) {
        let Ok(basis) = self.basis() else {
            return;
        };
        match quiver_tools_kern::umzug::ordner_umbenennen(
            &basis.join(SCHLUESSEL_ALT),
            &basis.join(SCHLUESSEL),
        ) {
            Ok(quiver_tools_kern::umzug::Umzug::Nichts) => {}
            Ok(quiver_tools_kern::umzug::Umzug::Umbenannt) => {
                tracing::info!("{} heißt jetzt {}", SCHLUESSEL_ALT, SCHLUESSEL);
            }
            Ok(quiver_tools_kern::umzug::Umzug::Beide) => tracing::info!(
                "{} und {} liegen beide vor; es bleibt bei dem, was der Auflöser liefert.",
                SCHLUESSEL_ALT,
                SCHLUESSEL
            ),
            Err(fehler) => {
                tracing::warn!("Der Schlüsselordner ließ sich nicht umbenennen: {fehler}")
            }
        }
    }

    /// Legt den aktuellen Schlüsselordner mit Rechten 0700 an.
    pub fn anlegen(&self) -> Result<(), PfadFehler> {
        let ordner = self.schluesselordner()?;
        ordner_anlegen(&ordner)
    }

    /// Einmaliger Umzug aus dem bisherigen Ort (Klartext-Schlüssel).
    ///
    /// Liegt am bisherigen Ort etwas und hier noch nichts, werden die privaten
    /// Schlüssel verschlüsselt, die öffentlichen Teile und `known_hosts`
    /// übernommen, alles zurückgelesen, verglichen – und **erst dann** der alte
    /// Ort geleert. Schlägt etwas fehl, bleibt der alte Ort unangetastet.
    pub fn umzug_aus(&self, alt: &Path) -> Result<bool, String> {
        let neu_basis = self.basis().map_err(|fehler| fehler.to_string())?;
        if neu_basis == alt {
            return Ok(false);
        }
        // Am alten Ort kann der Ordner noch deutsch heißen.
        let alt_schluessel = if alt.join(SCHLUESSEL).exists() {
            alt.join(SCHLUESSEL)
        } else {
            alt.join(SCHLUESSEL_ALT)
        };
        let alt_hosts = alt.join("known_hosts");
        if !alt_schluessel.exists() && !alt_hosts.exists() {
            return Ok(false);
        }
        // Am neuen Ort liegt schon etwas: nichts überschreiben.
        let neu_schluessel = self
            .schluesselordner()
            .map_err(|fehler| fehler.to_string())?;
        if neu_schluessel
            .read_dir()
            .map(|eintraege| eintraege.flatten().next().is_some())
            .unwrap_or(false)
            || neu_basis.join("known_hosts").exists()
        {
            return Ok(false);
        }

        let mut abgelegt: Vec<PathBuf> = Vec::new();
        let mut werte: Vec<(PathBuf, String)> = Vec::new();

        let ergebnis = (|| -> Result<(), String> {
            if let Ok(eintraege) = alt_schluessel.read_dir() {
                let mut eintraege: Vec<_> =
                    eintraege.flatten().map(|eintrag| eintrag.path()).collect();
                eintraege.sort();
                for von in eintraege {
                    let Some(name) = von.file_name().and_then(|name| name.to_str()) else {
                        return Err(format!("{} hat keinen lesbaren Namen", von.display()));
                    };
                    if von.is_dir() {
                        return Err(format!("{} ist ein Ordner", von.display()));
                    }
                    let (nach_name, verpacken) = if name.ends_with(".pub") {
                        (name.to_string(), false)
                    } else {
                        (format!("{name}{}", self.schutz.endung()), true)
                    };
                    kopieren(
                        self.schutz(),
                        &von,
                        &neu_schluessel.join(nach_name),
                        verpacken,
                        &mut abgelegt,
                        &mut werte,
                    )?;
                }
            }
            if alt_hosts.exists() {
                kopieren(
                    self.schutz(),
                    &alt_hosts,
                    &neu_basis.join("known_hosts"),
                    false,
                    &mut abgelegt,
                    &mut werte,
                )?;
            }
            // Zurücklesen und vergleichen, erst dann den alten Ort leeren.
            for (pfad, original) in &werte {
                let roh = std::fs::read_to_string(pfad)
                    .map_err(|fehler| format!("{} ist nicht lesbar: {fehler}", pfad.display()))?;
                let klar = self
                    .schutz
                    .auspacken(&roh)
                    .map_err(|fehler| format!("{}: {fehler}", pfad.display()))?;
                if &klar != original {
                    return Err(format!(
                        "{} enthält nach dem Schreiben nicht denselben Schlüssel",
                        pfad.display()
                    ));
                }
            }
            Ok(())
        })();

        match ergebnis {
            Ok(()) => {
                let _ = std::fs::remove_file(alt.join("known_hosts"));
                if let Ok(eintraege) = alt_schluessel.read_dir() {
                    for eintrag in eintraege.flatten() {
                        let _ = std::fs::remove_file(eintrag.path());
                    }
                }
                let _ = std::fs::remove_dir(&alt_schluessel);
                let _ = std::fs::remove_dir(alt);
                Ok(true)
            }
            Err(fehler) => {
                // Nichts Halbes am neuen Ort zurücklassen: der nächste Start
                // versucht es noch einmal, der alte Ort bleibt unangetastet.
                for pfad in abgelegt {
                    let _ = std::fs::remove_file(pfad);
                }
                Err(fehler)
            }
        }
    }
}

/// Liegt im Ordner mindestens ein privater Schlüssel? Mit Vertrag ist das
/// eine `*.enc`; ohne Vertrag eine offene Datei, die nicht `.pub` ist. Eine
/// leere Mappe oder eine Mappe voller `.pub` zählt nicht.
fn hat_privaten_schluessel(ordner: &Path) -> bool {
    let Ok(eintraege) = std::fs::read_dir(ordner) else {
        return false;
    };
    eintraege.flatten().any(|eintrag| {
        let name = eintrag.file_name();
        let name = name.to_string_lossy();
        eintrag.path().is_file() && !name.starts_with('.') && !name.ends_with(".pub")
    })
}

/// Eine Datei übernehmen: Klartext kopieren oder (private Schlüssel)
/// verschlüsseln. Merkt sich, was geschrieben wurde und was wieder
/// herauszulesen sein muss.
fn kopieren(
    schutz: &Schutz,
    von: &Path,
    nach: &Path,
    verpacken: bool,
    abgelegt: &mut Vec<PathBuf>,
    werte: &mut Vec<(PathBuf, String)>,
) -> Result<(), String> {
    let text = std::fs::read_to_string(von)
        .map_err(|fehler| format!("{} ist nicht lesbar: {fehler}", von.display()))?;
    let inhalt = if verpacken {
        let inhalt = schutz
            .verpacken(&text)
            .map_err(|fehler| format!("{}: {fehler}", von.display()))?;
        werte.push((nach.to_path_buf(), text));
        inhalt
    } else {
        text
    };
    datei_schreiben(nach, &inhalt).map_err(|fehler| fehler.to_string())?;
    abgelegt.push(nach.to_path_buf());
    Ok(())
}

/// Der bisherige Ort: `<QUIVER_SSH_DATA>/quiver-tools/ssh` oder
/// `<daten>/quiver-tools/ssh`.
#[cfg(not(test))]
fn bisheriger_ort() -> Option<PathBuf> {
    match quiver_tools_kern::umgebung::env_with_legacy(DATEN, DATEN_ALT) {
        Some(wert) => Some(PathBuf::from(wert).join("quiver-tools").join("ssh")),
        None => dirs::data_dir().map(|ordner| ordner.join("quiver-tools").join("ssh")),
    }
}

/// `$HOME` (bzw. `%USERPROFILE%`), ohne Plattformwechsel im Code.
pub fn heim() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .filter(|wert| !wert.is_empty())
        .map(PathBuf::from)
}

/// `<pfad>.pub` – eine Endung `.enc` fällt weg:
/// `web-01_ed25519.enc` → `web-01_ed25519.pub`.
pub fn oeffentlich(privat: &Path) -> PathBuf {
    let mut name = privat.as_os_str().to_os_string();
    if let Some(ohne) = name.to_str().and_then(|text| text.strip_suffix(".enc")) {
        name = ohne.into();
    }
    name.push(".pub");
    PathBuf::from(name)
}

/// Einen Ordner anlegen (samt Eltern) und auf 0700 setzen.
pub fn ordner_anlegen(ordner: &Path) -> Result<(), PfadFehler> {
    std::fs::create_dir_all(ordner)
        .map_err(|fehler| PfadFehler::Anlegen(ordner.to_path_buf(), fehler.to_string()))?;
    nur_ich_ordner(ordner)
        .map_err(|fehler| PfadFehler::Anlegen(ordner.to_path_buf(), fehler.to_string()))
}

/// Eine Datei schreiben und auf 0600 setzen.
pub fn datei_schreiben(datei: &Path, inhalt: &str) -> Result<(), PfadFehler> {
    if let Some(eltern) = datei.parent() {
        ordner_anlegen(eltern)?;
    }
    std::fs::write(datei, inhalt)
        .map_err(|fehler| PfadFehler::Schreiben(datei.to_path_buf(), fehler.to_string()))?;
    nur_ich(datei).map_err(|fehler| PfadFehler::Schreiben(datei.to_path_buf(), fehler.to_string()))
}

/// Eine vorhandene Datei auf 0600 setzen (z. B. eine `known_hosts`, die eine
/// Bibliothek angelegt hat).
pub fn enge_rechte(datei: &Path) -> std::io::Result<()> {
    nur_ich(datei)
}

/// Eine Datei entsteht mit 0600 – unter Windows mit einer DACL, die nur den
/// Benutzer nennt (siehe `quiver_tools_kern::rechte`).
fn nur_ich(datei: &Path) -> std::io::Result<()> {
    quiver_tools_kern::rechte::setzen(datei, 0o600)
}

fn nur_ich_ordner(ordner: &Path) -> std::io::Result<()> {
    quiver_tools_kern::rechte::setzen(ordner, 0o700)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schluessel_und_vorlaeufig_liegen_nebeneinander() {
        let pfade = Pfade::neu("/daten/quiver-tools/ssh", None);
        assert_eq!(
            pfade.schluessel("web-01").unwrap(),
            PathBuf::from("/daten/quiver-tools/ssh/keys/web-01_ed25519")
        );
        assert_eq!(
            pfade.vorlaeufig("web-01").unwrap(),
            PathBuf::from("/daten/quiver-tools/ssh/keys/web-01_ed25519.neu")
        );
        assert_eq!(
            oeffentlich(&pfade.vorlaeufig("web-01").unwrap()),
            PathBuf::from("/daten/quiver-tools/ssh/keys/web-01_ed25519.neu.pub")
        );
        assert_eq!(
            pfade.bekannte_hosts().unwrap(),
            PathBuf::from("/daten/quiver-tools/ssh/known_hosts")
        );
    }

    /// Mit dem Vertrag heißen private Schlüssel `.enc`; der öffentliche Teil
    /// bleibt `…_ed25519.pub` (die Endung fällt weg).
    #[test]
    fn mit_vertrag_heissen_die_privaten_schluessel_enc() {
        let schutz = Schutz::Verschluesselt(
            quiver_tools_kern::schluessel::Schluessel::aus_hex(&"11".repeat(32)).unwrap(),
        );
        let pfade = Pfade::mit_schutz("/daten/ssh", None, schutz);
        assert_eq!(
            pfade.schluessel("web-01").unwrap(),
            PathBuf::from("/daten/ssh/keys/web-01_ed25519.enc")
        );
        assert_eq!(
            pfade.vorlaeufig("web-01").unwrap(),
            PathBuf::from("/daten/ssh/keys/web-01_ed25519.neu.enc")
        );
        assert_eq!(
            oeffentlich(&pfade.schluessel("web-01").unwrap()),
            PathBuf::from("/daten/ssh/keys/web-01_ed25519.pub")
        );
        assert_eq!(
            oeffentlich(&pfade.vorlaeufig("web-01").unwrap()),
            PathBuf::from("/daten/ssh/keys/web-01_ed25519.neu.pub")
        );
    }

    #[test]
    fn bekannte_dateien_enthalten_das_home() {
        let pfade = Pfade::neu("/daten/quiver-tools/ssh", Some(PathBuf::from("/home/test")));
        let dateien = pfade.bekannte_dateien().unwrap();
        assert_eq!(dateien.len(), 2);
        assert_eq!(
            dateien[0],
            PathBuf::from("/daten/quiver-tools/ssh/known_hosts")
        );
        assert_eq!(dateien[1], PathBuf::from("/home/test/.ssh/known_hosts"));

        let ohne_heim = Pfade::neu("/daten/quiver-tools/ssh", None);
        assert_eq!(ohne_heim.bekannte_dateien().unwrap().len(), 1);
    }

    #[test]
    fn ohne_datenordner_ist_alles_ein_fehler_und_kein_panik() {
        let pfade = Pfade {
            basis: None,
            heim: None,
            schutz: Schutz::Offen,
        };
        assert_eq!(
            pfade.schluessel("a").unwrap_err(),
            PfadFehler::KeinDatenordner
        );
        assert_eq!(
            pfade.bekannte_hosts().unwrap_err(),
            PfadFehler::KeinDatenordner
        );
    }

    #[test]
    fn dateien_und_ordner_bekommen_enge_rechte() {
        let temp = tempfile::tempdir().unwrap();
        let pfade = Pfade::neu(temp.path().join("quiver-tools/ssh"), None);
        pfade.anlegen().unwrap();
        let datei = pfade.schluessel("web-01").unwrap();
        datei_schreiben(&datei, "geheim").unwrap();
        assert_eq!(std::fs::read_to_string(&datei).unwrap(), "geheim");

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let rechte = std::fs::metadata(&datei).unwrap().permissions().mode() & 0o777;
            assert_eq!(rechte, 0o600);
            let ordner = datei.parent().unwrap();
            let rechte = std::fs::metadata(ordner).unwrap().permissions().mode() & 0o777;
            assert_eq!(rechte, 0o700);
        }
    }

    fn verschluesselt() -> Schutz {
        Schutz::Verschluesselt(
            quiver_tools_kern::schluessel::Schluessel::aus_hex(&"ab".repeat(32)).unwrap(),
        )
    }

    /// Einmaliger Umzug: alte Klartext-Schlüssel werden verschlüsselt
    /// übernommen, `known_hosts` und `.pub` bleiben offen, erst danach ist der
    /// alte Ort leer.
    #[test]
    fn umzug_verschluesselt_alte_schluessel_und_uebernimmt_known_hosts() {
        let temp = tempfile::tempdir().unwrap();
        let alt = temp.path().join("alt/quiver-tools/ssh");
        std::fs::create_dir_all(alt.join("schluessel")).unwrap();
        let altes = crate::schluessel::erzeugen(
            &alt.join("schluessel/web-01_ed25519"),
            "quiver-ssh web-01",
            &Schutz::Offen,
        )
        .unwrap();
        let altes_oeffentlich = std::fs::read_to_string(&altes.oeffentlich).unwrap();
        std::fs::write(
            alt.join("known_hosts"),
            "[example.test]:22 ssh-ed25519 AAAA\n",
        )
        .unwrap();

        let neu = Pfade::mit_schutz(temp.path().join("neu/ssh"), None, verschluesselt());
        assert!(neu.umzug_aus(&alt).unwrap(), "der Umzug hat stattgefunden");

        let datei = neu.schluessel("web-01").unwrap();
        assert!(datei.ends_with("web-01_ed25519.enc"), "{datei:?}");
        let roh = std::fs::read_to_string(&datei).unwrap();
        assert!(!roh.contains("PRIVATE KEY"), "Klartext am neuen Ort");
        assert!(crate::verschluesselt::ist_verpackt(&roh), "{roh}");

        // Der verschlüsselte Schlüssel ist mit dem Schlüssel vom Client lesbar
        // und derselbe wie vorher.
        let geladen = crate::schluessel::laden(&datei, neu.schutz()).unwrap();
        assert_eq!(
            crate::schluessel::fingerprint(geladen.public_key()),
            altes.fingerprint
        );
        // Öffentlicher Teil und known_hosts liegen offen da.
        assert_eq!(
            std::fs::read_to_string(oeffentlich(&datei)).unwrap(),
            altes_oeffentlich
        );
        assert_eq!(
            std::fs::read_to_string(neu.bekannte_hosts().unwrap()).unwrap(),
            "[example.test]:22 ssh-ed25519 AAAA\n"
        );
        // Erst jetzt ist der alte Ort leer.
        assert!(!alt.exists(), "{alt:?} liegt noch da");
    }

    /// Bricht der Umzug ab, bleibt der alte Ort unangetastet und am neuen Ort
    /// liegt nichts Halbes.
    #[test]
    fn ein_kaputter_alter_ort_bleibt_liegen() {
        let temp = tempfile::tempdir().unwrap();
        let alt = temp.path().join("alt");
        // Ein Ordner, wo eine Schlüsseldatei liegen müsste: nicht lesbar.
        std::fs::create_dir_all(alt.join("schluessel/web-01_ed25519")).unwrap();
        std::fs::write(alt.join("known_hosts"), "alt\n").unwrap();

        let neu = Pfade::mit_schutz(temp.path().join("neu"), None, verschluesselt());
        let fehler = neu.umzug_aus(&alt).unwrap_err();
        assert!(fehler.contains("Ordner"), "{fehler}");

        assert!(
            alt.join("known_hosts").exists(),
            "der alte Ort ist angetastet"
        );
        assert!(alt.join("schluessel/web-01_ed25519").is_dir());
        assert!(!neu.schluessel("web-01").unwrap().exists());
        assert!(
            !neu.bekannte_hosts().unwrap().exists(),
            "es wurde trotzdem etwas geschrieben"
        );
    }

    /// Liegt am neuen Ort schon etwas, wird nichts umgezogen.
    #[test]
    fn ein_belegter_neuer_ort_bleibt_unberuehrt() {
        let temp = tempfile::tempdir().unwrap();
        let alt = temp.path().join("alt");
        std::fs::create_dir_all(alt.join("schluessel")).unwrap();
        crate::schluessel::erzeugen(
            &alt.join("schluessel/web-01_ed25519"),
            "alt",
            &Schutz::Offen,
        )
        .unwrap();

        let neu = Pfade::mit_schutz(temp.path().join("neu"), None, verschluesselt());
        crate::schluessel::erzeugen(&neu.schluessel("web-01").unwrap(), "neu", neu.schutz())
            .unwrap();
        assert!(!neu.umzug_aus(&alt).unwrap(), "nichts umgezogen");
        assert!(alt.join("schluessel/web-01_ed25519").exists());
    }

    /// Wächter: die Pfade aus der Umgebung liegen im Test nie unter `HOME` –
    /// sonst schriebe ein Unit-Test in die echten Schlüssel des Users oder
    /// läse dessen `~/.ssh/known_hosts` (Aufgabe 11).
    #[test]
    fn die_pfade_aus_der_umgebung_liegen_im_test_nicht_unter_home() {
        let pfade = Pfade::aus_umgebung();
        let basis = pfade.basis().expect("kein Datenordner im Test");
        for name in ["HOME", "USERPROFILE"] {
            let Some(heim) = std::env::var_os(name).filter(|wert| !wert.is_empty()) else {
                continue;
            };
            let heim = PathBuf::from(heim);
            assert!(
                !basis.starts_with(&heim),
                "{basis:?} liegt unter {name}={heim:?}"
            );
        }
        assert!(basis.starts_with(std::env::temp_dir()), "{basis:?}");
        assert!(pfade.heim.is_none(), "im Test kein Home: {pfade:?}");
    }
    /// Liegt der neue Ordner leer da und der alte voll, gelten die alten
    /// Schlüssel; nichts wird beiseitegelegt.
    #[test]
    fn ein_leerer_neuer_schluesselordner_laesst_die_alten_gelten() {
        let temp = tempfile::tempdir().unwrap();
        let basis = temp.path().join("ssh");
        let alt = basis.join(SCHLUESSEL_ALT);
        std::fs::create_dir_all(&alt).unwrap();
        std::fs::write(alt.join("web-01_ed25519.enc"), b"x").unwrap();
        std::fs::create_dir_all(basis.join(SCHLUESSEL)).unwrap();

        let pfade = Pfade::mit_schutz(&basis, None, verschluesselt());
        pfade.namens_umzug();

        let datei = pfade.schluessel("web-01").unwrap();
        assert_eq!(datei.parent(), Some(alt.as_path()), "{datei:?}");
        assert_eq!(std::fs::read(&datei).unwrap(), b"x");
        assert!(alt.exists(), "der alte Ordner ist weg");
        assert!(basis.join(SCHLUESSEL).is_dir());
        assert!(
            std::fs::read_dir(&basis)
                .unwrap()
                .flatten()
                .all(|eintrag| !eintrag.file_name().to_string_lossy().contains(".old-")),
            "es wurde etwas beiseitegelegt"
        );
    }

    /// Scheitert das Umbenennen des Schlüsselordners, bleibt der alte lesbar
    /// und beschreibbar; der nächste Start holt den Umzug nach.
    #[cfg(unix)]
    #[test]
    fn ein_gescheiterter_schluessel_umzug_bleibt_nutzbar_und_wird_nachgeholt() {
        use std::os::unix::fs::PermissionsExt;

        let temp = tempfile::tempdir().unwrap();
        let basis = temp.path().join("ssh");
        let alt = basis.join(SCHLUESSEL_ALT);
        std::fs::create_dir_all(&alt).unwrap();
        std::fs::write(alt.join("web-01_ed25519.enc"), b"x").unwrap();

        let rechte = std::fs::metadata(&basis).unwrap().permissions();
        std::fs::set_permissions(&basis, std::fs::Permissions::from_mode(0o500)).unwrap();

        let pfade = Pfade::mit_schutz(&basis, None, verschluesselt());
        pfade.namens_umzug();
        let datei = pfade.schluessel("web-01").unwrap();
        assert_eq!(datei.parent(), Some(alt.as_path()), "{datei:?}");
        assert_eq!(std::fs::read(&datei).unwrap(), b"x");
        let neuer = pfade.schluessel("web-02").unwrap();
        datei_schreiben(&neuer, "y").unwrap();
        assert!(neuer.starts_with(&alt), "{neuer:?}");
        assert!(
            !basis.join(SCHLUESSEL).exists(),
            "es entstand ein leerer Ordner"
        );

        std::fs::set_permissions(&basis, rechte).unwrap();

        let nochmal = Pfade::mit_schutz(&basis, None, verschluesselt());
        nochmal.namens_umzug();
        let neu = basis.join(SCHLUESSEL);
        assert!(neu.is_dir(), "der Umzug wurde nicht nachgeholt");
        assert!(!alt.exists());
        assert_eq!(std::fs::read(neu.join("web-01_ed25519.enc")).unwrap(), b"x");
        assert_eq!(std::fs::read(neu.join("web-02_ed25519.enc")).unwrap(), b"y");
    }
}
