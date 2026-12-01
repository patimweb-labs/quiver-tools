# 20 – rea mit ausliefern

[rea](https://github.com/morluto/rea) (npm `rea-agents`, MIT) wird **mit quiver
ausgeliefert**: je Ziel ein eigenständiges Programm `quiver-rea` (macOS arm64 und
x64, Linux x64 und arm64, Windows x64), in `PROGRAMME.json` und `SHA256SUMS` wie
die Rust-Werkzeuge.

- **Ein Rust-Programm je Ziel** (`crates/rea`, MIT) mit einem eingebetteten
  xz-Archiv aus **Node 22 LTS**, `node_modules` von rea (`npm ci`) und den
  Lizenzen. Am Gerät: kein Node, kein npm, kein Download zur Laufzeit.
- **Node 22.23.5, offiziell und unverändert.** Fassung und SHA-256 je Ziel in
  `rea/node.lock.json`; die Signatur von `SHASUMS256.txt.asc` prüft
  `rea/node-anheben.sh` beim Anheben, der Bau prüft gegen die Lock-Datei.
- **Erster Start:** entpacken nach `$QUIVER_TOOL_DATA/runtime/<version>-<summe>/`,
  danach `node …/rea-agents/scripts/rea.mjs mcp` als Kindprozess, stdio
  durchgereicht, Signale und Exit-Code weitergegeben. Alte `runtime`-Stände
  fliegen raus, sobald der neue läuft.
- **Feste rea-Version** `rea-agents@6.9.0` (12.11.2026) an einer Stelle
  (`rea/package.json`), `package-lock.json` mit Prüfsumme je Paket. Anheben:
  `rea/anheben.sh <version>`. Begründung und Preis: [ADR 0016](../adr/0016-rea.md).
- **Alles im Datenordner:** reas `HOME` (`<basis>/rea/home`), `XDG_*`,
  `TMPDIR`, `REA_KUNA_CACHE_DIR` zeigen dorthin; ohne `QUIVER_TOOL_DATA` nach
  `<data_local>/quiver-tools/rea`. Geprüft im Rauchtest.
- **Werkzeug-Auswahl über reas eigene Gruppen** (`REA_MCP_TOOL_FAMILIES`), als
  Feld `mcp_tool_families` im Eintrag, Standard leer = alle 255.
- **`setup`/`update` nicht erreichbar**, keine Telemetrie, kein Selbst-Update
  (rea hat beides nicht; der Einstieg kennt nur `mcp`, `eintrag`, `testen`,
  `--version`, `--help`).
- **Rampe**: `frida` (optional, 94 MB) und die Plattform-Binaries fremder Ziele
  fliegen raus — 49 MB Programm (davon 43 MB Archiv), 308 MB entpackt.
- **PTY geht.** `@lydell/node-pty` liefert mit der eingebetteten Laufzeit
  Ausgabe; `verteilung/rea-rauchtest.sh` prüft es je Ziel (`PTY-OK`).
- **Lizenzen**: `rea/THIRD_PARTY_LICENSES.md`, erzeugt aus dem Lockfile, mit der
  `LICENSE` der Node-Ausgabe. Gemeldet: `openpgp` (LGPL-3.0+).
- **Rauchtest** in `verteilung/rea-rauchtest.sh` (temporärer Datenordner,
  temporäres Zuhause, `initialize` und `tools/list`, PTY, Frist); er läuft in
  Paketbau und CI für jedes Ziel.
- Doku: [docs/tools/rea.md](../tools/rea.md). Ghidra: [Aufgabe 21](21-ghidra.md).
