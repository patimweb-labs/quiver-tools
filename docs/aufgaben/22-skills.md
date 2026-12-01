# 22 – quiver-skills

Neues Tool `quiver-skills`: Agent-Skills über MCP an alle Agenten, die quiver
benutzen. ADR [0017](../adr/0017-skills.md). Aufbau und Felder wie
[18-drawio.md](18-drawio.md); Vorlage für die Form ist ein einfaches Tool
(`crates/drawio`).

- Quelle: <https://github.com/mattpocock/skills>, festgelegt auf Commit
  `5863806dd4e15c63174bee4e7515a4256792ecfa` (2026-11-12, MIT). Im Repo unter
  `crates/skills/quellen/mattpocock/` mit `LICENSE` und `QUELLE.toml`.
- **Ohne** `skills/in-progress/` (der Autor führt sie als unfertig) und ohne
  `deprecated/`. Alle anderen Kategorien: `engineering`, `misc`, `productivity` →
  **31 Skills**. `agents/openai.yaml` und andere Zusatzdateien bleiben. Skripte
  gehen als Text mit, werden nie ausgeführt.
- Eingebettet über `build.rs`: jede Datei gzip-gepackt, Frontmatter beim Bau
  geprüft, Namensgleichheit → erste Quelle gewinnt, Warnung im Build. 232 KB roh (88 Dateien plus Lizenz),
  107 KB gepackt.
- `crates/skills/anheben.sh <quelle> <commit>` holt einen neuen Stand und zeigt
  den Diff der Dateiliste.

## Werkzeuge (englisch)

| Werkzeug | Art | Parameter |
|---|---|---|
| `skills_list` | lesend | `query` |
| `skill_read` | lesend | `name`, `file` (Standard `SKILL.md`) |
| `skill_install` | nur mit `install` | `name`, `agent`, `confirm` |
| `skill_uninstall` | nur mit `install` | `name`, `agent`, `confirm` |

- `skills_list`: Name, Beschreibung, Kategorie, Quelle (URL, Commit, Datum,
  Lizenz, Urheber) und die Zusatzdateien; `query` filtert über Name und
  Beschreibung.
- `skill_read`: nur Dateien aus der Liste plus `LICENSE`; `..`, führender `/` und
  Backslash sind gesperrt.
- `skill_install`: `claude_code` (`~/.claude/skills/`) und `pi`
  (`~/.pi/agent/skills/`) – beide nachgesehen; alles andere (auch `codex`) wird
  abgelehnt, weil ungeprüft. Ohne `confirm: true` nur der Plan. Markierung
  `.quiver-skills.json` mit Quelle und Commit; fremde Ordner werden nie
  überschrieben.
- `skill_uninstall`: entfernt nur markierte Ordner, ohne `confirm: true` nur der
  Plan.
- Server-Instruktionen: „es gibt Skills, prüfe mit `skills_list`, lies mit
  `skill_read`, folge ihm“ – Namen und Einzeiler, solange das unter etwa
  2.000 Zeichen bleibt, sonst nur die Anzahl.

## Felder

| Feld | Art | Standard |
|---|---|---|
| `install` | Schalter | **aus** |
| `filter` | Text | – (leer = alle) |

Schalter verstehen `true`/`false`. Ohne `install` fehlen die beiden schreibenden
Werkzeuge in `tools/list` ganz.

## Einbindung, Lizenz, Doku

- Workspace-Mitglied, `[[bin]] quiver-skills`, Release über `verteilung/paket.sh`
  (erkennt die Programme an `crates/*/Cargo.toml`), Cargo.lock in
  `release-please-config.json`, Eintrag in `crates/kern/tests/eintrag_namen.rs`.
- Crate unter MIT; die Skills behalten ihre MIT-Lizenz mit Copyright von Matt
  Pocock.
- Doku: `docs/tools/skills.md`, `docs/adr/0017-skills.md`, Listen in
  `docs/tools/README.md` und `README.md`.

## Tests

Gültiges Frontmatter und eindeutige Namen, `in-progress` nicht dabei, Index
gleich Datei, `skills_list`/`skill_read`, Suche, Filter, Pfad-Ausbruch,
`skill_install`/`skill_uninstall` nur gegen temporäres Home (Plan ohne `confirm`,
Markierung, fremder Ordner bleibt, Deinstallation nur markierter Ordner), Fehlen
der Werkzeuge ohne Schalter, Länge der Instruktionen. **Nie** das echte Home.
