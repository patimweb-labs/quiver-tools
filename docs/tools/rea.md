# rea — Reverse Engineering

`quiver-rea` bringt [rea](https://github.com/morluto/rea) (npm `rea-agents`, MIT)
als eigenes Programm mit: ein MCP-Server über stdio, ohne Node, ohne npm und ohne
Download zur Laufzeit.

rea untersucht **Dateien auf diesem Gerät**: native Programme (Mach-O, PE, ELF),
Electron- und Web-Bundles, JavaScript und Source Maps, Android-Pakete,
Datenträger und Rohdaten. Was es findet, kommt als Beleg („Evidence“) zurück, den
der Agent weiterverwenden kann.

## Kein Zugang, keine Felder

`quiver-rea eintrag` zeigt es: der Bibliothekseintrag hat **keine Felder**. rea
braucht keine Anmeldung und kein Geheimnis; ein Werkzeugaufruf nennt den Pfad,
den er untersuchen soll.

```json
{
  "id": "rea",
  "version": "0.5.1",
  "titel": "Reverse Engineering",
  "herkunft": "eigen",
  "laufzeit": { "art": "stdio", "befehl": "quiver-rea", "umgebung": {} },
  "felder": []
}
```

## Was am Gerät installiert sein muss

rea selbst bringt keine Analyse-Engine für native Programme mit. Für diese Arbeit
muss **eines** der folgenden Werkzeuge auf dem Gerät vorhanden sein; rea findet
es über den Pfad oder über eine Umgebungsvariable (`REA_KUNA_COMMAND`,
`REA_HOPPER_STARTUP_TIMEOUT_MS` …):

| Werkzeug | Wofür |
| --- | --- |
| **Hopper** (mit `hopper` im Pfad) | Disassembler/Dekomplier für macOS und Linux, die REA über eine Python-Brücke steuert |
| **Ghidra** | freie Analyse-Suite, über eine Java-Brücke eingebunden |
| **IDA** (mit `ida`-MCP) | kommerziell, über den MCP-Server von IDA |
| **Kuna** | Dekompiler, über `REA_KUNA_COMMAND` |

Dazu kommen je nach Aufgabe **Python 3** (für die Brücken-Skripte), **jadx**
(Android), **lldb/pwndbg/pwntools** (dynamische Analyse) und **Docker**. Fehlt
eines davon, antwortet das jeweilige Werkzeug mit einem Hinweis; der Server
startet trotzdem.

**Nicht mitgeliefert** wird `frida` (dynamische Instrumentierung von Mobil-Apps,
94 MB). `frida` ist bei rea eine *optionale* Abhängigkeit; die Werkzeuge, die es
bräuchten, melden es als fehlend. Warum: [ADR 0016](../adr/0016-rea.md).

## Wie quiver es ausliefert

Für jedes der fünf Ziele liegt im Release ein eigenes Programm **`quiver-rea`**:

| System | Architektur |
| --- | --- |
| macOS | `aarch64`, `x86_64` |
| Linux | `x86_64`, `aarch64` |
| Windows | `x86_64` |

Es steht in `LISTE.json` des Archivs und in `PROGRAMME.json` des Releases wie
jedes andere Programm, mit Größe und SHA-256. Der quiver-Server liefert es einem
Gerät wie die Rust-Werkzeuge; `quiver-rea eintrag` ist der Bibliothekseintrag.

**Beim ersten Start** entpackt `quiver-rea` sein npm-Paket einmal in den
Zwischenspeicher des Users und startet danach von dort:

| System | Ordner |
| --- | --- |
| macOS | `~/Library/Caches/quiver-rea/<version>-<summe>/` |
| Linux | `$XDG_CACHE_HOME/quiver-rea/…` (sonst `~/.cache/quiver-rea/…`) |
| Windows | `%LOCALAPPDATA%\quiver-rea\…` |

Das sind rund 190 MB, die erste Start braucht ein paar Sekunden. Ist der Ordner
nicht schreibbar, weicht das Programm auf den temporären Ordner aus. Ein neues
Release legt einen **neuen** Ordner an; alte dürfen gelöscht werden.

## Die feste Version

`quiver-rea` enthält **`rea-agents@6.9.0`** (veröffentlicht am 12.11.2026), nicht
die jeweils neueste Fassung: eine Version, die zwei Wochen alt ist, haben andere
benutzt. Die Version steht an genau einer Stelle — `rea/package.json` —, und
`rea/package-lock.json` mit Prüfsumme je Paket hält fest, welcher Code im
Programm steckt (`npm ci` im Bau).

**Anheben:**

```bash
rea/anheben.sh 6.10.1                       # Version, Lockfile, Lizenzen
BUN="npx --yes bun@$(cat rea/bun-version)" verteilung/rea-bauen.sh dist/quiver-rea
verteilung/rea-rauchtest.sh dist/quiver-rea
```

Danach in diesem Text die Version und in [ADR 0016](../adr/0016-rea.md) die
Begründung nachziehen. `rea/anheben.sh` warnt, wenn die neue Fassung jünger als
14 Tage ist.

## Was der Einstieg kann — und was nicht

```bash
quiver-rea              # MCP über stdin/stdout (so startet quiver es)
quiver-rea eintrag      # Bibliothekseintrag (JSON)
quiver-rea testen       # prüfen, ob der Server startet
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
und Quelle, erzeugt aus `rea/package-lock.json`. Eine Lizenz ist eine
**Empfehlung, vor dem Ausliefern zu prüfen**: rea selbst ist MIT,
`openpgp@6.3.2` (Transitive Abhängigkeit) steht unter **LGPL-3.0+**.

## Grenzen unter Bun

rea ist für Node gebaut; `quiver-rea` fährt es unter Bun (warum, steht im ADR).
Zwei Dinge sind dadurch eingeschränkt:

- **Terminal-Mitschnitt** (`@lydell/node-pty`): das native Modul lädt, ein
  Prozess startet auch, aber die Ausgabe des Terminals kommt nicht an. Werkzeuge,
  die den Terminal-Output eines Prozesses auswerten, bleiben leer.
- **Frida** fehlt (siehe oben).

Alles, was Dateien liest — Binärformate, Bundles, JavaScript, Pakete,
Datenträger —, läuft.
