# 0015 – Blender: Portierung statt `uv`-Bundle, GPL-Kiste, eigenes Sicherheitsmodell

> Stand: 2026-12-01. Aufgabe: [docs/aufgaben/19-blender.md](../aufgaben/19-blender.md).
> Vorlage: Blender Lab `blender_mcp`, Version 1.0.2, Commit `dbbf836`
> (<https://projects.blender.org/lab/blender_mcp>), gelesen, nicht ausgeführt.

## Kontext

Blender Lab veröffentlicht einen MCP-Server für Blender: ein Python-Programm
(`blender-mcp`), das ein MCP-Client über stdio startet und das über einen
TCP-Socket mit einem Blender-Add-on spricht. Das Add-on läuft in Blender, führt
Python aus und schickt das Ergebnis zurück. Ausgeliefert wird das Ganze als
`uv`-Projekt: der Client braucht Python ≥ 3.10 und `uv`, das beim ersten Start
`docutils`, `mcp` und `pyyaml` von PyPI holt.

Für quiver-tools ist das die falsche Form: hier ist jedes Werkzeug ein kleines
Programm ohne Laufzeit, ohne `npx`, ohne Python. Fünf Entscheidungen prägen die
Portierung:

1. **Wie viel Original?** Ein Agent soll das Werkzeug genauso benutzen wie in
   Claude. Also: dieselben Namen, Beschreibungen, Parameter, Kennzeichnungen
   und Antwortformen – und dieselbe Dokumentationssuche, sonst liefert eine
   Anfrage andere Treffer.
2. **Was passiert mit dem Python, das in Blender läuft?** Es sind rund 2 000
   Zeilen, die `bpy` benutzen, und sie sind der eigentliche Inhalt der
   Werkzeuge.
3. **Was passiert mit 16 MB Dokumentation?** Die Vorlage liefert die
   Blender-Python-API und das Handbuch als RST mit; ohne sie ist
   `search_*_docs` und `get_python_api_docs` wertlos.
4. **Welche Lizenz?** Die Vorlage steht unter GPL-3.0-or-later, dieser
   Arbeitsbereich unter MIT.
5. **Wie sicher ist das?** Das Add-on hat keine Anmeldung. Wer den Port
   erreicht, führt Code in Blender aus.

## Entscheidung

### 1. Portierung, keine Einbettung von Python

`quiver-blender` ist ein Rust-Programm, das dasselbe tut wie das Original. Kein
Python auf dem Gerät, kein `uv`, nichts von PyPI. Der Vertrag mit dem Agenten
ist zeichengleich: die Beschreibungen stammen aus dem Abzug
`EXPECTED_TOOLS` der Vorlage (`crates/blender/tests/original_werkzeuge.json`)
und werden von `tests/vertrag.rs` wortgleich geprüft.

*Preis:* jede Änderung am Original muss von Hand nachgezogen werden. Ein
Skript, das die Vorlage liest, gibt es bewusst nicht – die Vorlage ist eine
Momentaufnahme, kein Build-Eingang.

### 2. Das Python in Blender bleibt Python, und es bleibt unverändert

Die `*_toolcode.py` und `_template_*.py` liegen als Dateien unter
`crates/blender/src/code/` und werden mit `include_str!` eingebettet. Zwei
Schritte macht das Programm, genau wie die Vorlage:

- **Einfügen**: `# @include_begin: _template_x.py` … `# @include_end` wird durch
  die Vorlage ersetzt (`toolcode_load_from_filepath`).
- **Aufrufform**: hinten wird `main(<Parameter>)` angehängt, und das Ergebnis
  wird zu `result` – oder, wenn `main` etwas Aufrufbares liefert, zu
  `check_is_finished` für die verzögerte Antwort des Add-ons
  (`toolcode_wrap_with_calling_convention`).

Die Parameter setzt `python::params` als `Params(name='Cube')` ein, mit
derselben `repr()`-Schreibweise wie CPython – sonst käme ein anderes Skript
heraus.

*Preis:* die Python-Dateien sind GPL-Code im Repo, also steht die Kiste unter
GPL. Das ist Punkt 4.

### 3. Das Protokoll ist das der Vorlage, mit Grenzen

TCP zum Add-on, JSON mit einem **Null-Byte** als Ende, nicht mit einer
Längenangabe im Kopf. Der Grund steht im Add-on: ein Screenshot als Base64
sprengt jeden Sendepuffer, das Add-on schreibt die Antwort in Stücken, und erst
das Null-Byte sagt, wo sie endet. Gelesen wird bis dorthin.

```text
→ {"type": "execute", "code": "<python>", "strict_json": true}\0
← {"status": "ok", "result": {...}}\0
```

Die Fehlermeldungen sind englisch und lauten wie im Original
(`Cannot connect to Blender at localhost:9876. …`); ergänzt ist nur der Verweis
auf die Add-on-Seite.

Grenzen, die die Vorlage nicht hatte:

| Grenze | Wert | Warum |
| --- | --- | --- |
| Antwort | 64 MiB | die Vorlage liest ohne Grenze; ein entlaufener Strom soll nicht den Speicher fressen |
| Frist zum Add-on | 300 s wie im Original, **2 s** für `blender_status` und `testen` | ein fremder, nicht erreichbarer Host darf die Statusabfrage nicht fünf Minuten aufhalten |
| `blender --background` | 120 s wie im Original | — |

*Preis:* eine Antwort über 64 MiB ist ein Fehler. Ein Screenshot in voller
Auflösung liegt bei 1–2 MB; die Grenze ist zwei Größenordnungen darüber.

### 4. Eigene GPL-Kiste, der Rest bleibt MIT

`crates/blender` steht unter `GPL-3.0-or-later`: `license` in der `Cargo.toml`,
`crates/blender/LICENSE` mit dem GPL-Text, SPDX-Köpfe in allen Dateien, ein
Vermerk „Portierung von Blender Lab blender_mcp (Blender Authors),
GPL-3.0-or-later“. Der übrige Arbeitsbereich bleibt MIT.

Die Richtung der Abhängigkeiten ist geprüft: die Kiste hängt nur an MIT- und
Apache-Bausteinen (`quiver-tools-kern`, `rmcp`, `serde`, `serde_json`,
`thiserror`, `tokio`, `tracing`, `regex`, `flate2`, `anyhow`) – und **keine**
MIT-Kiste des Arbeitsbereichs hängt an `quiver-blender`. Ein GPL-Programm neben
MIT-Programmen in einem Archiv ist unbedenklich, solange nichts davon das andere
einbindet; `verteilung/paket.sh` legt die Programme flach nebeneinander, ohne
sie zu linken.

*Preis:* `grep -r "GPL"` findet ab jetzt eine zweite Lizenz im Repo. Wer die
Kiste forkt, forkt GPL-Code. Ein `cargo deny` gibt es in diesem Repo nicht; die
Prüfung ist darum hier festgehalten und in `tests/lizenz.rs` maschinell: die
Kiste darf in keiner `Cargo.toml` eines MIT-Crates als Abhängigkeit stehen.

### 5. Eigenes Sicherheitsmodell – und warum es vom Rest abweicht

Das Add-on hat **keine Anmeldung**. Es lauscht auf `localhost:9876`, und wer
diesen Port erreicht, führt beliebigen Python-Code in Blender aus. Alles, was
dieses Programm dagegen tun kann, ist:

- **nur den eingestellten Host verbinden** – es gibt keine Liste, kein
  Ausprobieren, keine Weiterleitung;
- **`blender_status` warnt**, sobald `mcp_host` nicht der eigene Rechner ist
  (`localhost`, `127.0.0.0/8`, `::1`, `*.localhost`);
- **`execute_code`** (Standard **an**) blendet `execute_blender_code` und
  `execute_blender_code_for_cli` aus der Werkzeugliste aus; ein Aufruf darauf
  antwortet mit einem Hinweis und schickt **nichts**;
- **keine Datei schreiben** außer dem, was die Werkzeuge selbst tun
  (`render_*_to_path` schreibt genau den Pfad, den der Agent nennt).

**Bewusst nicht übernommen** ist der Schreibschutz des Kerns (SPEC §2b): das
Original hat keinen `write`-Schalter, und `jump_to_tab_by_name` zu sperren
änderte das Verhalten, auf das ein Agent gebaut hat. Die Kennzeichnungen
(`destructiveHint` für die beiden `execute_*`, die vier `jump_*` und
`render_thumbnail_to_path`) sind dieselben wie im Original; sie sind ein Hinweis
an den Client, keine Sperre. Die Sperre ist `execute_code`.

*Preis:* ein Agent kann Arbeitsbereiche wechseln und ein Thumbnail über eine
Datei rendern, ohne dass der User etwas einschalten muss. Das ist genau das
Verhalten des Originals; es steht in [security.md](../security.md) und in der
Hilfe des Feldes.

## Folgen

- Neues Programm `quiver-blender`, fünfundzwanzig Werkzeuge des Originals plus
  `blender_status` und `blender_profile`; die `_for_cli`-Werkzeuge brauchen kein
  laufendes Blender, sondern `blender --background`.
- Die Dokumentation liegt eingebettet im Programm (16 MB RST → 2,5 MB gzip); das
  gestrippte Release-Programm wächst dadurch von 5,0 MB auf 7,5 MB.
- Tests laufen gegen ein **Mock-Add-on** im Testprozess (TCP, Null-Byte-JSON)
  und gegen ein Shell-Skript als `BLENDER_PATH`. Kein Test startet Blender, kein
  Test liest das echte HOME.
- Der Vertrag mit dem Original ist ein Test
  (`crates/blender/tests/vertrag.rs`): Namen, Beschreibungen, Parametertypen,
  Pflichtfelder, Auswahlwerte und Standardwerte.
- Das Add-on liefern wir **nicht** aus. Der User installiert die offizielle
  Erweiterung; jede Meldung nennt <https://www.blender.org/lab/mcp-server/>.

## Grenzen, die bewusst bleiben

- **Der RST-Leser ist nicht docutils.** Er bildet die Sicht der Vorlage nach
  (Abschnitte, Absätze, die drei Gruppen von Anweisungen, Definitionen), aber
  Inline-Auszeichnung (`*kursiv*`, ```literal```) bleibt im Absatztext stehen,
  statt weggerendert zu werden. Die Wörter sind dieselben, also auch die
  Treffer; der `text` eines Treffers kann sich in der Auszeichnung
  unterscheiden. Das steht auch im Kopf von `src/doku/rst.rs`.
- **Was nur ein echtes Blender zeigt:** ob die Python-Schnipsel in der
  jeweiligen Blender-Version laufen, ob eine Antwort so aussieht wie erwartet,
  und ob das Add-on wirklich auf `localhost:9876` lauscht.
- **Kein HTTP-Transport.** Das Original kann zusätzlich per HTTP dienen (für die
  Web-Oberfläche von Llama.cpp). Hier gibt es nur stdio, wie bei jedem anderen
  Programm dieses Arbeitsbereichs.
- **Keine eigene Add-on-Version** und keine Anmeldung – beides gibt es im
  Original nicht, und beides wäre eine eigene Erfindung.
