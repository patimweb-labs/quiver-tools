// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! `quiver-rea`: rea (Reverse Engineering) als MCP-Tool (Aufgabe 20).
//!
//! Das Programm ist **ein** Programm je Ziel und bringt alles mit, was rea zum
//! Laufen braucht:
//!
//! - **Node 22 LTS, offiziell und unverändert** (Fassung in `rea/node.lock.json`,
//!   SHA-256 je Ziel ebenfalls dort). Kein Node auf dem Gerät, kein npm, kein
//!   Download zur Laufzeit.
//! - **`node_modules` von rea**, gebaut mit `npm ci` für genau dieses Ziel.
//! - **Der Ghidra-Teil** — Ghidra und ein JDK kommen **nicht** mit, sie werden
//!   auf Abruf geprüft nachgeladen ([`ghidra`]).
//!
//! Beim ersten Start wird das Archiv einmal nach `<basis>/runtime/<version>-
//! <summe>/` entpackt; danach läuft rea von dort als Kindprozess, und MCP geht
//! durch ([`laufzeit`]). Alles, was rea selbst ablegt, landet unter
//! `<basis>/rea/` ([`umgebung`]). Warum Node und nicht Bun, was das kostet und
//! was verworfen wurde: `docs/adr/0016-rea.md`.

pub mod ablage;
pub mod eingebettet;
pub mod entpacken;
pub mod ghidra;
pub mod laufzeit;
pub mod mcp;
pub mod umgebung;
pub mod werkzeug;

pub use werkzeug::Rea;
// Der Eintrag kommt aus dem Kern; hier nur weitergereicht, damit `main` kurz bleibt.
pub use quiver_tools_kern::eintrag;

/// Kurzname: Teil des Programms (`quiver-rea`) und der Werkzeugnamen.
pub const NAME: &str = werkzeug::NAME;
/// Anzeigename im quiver-Fenster.
pub const TITEL: &str = werkzeug::TITEL;

/// Die Hilfe von `quiver-rea --help`.
pub fn hilfe() -> String {
    format!(
        "quiver-{NAME} — {TITEL}

  quiver-{NAME}              MCP über stdin/stdout (so startet quiver es)
  quiver-{NAME} eintrag      der Bibliothekseintrag für quiver (JSON)
  quiver-{NAME} testen       prüfen, ob der Server startet
  quiver-{NAME} --version    Name und Version
  quiver-{NAME} --help       diese Hilfe

rea {rea} auf Node {node} (beides MIT), eingebaut in quiver-tools {werkzeug}.
Beim ersten Start wird der Baum einmal entpackt, nach
  <QUIVER_TOOL_DATA>/runtime/{kennung}/
Ohne QUIVER_TOOL_DATA in den Datenordner des Systems. reas eigene Daten liegen
unter <datenordner>/rea/; Ghidra und das JDK holen die MCP-Werkzeuge
ghidra_install und ghidra_status auf Abruf.

Weitere Argumente reicht quiver-{NAME} nicht durch; reas eigener Befehlssatz
(`setup`, `update`, `doctor`) ist hier nicht erreichbar.
",
        rea = eingebettet::rea_version(),
        node = eingebettet::node_version(),
        werkzeug = env!("CARGO_PKG_VERSION"),
        kennung = eingebettet::kennung(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn die_hilfe_nennt_alles_wichtige() {
        let text = hilfe();
        assert!(text.contains("quiver-rea"));
        assert!(text.contains("eintrag"));
        assert!(text.contains("testen"));
        assert!(text.contains("runtime/"));
        assert!(text.contains("ghidra_install"));
        // reas eigene Befehle sind ausdrücklich nicht erreichbar.
        assert!(text.contains("setup"));
    }
}
