# quiver-skills

Agent-Skills als MCP-Tool: **lesen, filtern und auf Wunsch in den Skill-Ordner
eines Agenten legen**. Reines Rust, die Skills stecken im Programm – **keine
Anmeldung, kein Netz**.

Für wen: für Agenten, die eine erprobte Arbeitsweise (TDD, Code-Review, Bug-Diagnose,
Schreiben für Agenten …) befolgen sollen, ohne dass jeder Agent die Skills einzeln
bekommt. Festlegungen und Preis: [ADR 0017](../../docs/adr/0017-skills.md).

```
quellen/<quelle>/skills/<kategorie>/<skill>/SKILL.md
        │  build.rs: Frontmatter prüfen, gzip, Index
        ▼
eingebetteter Katalog ──► skills_list / skill_read ──► Agent
                       └► skill_install (nur mit Schalter) ──► ~/.claude/skills/…
```

## Felder (quiver-Fenster)

| Feld | Art | Pflicht | Standard | Bedeutung |
|---|---|---|---|---|
| `install` | Schalter | nein | **aus** | zeigt und erlaubt `skill_install` und `skill_uninstall` |
| `filter` | Text | nein | – | Kategorien oder Namen, kommagetrennt; leer = alle |

Es gibt **keine Zugangsdaten**.

```bash
quiver-skills            # MCP über stdio (so startet quiver es)
quiver-skills eintrag    # Bibliothekseintrag für mcp-quiver
quiver-skills testen     # Katalog und Schalter prüfen (SKILLS_INSTALL, SKILLS_FILTER)
```

## Werkzeuge

| Werkzeug | Art | Antwort |
|---|---|---|
| `skills_list` | lesend | Name, Beschreibung, Kategorie, Quelle mit Lizenz und Commit, Zusatzdateien; `query` filtert |
| `skill_read` | lesend | eine Datei als Text (`SKILL.md` oder eine Datei aus der Liste, `LICENSE` für die Lizenz) |
| `skill_install` | nur mit `install` | Plan ohne `confirm: true`; danach der Skill im Ordner eines Agenten, mit Markierung |
| `skill_uninstall` | nur mit `install` | Plan ohne `confirm: true`; entfernt nur Ordner mit Markierung |

Angebotene Ziele (beide nachgesehen): `claude_code` → `~/.claude/skills/<name>/`,
`pi` → `~/.pi/agent/skills/<name>/`. Jeder andere Agent – auch `codex` – wird
abgelehnt, weil sein Skill-Ordner nicht geprüft ist.

## Quellen

| Quelle | Upstream | Commit | Lizenz |
|---|---|---|---|
| `mattpocock` | <https://github.com/mattpocock/skills> | `5863806dd4e15c63174bee4e7515a4256792ecfa` | MIT, Copyright (c) 2026 Matt Pocock |

31 Skills in `engineering`, `misc` und `productivity`; `in-progress/` und
`deprecated/` bleiben draußen. Jede Quelle ist ein Ordner unter `quellen/` mit
`QUELLE.toml`; bei Namensgleichheit gewinnt die erste Quelle, und der Build warnt.
232 KB Text werden zu 107 KB gepackt; das Programm wiegt 4,9 MB (macOS aarch64,
ungestrippt).

```bash
crates/skills/anheben.sh mattpocock <commit>   # neuer Stand + Diff der Dateiliste
```

## Tests

`cargo test -p quiver-skills` – ohne Netz, ohne echtes Home: die
Installationstests laufen gegen ein temporäres Verzeichnis, das sie dem Server
mitgeben.

Grenzen und Details: [docs/tools/skills.md](../../docs/tools/skills.md).
