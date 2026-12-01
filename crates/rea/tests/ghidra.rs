// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Ghidra und das JDK auf Abruf (Aufgabe 21).
//!
//! **Kein Test lädt etwas Echtes.** Ein kleiner HTTP-Server im Test liefert
//! winzige Archive aus; die Lock-Datei dazu entsteht im Test mit den Summen
//! dieser Archive. Geprüft wird, was schiefgehen kann: falsche Prüfsumme,
//! abgebrochener Download, Abbruch durch den Aufrufer — und dass am Ende nur
//! unter `QUIVER_TOOL_DATA` etwas liegt.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use quiver_rea::ablage::Orte;
use quiver_rea::ghidra::sperre::{Datei, Ghidra, Jdk, JdkDatei, Sperre};
use quiver_rea::ghidra::{self, Auftrag};
use sha2::{Digest, Sha256};

const ZIEL: &str = "darwin-aarch64";

/// Ein ZIP mit dem, was `ghidra_vollstaendig` verlangt.
fn ghidra_zip(wurzel: &str) -> Vec<u8> {
    let mut puffer = std::io::Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut puffer);
        for name in [
            format!("{wurzel}/support/analyzeHeadless"),
            format!("{wurzel}/support/analyzeHeadless.bat"),
            format!("{wurzel}/Ghidra/application.properties"),
            format!("{wurzel}/ghidraRun"),
        ] {
            zip.start_file(
                name,
                zip::write::SimpleFileOptions::default()
                    .compression_method(zip::CompressionMethod::Deflated)
                    .unix_permissions(0o755),
            )
            .unwrap();
            zip.write_all(b"# attrappe\n").unwrap();
        }
        zip.finish().unwrap();
    }
    puffer.into_inner()
}

/// Ein tar.gz mit dem, was `jdk_vollstaendig` verlangt.
fn jdk_tar_gz(wurzel: &str) -> Vec<u8> {
    let mut puffer = Vec::new();
    {
        let mut tar = tar::Builder::new(&mut puffer);
        for name in [
            format!("{wurzel}/bin/java"),
            format!("{wurzel}/bin/java.exe"),
            format!("{wurzel}/release"),
        ] {
            let inhalt = b"# attrappe\n";
            let mut kopf = tar::Header::new_gnu();
            kopf.set_size(inhalt.len() as u64);
            kopf.set_mode(0o755);
            kopf.set_cksum();
            tar.append_data(&mut kopf, name, &inhalt[..]).unwrap();
        }
        tar.finish().unwrap();
    }

    let mut gepackt = Vec::new();
    {
        let mut gz = flate2::write::GzEncoder::new(&mut gepackt, flate2::Compression::fast());
        gz.write_all(&puffer).unwrap();
        gz.finish().unwrap();
    }
    gepackt
}

fn summe(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Ein HTTP-Server, der die beiden Dateien ausliefert.
///
/// Die Annahme läuft nicht blockierend (der Faden endet nach einer Minute von
/// selbst), der **Verbindungs**-Socket danach ausdrücklich blockierend mit
/// Zeitlimit: auf macOS erbt ein angenommener Socket sonst `O_NONBLOCK`, und
/// dann liest der Server je nach Timing eine leere Anfrage — genau das hat
/// diesen Test anfangs flattern lassen.
fn server(ghidra: Vec<u8>, jdk: Vec<u8>) -> (u16, std::thread::JoinHandle<()>) {
    let hoerer = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = hoerer.local_addr().unwrap().port();
    hoerer.set_nonblocking(true).unwrap();

    let faden = std::thread::spawn(move || {
        let beginn = std::time::Instant::now();
        loop {
            if beginn.elapsed() > std::time::Duration::from_secs(60) {
                return;
            }
            let Ok((mut strom, _)) = hoerer.accept() else {
                std::thread::sleep(std::time::Duration::from_millis(10));
                continue;
            };
            let _ = strom.set_nonblocking(false);
            let _ = strom.set_read_timeout(Some(std::time::Duration::from_secs(10)));
            let anfrage = kopfzeilen_lesen(&mut strom);
            let antwort: &[u8] = if anfrage.contains("ghidra.zip") {
                &ghidra
            } else if anfrage.contains("jdk.tar.gz") {
                &jdk
            } else {
                b""
            };
            let kopf = if antwort.is_empty() {
                "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    .to_string()
            } else {
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    antwort.len()
                )
            };
            let _ = strom.write_all(kopf.as_bytes());
            let _ = strom.write_all(antwort);
            let _ = strom.flush();
        }
    });
    (port, faden)
}

/// Lesen, bis die Kopfzeilen vollständig sind.
fn kopfzeilen_lesen(strom: &mut std::net::TcpStream) -> String {
    let mut puffer = Vec::new();
    let mut block = [0u8; 1024];
    loop {
        match strom.read(&mut block) {
            Ok(0) => break,
            Ok(gelesen) => {
                puffer.extend_from_slice(&block[..gelesen]);
                if puffer.windows(4).any(|fenster| fenster == b"\r\n\r\n") {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    String::from_utf8_lossy(&puffer).to_string()
}

/// Ein Server, der nur die Hälfte schickt und dann zumacht.
fn abbrechender_server() -> (u16, std::thread::JoinHandle<()>) {
    let hoerer = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = hoerer.local_addr().unwrap().port();
    let faden = std::thread::spawn(move || {
        if let Ok((mut strom, _)) = hoerer.accept() {
            let _ = strom.set_nonblocking(false);
            let _ = strom.set_read_timeout(Some(std::time::Duration::from_secs(10)));
            let mut puffer = [0u8; 4096];
            let _ = strom.read(&mut puffer);
            let _ = strom.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Length: 1048576\r\nConnection: close\r\n\r\n",
            );
            let _ = strom.write_all(&[0u8; 64]);
            let _ = strom.flush();
        }
    });
    (port, faden)
}

fn lock(port: u16, ghidra_bytes: &[u8], jdk_bytes: &[u8], ghidra_version: &str) -> Sperre {
    let mut dateien = BTreeMap::new();
    dateien.insert(
        ZIEL.to_string(),
        JdkDatei {
            version: "21.0.13+9".to_string(),
            name: "jdk.tar.gz".to_string(),
            url: format!("http://127.0.0.1:{port}/jdk.tar.gz"),
            bytes: jdk_bytes.len() as u64,
            sha256: summe(jdk_bytes),
        },
    );
    Sperre {
        hinweis: "Test".to_string(),
        ghidra: Ghidra {
            version: ghidra_version.to_string(),
            tag: format!("Ghidra_{ghidra_version}_build"),
            freigabe: "2026-10-22".to_string(),
            datei: Datei {
                name: "ghidra.zip".to_string(),
                url: format!("http://127.0.0.1:{port}/ghidra.zip"),
                bytes: ghidra_bytes.len() as u64,
                sha256: summe(ghidra_bytes),
            },
        },
        jdk: Jdk {
            major: 21,
            fassungen: vec!["21.0.13+9".to_string()],
            dateien,
        },
    }
}

fn orte(ordner: &std::path::Path) -> Orte {
    Orte::aus_werten(Some(ordner.display().to_string()), None, None, None).unwrap()
}

fn argumente(confirm: bool) -> serde_json::Value {
    serde_json::json!({ "confirm": confirm })
}

/// Alle Pfade unterhalb von `wurzel` (relativ), ohne den Inhalt selbst.
fn baum(wurzel: &std::path::Path) -> Vec<String> {
    let mut liste = Vec::new();
    let mut stapel = vec![wurzel.to_path_buf()];
    while let Some(ordner) = stapel.pop() {
        let Ok(eintraege) = std::fs::read_dir(&ordner) else {
            continue;
        };
        for eintrag in eintraege.flatten() {
            let pfad = eintrag.path();
            let relativ = pfad.strip_prefix(wurzel).unwrap().display().to_string();
            liste.push(relativ);
            if pfad.is_dir() {
                stapel.push(pfad);
            }
        }
    }
    liste.sort();
    liste
}

#[test]
fn ohne_confirm_nur_der_plan() {
    let ziel = tempfile::tempdir().unwrap();
    let ghidra_bytes = ghidra_zip("ghidra_12.2_PUBLIC");
    let jdk_bytes = jdk_tar_gz("jdk-21.0.13+9");
    let (port, _faden) = server(ghidra_bytes.clone(), jdk_bytes.clone());
    let sperre = lock(port, &ghidra_bytes, &jdk_bytes, "12.2");
    let auftrag = Auftrag {
        sperre: &sperre,
        ziel: ZIEL,
    };
    let orte = orte(ziel.path());
    let abbruch = AtomicBool::new(false);
    let melden = |_: f64, _: f64, _: &str| {};

    let text = ghidra::ausfuehren_mit(
        "ghidra_install",
        &argumente(false),
        &orte,
        &auftrag,
        &abbruch,
        &melden,
    )
    .unwrap();

    assert!(text.contains("ghidra.zip"), "text: {text}");
    assert!(text.contains(&sperre.ghidra.datei.sha256), "text: {text}");
    assert!(text.contains("127.0.0.1"), "text: {text}");
    assert!(text.contains("confirm"));
    // Nichts angelegt, nichts geladen.
    assert!(
        baum(ziel.path()).is_empty(),
        "angelegt: {:?}",
        baum(ziel.path())
    );
}

#[test]
fn mit_stimmender_summe_wird_installiert() {
    let ziel = tempfile::tempdir().unwrap();
    let ghidra_bytes = ghidra_zip("ghidra_12.2_PUBLIC");
    let jdk_bytes = jdk_tar_gz("jdk-21.0.13+9");
    let (port, _faden) = server(ghidra_bytes.clone(), jdk_bytes.clone());
    let sperre = lock(port, &ghidra_bytes, &jdk_bytes, "12.2");
    let auftrag = Auftrag {
        sperre: &sperre,
        ziel: ZIEL,
    };
    let orte = orte(ziel.path());
    let abbruch = AtomicBool::new(false);
    let gemeldet = std::sync::Arc::new(std::sync::Mutex::new(Vec::<f64>::new()));
    let sammeln = Arc::clone(&gemeldet);
    let melden = move |wert: f64, _gesamt: f64, _text: &str| {
        sammeln.lock().unwrap().push(wert);
    };

    let text = ghidra::ausfuehren_mit(
        "ghidra_install",
        &argumente(true),
        &orte,
        &auftrag,
        &abbruch,
        &melden,
    )
    .unwrap();

    assert!(text.contains("Ghidra 12.2"), "text: {text}");
    // Ghidra liegt ausgepackt dort, wo GHIDRA_INSTALL_DIR hinzeigt.
    let ghidra_home = orte.ghidra().join("12.2");
    assert!(
        ghidra::ghidra_vollstaendig(&ghidra_home),
        "{} fehlt",
        ghidra_home.display()
    );
    // Das JDK ebenso, mit bin/java.
    let jdk_home = orte.jdk().join("21.0.13+9");
    assert!(
        ghidra::jdk_vollstaendig(&jdk_home),
        "{} fehlt",
        jdk_home.display()
    );
    // Der Fortschritt ist gestiegen und endet bei 100.
    let werte = gemeldet.lock().unwrap();
    assert!(werte.len() > 2, "kaum Fortschritt: {werte:?}");
    assert_eq!(werte.last().copied(), Some(100.0));
    // Der Zwischenordner ist leer: nichts Halbes bleibt liegen.
    assert!(
        baum(&orte.abholung()).is_empty(),
        "in der Abholung liegt: {:?}",
        baum(&orte.abholung())
    );
}

#[test]
fn eine_falsche_summe_bricht_ab_und_laesst_nichts_liegen() {
    let ziel = tempfile::tempdir().unwrap();
    let ghidra_bytes = ghidra_zip("ghidra_12.2_PUBLIC");
    let jdk_bytes = jdk_tar_gz("jdk-21.0.13+9");
    let (port, _faden) = server(ghidra_bytes.clone(), jdk_bytes.clone());
    let mut sperre = lock(port, &ghidra_bytes, &jdk_bytes, "12.2");
    sperre.ghidra.datei.sha256 = "0".repeat(64);
    let auftrag = Auftrag {
        sperre: &sperre,
        ziel: ZIEL,
    };
    let orte = orte(ziel.path());
    let abbruch = AtomicBool::new(false);
    let melden = |_: f64, _: f64, _: &str| {};

    let fehler = ghidra::ausfuehren_mit(
        "ghidra_install",
        &argumente(true),
        &orte,
        &auftrag,
        &abbruch,
        &melden,
    )
    .unwrap_err();

    assert!(fehler.contains("Prüfsumme"), "fehler: {fehler}");
    assert!(!orte.ghidra().join("12.2").exists());
    assert!(!orte.jdk().join("21.0.13+9").exists());
    assert!(
        baum(&orte.abholung()).is_empty(),
        "{:?}",
        baum(&orte.abholung())
    );
}

#[test]
fn ein_abgebrochener_download_laesst_nichts_liegen() {
    let ziel = tempfile::tempdir().unwrap();
    let (port, faden) = abbrechender_server();
    let sperre = lock(port, b"egal", b"egal", "12.2");
    let auftrag = Auftrag {
        sperre: &sperre,
        ziel: ZIEL,
    };
    let orte = orte(ziel.path());
    let abbruch = AtomicBool::new(false);
    let melden = |_: f64, _: f64, _: &str| {};

    let fehler = ghidra::ausfuehren_mit(
        "ghidra_install",
        &argumente(true),
        &orte,
        &auftrag,
        &abbruch,
        &melden,
    )
    .unwrap_err();
    let _ = faden.join();

    assert!(!orte.ghidra().join("12.2").exists());
    assert!(
        baum(&orte.abholung()).is_empty(),
        "{:?}",
        baum(&orte.abholung())
    );
    // Ein Hinweis auf den Abbruch muss es sein, nicht ein stummes Ende.
    assert!(
        fehler.contains("abgebrochen") || fehler.contains("Verbindung"),
        "fehler: {fehler}"
    );
}

#[test]
fn ein_abbruch_durch_den_aufrufer_haelt_an() {
    let ziel = tempfile::tempdir().unwrap();
    let ghidra_bytes = ghidra_zip("ghidra_12.2_PUBLIC");
    let jdk_bytes = jdk_tar_gz("jdk-21.0.13+9");
    let (port, _faden) = server(ghidra_bytes.clone(), jdk_bytes.clone());
    let sperre = lock(port, &ghidra_bytes, &jdk_bytes, "12.2");
    let auftrag = Auftrag {
        sperre: &sperre,
        ziel: ZIEL,
    };
    let orte = orte(ziel.path());
    let abbruch = AtomicBool::new(true);
    let melden = |_: f64, _: f64, _: &str| {};

    let fehler = ghidra::ausfuehren_mit(
        "ghidra_install",
        &argumente(true),
        &orte,
        &auftrag,
        &abbruch,
        &melden,
    )
    .unwrap_err();
    assert!(fehler.contains("abgebrochen"), "fehler: {fehler}");
    assert!(!orte.ghidra().join("12.2").exists());
    assert!(
        baum(&orte.abholung()).is_empty(),
        "{:?}",
        baum(&orte.abholung())
    );
}

#[test]
fn alles_liegt_nur_unter_quiver_tool_data() {
    let ziel = tempfile::tempdir().unwrap();
    let daten = ziel.path().join("daten");
    std::fs::create_dir_all(&daten).unwrap();
    let ghidra_bytes = ghidra_zip("ghidra_12.2_PUBLIC");
    let jdk_bytes = jdk_tar_gz("jdk-21.0.13+9");
    let (port, _faden) = server(ghidra_bytes.clone(), jdk_bytes.clone());
    let sperre = lock(port, &ghidra_bytes, &jdk_bytes, "12.2");
    let auftrag = Auftrag {
        sperre: &sperre,
        ziel: ZIEL,
    };
    let orte = orte(&daten);
    let abbruch = AtomicBool::new(false);
    let melden = |_: f64, _: f64, _: &str| {};

    ghidra::ausfuehren_mit(
        "ghidra_install",
        &argumente(true),
        &orte,
        &auftrag,
        &abbruch,
        &melden,
    )
    .unwrap();

    // Im temporären Elternordner steht neben „daten“ nichts.
    let oben: Vec<_> = std::fs::read_dir(ziel.path())
        .unwrap()
        .flatten()
        .map(|eintrag| eintrag.file_name().to_string_lossy().to_string())
        .collect();
    assert_eq!(oben, vec!["daten".to_string()], "oben liegt: {oben:?}");
}

#[test]
fn ein_versionswechsel_entfernt_die_alte_fassung() {
    let ziel = tempfile::tempdir().unwrap();
    let ghidra_bytes = ghidra_zip("ghidra_12.2_PUBLIC");
    let jdk_bytes = jdk_tar_gz("jdk-21.0.13+9");
    let (port, _faden) = server(ghidra_bytes.clone(), jdk_bytes.clone());
    let orte = orte(ziel.path());
    let abbruch = AtomicBool::new(false);
    let melden = |_: f64, _: f64, _: &str| {};

    // Erste Fassung: 12.1.4.
    let alt = lock(port, &ghidra_bytes, &jdk_bytes, "12.1.4");
    ghidra::ausfuehren_mit(
        "ghidra_install",
        &argumente(true),
        &orte,
        &Auftrag {
            sperre: &alt,
            ziel: ZIEL,
        },
        &abbruch,
        &melden,
    )
    .unwrap();
    assert!(orte.ghidra().join("12.1.4").is_dir());

    // Neue Fassung: 12.2. Danach bleibt nur die neue stehen.
    let neu = lock(port, &ghidra_bytes, &jdk_bytes, "12.2");
    ghidra::ausfuehren_mit(
        "ghidra_install",
        &argumente(true),
        &orte,
        &Auftrag {
            sperre: &neu,
            ziel: ZIEL,
        },
        &abbruch,
        &melden,
    )
    .unwrap();

    assert!(orte.ghidra().join("12.2").is_dir());
    assert!(
        !orte.ghidra().join("12.1.4").exists(),
        "die alte Fassung liegt noch da"
    );
}

#[test]
fn uninstall_entfernt_beides() {
    let ziel = tempfile::tempdir().unwrap();
    let ghidra_bytes = ghidra_zip("ghidra_12.2_PUBLIC");
    let jdk_bytes = jdk_tar_gz("jdk-21.0.13+9");
    let (port, _faden) = server(ghidra_bytes.clone(), jdk_bytes.clone());
    let sperre = lock(port, &ghidra_bytes, &jdk_bytes, "12.2");
    let orte = orte(ziel.path());
    let abbruch = AtomicBool::new(false);
    let melden = |_: f64, _: f64, _: &str| {};
    let auftrag = Auftrag {
        sperre: &sperre,
        ziel: ZIEL,
    };

    ghidra::ausfuehren_mit(
        "ghidra_install",
        &argumente(true),
        &orte,
        &auftrag,
        &abbruch,
        &melden,
    )
    .unwrap();
    assert!(orte.ghidra().exists());

    // Ohne `confirm` wird nichts entfernt.
    let text = ghidra::ausfuehren_mit(
        "ghidra_uninstall",
        &argumente(false),
        &orte,
        &auftrag,
        &abbruch,
        &melden,
    )
    .unwrap();
    assert!(text.contains("Nichts entfernt"), "text: {text}");
    assert!(orte.ghidra().exists());

    let text = ghidra::ausfuehren_mit(
        "ghidra_uninstall",
        &argumente(true),
        &orte,
        &auftrag,
        &abbruch,
        &melden,
    )
    .unwrap();
    assert!(text.contains("entfernt"), "text: {text}");
    assert!(!orte.ghidra().exists());
    assert!(!orte.jdk().exists());
}

#[test]
fn status_ohne_installation_sagt_was_fehlt() {
    let ziel = tempfile::tempdir().unwrap();
    let ghidra_bytes = ghidra_zip("ghidra_12.2_PUBLIC");
    let jdk_bytes = jdk_tar_gz("jdk-21.0.13+9");
    let sperre = lock(9, &ghidra_bytes, &jdk_bytes, "12.2");
    let orte = orte(ziel.path());
    let auftrag = Auftrag {
        sperre: &sperre,
        ziel: ZIEL,
    };

    let text = ghidra::status_text(&orte, &auftrag);
    assert!(text.contains("nicht installiert"), "text: {text}");
    assert!(text.contains("nein"), "text: {text}");
    assert!(text.contains("ghidra_install"), "text: {text}");
    // Und die feste Fassung steht darin.
    assert!(text.contains("12.2"));
    assert!(text.contains("21.0.13+9"));
}
