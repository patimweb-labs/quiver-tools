# 21 – Ghidra und das JDK auf Abruf

rea kann native Programme mit Ghidra analysieren. Ghidra kommt aber **nicht** ins
Paket: 543 MB, dazu ein JDK mit 200 MB. Statt dessen kann `quiver-rea` beides
geprüft nachladen — immer an denselben Ort im Datenordner des Eintrags.

## Ablage

Alles unter `QUIVER_TOOL_DATA` (ohne die Variable:
`<data_local>/quiver-tools/rea`):

```
$QUIVER_TOOL_DATA/ghidra/<version>/…   GHIDRA_INSTALL_DIR zeigt hierher
$QUIVER_TOOL_DATA/jdk/<version>/…      JAVA_HOME zeigt hierher
$QUIVER_TOOL_DATA/abholung/            Zwischenordner für die Downloads
```

reas eigene Daten liegen ebenfalls dort (`$QUIVER_TOOL_DATA/rea/…`, siehe
[Aufgabe 20](20-rea.md)). Alte Fassungen werden nach erfolgreichem Wechsel
entfernt; nur die aktuelle bleibt.

## Feste Fassungen

| Was | Version | Freigabe | Größe | Quelle | SHA-256 |
| --- | --- | --- | --- | --- | --- |
| Ghidra | 12.2 | 2026-10-22 | 543 MB | `github.com/NationalSecurityAgency/ghidra/releases/download/Ghidra_12.2_build/` | `2c2cd776db3c1f6a097ba418922378ac3649cadd5e844a6f5f088ae628a7be67` |
| Eclipse Temurin 21 | 21.0.13+9 | 2026-10-22 | 190–210 MB je Ziel | `api.adoptium.net` → GitHub-Release von adoptium | je Ziel, siehe Lock-Datei |

Beide sind mindestens zwei Wochen alt. Die Prüfsummen stehen **fest im Repo**
(`rea/ghidra.lock.json`); keine Prüfsumme kommt beim Installieren vom Server.
Anheben: `rea/ghidra-anheben.sh [version]` — holt Version, Quelle, Größe und
Summe und schreibt die Lock-Datei. Geladen wird dabei nichts Großes.

Ghidra 12.2 ist reas „verifizierte“ Fassung nicht: rea 6.9.0 ist gegen **12.1.4**
geprüft und akzeptiert Fassungen derselben Linie ab 12.1 als *compatible*
(`dist/ghidra/GhidraReleasePolicy.js`). 12.2 läuft damit, und rea führt die
beobachtete Fassung in der Sitzung mit.

## Werkzeuge

| Werkzeug | Eingabe | Was es tut |
| --- | --- | --- |
| `ghidra_status` | — | Ghidra und JDK mit Version, Pfad, Größe; vollständig? benutzt rea es? feste Fassung. Lädt nichts. |
| `ghidra_install` | `confirm` (bool) | Ohne `confirm: true` **nur der Plan**: Quellen, Größen, SHA-256, Zielpfade. Mit `confirm`: laden, prüfen, in einen Zwischenordner entpacken, prüfen, umbenennen — dann die alte Fassung entfernen. Fortschritt als MCP-Progress, abbrechbar über `notifications/cancelled`. |
| `ghidra_uninstall` | `confirm` (bool) | Entfernt Ghidra und das JDK aus dem Datenordner. |

Die drei Werkzeuge gehören **`quiver-rea`**, nicht rea: das Programm reicht den
MCP-Verkehr an rea durch, ergänzt `tools/list` um die drei und beantwortet sie
selbst. rea selbst kennt kein Nachladen.

## Wie rea Ghidra findet

`GHIDRA_INSTALL_DIR` und `JAVA_HOME`, gelesen in `dist/config/environment.js`
und `dist/ghidra/GhidraInstallation.js`. `quiver-rea` setzt beide beim Start des
Kindes — aber nur, wenn die Installation vollständig ist
(`support/analyzeHeadless`, `Ghidra/application.properties`, `bin/java`; auf
macOS unter `Contents/Home`). Sonst bleiben sie weg, und rea sucht selbst und
meldet, was fehlt.

**Eine Installation wirkt ab dem nächsten Start** des Servers. `ghidra_status`
sagt das ausdrücklich.

## Tests (ohne echten Download)

`crates/rea/tests/ghidra.rs` mit einem lokalen HTTP-Server, der winzige
Fake-Archive ausliefert, und einer Lock-Datei, die im Test entsteht:

1. ohne `confirm` nur der Plan, nichts angelegt;
2. richtige Prüfsumme → Ghidra und JDK liegen vollständig da, Fortschritt endet
   bei 100 %, der Zwischenordner ist leer;
3. falsche Prüfsumme → Abbruch mit Meldung, nichts bleibt liegen;
4. abgebrochener Download (Server schickt die Hälfte und schließt) → Abbruch;
5. Abbruch durch den Aufrufer (`confirm` + `cancelled`) → Abbruch;
6. alles liegt nur unter `QUIVER_TOOL_DATA`;
7. Versionswechsel entfernt die alte Fassung;
8. `uninstall` entfernt beides, ohne `confirm` nichts.

Dazu in `crates/rea/tests/laufzeit.rs`: `tools/list` enthält die drei Werkzeuge,
`ghidra_status` wird von `quiver-rea` beantwortet (und nicht an rea gegeben), und
ein Start mit `QUIVER_TOOL_DATA` legt unter dem temporären `HOME` nichts an.

## Offen

- **Kein Test gegen die echten Quellen.** Geprüft werden Ablauf und Prüfsummen
  gegen Attrappen; der erste echte Download ist ein Handgriff
  (`quiver-rea` starten, `ghidra_install` mit `confirm: true`).
- **Ghidra 12.2 ist nicht reas verifizierte Fassung** (12.1.4). Wer genau die
  geprüfte Fassung will: `rea/ghidra-anheben.sh 12.1.4`.
