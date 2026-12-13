# rea — Reverse Engineering

`quiver-rea` bringt [rea](https://github.com/morluto/rea) (npm `rea-agents`, MIT)
als eigenes Programm mit: ein MCP-Server über stdio, mit **Node 22 LTS** darin —
ohne Node-Installation auf dem Gerät, ohne npm und ohne Download zur Laufzeit.
Ghidra und ein JDK kommen **auf Abruf** dazu (`ghidra_install`).

rea untersucht **Dateien auf diesem Gerät**: native Programme (Mach-O, PE, ELF),
Electron- und Web-Bundles, JavaScript und Source Maps, Android-Pakete,
Datenträger und Rohdaten. Was es findet, kommt als Beleg („Evidence“) zurück, den
der Agent weiterverwenden kann.

## Ein Feld: die Werkzeug-Gruppen

`quiver-rea eintrag` zeigt den Bibliothekseintrag. Es gibt keinen Zugang und kein
Geheimnis — aber **ein** Feld:

```json
{
  "id": "rea",
  "version": "0.5.1",
  "titel": "Reverse Engineering",
  "beschreibung": "rea als MCP-Server: native Programme, …",
  "herkunft": "eigen",
  "laufzeit": {
    "art": "stdio",
    "befehl": "quiver-rea",
    "umgebung": { "REA_MCP_TOOL_FAMILIES": "${mcp_tool_families}" }
  },
  "felder": [
    {
      "name": "mcp_tool_families",
      "titel": "Werkzeug-Gruppen",
      "beschreibung": "Leer = alle 255 Werkzeuge anmelden. …",
      "art": "text",
      "quelle": "client",
      "pflicht": false,
      "standard": null
    }
  ]
}
```

rea liefert **255 Werkzeuge**, und jedes Schema liegt in der Sitzung des Agenten.
rea kennt dafür eine eigene Möglichkeit, weniger anzumelden:
`REA_MCP_TOOL_FAMILIES` (`dist/config/mcpToolFamilies.js`, geprüft gegen die
Liste in `dist/contracts/toolFamilyIds.js`). Der Wert ist eine kommagetrennte
Liste von Gruppen-Kennungen:

```
direct, enhanced, native, artifact, managed, firmware, android, pcap, flutter,
frida, apktool, jeb, adb, browser, electron, javascript-runtime, application,
session
```

- **Leer (Standard): alle** — rea meldet alles an, wie ohne die Variable.
- Sonst eine Teilmenge, z. B. `native,direct` — die übrigen Werkzeuge sind dann
  nicht in `tools/list` und kosten keinen Kontext.
- Unbekannte Kennungen weist **rea** mit einer klaren Meldung ab; `quiver-rea`
  erfindet keine eigenen Gruppen und filtert nicht selbst.
- Ein leeres Feld gibt `quiver-rea` **nicht** als leere Variable weiter (rea
  verlangt eine nicht leere Liste): leer heißt „Variable nicht gesetzt“.

Nachgemessen mit rea 6.9.0: `tools/list` liefert 255 Werkzeuge, mit
`quiver-rea` 258 (die drei Ghidra-Werkzeuge kommen vom Programm selbst).

## Was am Gerät installiert sein muss

rea selbst bringt keine Analyse-Engine für native Programme mit. Für diese Arbeit
muss **eines** der folgenden Werkzeuge auf dem Gerät liegen; rea findet es über
den Pfad oder über eine Umgebungsvariable (`REA_KUNA_COMMAND`,
`REA_HOPPER_STARTUP_TIMEOUT_MS`, `GHIDRA_INSTALL_DIR`, `JAVA_HOME` …):

| Werkzeug | Wofür |
| --- | --- |
| **Ghidra** | freie Analyse-Suite, über eine Java-Brücke eingebunden — **holt `quiver-rea` auf Abruf**, siehe unten |
| **Hopper** (mit `hopper` im Pfad) | Disassembler/Dekomplier für macOS und Linux, die rea über eine Python-Brücke steuert |
| **IDA** (mit `ida`-MCP) | kommerziell, über den MCP-Server von IDA |
| **Kuna** | Dekompiler, über `REA_KUNA_COMMAND` |

Dazu kommen je nach Aufgabe **Python 3** (für die Brücken-Skripte), **jadx**
(Android), **lldb/pwndbg/pwntools** (dynamische Analyse) und **Docker**. Fehlt
eines davon, antwortet das jeweilige Werkzeug mit einem Hinweis; der Server
startet trotzdem.

**Nicht mitgeliefert** wird `frida` (dynamische Instrumentierung von Mobil-Apps,
94 MB). `frida` ist bei rea eine *optionale* Abhängigkeit; die Werkzeuge, die es
bräuchten, melden es als fehlend. Warum: [ADR 0016](../adr/0016-rea.md).

## Ghidra und das JDK auf Abruf

Ghidra ist rund 543 MB groß, dazu kommt ein JDK mit 200 MB — das kommt **nicht**
ins Paket. Statt dessen kann `quiver-rea` beides **geprüft nachladen**, immer an
denselben Ort im Datenordner des Eintrags:

| Was | Version | Größe (gepackt) | Quelle |
| --- | --- | --- | --- |
| Ghidra | **12.1.4** (2026-09-21) | 543 MB | `github.com/NationalSecurityAgency/ghidra/releases` |
| Eclipse Temurin JDK | **21.0.13+9** (2026-10-22) | 190–210 MB, je Ziel | `api.adoptium.net` (GitHub-Release von adoptium) |

Beide Fassungen sind mindestens zwei Wochen alt und stehen mit Quelle, Größe und
**SHA-256** in `rea/ghidra.lock.json` — die Prüfsumme kommt nie vom Server,
sondern aus dieser Datei im Repo (`ghidra-anheben.sh` schreibt sie). Die Ablage:

```
<datenordner>/ghidra/12.1.4/           GHIDRA_INSTALL_DIR zeigt hierher
<datenordner>/jdk/21.0.13+9/          JAVA_HOME zeigt hierher (macOS: …/Contents/Home)
```

`<datenordner>` ist `QUIVER_TOOL_DATA`; ohne die Variable
`<data_local>/quiver-tools/rea`. Details unter [Ablage](#ablage).

Die drei Werkzeuge:

| Werkzeug | Was es tut |
| --- | --- |
| `ghidra_status` | Was liegt da (Ghidra und JDK mit Version, Pfad, Größe)? Ist es vollständig? Benutzt rea es? Nichts wird geladen. |
| `ghidra_install` | **Ohne `confirm: true`** nur der Plan: Quellen, Größen, Prüfsummen, Zielpfade. Mit `confirm: true`: laden, SHA-256 prüfen, in einen Zwischenordner entpacken, prüfen, umbenennen — erst dann die alte Fassung entfernen. Fortschritt über MCP-Progress, abbrechbar über `notifications/cancelled`. |
| `ghidra_uninstall` | Entfernt Ghidra und das JDK aus dem Datenordner (mit `confirm: true`); ohne `confirm` nur die Liste dessen, was weg wäre. |

**Wie rea es findet:** `quiver-rea` übergibt dem rea-Kindprozess
`GHIDRA_INSTALL_DIR` und `JAVA_HOME` — aber nur, wenn beide Installationen
vollständig sind (`support/analyzeHeadless`, `bin/java`). Sonst bleiben die
Variablen weg, und rea sucht selbst und meldet, was fehlt. Eine frisch
installierte Fassung gilt deshalb ab dem **nächsten** Start des Servers;
`ghidra_status` sagt das auch.

rea ist gegen **Ghidra 12.1.4** geprüft und nimmt Fassungen derselben Linie ab
12.1 an (`dist/ghidra/GhidraReleasePolicy.js`). `quiver-rea` installiert
darum genau **12.1.4**, die Fassung, gegen die rea seine Brücke prüft.

## Wie quiver es ausliefert

Für jedes der fünf Ziele liegt im Release ein eigenes Programm **`quiver-rea`** —
ein kleines Rust-Programm (`crates/rea`, MIT) mit einem eingebetteten Archiv aus

- **Node 22.23.5** (offiziell, unverändert, nur `bin/node` und die Lizenz),
- **`node_modules` von rea** (`npm ci`, für genau dieses Ziel gekürzt),
- `NODE-LICENSE` und `THIRD_PARTY_LICENSES.md`.

| System | Architektur | Programm | entpackt |
| --- | --- | --- | --- |
| macOS | `aarch64` | **49 MB** (48.712.472 Bytes, davon 43 MB Archiv) | 308 MB (10.868 Dateien) |
| macOS | `x86_64` | offen | offen |
| Linux | `x86_64`, `aarch64` | offen | offen |
| Windows | `x86_64` | offen | offen |

Gemessen am 2026-12-01 auf macOS arm64 (`ls -l`, `du -sh`); die übrigen Ziele
entstehen in der CI und stehen dann in `PROGRAMME.json` des Releases.

Es steht in `LISTE.json` des Archivs und in `PROGRAMME.json` des Releases wie
jedes andere Programm, mit Größe und SHA-256. Der quiver-Server liefert es einem
Gerät wie die Rust-Werkzeuge; `quiver-rea eintrag` ist der Bibliothekseintrag.

## Ablage

**Beim ersten Start** entpackt `quiver-rea` sein Archiv nach
`$QUIVER_TOOL_DATA/runtime/<version>-<summe>/` (die Summe ist die des Archivs,
also je Release ein eigener Ordner). Jeder weitere Start läuft von dort, ohne zu
entpacken. **Alte `runtime`-Stände werden entfernt**, sobald der neue Stand ein
paar Sekunden läuft — nicht vorher: ein Programm, das sofort aussteigt, nimmt den
vorigen Stand nicht mit.

Vor jedem Start prüft `quiver-rea`, ob `runtime/…/node` ausführbar ist, und setzt
das x-Bit für den Eigentümer neu, wenn es fehlt. quiver-Clients bis 0.17.2 nahmen
es beim Härten des Datenordners weg (mcp-quiver #97); ein solcher Ordner heilt
sich damit selbst und muss nicht gelöscht werden.

reas **eigene Daten, Einstellungen und Zwischenstände** liegen ebenfalls im
Datenordner, nicht im Zuhause des Users:

| Variable | Wert |
| --- | --- |
| `HOME`, `USERPROFILE` | `<datenordner>/rea/home` |
| `XDG_CACHE_HOME` | `<datenordner>/rea/cache` |
| `XDG_CONFIG_HOME` | `<datenordner>/rea/config` |
| `XDG_DATA_HOME` | `<datenordner>/rea/data` |
| `XDG_STATE_HOME` | `<datenordner>/rea/state` |
| `TMPDIR`, `TMP`, `TEMP` | `<datenordner>/rea/tmp` |
| `APPDATA`, `LOCALAPPDATA` (Windows) | `<datenordner>/rea/appdata`, `…/localappdata` |
| `REA_KUNA_CACHE_DIR` | `<datenordner>/rea/cache/rea/kuna` |
| `GHIDRA_INSTALL_DIR`, `JAVA_HOME` | nur wenn vollständig installiert (siehe oben) |

Im rea-Code nachgesehen (6.9.0): `dist/config/homeDirectory.js` (HOME,
USERPROFILE, HOMEDRIVE+HOMEPATH), `dist/config/kunaCacheDirectory.js` (Cache
unter `$HOME/Library/Caches/rea` bzw. `$XDG_CACHE_HOME/rea`), `tmpdir()` für alle
Zwischenstände, `playwright-core` für `$HOME/Library/Caches/ms-playwright`. Ein
Test in `verteilung/rea-rauchtest.sh` prüft mit gesetztem `QUIVER_TOOL_DATA` und
temporärem Zuhause, dass ein Start mit `initialize` und `tools/list` **nichts**
außerhalb des Datenordners anlegt.

**Ohne `QUIVER_TOOL_DATA`** (Start von Hand) ist der Datenordner
`<data_local>/quiver-tools/rea` — auf macOS
`~/Library/Application Support/quiver-tools/rea`, auf Linux
`$XDG_DATA_HOME/quiver-tools/rea` (sonst `~/.local/share/…`), auf Windows
`%LOCALAPPDATA%\quiver-tools\rea`. Nie das Arbeitsverzeichnis, nie ein
Zwischenspeicher-Ordner.

## Die festen Versionen

Zwei Fassungen, zwei Lock-Dateien, beide im Repo:

| Was | Datei | Anheben |
| --- | --- | --- |
| `rea-agents@6.9.0` (12.11.2026) | `rea/package.json` + `rea/package-lock.json` (`integrity` je Paket, `npm ci`) | `rea/anheben.sh 6.10.1` |
| **Node 22.23.5** (11.11.2026) | `rea/node.lock.json` (Version, Freigabedatum, SHA-256 je Ziel) | `rea/node-anheben.sh` |
| Ghidra 12.1.4 / Temurin 21.0.13+9 | `rea/ghidra.lock.json` | `rea/ghidra-anheben.sh` |

Beide Programmfassungen sind **mindestens zwei Wochen alt**: eine Version, die
andere schon benutzt haben, ist als erster Eindruck die bessere Wahl. Die
Skripte warnen, wenn eine Fassung jünger ist.

`rea/node-anheben.sh` prüft beim Anheben **einmal** die Signatur von
`SHASUMS256.txt.asc` (Schlüssel von `nodejs/release-keys`), nicht bei jedem Bau:
der Bau prüft den Download gegen die SHA-256 aus der Lock-Datei, damit er sich
nicht selbst bestätigt.

**Anheben:**

```bash
rea/anheben.sh 6.10.1          # rea, Lockfile, Lizenzen
rea/node-anheben.sh            # Node: neueste 22-LTS-Fassung, die 14 Tage alt ist
verteilung/rea-bauen.sh dist/quiver-rea
verteilung/rea-rauchtest.sh dist/quiver-rea
```

Danach in diesem Text und in [ADR 0016](../adr/0016-rea.md) die Versionen
nachziehen.

## Was der Einstieg kann — und was nicht

```bash
quiver-rea              # MCP über stdin/stdout (so startet quiver es)
quiver-rea eintrag      # Bibliothekseintrag (JSON)
quiver-rea testen       # entpacken und die eingebettete Laufzeit fragen
quiver-rea --version    # rea <Version der Werkzeuge>
quiver-rea --help       # beide Versionen, Speicherort
```

reas eigene Befehle — `setup` (schreibt MCP-Einträge in Agenten-Konfigurationen),
`update` (installiert sich selbst global über npm oder Bun) und `doctor` — sind
über `quiver-rea` **nicht** erreichbar. Es gibt auch nichts abzuschalten: rea
sendet keine Telemetrie und prüft beim Start nicht auf neue Versionen (siehe
ADR 0016).

## Lizenzen

`rea/THIRD_PARTY_LICENSES.md` listet jedes Paket im Programm mit Version, Lizenz
und Quelle (erzeugt aus `rea/package-lock.json`) und druckt die Lizenz der
Node-Ausgabe ab — MIT mit allen eingebündelten Bestandteilen (OpenSSL, V8, ICU,
npm …). Eine Lizenz ist eine **Empfehlung, vor dem Ausliefern zu prüfen**: rea
selbst ist MIT, `openpgp@6.3.2` (transitive Abhängigkeit) steht unter
**LGPL-3.0+** und liegt als unveränderte, ersetzbare Quelldatei im Archiv.

## Grenzen

- **Hopper im eigenen Benutzerordner wird nicht mehr gefunden.** rea sucht den
  Hopper-Starter unter `$HOME/Applications/…` und in den Systempfaden
  (`dist/application/HopperLauncherDiscovery.js`); `HOME` zeigt hier aber auf
  den Datenordner. Eine Installation in `/Applications` funktioniert, und wer
  Hopper unter seinem echten Zuhause liegen hat, setzt
  `HOPPER_LAUNCHER_PATH` auf den Starter. Alles andere, was rea über `HOME`,
  `XDG_*` und `TMPDIR` findet, liegt ohnehin an derselben Stelle.
- **`frida` fehlt** (siehe oben).
- **Ghidra und das JDK brauchen Netz** beim Installieren — einmalig, mit
  `confirm: true`, danach nie wieder.
- Ein neues Release entpackt einen neuen `runtime`-Ordner; der alte wird beim
  nächsten Start entfernt (nicht sofort beim Installieren des Programms).
- Der Bau hängt am npm-Registry und an `nodejs.org/dist` (nur im CI und lokal
  beim Bauen).

## Connection test

The library entry carries **no** `connectionTest`, so quiver shows **no** button
for this program. rea works only on files of this device, and its Ghidra runtime is fetched on demand. `quiver-rea testen` unpacks the embedded runtime and asks it for its version.

```
$ quiver-rea testen
OK · rea 1.5.0 · Node v22.9.0 · 4200 ms
```

The first line is the summary the window shows. A failure ends with exit 1 and puts
cause and remedy in the first line on stderr (certificate → the `ca_certificate`
field, `401` → user, password or token, DNS or timeout → address and VPN). No
password, token or header appears in any line. Background:
[connection test](../verbindung.md).
