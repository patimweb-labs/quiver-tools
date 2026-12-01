// SPDX-License-Identifier: GPL-3.0-or-later
//
// Portierung von Blender Lab `blender_mcp` (Blender Authors), GPL-3.0-or-later.

//! Wo das Blender-Programm liegt – und **wie** es gefunden wurde.
//!
//! Die `_for_cli`-Werkzeuge starten `blender --background`; sie brauchen das
//! Programm, nicht das Add-on. Vier Wege, in dieser Reihenfolge:
//!
//! | Weg | Woher |
//! |---|---|
//! | [`Weg::Feld`] | das Feld `path` (`BLENDER_PATH`), wenn die Datei da ist |
//! | [`Weg::Laufend`] | das laufende Blender, nach `bpy.app.binary_path` gefragt |
//! | [`Weg::Suchpfad`] | `PATH`, unter Windows mit den Endungen aus `PATHEXT` |
//! | [`Weg::Ort`] | die üblichen Orte, siehe [`orte`] |
//!
//! **Es muss funktionieren, egal wo Blender installiert ist.** Darum sind die
//! Orte eine Liste aus Daten statt einer Abfrage des Systems: Installer,
//! Microsoft Store, Steam (auch weitere Bibliotheken aus `libraryfolders.vdf`),
//! Homebrew, Flatpak, Snap und ein entpacktes Zip im Feld `path`.
//!
//! Alles hier ist ohne echtes Blender und ohne echtes `HOME` prüfbar:
//! [`Umgebung`] wird im Betrieb aus dem Prozess gefüllt und im Test aus
//! temporären Ordnern, [`finden`] bekommt die Frage an das laufende Blender als
//! Funktion – so bleibt die Auswahl eine reine Funktion über Daten.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;

use crate::addon::{self, Ziel};

/// Der Name, unter dem das Programm gesucht wird.
pub const NAME: &str = "blender";
/// So lange darf die Frage an das laufende Blender dauern.
pub const FRIST_LAUFEND: Duration = Duration::from_secs(2);
/// Die geprüften Wege, für `blender_status` und die Fehlermeldung.
pub const WEGE: &str = "the `path` field (BLENDER_PATH), the running Blender, the PATH and the \
                       usual install locations";

/// Der Weg, über den das Programm gefunden wurde.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weg {
    /// Das Feld `path` (`BLENDER_PATH`).
    Feld,
    /// Das laufende Blender, nach seinem Programm gefragt.
    Laufend,
    /// Der Suchpfad (`PATH`).
    Suchpfad,
    /// Einer der üblichen Orte.
    Ort,
}

impl Weg {
    /// Der Weg als Text für `blender_status`.
    pub fn als_text(self) -> &'static str {
        match self {
            Weg::Feld => "the `path` field",
            Weg::Laufend => "the running Blender",
            Weg::Suchpfad => "the PATH",
            Weg::Ort => "a usual install location",
        }
    }
}

/// Was gefunden wurde: der Pfad und der Weg dorthin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fund {
    pub weg: Weg,
    pub pfad: PathBuf,
}

impl Fund {
    /// Ein fest vorgegebenes Programm (Tests und Sonderfälle).
    ///
    /// Es wird wie eine Angabe im Feld `path` behandelt und nicht noch einmal
    /// gesucht.
    pub fn fest(pfad: impl Into<PathBuf>) -> Self {
        Fund {
            weg: Weg::Feld,
            pfad: pfad.into(),
        }
    }
}

/// Die Basisordner, aus denen sich die Orte ergeben.
///
/// Kein Feld fragt das Betriebssystem: was in der Umgebung steht, wird geprüft,
/// und was nicht da ist, fällt weg. So lässt sich jeder Fall – Windows, macOS,
/// Linux – auf jedem System prüfen.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Umgebung {
    /// `HOME` beziehungsweise `USERPROFILE`.
    pub zuhause: Option<PathBuf>,
    /// `LOCALAPPDATA` – darunter liegt der Alias aus dem Microsoft Store.
    pub localappdata: Option<PathBuf>,
    /// `PROGRAMFILES` und `PROGRAMFILES(X86)`.
    pub programme: Vec<PathBuf>,
    /// `PATH`.
    pub suchpfad: Vec<PathBuf>,
    /// `PATHEXT`, etwa `[".COM", ".EXE", …]`.
    pub pathext: Vec<String>,
}

impl Umgebung {
    /// Die Umgebung dieses Prozesses.
    pub fn aus_prozess() -> Self {
        Umgebung {
            zuhause: ordner("HOME").or_else(|| ordner("USERPROFILE")),
            localappdata: ordner("LOCALAPPDATA"),
            programme: ["PROGRAMFILES", "PROGRAMFILES(X86)"]
                .iter()
                .filter_map(|name| ordner(name))
                .collect(),
            suchpfad: std::env::var_os("PATH")
                .map(|pfad| {
                    std::env::split_paths(&pfad)
                        .filter(|ordner| !ordner.as_os_str().is_empty())
                        .collect()
                })
                .unwrap_or_default(),
            pathext: std::env::var("PATHEXT")
                .map(|wert| {
                    wert.split(';')
                        .map(str::trim)
                        .filter(|endung| endung.starts_with('.'))
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default(),
        }
    }
}

/// Eine Umgebungsvariable als Ordner, wenn sie gesetzt und nicht leer ist.
fn ordner(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .map(PathBuf::from)
        .filter(|pfad| !pfad.as_os_str().is_empty())
}

/// Das Blender-Programm finden: Feld, laufendes Blender, `PATH`, Ort.
///
/// *laufendes* wird nur gefragt, wenn das Feld `path` nicht greift, und die
/// Antwort wird nur genommen, wenn die Datei wirklich da ist.
pub fn finden(
    umgebung: &Umgebung,
    einstellung: Option<&str>,
    laufendes: impl FnOnce() -> Option<PathBuf>,
) -> Option<Fund> {
    finden_unter(umgebung, einstellung, laufendes, &orte(umgebung))
}

/// Wie [`finden`], aber mit vorgegebenen Orten – damit die Reihenfolge ohne
/// Rücksicht auf den Rechner prüfbar bleibt.
pub fn finden_unter(
    umgebung: &Umgebung,
    einstellung: Option<&str>,
    laufendes: impl FnOnce() -> Option<PathBuf>,
    orte: &[PathBuf],
) -> Option<Fund> {
    if let Some(pfad) = einstellung
        .map(str::trim)
        .filter(|pfad| !pfad.is_empty())
        .map(PathBuf::from)
        .filter(|pfad| pfad.is_file())
    {
        return Some(Fund {
            weg: Weg::Feld,
            pfad,
        });
    }
    if let Some(pfad) = laufendes().filter(|pfad| pfad.is_file()) {
        return Some(Fund {
            weg: Weg::Laufend,
            pfad,
        });
    }
    if let Some(pfad) = im_suchpfad(umgebung, NAME) {
        return Some(Fund {
            weg: Weg::Suchpfad,
            pfad,
        });
    }
    orte.iter()
        .find(|kandidat| kandidat.is_file())
        .map(|pfad| Fund {
            weg: Weg::Ort,
            pfad: pfad.clone(),
        })
}

/// Blender im Suchpfad (`PATH`).
///
/// Unter Windows trägt die Datei eine Endung: durchsucht wird `blender` mit
/// jeder Endung aus `PATHEXT` und danach ohne. Ohne `PATHEXT` zählt nur der
/// nackte Name.
pub fn im_suchpfad(umgebung: &Umgebung, name: &str) -> Option<PathBuf> {
    for ordner in &umgebung.suchpfad {
        for dateiname in dateinamen(umgebung, name) {
            let kandidat = ordner.join(dateiname);
            if kandidat.is_file() {
                return Some(kandidat);
            }
        }
    }
    None
}

/// Die Namen, unter denen *name* in einem Ordner stehen kann.
fn dateinamen(umgebung: &Umgebung, name: &str) -> Vec<String> {
    let mut namen: Vec<String> = umgebung
        .pathext
        .iter()
        .map(|endung| format!("{name}{endung}"))
        .collect();
    if !namen.iter().any(|vorhanden| vorhanden == name) {
        namen.push(name.to_string());
    }
    namen
}

/// Die Orte, an denen Blender liegt – ohne Rücksicht auf das System, an dem
/// dieses Programm gerade läuft: was in der Umgebung steht, wird geprüft.
///
/// Reihenfolge: App-Bündel, Homebrew und die Paketverwaltungen unter Linux, die
/// Versionsordner des Windows-Installers, der Microsoft-Store-Alias, Steam.
pub fn orte(umgebung: &Umgebung) -> Vec<PathBuf> {
    let mut orte: Vec<PathBuf> = Vec::new();

    // macOS: das App-Bündel, systemweit und im Benutzerordner.
    orte.push(Path::new("/Applications").join(BUENDEL));
    if let Some(zuhause) = &umgebung.zuhause {
        orte.push(zuhause.join("Applications").join(BUENDEL));
    }

    // Homebrew (Apple Silicon und Intel) und die Paketverwaltungen unter Linux.
    for pfad in [
        "/opt/homebrew/bin/blender",
        "/usr/local/bin/blender",
        "/usr/bin/blender",
        "/snap/bin/blender",
        "/var/lib/flatpak/exports/bin/org.blender.Blender",
    ] {
        orte.push(PathBuf::from(pfad));
    }
    if let Some(zuhause) = &umgebung.zuhause {
        orte.push(zuhause.join(".local/share/flatpak/exports/bin/org.blender.Blender"));
    }

    // Windows: der Installer legt je Version einen eigenen Ordner an.
    for basis in &umgebung.programme {
        orte.extend(versionen_unter(&basis.join("Blender Foundation")));
    }

    // Windows: der Alias, den der Microsoft Store anlegt.
    if let Some(localappdata) = &umgebung.localappdata {
        orte.push(
            localappdata
                .join("Microsoft")
                .join("WindowsApps")
                .join("blender.exe"),
        );
    }

    // Steam: die eigene Bibliothek und die aus `libraryfolders.vdf`.
    for bibliothek in steam_bibliotheken(umgebung) {
        orte.extend(steam_orte(&bibliothek));
    }
    orte
}

/// `Blender.app/Contents/MacOS/Blender` – der Weg in das App-Bündel hinein.
const BUENDEL: &str = "Blender.app/Contents/MacOS/Blender";

/// `…\Blender Foundation\Blender <version>\blender.exe`, neueste zuerst.
///
/// Sortiert wird nach Nummern, nicht als Text: „Blender 10.0“ ist neuer als
/// „Blender 5.3“.
pub fn versionen_unter(stiftung: &Path) -> Vec<PathBuf> {
    let Ok(eintraege) = std::fs::read_dir(stiftung) else {
        // Kein Ordner, kein Leserecht: dieser Ort fällt einfach weg.
        return Vec::new();
    };
    let mut versionen: Vec<PathBuf> = eintraege
        .flatten()
        .map(|eintrag| eintrag.path())
        .filter(|pfad| pfad.is_dir())
        .collect();
    versionen.sort_by(|a, b| {
        versionsnummer(b)
            .cmp(&versionsnummer(a))
            .then_with(|| b.cmp(a))
    });
    versionen
        .into_iter()
        .map(|version| version.join("blender.exe"))
        .collect()
}

/// Die Nummern in einem Ordnernamen: `Blender 4.2` → `[4, 2]`.
fn versionsnummer(pfad: &Path) -> Vec<u64> {
    let name = pfad
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    name.split(|zeichen: char| !zeichen.is_ascii_digit())
        .filter_map(|teil| teil.parse::<u64>().ok())
        .collect()
}

/// Die Steam-Wurzeln, die sich aus der Umgebung ergeben.
fn steam_wurzeln(umgebung: &Umgebung) -> Vec<PathBuf> {
    let mut wurzeln: Vec<PathBuf> = umgebung
        .programme
        .iter()
        .map(|basis| basis.join("Steam"))
        .collect();
    let Some(zuhause) = &umgebung.zuhause else {
        return wurzeln;
    };
    // macOS liegt unter „Application Support“, Linux an zwei Stellen.
    wurzeln.push(
        zuhause
            .join("Library")
            .join("Application Support")
            .join("Steam"),
    );
    wurzeln.push(zuhause.join(".steam").join("steam"));
    wurzeln.push(zuhause.join(".local/share/Steam"));
    wurzeln
}

/// Alle Steam-Bibliotheken: die Wurzel selbst und was in ihrer
/// `libraryfolders.vdf` steht.
///
/// Fehler werden übergangen – eine unlesbare Datei heißt nur, dass die übrigen
/// Bibliotheken fehlen.
fn steam_bibliotheken(umgebung: &Umgebung) -> Vec<PathBuf> {
    let mut bibliotheken: Vec<PathBuf> = Vec::new();
    for wurzel in steam_wurzeln(umgebung) {
        merken(&mut bibliotheken, wurzel.clone());
        let vdf = wurzel.join("steamapps").join("libraryfolders.vdf");
        let Ok(text) = std::fs::read_to_string(vdf) else {
            continue;
        };
        for bibliothek in vdf_bibliotheken(&text) {
            merken(&mut bibliotheken, bibliothek);
        }
    }
    bibliotheken
}

/// Einen Pfad einmal in die Liste legen.
fn merken(liste: &mut Vec<PathBuf>, pfad: PathBuf) {
    if !liste.contains(&pfad) {
        liste.push(pfad);
    }
}

/// Die Bibliotheken, unter denen Steam Blender ablegt.
///
/// Steam legt dasselbe Verzeichnis je System anders ab; geprüft wird alles,
/// vorhanden ist nur eine Datei davon.
fn steam_orte(bibliothek: &Path) -> Vec<PathBuf> {
    let common = bibliothek.join("steamapps").join("common").join("Blender");
    vec![
        common.join("blender.exe"),
        common.join(BUENDEL),
        common.join("blender"),
    ]
}

/// Die Bibliothekspfade aus einer `libraryfolders.vdf`.
///
/// Der Parser ist absichtlich klein: gelesen werden Paare `"Schlüssel" "Wert"`;
/// ein Pfad ist ein Wert, dessen Schlüssel `path` heißt oder – in der alten
/// Form der Datei – eine Nummer ist. App-Nummern in einem `apps`-Block werden
/// übergangen, Klammern und alles andere auch. Sieht die Datei anders aus,
/// ergibt sie einfach keine Bibliothek.
pub fn vdf_bibliotheken(text: &str) -> Vec<PathBuf> {
    let mut bibliotheken: Vec<PathBuf> = Vec::new();
    let mut tiefe: usize = 0;
    // Tiefe des `apps`-Blocks, solange einer offen ist: darin stehen Nummern.
    let mut apps: Option<usize> = None;
    // Ein Schlüssel, der noch auf seine `{` wartet.
    let mut wartet: Option<String> = None;

    for zeile in text.lines() {
        let zeile = zeile.trim();
        if zeile.is_empty() || zeile.starts_with("//") {
            continue;
        }
        let teile = anfuehrungszeichen(zeile);
        if zeile.contains('{') {
            tiefe += 1;
            let name = match teile.len() {
                1 => Some(teile[0].to_string()),
                _ => wartet.take(),
            };
            if name
                .as_deref()
                .is_some_and(|name| name.eq_ignore_ascii_case("apps"))
            {
                apps = Some(tiefe);
            }
            wartet = None;
            continue;
        }
        if zeile.contains('}') {
            if apps == Some(tiefe) {
                apps = None;
            }
            tiefe = tiefe.saturating_sub(1);
            wartet = None;
            continue;
        }
        if apps.is_some() {
            continue;
        }
        match teile.len() {
            0 => wartet = None,
            // Ein einzelner Name ist der Schlüssel eines folgenden Blocks.
            1 => wartet = Some(teile[0].to_string()),
            _ => {
                let schluessel = teile[0];
                let wert = teile[1];
                let ist_pfad = schluessel.eq_ignore_ascii_case("path")
                    // Alte Form: `"1"  "D:\\SteamLibrary"` auf der obersten Ebene.
                    || (tiefe == 1
                        && !schluessel.is_empty()
                        && schluessel.chars().all(|zeichen| zeichen.is_ascii_digit()));
                if ist_pfad && !wert.trim().is_empty() {
                    // In der Datei steht ein doppelter Backslash als Trennzeichen.
                    merken(&mut bibliotheken, PathBuf::from(wert.replace("\\\\", "\\")));
                }
                wartet = None;
            }
        }
    }
    bibliotheken
}

/// Die Zeichenketten einer Zeile, die in Anführungszeichen stehen.
fn anfuehrungszeichen(zeile: &str) -> Vec<&str> {
    let mut teile: Vec<&str> = Vec::new();
    let mut rest = zeile;
    while let Some(start) = rest.find('"') {
        let nach = &rest[start + 1..];
        let Some(ende) = nach.find('"') else { break };
        teile.push(&nach[..ende]);
        rest = &nach[ende + 1..];
    }
    teile
}

/// Das laufende Blender nach seinem Programm fragen (`bpy.app.binary_path`).
///
/// Das Schnipsel ist fest und harmlos: es liest einen Pfad und ändert nichts.
/// Es ist **kein** `execute_blender_code`, also auch ohne den Schalter
/// `execute_code` erlaubt. Antwortet das Add-on nicht, bleibt es bei dieser
/// einen Frage – die Frist ist kurz.
pub fn laufendes_blender(ziel: &Ziel) -> Option<PathBuf> {
    let abfrage = "import bpy\nresult = {\"binary_path\": bpy.app.binary_path}\n";
    let antwort = addon::senden_mit(ziel, abfrage, true, FRIST_LAUFEND).ok()?;
    let ergebnis = antwort.ergebnis().ok()?;
    antwort_binary_path(ergebnis.get("binary_path"))
}

/// `binary_path` aus der Antwort, wenn die Datei existiert.
fn antwort_binary_path(wert: Option<&Value>) -> Option<PathBuf> {
    let pfad = wert?.as_str()?.trim();
    if pfad.is_empty() {
        return None;
    }
    let pfad = PathBuf::from(pfad);
    pfad.is_file().then_some(pfad)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ein Ordner mit einer Datei darin; der Pfad ist relativ zu *basis*.
    fn datei(basis: &Path, relativ: &str) -> PathBuf {
        let pfad = basis.join(relativ);
        std::fs::create_dir_all(pfad.parent().unwrap()).unwrap();
        std::fs::write(&pfad, b"").unwrap();
        pfad
    }

    /// Eine Umgebung mit einem temporären Zuhause und leerem Suchpfad.
    fn umgebung(zuhause: &Path) -> Umgebung {
        Umgebung {
            zuhause: Some(zuhause.to_path_buf()),
            ..Umgebung::default()
        }
    }

    /// Kein laufendes Blender.
    fn keins() -> Option<PathBuf> {
        None
    }

    #[test]
    fn das_feld_gewinnt_wenn_die_datei_da_ist() {
        let ordner = tempfile::tempdir().unwrap();
        let programm = datei(ordner.path(), "portable/blender");
        let im_pfad = datei(ordner.path(), "bin/blender");
        let mut umgebung = umgebung(ordner.path());
        umgebung.suchpfad = vec![im_pfad.parent().unwrap().to_path_buf()];

        let gefunden = finden(&umgebung, Some(&programm.to_string_lossy()), || {
            panic!("das Feld greift, das laufende Blender wird nicht gefragt")
        })
        .expect("Fund");
        assert_eq!(gefunden.weg, Weg::Feld);
        assert_eq!(gefunden.pfad, programm);
    }

    #[test]
    fn ein_feld_ohne_datei_faellt_durch() {
        let ordner = tempfile::tempdir().unwrap();
        let programm = datei(ordner.path(), "bin/blender");
        let mut umgebung = umgebung(ordner.path());
        umgebung.suchpfad = vec![programm.parent().unwrap().to_path_buf()];

        // Die Angabe zeigt ins Leere: gesucht wird weiter.
        let gefunden = finden(&umgebung, Some("/gibt/es/nicht"), keins).expect("Fund");
        assert_eq!(gefunden.weg, Weg::Suchpfad);
        assert_eq!(gefunden.pfad, programm);
        // Ein leerer Wert zählt nicht als Angabe.
        assert_eq!(
            finden(&umgebung, Some("   "), keins).map(|fund| fund.weg),
            Some(Weg::Suchpfad)
        );
    }

    /// Feld, laufendes Blender, `PATH`, Ort – in dieser Reihenfolge.
    #[test]
    fn die_wege_kommen_in_der_reihenfolge() {
        let ordner = tempfile::tempdir().unwrap();
        let feld = datei(ordner.path(), "feld/blender");
        let laufend = datei(ordner.path(), "laufend/blender");
        let im_pfad = datei(ordner.path(), "pfad/blender");
        let ort = datei(ordner.path(), "ort/blender");
        let mut umgebung = umgebung(ordner.path());
        umgebung.suchpfad = vec![im_pfad.parent().unwrap().to_path_buf()];
        let orte = vec![ort.clone()];
        let laufend_pfad = laufend.clone();

        let nur_feld = finden_unter(
            &umgebung,
            Some(&feld.to_string_lossy()),
            || Some(laufend_pfad.clone()),
            &orte,
        )
        .expect("Feld");
        assert_eq!(nur_feld.weg, Weg::Feld);

        let nur_laufend =
            finden_unter(&umgebung, None, || Some(laufend.clone()), &orte).expect("laufend");
        assert_eq!(nur_laufend.weg, Weg::Laufend);
        assert_eq!(nur_laufend.pfad, laufend);

        // Ein laufendes Blender, dessen Pfad es nicht gibt, zählt nicht.
        let ohne_laufendes =
            finden_unter(&umgebung, None, || Some(ordner.path().join("weg")), &orte)
                .expect("Suchpfad");
        assert_eq!(ohne_laufendes.weg, Weg::Suchpfad);
        assert_eq!(ohne_laufendes.pfad, im_pfad);

        let nur_ort = finden_unter(
            &Umgebung {
                suchpfad: Vec::new(),
                ..umgebung.clone()
            },
            None,
            keins,
            &orte,
        )
        .expect("Ort");
        assert_eq!(nur_ort.weg, Weg::Ort);
        assert_eq!(nur_ort.pfad, ort);
    }

    #[test]
    fn ohne_orte_wird_nichts_gefunden() {
        let ordner = tempfile::tempdir().unwrap();
        assert_eq!(
            finden_unter(&umgebung(ordner.path()), None, keins, &[]),
            None
        );
    }

    #[test]
    fn unter_windows_zaehlt_pathext() {
        let ordner = tempfile::tempdir().unwrap();
        // Die Endung steht hier groß, damit der Test auch auf einem
        // Dateisystem besteht, das Groß- und Kleinschreibung unterscheidet.
        let programm = datei(ordner.path(), "Programme/Blender/blender.EXE");
        let mut umgebung = umgebung(ordner.path());
        umgebung.suchpfad = vec![programm.parent().unwrap().to_path_buf()];

        // Ohne `PATHEXT` wird der nackte Name gesucht – und nicht gefunden.
        assert_eq!(im_suchpfad(&umgebung, "blender"), None);

        umgebung.pathext = vec![".COM".into(), ".EXE".into(), ".BAT".into()];
        assert_eq!(im_suchpfad(&umgebung, "blender"), Some(programm));
        assert_eq!(
            dateinamen(&umgebung, "blender"),
            vec![
                "blender.COM".to_string(),
                "blender.EXE".to_string(),
                "blender.BAT".to_string(),
                "blender".to_string()
            ]
        );

        // Der nackte Name bleibt als letzter Versuch dabei.
        let ohne_endung = datei(ordner.path(), "portable/blender");
        let mut umgebung_ohne = umgebung.clone();
        umgebung_ohne.suchpfad = vec![ohne_endung.parent().unwrap().to_path_buf()];
        assert_eq!(im_suchpfad(&umgebung_ohne, "blender"), Some(ohne_endung));
    }

    #[test]
    fn versionsordner_werden_nach_nummern_sortiert() {
        let ordner = tempfile::tempdir().unwrap();
        let stiftung = ordner.path().join("Blender Foundation");
        for version in ["Blender 4.2", "Blender 5.3", "Blender 10.0", "Blender 5.10"] {
            std::fs::create_dir_all(stiftung.join(version)).unwrap();
        }
        // Eine Datei ist kein Versionsordner.
        std::fs::write(stiftung.join("liesmich.txt"), b"").unwrap();

        let orte = versionen_unter(&stiftung);
        assert_eq!(
            orte,
            vec![
                stiftung.join("Blender 10.0").join("blender.exe"),
                stiftung.join("Blender 5.10").join("blender.exe"),
                stiftung.join("Blender 5.3").join("blender.exe"),
                stiftung.join("Blender 4.2").join("blender.exe"),
            ]
        );
        // Ohne Ordner gibt es keine Orte – kein Fehler.
        assert!(versionen_unter(&ordner.path().join("gibtsnicht")).is_empty());
    }

    #[test]
    fn libraryfolders_nennt_zwei_bibliotheken() {
        let vdf = r#"
"libraryfolders"
{
	"0"
	{
		"path"		"C:\\Program Files (x86)\\Steam"
		"label"		""
		"contentid"		"1234"
		"apps"
		{
			"228980"		"5678"
			"365670"		"9012"
		}
	}
	"1"
	{
		"path"		"D:\\SteamLibrary"
		"apps"
		{
			"228980"		"3456"
		}
	}
	"contentstatsid"		"42"
}
"#;
        assert_eq!(
            vdf_bibliotheken(vdf),
            vec![
                PathBuf::from("C:\\Program Files (x86)\\Steam"),
                PathBuf::from("D:\\SteamLibrary"),
            ]
        );

        // Die alte Form: Nummern als Schlüssel, direkt unter der Wurzel.
        let alt = "\"LibraryFolders\"\n{\n\t\"TimeNextStatsReport\"\t\"1\"\n\t\"1\"\t\"E:\\\\Steam\"\n}\n";
        assert_eq!(vdf_bibliotheken(alt), vec![PathBuf::from("E:\\Steam")]);

        // Was kein Paar ist, ergibt nichts.
        assert!(vdf_bibliotheken("").is_empty());
        assert!(vdf_bibliotheken("// nur ein Kommentar\n").is_empty());
    }

    #[test]
    fn steam_bibliotheken_stehen_in_den_orten() {
        let ordner = tempfile::tempdir().unwrap();
        let zuhause = ordner.path().to_path_buf();
        let steam = zuhause.join(".local/share/Steam");
        std::fs::create_dir_all(steam.join("steamapps")).unwrap();
        std::fs::write(
            steam.join("steamapps/libraryfolders.vdf"),
            "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\"/zweite/platte/Steam\"\n\t}\n}\n",
        )
        .unwrap();

        let orte = orte(&umgebung(&zuhause));
        assert!(orte.contains(&steam.join("steamapps/common/Blender/blender")));
        assert!(orte.contains(&PathBuf::from(
            "/zweite/platte/Steam/steamapps/common/Blender/blender"
        )));
    }

    /// Jedes System hat seinen Eintrag; geprüft wird alles, was die Umgebung
    /// hergibt.
    #[test]
    fn die_orte_decken_alle_systeme_ab() {
        let umgebung = Umgebung {
            zuhause: Some(PathBuf::from("/zuhause")),
            localappdata: Some(PathBuf::from("/lokal")),
            programme: vec![PathBuf::from("/programme")],
            ..Umgebung::default()
        };
        let orte = orte(&umgebung);
        for erwartet in [
            PathBuf::from("/Applications/Blender.app/Contents/MacOS/Blender"),
            PathBuf::from("/zuhause/Applications/Blender.app/Contents/MacOS/Blender"),
            PathBuf::from("/opt/homebrew/bin/blender"),
            PathBuf::from("/usr/local/bin/blender"),
            PathBuf::from("/usr/bin/blender"),
            PathBuf::from("/snap/bin/blender"),
            PathBuf::from("/var/lib/flatpak/exports/bin/org.blender.Blender"),
            PathBuf::from("/zuhause/.local/share/flatpak/exports/bin/org.blender.Blender"),
            PathBuf::from("/lokal/Microsoft/WindowsApps/blender.exe"),
            PathBuf::from("/programme/Steam/steamapps/common/Blender/blender.exe"),
            PathBuf::from("/zuhause/Library/Application Support/Steam/steamapps/common/Blender/blender.exe"),
            PathBuf::from("/zuhause/.steam/steam/steamapps/common/Blender/blender"),
            PathBuf::from("/zuhause/.local/share/Steam/steamapps/common/Blender/Blender.app/Contents/MacOS/Blender"),
        ] {
            assert!(orte.contains(&erwartet), "{} fehlt", erwartet.display());
        }
    }

    /// Ein entpacktes Zip liegt nur im Feld `path` – und wird dort gefunden.
    #[test]
    fn eine_portable_installation_kommt_ueber_das_feld() {
        let ordner = tempfile::tempdir().unwrap();
        let programm = datei(ordner.path(), "Downloads/blender-5.3/blender");
        let gefunden = finden(
            &Umgebung::default(),
            Some(&programm.to_string_lossy()),
            keins,
        )
        .expect("Fund");
        assert_eq!(gefunden.pfad, programm);
    }

    #[test]
    fn der_weg_hat_einen_text() {
        assert_eq!(Weg::Feld.als_text(), "the `path` field");
        assert_eq!(Weg::Laufend.als_text(), "the running Blender");
        assert_eq!(Weg::Suchpfad.als_text(), "the PATH");
        assert_eq!(Weg::Ort.als_text(), "a usual install location");
        assert!(WEGE.contains("BLENDER_PATH"), "{WEGE}");
    }

    #[test]
    fn ein_leerer_binary_path_zaehlt_nicht() {
        let ordner = tempfile::tempdir().unwrap();
        let programm = datei(ordner.path(), "blender");
        assert_eq!(
            antwort_binary_path(Some(&Value::from(programm.to_string_lossy().as_ref()))),
            Some(programm)
        );
        assert_eq!(antwort_binary_path(Some(&Value::from("  "))), None);
        assert_eq!(
            antwort_binary_path(Some(&Value::from("/gibt/es/nicht"))),
            None
        );
        assert_eq!(antwort_binary_path(None), None);
    }
}
