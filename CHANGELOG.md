# Changelog

Alle nennenswerten Änderungen an quiver-tools. Das Format folgt
[Keep a Changelog](https://keepachangelog.com/de/1.1.0/), die Versionen
[Semantic Versioning](https://semver.org/lang/de/).

Pflegt `release-please` aus den Conventional Commits; von Hand kommt nur der
Eintrag zur ersten Version hierher. Der Tag ist `v<Version>` und muss zur
Version in `[workspace.package]` passen.

## [0.7.1](https://github.com/patimweb-labs/quiver-tools/compare/v0.7.0...v0.7.1) (2026-12-02)


### Behoben

* **kern:** Zertifikatsprüfung für jeden Host abschaltbar, mit Warnung ([0348cb6](https://github.com/patimweb-labs/quiver-tools/commit/0348cb6ca1849ca2c9a3696b1e1405b2040d5398))
* **kern:** Zertifikatsprüfung für jeden Host abschaltbar, mit Warnung ([e33a3aa](https://github.com/patimweb-labs/quiver-tools/commit/e33a3aa68cbbbb723621dc57f9e11ecaf86fcab8))

## [0.7.0](https://github.com/patimweb-labs/quiver-tools/compare/v0.6.0...v0.7.0) (2026-12-01)


### Neu

* **rea:** Node 22 LTS einbetten, Ghidra auf Abruf ([288d97b](https://github.com/patimweb-labs/quiver-tools/commit/288d97b7dfe86c28f415c48a3f9a880e87f85f63))
* **rea:** quiver-rea – rea mit eingebettetem Node, Ghidra auf Abruf ([525f539](https://github.com/patimweb-labs/quiver-tools/commit/525f5393c3338b546cf379a8dd98eef173efd8b7))
* **skills:** Katalog, vier Werkzeuge und Installation in Agenten-Ordner ([0e5ef5c](https://github.com/patimweb-labs/quiver-tools/commit/0e5ef5c3e5f5a9591916dd1f30060a37d9149ea8))
* **skills:** Quelle mattpocock auf Commit 5863806 festschreiben ([39f3c3e](https://github.com/patimweb-labs/quiver-tools/commit/39f3c3e5c86d7734e9b20deab797bfca45b5ab97))
* **skills:** quiver-skills – Skills über MCP verteilen ([e7604af](https://github.com/patimweb-labs/quiver-tools/commit/e7604af9d0f6bf56c6a8c1daacb5b204ae3c6054))
* **zep:** Anmeldung im Browser als gleichwertige Wahl ([b388e9c](https://github.com/patimweb-labs/quiver-tools/commit/b388e9c40cebf7657d2c54ec4349a7ab1f2cdd7e))
* **zep:** Anmeldung im Browser als gleichwertige Wahl ([f440600](https://github.com/patimweb-labs/quiver-tools/commit/f440600a5963566fd02b4c493ebb7268cd5a2ed3))


### Behoben

* **blender:** Blender überall finden ([26d5487](https://github.com/patimweb-labs/quiver-tools/commit/26d5487c14bab713971ac73ab157e1b65f663895))
* **blender:** Blender überall finden ([d95f3f4](https://github.com/patimweb-labs/quiver-tools/commit/d95f3f41234fa83994c55090a0941709ec55bc8d))
* **rea:** Ghidra 12.1.4, die Fassung, gegen die rea prüft ([3ac1352](https://github.com/patimweb-labs/quiver-tools/commit/3ac135206539f176f4aee85ecb3a301664d267f4))
* **rea:** Lock-Datei unter Windows mit cygpath-Pfad lesen ([1eb08c3](https://github.com/patimweb-labs/quiver-tools/commit/1eb08c3c33bb167250776d22942ce54228a5a1b0))
* **rea:** Tests unter Windows und ohne echten Download ([9bfa0bc](https://github.com/patimweb-labs/quiver-tools/commit/9bfa0bc60d883d07a692b042928840046ffb7bce))
* **rea:** Tests unter Windows und ohne echten Download ([b327fcf](https://github.com/patimweb-labs/quiver-tools/commit/b327fcf0c1c1c3422a5e7625ff0963e715e399e2))


### Dokumentation

* **rea:** ADR 0016, Tool-Seite und Listen auf Node und Ghidra ([f1fba6f](https://github.com/patimweb-labs/quiver-tools/commit/f1fba6ffb58cfe0c09780eea4f60230323931894))
* **rea:** Größe des entpackten Baums belegen ([405c566](https://github.com/patimweb-labs/quiver-tools/commit/405c566875966887405124fbe5590c9c98fd7bbe))
* **rea:** Hopper im Benutzerordner und das umgelenkte HOME ([bf84ee2](https://github.com/patimweb-labs/quiver-tools/commit/bf84ee2c047672ff4be093ece01280f23c8ce20a))
* **skills:** Tool-Seite, ADR 0017, Aufgabe 22 und die Listen ([8751541](https://github.com/patimweb-labs/quiver-tools/commit/87515410bef931f4ccbe2ad74ef14fb073260e51))
* **zep:** beide Anmeldewege beschreiben ([96a0314](https://github.com/patimweb-labs/quiver-tools/commit/96a0314157dfd01ebe2f52171fddc54fb7ddbcf9))


### Bau und Pakete

* **skills:** Programm in Workspace, Release und Eintragsvertrag aufnehmen ([f60270a](https://github.com/patimweb-labs/quiver-tools/commit/f60270a400d26943307af2a1bbdabddf99c9e696))

## [0.6.0](https://github.com/patimweb-labs/quiver-tools/compare/v0.5.1...v0.6.0) (2026-12-01)


### Neu

* **blender:** Blender-API und Handbuch eingebettet und durchsuchbar ([de35b13](https://github.com/patimweb-labs/quiver-tools/commit/de35b1374772d26a8cf9e98493707f62e8aaec99))
* **blender:** quiver-blender – Portierung des offiziellen Blender-Lab-MCP ([74706f7](https://github.com/patimweb-labs/quiver-tools/commit/74706f7c1ff5e62b6cd33a033c2b3e38f34e34de))
* **blender:** Werkzeuge, Protokoll und eingebettetes Python des Originals ([d78e1e9](https://github.com/patimweb-labs/quiver-tools/commit/d78e1e929f38f40aff1163b4ed80573ce67a6e17))
* **kern:** mcp_host, mcp_port, path und execute_code im Profil zeigen ([713b61e](https://github.com/patimweb-labs/quiver-tools/commit/713b61ebfa0b7777798e5367bb6181eb8f9b0020))


### Dokumentation

* **blender:** Lizenzen der eingebetteten Blender-Doku nennen ([b4d950f](https://github.com/patimweb-labs/quiver-tools/commit/b4d950f55bbb585c8d152cdb10b0d56b973d7c74))
* **blender:** Werkzeugseite, ADR 0015 und Aufgabe 19 ([606a37f](https://github.com/patimweb-labs/quiver-tools/commit/606a37f6c206bf3f6396d6d56f5f02492fef719a))


### Bau und Pakete

* **blender:** Kiste quiver-blender unter GPL-3.0-or-later in den Arbeitsbereich ([e81edc7](https://github.com/patimweb-labs/quiver-tools/commit/e81edc7f37331dc9587379a1f5c6d7666f6bf4ed))

## [0.5.1](https://github.com/patimweb-labs/quiver-tools/compare/v0.5.0...v0.5.1) (2026-11-30)


### Behoben

* **diagramm:** englische Modell-Schlüssel wie im Schema, deutsche als Alias ([71a1881](https://github.com/patimweb-labs/quiver-tools/commit/71a188160e8a4d483e7fc0c23028473a42d02fb8))
* **diagramm:** englische Modell-Schlüssel wie im Schema, deutsche als Alias ([4034287](https://github.com/patimweb-labs/quiver-tools/commit/40342879d54a6a5e12ec0e96ab148f87aecdaa0f))


### Dokumentation

* Diagramm-Modell mit englischen Schlüsseln ([521b5e3](https://github.com/patimweb-labs/quiver-tools/commit/521b5e31ddec7befe817990ecf5f4f0817902e2f))
* eine Seite je Tool, Härtung und Entwicklung nach docs/ ([8ac281e](https://github.com/patimweb-labs/quiver-tools/commit/8ac281e407943648a5d90e32e46daff631b8d8bf))
* README als Produktseite (Entwurf) ([aa47075](https://github.com/patimweb-labs/quiver-tools/commit/aa4707565f86cbe24afd010948573fccfc1cb0ad))
* README als Produktseite, eine Seite je Tool ([5231522](https://github.com/patimweb-labs/quiver-tools/commit/5231522b5bc67466faaa949049510f34d699b6a2))

## [0.5.0](https://github.com/patimweb-labs/quiver-tools/compare/v0.4.0...v0.5.0) (2026-11-30)


### Neu

* **kern:** englische Namen mit Rückfall auf die alten ([fcb9f8b](https://github.com/patimweb-labs/quiver-tools/commit/fcb9f8bf7ad71a2e66ebd39cc95ebe9bbeb237cb))


### Behoben

* Feldnamen im Bibliothekseintrag bleiben stabil ([520c018](https://github.com/patimweb-labs/quiver-tools/commit/520c018fab01d4000ed8923c61b9fbe0d2cbedfd))
* Umzug fällt auf die alten Namen zurück, statt leer anzufangen ([aaec5e7](https://github.com/patimweb-labs/quiver-tools/commit/aaec5e7b6d566dc6edf2cdb80abf07e25e352e77))


### Umgebaut

* Dateien im Datenordner englisch benennen und beim Start umziehen ([959f5eb](https://github.com/patimweb-labs/quiver-tools/commit/959f5eb8bff867b232f2e428771904edeb3daa07))
* englische Namen für Dateien, Variablen und Tool-Parameter ([dcb81e7](https://github.com/patimweb-labs/quiver-tools/commit/dcb81e795bb8896936b94a300209a8bbc50eccf1))
* englische Umgebungsvariablen und MCP-Parameter ([6e0cc7b](https://github.com/patimweb-labs/quiver-tools/commit/6e0cc7b6327ca7204ae0d1f0fe5f9276eab056b1))
* **m365:** englische Parameter, Ergebnisfelder und Beschreibungen ([d3530f0](https://github.com/patimweb-labs/quiver-tools/commit/d3530f090824aa1e29dc625fb1e819e33ea88679))


### Dokumentation

* Umgebungsvariablen, Dateien und Parameter alt → neu ([fa08589](https://github.com/patimweb-labs/quiver-tools/commit/fa085891bd9d5509cda58be5caedd45026af3bd0))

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
