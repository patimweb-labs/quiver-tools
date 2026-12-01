// SPDX-License-Identifier: GPL-3.0-or-later
//
// Portierung von Blender Lab `blender_mcp` (Blender Authors), GPL-3.0-or-later.

//! `blender --background` starten und das Tool-Skript darin ausführen
//! (`tools_helpers/blender_cli.py`).
//!
//! Die `_for_cli`-Werkzeuge brauchen kein laufendes Blender: sie öffnen die
//! `.blend`-Datei in einem zweiten Prozess. Der Code wandert als
//! `--python-expr` hinein, und weil Blender auf stdout alles Mögliche schreibt,
//! trägt die Antwort eine Marke:
//!
//! ```text
//! __BLMCP_RESULT__{"…": …}
//! __BLMCP_ERROR__"Meldung"
//! ```
//!
//! **Welches Programm?** `BLENDER_PATH`, sonst `blender` aus dem Suchpfad, sonst
//! einer der üblichen Orte. Die Vorlage kennt nur `blender` aus dem Suchpfad;
//! wer Blender über den Installer auf einem Mac oder unter Windows installiert
//! hat, fand es dort nicht. Die Reihenfolge ist darum erweitert, der Name der
//! Variablen nicht.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Map, Value};

use crate::addon::{self, Ziel};
use crate::fehler::CliFehler;

/// Marke vor der Antwort im Ausgang von Blender.
pub const ERGEBNIS_MARKE: &str = "__BLMCP_RESULT__";
/// Marke vor einer Fehlermeldung im Ausgang von Blender.
pub const FEHLER_MARKE: &str = "__BLMCP_ERROR__";
/// Frist für den Hintergrundlauf (Vorlage: `_CLI_TIMEOUT = 120.0`).
pub const FRIST_SEKUNDEN: f64 = 120.0;
/// So viele Nummern werden für eine Sicherungskopie probiert.
pub const MAX_NUMMERN: usize = 10_000;
/// Wie oft nach dem Kindprozess gesehen wird.
const TAKT: Duration = Duration::from_millis(20);

/// Das Programm, das gestartet wird.
///
/// `einstellung` ist der Wert aus dem Feld `path` (`BLENDER_PATH`). Ohne Angabe
/// wird gesucht: erst im Suchpfad, dann an den üblichen Orten.
pub fn blender_pfad(einstellung: Option<&str>) -> PathBuf {
    if let Some(pfad) = einstellung.map(str::trim).filter(|pfad| !pfad.is_empty()) {
        return PathBuf::from(pfad);
    }
    if let Some(pfad) = im_suchpfad("blender") {
        return pfad;
    }
    for kandidat in uebliche_orte() {
        if kandidat.is_file() {
            return kandidat;
        }
    }
    // Nichts gefunden: der Fehler nennt dann diesen Namen.
    PathBuf::from("blender")
}

/// `blender` im Suchpfad (`PATH`).
fn im_suchpfad(name: &str) -> Option<PathBuf> {
    let pfad = std::env::var_os("PATH")?;
    for ordner in std::env::split_paths(&pfad) {
        if ordner.as_os_str().is_empty() {
            continue;
        }
        let kandidat = ordner.join(name);
        if kandidat.is_file() {
            return Some(kandidat);
        }
    }
    None
}

/// Die Orte, an denen ein Installer Blender ablegt.
///
/// Alle werden auf jedem System geprüft – eine Liste statt einer Abfrage des
/// Systems, damit hier nichts plattformabhängig ist.
pub fn uebliche_orte() -> Vec<PathBuf> {
    let mut orte = vec![
        PathBuf::from("/Applications/Blender.app/Contents/MacOS/Blender"),
        PathBuf::from("/usr/bin/blender"),
        PathBuf::from("/usr/local/bin/blender"),
        PathBuf::from("/snap/bin/blender"),
        PathBuf::from("/var/lib/flatpak/exports/bin/org.blender.Blender"),
    ];
    if let Some(zuhause) = std::env::var_os("HOME").map(PathBuf::from) {
        orte.push(zuhause.join(".local/share/flatpak/exports/bin/org.blender.Blender"));
    }
    orte.extend(windows_orte());
    orte
}

/// `…\Blender Foundation\Blender <version>\blender.exe`, neueste zuerst.
fn windows_orte() -> Vec<PathBuf> {
    let mut orte = Vec::new();
    for variable in ["PROGRAMFILES", "PROGRAMFILES(X86)"] {
        let Some(basis) = std::env::var_os(variable).map(PathBuf::from) else {
            continue;
        };
        let stiftung = basis.join("Blender Foundation");
        let Ok(eintraege) = std::fs::read_dir(&stiftung) else {
            continue;
        };
        let mut versionen: Vec<PathBuf> = eintraege
            .flatten()
            .map(|eintrag| eintrag.path())
            .filter(|pfad| pfad.is_dir())
            .collect();
        versionen.sort();
        versionen.reverse();
        for version in versionen {
            orte.push(version.join("blender.exe"));
        }
    }
    orte
}

/// Das Python-Gerüst, in das *code* wandert (`run_blender_cli`).
///
/// Wortgleich zur Vorlage: `result` muss ein Objekt sein, die Antwort trägt die
/// Marke, und ein Fehler wird als Meldung ausgegeben statt den Prozess zu
/// beenden.
pub fn geruest(code: &str) -> String {
    format!(
        "import json\n\
         try:\n\
         \x20   _ns = {{'result': {{}}}}\n\
         \x20   exec({code}, _ns)\n\
         \x20   _result = _ns['result']\n\
         \x20   if not isinstance(_result, dict):\n\
         \x20       raise TypeError(\n\
         \x20           'The `result` variable must be a dict, not ' +\n\
         \x20           type(_result).__name__ +\n\
         \x20           '. Wrap your return value: `result = {{\"key\": value}}`')\n\
         \x20   print(\"{ERGEBNIS_MARKE}\" + json.dumps(_result, default=repr))\n\
         except Exception as ex:\n\
         \x20   print(\"{FEHLER_MARKE}\" + json.dumps(str(ex)))\n",
        code = crate::python::text_repr(code),
    )
}

/// Der Code in einem Hintergrund-Blender ausführen.
pub fn ausfuehren(
    programm: &Path,
    blend_file: &str,
    code: &str,
    frist: Duration,
) -> Result<Map<String, Value>, CliFehler> {
    let mut kind = Command::new(programm)
        .arg("--background")
        .arg(blend_file)
        .arg("--python-expr")
        .arg(geruest(code))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|fehler| match fehler.kind() {
            std::io::ErrorKind::NotFound => CliFehler::NichtGefunden {
                pfad: programm.display().to_string(),
            },
            _ => CliFehler::NichtGefunden {
                pfad: programm.display().to_string(),
            },
        })?;

    // Beide Ströme nebenher leeren: sonst blockiert Blender, sobald ein Puffer
    // voll ist, und der Lauf endet im Zeitlimit.
    let stdout = kind.stdout.take();
    let stderr = kind.stderr.take();
    let leser_aus = std::thread::spawn(move || {
        let mut text = String::new();
        if let Some(mut strom) = stdout {
            let _ = strom.read_to_string(&mut text);
        }
        text
    });
    let leser_fehler = std::thread::spawn(move || {
        let mut text = String::new();
        if let Some(mut strom) = stderr {
            let _ = strom.read_to_string(&mut text);
        }
        text
    });

    let beginn = Instant::now();
    let status = loop {
        match kind.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {}
            Err(fehler) => {
                let _ = kind.kill();
                let _ = kind.wait();
                return Err(CliFehler::Blender {
                    text: fehler.to_string(),
                });
            }
        }
        if beginn.elapsed() >= frist {
            let _ = kind.kill();
            let _ = kind.wait();
            break None;
        }
        std::thread::sleep(TAKT);
    };

    let aus = leser_aus.join().unwrap_or_default();
    let fehler_aus = leser_fehler.join().unwrap_or_default();
    if status.is_none() {
        return Err(CliFehler::Zeitlimit {
            sekunden: frist.as_secs_f64(),
        });
    }
    ausgabe_lesen(&aus, &fehler_aus)
}

/// Die Marke im Ausgang suchen (`run_blender_cli`, zweite Hälfte).
pub fn ausgabe_lesen(stdout: &str, stderr: &str) -> Result<Map<String, Value>, CliFehler> {
    for zeile in stdout.lines() {
        if let Some(rest) = zeile.strip_prefix(ERGEBNIS_MARKE) {
            let wert: Value = serde_json::from_str(rest).map_err(|fehler| CliFehler::Blender {
                text: fehler.to_string(),
            })?;
            return match wert {
                Value::Object(objekt) => Ok(objekt),
                anderes => Err(CliFehler::KeinObjekt {
                    text: format!("{anderes:?}"),
                }),
            };
        }
        if let Some(rest) = zeile.strip_prefix(FEHLER_MARKE) {
            let text: String =
                serde_json::from_str(rest).unwrap_or_else(|_| rest.trim().to_string());
            return Err(CliFehler::Blender { text });
        }
    }
    Err(CliFehler::OhneAntwort {
        stdout: stdout.to_string(),
        stderr: stderr.to_string(),
    })
}

/// Der Pfad, unter dem eine Sicherungskopie landet: `…_mcp_0001.blend`.
///
/// Die erste freie Nummer gewinnt; vorhandene Dateien werden nie angefasst.
pub fn freier_nummern_pfad(datei: &Path) -> Result<PathBuf, CliFehler> {
    let ordner = datei.parent().unwrap_or(Path::new("."));
    let stamm = datei
        .file_stem()
        .map(|stamm| stamm.to_string_lossy().into_owned())
        .unwrap_or_default();
    let endung = datei
        .extension()
        .map(|endung| format!(".{}", endung.to_string_lossy()))
        .unwrap_or_default();
    for nummer in 1..MAX_NUMMERN {
        let kandidat = ordner.join(format!("{stamm}_mcp_{nummer:04}{endung}"));
        if !kandidat.exists() {
            return Ok(kandidat);
        }
    }
    Err(CliFehler::Blender {
        text: format!(
            "Could not find an unused numbered path for '{}'",
            datei.display()
        ),
    })
}

/// Pfad auflösen wie `os.path.realpath`: Symbole und `..` weg, ohne dass die
/// Datei dafür existieren muss.
pub fn echter_pfad(pfad: &str) -> PathBuf {
    let als_pfad = PathBuf::from(pfad);
    if let Ok(aufgeloest) = std::fs::canonicalize(&als_pfad) {
        return aufgeloest;
    }
    // Nicht vorhanden: den nächsten vorhandenen Vorfahren auflösen und den
    // Rest normalisiert anhängen. So wird aus `/var/…` auch dann
    // `/private/var/…`, wenn die Datei selbst noch fehlt.
    let absolut = if als_pfad.is_absolute() {
        als_pfad.clone()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(&als_pfad)
    };
    let mut rest: Vec<std::ffi::OsString> = Vec::new();
    let mut vorfahr = absolut.clone();
    loop {
        if let Ok(mut aufgeloest) = std::fs::canonicalize(&vorfahr) {
            for teil in rest.iter().rev() {
                aufgeloest.push(teil);
            }
            return normalisiere(&aufgeloest);
        }
        let Some(eltern) = vorfahr.parent() else {
            break;
        };
        if let Some(letzte) = vorfahr.components().next_back() {
            rest.push(letzte.as_os_str().to_os_string());
        }
        vorfahr = eltern.to_path_buf();
    }
    normalisiere(&absolut)
}

/// `..` und `.` aus einem Pfad entfernen, ohne das Dateisystem zu fragen.
fn normalisiere(pfad: &Path) -> PathBuf {
    let mut teile: Vec<std::ffi::OsString> = Vec::new();
    for teil in pfad.components() {
        match teil {
            std::path::Component::ParentDir => {
                teile.pop();
            }
            std::path::Component::CurDir => {}
            anderes => teile.push(anderes.as_os_str().to_os_string()),
        }
    }
    teile.iter().collect()
}

/// Räumt eine Sicherungskopie beim Verlassen ab – auch bei einem Fehler.
struct Aufraeumer(Option<PathBuf>);

impl Drop for Aufraeumer {
    fn drop(&mut self) {
        if let Some(pfad) = self.0.take() {
            let _ = std::fs::remove_file(pfad);
        }
    }
}

/// Mit einer `.blend`-Datei arbeiten, die den Stand des laufenden Blender hat
/// (`synced_blend_for_cli`).
///
/// Hat ein laufendes Blender dieselbe Datei mit ungesicherten Änderungen offen,
/// wird eine numerierte Kopie gesichert, *f* bekommt sie, und danach wird sie
/// gelöscht. Ohne laufendes Blender oder ohne Änderungen bleibt der Pfad, wie
/// er ist.
pub fn mit_synchronem_blend<T, F>(
    ziel: &Ziel,
    blend_file: &str,
    f: F,
) -> Result<T, crate::fehler::Fehler>
where
    F: FnOnce(&str) -> Result<T, crate::fehler::Fehler>,
{
    let abfrage = "import bpy, os\nresult = {\"is_dirty\": bpy.data.is_dirty, \"filepath\": bpy.data.filepath}\n";
    let antwort = match addon::senden(ziel, abfrage, true) {
        Ok(antwort) => antwort,
        // Kein laufendes Blender: die Datei auf der Platte ist der Stand.
        Err(_) => return f(blend_file),
    };
    antwort.pruefe_ok()?;

    let ergebnis = antwort.ergebnis()?;
    let schmutzig = ergebnis
        .get("is_dirty")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let offen = ergebnis
        .get("filepath")
        .and_then(Value::as_str)
        .unwrap_or_default();

    if offen.is_empty() || echter_pfad(blend_file) != echter_pfad(offen) || !schmutzig {
        return f(blend_file);
    }

    let kopie = freier_nummern_pfad(Path::new(blend_file))?;
    let sicherung = format!(
        "import bpy\nbpy.ops.wm.save_as_mainfile(filepath={}, copy=True)\n",
        crate::python::text_repr(&kopie.to_string_lossy())
    );
    let antwort = addon::senden(ziel, &sicherung, true)?;
    antwort.pruefe_ok()?;

    // Der Aufräumer löscht die Kopie beim Verlassen – auch bei einem Fehler.
    let _aufraeumer = Aufraeumer(Some(kopie.clone()));
    f(&kopie.to_string_lossy())
}

/// Die Namen der Umgebungsvariablen dieses Werkzeugs, für `testen` und die
/// Fehlermeldung.
pub fn umgebung() -> BTreeMap<&'static str, &'static str> {
    BTreeMap::from([
        ("BLENDER_MCP_HOST", "mcp_host"),
        ("BLENDER_MCP_PORT", "mcp_port"),
        ("BLENDER_PATH", "path"),
        ("BLENDER_EXECUTE_CODE", "execute_code"),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn das_geruest_ist_das_der_vorlage() {
        let text = geruest("result = {'a': 1}");
        assert!(text.starts_with("import json\ntry:\n"), "{text}");
        assert!(text.contains("_ns = {'result': {}}"), "{text}");
        // Ein Code mit `'` und ohne `"` steht in doppelten Anfuehrungszeichen,
        // genau wie `repr()` ihn schreibt.
        assert!(text.contains("exec(\"result = {'a': 1}\", _ns)"), "{text}");
        assert!(
            text.contains("print(\"__BLMCP_RESULT__\" + json.dumps(_result, default=repr))"),
            "{text}"
        );
        assert!(
            text.contains("print(\"__BLMCP_ERROR__\" + json.dumps(str(ex)))"),
            "{text}"
        );
        assert!(text.contains("`result = {\"key\": value}`"), "{text}");
    }

    #[test]
    fn die_antwort_wird_an_der_marke_gelesen() {
        let aus = ausgabe_lesen(
            "Blender 5.1\nalias mesh\n__BLMCP_RESULT__{\"objects\": 3}\n",
            "",
        )
        .unwrap();
        assert_eq!(aus.get("objects"), Some(&Value::from(3)));

        let fehler = ausgabe_lesen("__BLMCP_ERROR__\"kaputt\"\n", "").unwrap_err();
        assert_eq!(
            fehler,
            CliFehler::Blender {
                text: "kaputt".into()
            }
        );

        let fehler = ausgabe_lesen("gar nichts\n", "irgendwas").unwrap_err();
        match fehler {
            CliFehler::OhneAntwort { stdout, stderr } => {
                assert!(stdout.contains("gar nichts"), "{stdout}");
                assert!(stderr.contains("irgendwas"), "{stderr}");
            }
            anderes => panic!("unerwartet: {anderes:?}"),
        }
    }

    #[test]
    fn ein_nicht_objekt_ist_ein_fehler() {
        let fehler = ausgabe_lesen("__BLMCP_RESULT__[1, 2]\n", "").unwrap_err();
        assert!(matches!(fehler, CliFehler::KeinObjekt { .. }), "{fehler:?}");
    }

    #[test]
    fn die_erste_marke_gewinnt() {
        let aus = ausgabe_lesen(
            "__BLMCP_RESULT__{\"a\": 1}\n__BLMCP_RESULT__{\"a\": 2}\n",
            "",
        )
        .unwrap();
        assert_eq!(aus.get("a"), Some(&Value::from(1)));
    }

    #[test]
    fn freie_nummern_ueberspringen_vorhandenes() {
        let ordner = tempfile::tempdir().unwrap();
        let datei = ordner.path().join("szene.blend");
        std::fs::write(&datei, b"").unwrap();
        assert_eq!(
            freier_nummern_pfad(&datei).unwrap(),
            ordner.path().join("szene_mcp_0001.blend")
        );
        std::fs::write(ordner.path().join("szene_mcp_0001.blend"), b"").unwrap();
        assert_eq!(
            freier_nummern_pfad(&datei).unwrap(),
            ordner.path().join("szene_mcp_0002.blend")
        );
    }

    #[test]
    fn der_echte_pfad_loest_punkte_auf() {
        let ordner = tempfile::tempdir().unwrap();
        let datei = ordner.path().join("a.blend");
        std::fs::write(&datei, b"").unwrap();
        let mit_punkten = ordner.path().join("unter").join("..").join("a.blend");
        assert_eq!(
            echter_pfad(&mit_punkten.to_string_lossy()),
            echter_pfad(&datei.to_string_lossy())
        );
        // Auch ohne die Datei bleibt ein Pfad übrig, der vergleichbar ist.
        let fehlt = ordner.path().join("gibtsnicht").join("..").join("a.blend");
        assert_eq!(
            echter_pfad(&fehlt.to_string_lossy()),
            echter_pfad(&datei.to_string_lossy())
        );
    }

    #[test]
    fn ohne_einstellung_wird_gesucht_und_die_einstellung_gewinnt() {
        assert_eq!(
            blender_pfad(Some("/eigenes/blender")),
            PathBuf::from("/eigenes/blender")
        );
        // Ein leerer Wert zählt nicht als Angabe.
        let gefunden = blender_pfad(Some("   "));
        assert!(!gefunden.as_os_str().is_empty());
    }

    #[test]
    fn die_ueblichen_orte_sind_eine_feste_liste() {
        let orte = uebliche_orte();
        assert!(orte.contains(&PathBuf::from("/usr/bin/blender")));
        assert!(orte
            .iter()
            .any(|ort| ort.to_string_lossy().contains("Blender.app")));
    }

    #[test]
    fn die_umgebung_nennt_die_vier_namen() {
        let umgebung = umgebung();
        assert_eq!(umgebung.get("BLENDER_MCP_HOST"), Some(&"mcp_host"));
        assert_eq!(umgebung.get("BLENDER_MCP_PORT"), Some(&"mcp_port"));
        assert_eq!(umgebung.get("BLENDER_PATH"), Some(&"path"));
        assert_eq!(umgebung.get("BLENDER_EXECUTE_CODE"), Some(&"execute_code"));
    }
}
