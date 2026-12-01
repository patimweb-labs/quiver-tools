// SPDX-License-Identifier: GPL-3.0-or-later
//
// Portierung von Blender Lab `blender_mcp` (Blender Authors), GPL-3.0-or-later.

//! Ein Mock-Add-on: TCP, JSON, Null-Byte – die Gegenstelle aus
//! `addon/blender_mcp_addon/mcp_to_blender_server.py`.
//!
//! Es tut so, als wäre es das offizielle Add-on: es nimmt **eine** Verbindung
//! an, liest die Anfrage bis zum Null-Byte, merkt sich den Code und antwortet
//! in der Form des Originals. Kein Test spricht mit einem echten Blender.

#![allow(dead_code)]

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde_json::Value;

/// Was das Mock-Add-on auf eine Anfrage tut.
#[derive(Debug, Clone)]
pub enum Verhalten {
    /// Antwortet mit `status: ok` und diesem `result`.
    Antwort(Value),
    /// Antwortet mit `status: error` und dieser Meldung.
    Fehler(String),
    /// Antwortet mit Bytes, die kein JSON sind.
    Kaputt(String),
    /// Nimmt die Verbindung an und schweigt.
    Schweigen(Duration),
    /// Schickt mehr als die Größengrenze, ohne Null-Byte.
    ZuViel(usize),
}

/// Ein laufendes Mock-Add-on.
pub struct Attrappe {
    pub port: u16,
    empfangene_anfragen: Arc<Mutex<Vec<Value>>>,
}

impl Attrappe {
    /// Startet das Mock-Add-on auf einem freien Port von `127.0.0.1`.
    ///
    /// Jede Anfrage wird nach *verhalten* beantwortet; `None` heißt „die
    /// Standardantwort“ `{"status": "ok", "result": {"ok": true}}`.
    pub fn starten(verhalten: Option<Verhalten>) -> Attrappe {
        let horcher = TcpListener::bind("127.0.0.1:0").expect("Port für die Attrappe");
        let port = horcher.local_addr().unwrap().port();
        let empfangene_anfragen = Arc::new(Mutex::new(Vec::new()));
        let gemerkt = Arc::clone(&empfangene_anfragen);

        thread::spawn(move || {
            for strom in horcher.incoming() {
                let Ok(mut strom) = strom else { break };
                let Ok(anfrage) = lies_anfrage(&mut strom) else {
                    continue;
                };
                gemerkt.lock().unwrap().push(anfrage);
                match verhalten.clone() {
                    None => schreibe(
                        &mut strom,
                        // `status` und `image_base64` im `result` brauchen nur die
                        // Bild-Werkzeuge; die anderen ignorieren beides.
                        &serde_json::json!({
                            "status": "ok",
                            "result": {
                                "ok": true,
                                "status": "ok",
                                "image_base64": "iVBORw0KGgo=",
                            },
                        }),
                    ),
                    Some(Verhalten::Antwort(wert)) => schreibe(&mut strom, &wert),
                    Some(Verhalten::Fehler(meldung)) => schreibe(
                        &mut strom,
                        &serde_json::json!({"status": "error", "message": meldung}),
                    ),
                    Some(Verhalten::Kaputt(text)) => {
                        let _ = strom.write_all(text.as_bytes());
                        let _ = strom.write_all(&[0]);
                    }
                    Some(Verhalten::Schweigen(dauer)) => {
                        thread::sleep(dauer);
                    }
                    Some(Verhalten::ZuViel(bytes)) => {
                        let brocken = vec![b'x'; 65536];
                        let mut geschrieben = 0;
                        while geschrieben < bytes {
                            if strom.write_all(&brocken).is_err() {
                                break;
                            }
                            geschrieben += brocken.len();
                        }
                    }
                }
                let _ = strom.flush();
            }
        });

        Attrappe {
            port,
            empfangene_anfragen,
        }
    }

    /// `host:port` für [`quiver_blender::addon::Ziel`].
    pub fn ziel(&self) -> quiver_blender::addon::Ziel {
        quiver_blender::addon::Ziel {
            host: "127.0.0.1".to_string(),
            port: self.port,
        }
    }

    /// Was bisher ankam.
    pub fn anfragen(&self) -> Vec<Value> {
        self.empfangene_anfragen.lock().unwrap().clone()
    }

    /// Der zuletzt gesendete Python-Code.
    pub fn letzter_code(&self) -> String {
        self.anfragen()
            .last()
            .and_then(|anfrage| anfrage["code"].as_str())
            .unwrap_or_default()
            .to_string()
    }

    /// Wurde `strict_json` gesetzt?
    pub fn letztes_strict_json(&self) -> Option<bool> {
        self.anfragen()
            .last()
            .and_then(|anfrage| anfrage["strict_json"].as_bool())
    }
}

/// Eine Anfrage bis zum Null-Byte lesen.
fn lies_anfrage(strom: &mut TcpStream) -> std::io::Result<Value> {
    let _ = strom.set_read_timeout(Some(Duration::from_secs(10)));
    let mut puffer = Vec::new();
    let mut brocken = [0u8; 4096];
    loop {
        let gelesen = strom.read(&mut brocken)?;
        if gelesen == 0 {
            break;
        }
        puffer.extend_from_slice(&brocken[..gelesen]);
        if puffer.contains(&0) {
            break;
        }
    }
    let ende = puffer.iter().position(|byte| *byte == 0).unwrap_or(0);
    serde_json::from_slice(&puffer[..ende]).map_err(std::io::Error::other)
}

/// Eine Antwort mit Null-Byte schreiben.
fn schreibe(strom: &mut TcpStream, wert: &Value) {
    let mut bytes = wert.to_string().into_bytes();
    bytes.push(0);
    let _ = strom.write_all(&bytes);
}

/// Ein Port, an dem niemand lauscht.
pub fn toter_port() -> u16 {
    let horcher = TcpListener::bind("127.0.0.1:0").expect("freier Port");
    let port = horcher.local_addr().unwrap().port();
    drop(horcher);
    port
}
