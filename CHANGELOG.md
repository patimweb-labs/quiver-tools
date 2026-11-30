# Changelog

Alle nennenswerten Änderungen an quiver-tools. Das Format folgt
[Keep a Changelog](https://keepachangelog.com/de/1.1.0/), die Versionen
[Semantic Versioning](https://semver.org/lang/de/).

Pflegt `release-please` aus den Conventional Commits; von Hand kommt nur der
Eintrag zur ersten Version hierher. Der Tag ist `v<Version>` und muss zur
Version in `[workspace.package]` passen.

## [0.4.0](https://github.com/patimweb-labs/quiver-tools/compare/v0.3.0...v0.4.0) (2026-11-30)


### Neu

* Tools nehmen ihren Schlüssel vom quiver-Client ([48ec31c](https://github.com/patimweb-labs/quiver-tools/commit/48ec31cf56bdd789b63a073c8b0c759d1a6ca450))
* Tools nehmen ihren Schlüssel vom quiver-Client ([9016256](https://github.com/patimweb-labs/quiver-tools/commit/9016256817fc2e3ab0cbd878f9811f552b715bf4))


### Behoben

* Ordnerrechte unter Windows vererben ([d6651d7](https://github.com/patimweb-labs/quiver-tools/commit/d6651d74045b409108ceae2b1606f34f4f40e1fa))
* Ordnerrechte unter Windows vererben ([e35f044](https://github.com/patimweb-labs/quiver-tools/commit/e35f044ba0312aae101cbcdd1864cb6513f30fbf))

## [0.3.0](https://github.com/patimweb-labs/quiver-tools/compare/v0.2.1...v0.3.0) (2026-11-30)


### Neu

* Release mit PROGRAMME.json ([9cc890a](https://github.com/patimweb-labs/quiver-tools/commit/9cc890a7e3c79f8374484711b8067b2cf8485113))
* Release mit PROGRAMME.json (alle Programme aller Systeme mit Prüfsumme) ([eee60e3](https://github.com/patimweb-labs/quiver-tools/commit/eee60e3fb51826e39250a86a3bb1843631ae8eac))

## [0.2.1](https://github.com/patimweb-labs/quiver-tools/compare/v0.2.0...v0.2.1) (2026-11-26)


### Behoben

* **m365:** startet ohne Anwendungs-ID und sagt, woher sie kommt ([e7a2fd8](https://github.com/patimweb-labs/quiver-tools/commit/e7a2fd80f756a3d71eac596706e5048c7f33479f))
* **m365:** startet ohne Anwendungs-ID und sagt, woher sie kommt ([a7d19f3](https://github.com/patimweb-labs/quiver-tools/commit/a7d19f39c2b851cc0597785e2a837e393c583840))

## [0.2.0](https://github.com/patimweb-labs/quiver-tools/compare/v0.1.0...v0.2.0) (2026-11-26)


### ⚠ BREAKING CHANGES

* **m365:** Ohne M365_CLIENT_ID startet quiver-m365 nicht mehr.

### Neu

* **m365:** Anwendungs-ID kommt vom Server statt aus dem Programm ([7836361](https://github.com/patimweb-labs/quiver-tools/commit/7836361a0bb0b0aa345dc9de7620d0fb8ac8c24c))

## [0.1.0](https://github.com/patimweb-labs/quiver-tools/releases/tag/v0.1.0) (2026-11-25)

Die erste Fassung: MCP-Werkzeuge als einzelne Programme, je System ein Archiv
(macOS `aarch64` und `x86_64`, Linux `x86_64` und `aarch64`, Windows `x86_64`)
mit `LISTE.json` und `SHA256SUMS`.

### Neu

* Kern: Werkzeug-Schnittstelle, Zugang aus der Umgebung, Bibliothekseintrag, MCP-Hilfen
* Outline, E-Mail, SSH, ABAP, ZEP, Microsoft 365, Jira, Confluence, Zephyr, Azure DevOps
* Diagramme lokal: Excalidraw, draw.io und ein eigenes Format
* `verteilung/`: bauen, strippen, ad hoc signieren (macOS), paketieren und jedes Programm vor der Veröffentlichung starten
