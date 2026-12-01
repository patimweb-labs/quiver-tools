// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Die MCP-Nachrichten, die `quiver-rea` selbst beantwortet.
//!
//! `quiver-rea` reicht den MCP-Verkehr an rea durch — bis auf zwei Stellen:
//! `tools/list` bekommt drei Werkzeuge mehr (die Ghidra-Werkzeuge), und Aufrufe
//! dieser drei beantwortet das Programm selbst. Alles andere gehört rea.
//!
//! Warum ein Zwischenstück und keine eigenen Server-Bibliothek: der Server ist
//! rea. Was hier dazukommt, ist eine Ergänzung um die Installation von Ghidra
//! und JDK — rea kann beides nicht nachladen.

use serde_json::{json, Value};

/// Die drei Werkzeuge, die `quiver-rea` zu reas Katalog hinzufügt.
pub const GHIDRA_WERKZEUGE: [&str; 3] = ["ghidra_status", "ghidra_install", "ghidra_uninstall"];

/// Ist der Name eines der Werkzeuge, die hier beantwortet werden?
pub fn ist_ghidra(name: &str) -> bool {
    GHIDRA_WERKZEUGE.contains(&name)
}

/// Die Beschreibungen der drei Werkzeuge für `tools/list`.
pub fn ghidra_beschreibungen(
    ghidra_version: &str,
    jdk_version: &str,
    ziel: &str,
    ghidra_bytes: u64,
    jdk_bytes: u64,
) -> Vec<Value> {
    let mb = |bytes: u64| bytes / (1024 * 1024);
    vec![
        json!({
            "name": "ghidra_status",
            "title": "Ghidra: Stand",
            "description": format!(
                "Was von Ghidra {ghidra_version} und Eclipse Temurin {jdk_version} im Datenordner \
                 dieses Eintrags liegt: Pfad, ob die Installation vollständig ist, und ob rea sie \
                 beim nächsten Start benutzt. Nichts wird geladen."
            ),
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false},
            "annotations": {"title": "Ghidra: Stand", "readOnlyHint": true},
        }),
        json!({
            "name": "ghidra_install",
            "title": "Ghidra und JDK holen",
            "description": format!(
                "Lädt Ghidra {ghidra_version} ({g} MB) und Eclipse Temurin {jdk_version} ({j} MB, \
                 {ziel}) aus den offiziellen Quellen, prüft beide gegen die fest hinterlegten \
                 SHA-256-Werte und legt sie im Datenordner dieses Eintrags ab. Ohne `confirm: true` \
                 kommt nur der Plan zurück (Quellen, Größen, Pfade) und es wird nichts geladen. \
                 Nach der Installation benutzt rea beides beim nächsten Start.",
                g = mb(ghidra_bytes),
                j = mb(jdk_bytes),
            ),
            "inputSchema": {
                "type": "object",
                "properties": {
                    "confirm": {
                        "type": "boolean",
                        "description": "Erst mit `true` wird geladen. Ohne diesen Wert gibt es nur den Plan."
                    }
                },
                "additionalProperties": false
            },
            "annotations": {"title": "Ghidra und JDK holen", "destructiveHint": true, "openWorldHint": true},
        }),
        json!({
            "name": "ghidra_uninstall",
            "title": "Ghidra und JDK entfernen",
            "description": "Entfernt Ghidra und das JDK aus dem Datenordner dieses Eintrags. \
                            Anderes bleibt unberührt.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "confirm": {
                        "type": "boolean",
                        "description": "Erst mit `true` wird entfernt."
                    }
                },
                "additionalProperties": false
            },
            "annotations": {"title": "Ghidra und JDK entfernen", "destructiveHint": true},
        }),
    ]
}

/// Die Kennung einer Anfrage als Schlüssel (Zahl oder Text, beides kommt vor).
pub fn id_schluessel(id: &Value) -> String {
    match id {
        Value::String(text) => format!("s:{text}"),
        andere => format!("n:{andere}"),
    }
}

/// Eine Antwort auf eine Anfrage.
pub fn antwort(id: &Value, ergebnis: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": ergebnis})
}

/// Ein Fehler in der Form, die MCP verlangt.
pub fn fehler(id: &Value, code: i64, text: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": text}})
}

/// Ein Werkzeugergebnis aus Text.
pub fn inhalt(id: &Value, text: &str, ist_fehler: bool) -> Value {
    antwort(
        id,
        json!({
            "content": [{"type": "text", "text": text}],
            "isError": ist_fehler,
        }),
    )
}

/// Eine Fortschrittsmeldung, wenn der Aufrufer ein `progressToken` geschickt hat.
pub fn fortschritt(token: &Value, wert: f64, gesamt: f64, text: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "method": "notifications/progress",
        "params": {"progressToken": token, "progress": wert, "total": gesamt, "message": text},
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drei_werkzeuge_mit_schema() {
        let liste =
            ghidra_beschreibungen("12.2", "21.0.13+9", "darwin-aarch64", 543 << 20, 190 << 20);
        assert_eq!(liste.len(), 3);
        for werkzeug in &liste {
            assert!(werkzeug["name"].is_string());
            assert_eq!(werkzeug["inputSchema"]["type"], "object");
            assert!(werkzeug["description"].as_str().unwrap().len() > 40);
        }
        let namen: Vec<_> = liste.iter().map(|w| w["name"].as_str().unwrap()).collect();
        assert_eq!(namen, GHIDRA_WERKZEUGE.to_vec());
    }

    #[test]
    fn nur_die_drei_sind_ghidra_werkzeuge() {
        assert!(ist_ghidra("ghidra_status"));
        assert!(!ist_ghidra("native_decompile"));
        assert!(!ist_ghidra("ghidra"));
    }

    #[test]
    fn zahlen_und_texte_als_kennung() {
        assert_eq!(id_schluessel(&json!(7)), "n:7");
        assert_eq!(id_schluessel(&json!("abc")), "s:abc");
        assert_ne!(id_schluessel(&json!(7)), id_schluessel(&json!("7")));
    }

    #[test]
    fn ein_werkzeugergebnis_hat_content_und_iserror() {
        let nachricht = inhalt(&json!(3), "fertig", false);
        assert_eq!(nachricht["result"]["content"][0]["type"], "text");
        assert_eq!(nachricht["result"]["content"][0]["text"], "fertig");
        assert_eq!(nachricht["result"]["isError"], false);
    }

    #[test]
    fn fortschritt_nennt_das_token() {
        let nachricht = fortschritt(&json!("t-1"), 10.0, 100.0, "lädt");
        assert_eq!(nachricht["method"], "notifications/progress");
        assert_eq!(nachricht["params"]["progressToken"], "t-1");
        assert_eq!(nachricht["params"]["progress"], 10.0);
    }
}
