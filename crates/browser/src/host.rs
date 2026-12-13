// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Der Native Host: der Browser startet `quiver-browser` mit der Herkunft der
//! Erweiterung als erstem Argument (`chrome-extension://<id>/`). Der Host
//! spricht auf stdin/stdout Native Messaging mit der Erweiterung und lauscht
//! am Treffpunkt auf MCP-Prozesse ([`crate::bruecke`]).
//!
//! Mehrere MCP-Prozesse dürfen gleichzeitig verbunden sein (zwei Agenten);
//! der Host vergibt eigene IDs und ordnet die Antworten zu. Endet stdin – der
//! Browser ist zu oder die Erweiterung neu geladen –, räumt er Socket und
//! Info-Datei weg und endet.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use interprocess::local_socket::tokio::{prelude::*, Stream};
use interprocess::local_socket::ListenerOptions;
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::{mpsc, Mutex};

use crate::bruecke::{Info, SocketName};
use crate::nachricht;
use crate::orte::{Socket, Treffpunkt, ERWEITERUNGS_ID};

/// Ist dieser Aufruf ein Start durch den Browser?
pub fn ist_host_aufruf(args: &[String]) -> bool {
    args.first()
        .is_some_and(|erstes| erstes.starts_with("chrome-extension://"))
}

/// Stammt der Aufruf von **unserer** Erweiterung? (Der Browser prüft das
/// schon über `allowed_origins`; doppelt hält besser.)
pub fn herkunft_erlaubt(args: &[String]) -> bool {
    args.first().is_some_and(|erstes| {
        erstes.trim_end_matches('/') == format!("chrome-extension://{ERWEITERUNGS_ID}")
    })
}

type Offen = Arc<Mutex<HashMap<u64, (mpsc::UnboundedSender<String>, Value)>>>;

/// Den Host mit stdin/stdout des Prozesses laufen lassen.
pub async fn laufen(treffpunkt: Treffpunkt) -> std::process::ExitCode {
    match laufen_mit(tokio::io::stdin(), tokio::io::stdout(), treffpunkt).await {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(fehler) => {
            eprintln!("quiver-browser (Host): {fehler}");
            std::process::ExitCode::FAILURE
        }
    }
}

/// Der Host über beliebige Ströme (Tests).
pub async fn laufen_mit<R, W>(eingang: R, ausgang: W, treffpunkt: Treffpunkt) -> anyhow::Result<()>
where
    R: AsyncRead + Unpin + Send + 'static,
    W: AsyncWrite + Unpin + Send + 'static,
{
    let socket = match &treffpunkt.socket {
        Socket::Datei(pfad) => SocketName::Datei(kurzer_socket(pfad)),
        // Eine Pipe je Host-Prozess: läuft ein zweiter Browser, nimmt er
        // dem ersten nicht den Namen weg. Die Info-Datei sagt, welcher gilt.
        Socket::Pipe(name) => SocketName::Pipe(format!("{name}-{}", std::process::id())),
    };
    if let Some(ordner) = treffpunkt.ordner() {
        std::fs::create_dir_all(ordner)?;
        quiver_tools_kern::rechte::setzen(ordner, 0o700)?;
    }
    if let SocketName::Datei(pfad) = &socket {
        // Ein Socket von einem abgestürzten Host blockiert sonst den Namen.
        let _ = std::fs::remove_file(pfad);
    }
    let horcher = ListenerOptions::new().name(socket.name()?).create_tokio()?;
    let info = Info {
        socket: socket.clone(),
        token: crate::bruecke::token(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        pid: std::process::id(),
    };
    info_schreiben(&treffpunkt.info, &info)?;

    let ausgang = Arc::new(Mutex::new(ausgang));
    let offen: Offen = Arc::new(Mutex::new(HashMap::new()));
    let naechste = Arc::new(AtomicU64::new(1));

    let annehmen = {
        let ausgang = ausgang.clone();
        let offen = offen.clone();
        let token = info.token.clone();
        tokio::spawn(async move {
            loop {
                let Ok(strom) = horcher.accept().await else {
                    continue;
                };
                tokio::spawn(kunde(
                    strom,
                    token.clone(),
                    ausgang.clone(),
                    offen.clone(),
                    naechste.clone(),
                ));
            }
        })
    };

    let mut eingang = eingang;
    let ergebnis = loop {
        match nachricht::lesen(&mut eingang).await {
            Ok(Some(nachricht)) => vom_browser(nachricht, &ausgang, &offen).await,
            Ok(None) => break Ok(()),
            Err(fehler) => break Err(anyhow::anyhow!("{fehler}")),
        }
    };

    annehmen.abort();
    // Offene Aufrufe nicht hängen lassen.
    for (_, (kanal, id)) in offen.lock().await.drain() {
        let _ = kanal.send(antwortzeile(
            &id,
            Err(crate::bruecke::Fehler::erweiterung_fehlt()),
        ));
    }
    aufraeumen(&treffpunkt, &socket, &info);
    ergebnis
}

/// Unix-Sockets dürfen höchstens etwa 104 Byte lang sein (macOS 104, Linux
/// 108). Ist der Pfad länger, liegt der Socket unter einem kurzen Namen im
/// Temp-Ordner; die Info-Datei nennt ihn, der Client findet ihn darüber.
pub fn kurzer_socket(pfad: &std::path::Path) -> std::path::PathBuf {
    const GRENZE: usize = 100;
    if pfad.as_os_str().len() <= GRENZE {
        return pfad.to_path_buf();
    }
    use sha2::Digest;
    let summe = sha2::Sha256::digest(pfad.to_string_lossy().as_bytes());
    let kurz: String = summe.iter().take(6).map(|b| format!("{b:02x}")).collect();
    std::env::temp_dir().join(format!("qvb-{kurz}.sock"))
}

/// Info-Datei: erst die leere Datei mit engen Rechten, dann der Inhalt.
fn info_schreiben(pfad: &std::path::Path, info: &Info) -> std::io::Result<()> {
    std::fs::write(pfad, b"")?;
    quiver_tools_kern::rechte::setzen(pfad, 0o600)?;
    std::fs::write(pfad, serde_json::to_vec(info)?)
}

/// Nur wegräumen, was noch uns gehört (ein neuer Host kann schon laufen).
fn aufraeumen(treffpunkt: &Treffpunkt, socket: &SocketName, info: &Info) {
    if crate::bruecke::info_lesen(&treffpunkt.info).is_some_and(|jetzt| jetzt.token == info.token) {
        let _ = std::fs::remove_file(&treffpunkt.info);
        if let SocketName::Datei(pfad) = socket {
            let _ = std::fs::remove_file(pfad);
        }
    }
}

/// Eine Nachricht der Erweiterung verteilen.
async fn vom_browser<W: AsyncWrite + Unpin>(
    nachricht: Value,
    ausgang: &Arc<Mutex<W>>,
    offen: &Offen,
) {
    if nachricht.get("art").and_then(Value::as_str) == Some("hallo") {
        let antwort = json!({ "art": "willkommen", "version": env!("CARGO_PKG_VERSION") });
        let _ = nachricht::schreiben(&mut *ausgang.lock().await, &antwort).await;
        return;
    }
    let Some(id) = nachricht.get("id").and_then(Value::as_u64) else {
        return;
    };
    let Some((kanal, kunden_id)) = offen.lock().await.remove(&id) else {
        return;
    };
    let ergebnis = match nachricht.get("fehler") {
        Some(fehler) => Err(serde_json::from_value(fehler.clone())
            .unwrap_or_else(|_| crate::bruecke::Fehler::neu("browser", fehler.to_string()))),
        None => Ok(nachricht.get("ok").cloned().unwrap_or(Value::Null)),
    };
    let _ = kanal.send(antwortzeile(&kunden_id, ergebnis));
}

fn antwortzeile(id: &Value, ergebnis: Result<Value, crate::bruecke::Fehler>) -> String {
    let wert = match ergebnis {
        Ok(ok) => json!({ "id": id, "ok": ok }),
        Err(fehler) => json!({ "id": id, "fehler": fehler }),
    };
    let mut zeile = wert.to_string();
    zeile.push('\n');
    zeile
}

/// Ein MCP-Prozess am Socket.
async fn kunde<W: AsyncWrite + Unpin + Send + 'static>(
    strom: Stream,
    token: String,
    ausgang: Arc<Mutex<W>>,
    offen: Offen,
    naechste: Arc<AtomicU64>,
) {
    let (lesen, mut schreiben) = tokio::io::split(strom);
    let mut lesen = BufReader::new(lesen);
    let (kanal, mut empfang) = mpsc::unbounded_channel::<String>();
    let schreiber = tokio::spawn(async move {
        while let Some(zeile) = empfang.recv().await {
            if schreiben.write_all(zeile.as_bytes()).await.is_err() {
                break;
            }
        }
    });

    let mut zeile = String::new();
    // Erste Zeile: das Token.
    let gemeldet = matches!(lesen.read_line(&mut zeile).await, Ok(n) if n > 0)
        && serde_json::from_str::<Value>(&zeile)
            .ok()
            .and_then(|wert| {
                wert.get("hallo")
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
            .is_some_and(|gesendet| gleich(gesendet.as_bytes(), token.as_bytes()));
    if !gemeldet {
        let _ = kanal.send(
            json!({ "fehler": { "code": "token", "text": "Falsches Token." } }).to_string() + "\n",
        );
        drop(kanal);
        let _ = schreiber.await;
        return;
    }
    let _ =
        kanal.send(json!({ "ok": { "version": env!("CARGO_PKG_VERSION") } }).to_string() + "\n");

    loop {
        zeile.clear();
        match lesen.read_line(&mut zeile).await {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let Ok(anfrage) = serde_json::from_str::<Value>(&zeile) else {
            continue;
        };
        let kunden_id = anfrage.get("id").cloned().unwrap_or(Value::Null);
        let id = naechste.fetch_add(1, Ordering::Relaxed);
        offen
            .lock()
            .await
            .insert(id, (kanal.clone(), kunden_id.clone()));
        let an_browser = json!({
            "id": id,
            "befehl": anfrage.get("befehl").cloned().unwrap_or(Value::Null),
            "args": anfrage.get("args").cloned().unwrap_or(json!({})),
        });
        if let Err(fehler) = nachricht::schreiben(&mut *ausgang.lock().await, &an_browser).await {
            offen.lock().await.remove(&id);
            let _ = kanal.send(antwortzeile(
                &kunden_id,
                Err(crate::bruecke::Fehler::neu("zu_gross", fehler.to_string())),
            ));
        }
    }
    drop(kanal);
    schreiber.abort();
}

/// Vergleich in fester Zeit (das Token ist ein Geheimnis).
fn gleich(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn der_browser_ruft_mit_der_herkunft() {
        let unser = vec![format!("chrome-extension://{ERWEITERUNGS_ID}/")];
        assert!(ist_host_aufruf(&unser));
        assert!(herkunft_erlaubt(&unser));
        // Windows hängt noch --parent-window an.
        let mit_fenster = vec![unser[0].clone(), "--parent-window=0".into()];
        assert!(herkunft_erlaubt(&mit_fenster));
        let fremd = vec!["chrome-extension://abcdefghijklmnopabcdefghijklmnop/".to_string()];
        assert!(ist_host_aufruf(&fremd));
        assert!(!herkunft_erlaubt(&fremd));
        assert!(!ist_host_aufruf(&["eintrag".to_string()]));
    }

    #[test]
    fn zu_lange_socketpfade_werden_kurz() {
        let kurz = std::path::Path::new("/run/user/1000/quiver-browser/bruecke.sock");
        assert_eq!(kurzer_socket(kurz), kurz);
        let lang = std::path::PathBuf::from(format!("/tmp/{}/b.sock", "x".repeat(120)));
        let ersatz = kurzer_socket(&lang);
        assert!(ersatz.as_os_str().len() < 104, "{ersatz:?}");
        assert_eq!(ersatz, kurzer_socket(&lang), "stabil");
    }

    #[test]
    fn token_vergleich() {
        assert!(gleich(b"abc", b"abc"));
        assert!(!gleich(b"abc", b"abd"));
        assert!(!gleich(b"abc", b"ab"));
    }
}
