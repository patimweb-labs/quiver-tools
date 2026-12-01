# 20 – rea mit ausliefern

[rea](https://github.com/morluto/rea) (npm `rea-agents`, MIT) wird **mit quiver
ausgeliefert**: je Ziel ein eigenständiges Programm `quiver-rea` (macOS arm64 und
x64, Linux x64 und arm64, Windows x64), in `PROGRAMME.json` und `SHA256SUMS` wie
die Rust-Werkzeuge.

- **Kein Node, kein npm, kein Download zur Laufzeit.** Das Programm startet rea
  als MCP-Server über stdio (`node …/rea.mjs mcp`).
- **Feste Version** `rea-agents@6.9.0` (12.11.2026) an einer Stelle
  (`rea/package.json`), `package-lock.json` mit Prüfsumme je Paket, `npm ci` im
  Bau. Anheben: `rea/anheben.sh <version>`.
- **Bun 1.4.5** (Datei `rea/bun-version`): `bun build --compile`, die Bun-Laufzeit
  plus das npm-Paket als eingebettetes Archiv. Beim ersten Start wird der Baum
  einmal in den Zwischenspeicher entpackt; das JS zu bündeln geht nicht, weil rea
  Kataloge, Brücken, Worker und `.node`-Dateien über `import.meta.url` auflöst.
  Begründung und Preis: [ADR 0016](../adr/0016-rea.md).
- **`setup`/`update` nicht erreichbar**, keine Telemetrie, kein Selbst-Update
  (rea hat beides nicht; der Einstieg kennt nur `mcp`, `eintrag`, `testen`,
  `--version`, `--help`).
- **Rampe**: `frida` (optional, 94 MB) und die Plattform-Binaries fremder Ziele
  fliegen raus — 123 MB (macOS arm64) statt 166 MB.
- **Lizenzen**: `rea/THIRD_PARTY_LICENSES.md`, erzeugt aus dem Lockfile. Gemeldet:
  `openpgp` (LGPL-3.0+).
- **Rauchtest** in `verteilung/rea-rauchtest.sh` (temporäres Zuhause, `initialize`
  und `tools/list`, Frist); er läuft in Paketbau und CI für jedes Ziel.
- Doku: [docs/tools/rea.md](../tools/rea.md).

**Offen:** Terminal-Mitschnitt (`@lydell/node-pty`) liefert unter Bun keine
Ausgabe — Bun, nicht die Einbettung.
