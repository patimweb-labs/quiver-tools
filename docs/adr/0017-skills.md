# 0017 – Skills: Werkzeuge statt Resources, Quellen im Programm, Installation nur per Schalter

> Stand: 2026-12-02. Aufgabe: [docs/aufgaben/22-skills.md](../aufgaben/22-skills.md).
> Quelle der ersten Skills: <https://github.com/mattpocock/skills>, Commit
> `5863806dd4e15c63174bee4e7515a4256792ecfa`.

## Kontext

Ein Skill ist ein Ordner mit `SKILL.md` – Frontmatter mit `name` und
`description`, danach Anweisungen – und optionalen Zusatzdateien (Vorlagen,
Skripte, `agents/openai.yaml`). Agenten wie Claude Code und pi lesen solche
Ordner aus einem festen Verzeichnis und laden den Inhalt erst, wenn eine Aufgabe
dazu passt.

`quiver-skills` soll diese Skills an **alle** Agenten bringen, die quiver
benutzen – ohne dass jeder Agent sie einzeln bekommt. Fünf Fragen prägen die
Bauform:

1. **Werkzeuge oder Resources?** MCP kennt beides. Der quiver-Client reicht aber
   heute nur die **Werkzeuge** eines Bibliothekseintrags an die Agenten durch;
   Resources und Erweiterungen kommen nicht an.
2. **Woher kommen die Skills?** Aus einem fremden Repository, das sich ändern
   kann. Ein Agent soll immer denselben, prüfbaren Stand sehen.
3. **Darf ein Agent Skills ablegen?** Das schreibt in ein Verzeichnis außerhalb
   des Arbeitsordners – in einen Ordner, den auch andere Werkzeuge und der
   Mensch benutzen.
4. **Wie kommt die Lizenz mit?** Die Skills sind MIT, unser Programm auch – aber
   der Copyright-Vermerk von Matt Pocock muss beim Verteilen dabei sein.
5. **Was kommt später?** MCP standardisiert Skills gerade (SEP-2640,
   `io.modelcontextprotocol/skills`, `skills/list`, `skill://`-Resources).

## Entscheidung

### 1. Werkzeuge, nicht Resources

`skills_list`, `skill_read`, `skill_install`, `skill_uninstall` sind Werkzeuge.
Ein Resource-Endpunkt wäre für MCP-Standards richtiger, aber er käme heute bei
keinem Agenten an: der Client gibt nur Werkzeuge weiter. `skills_list` liefert
deshalb die Metadaten (Name, Beschreibung, Kategorie, Quelle, Zusatzdateien) und
`skill_read` den Text einer Datei – der Agent liest damit genau so, wie er eine
Resource läse.

*Begründung:* ein Werkzeug, das ankommt, ist mehr wert als eine Resource, die
niemand sieht. *Preis:* der Text geht als Werkzeug-Antwort durch das
Sprachmodell, nicht als Resource in einen Cache – für Skills von wenigen
Kilobyte ist das der richtige Preis.

### 2. Quellen festgeschrieben und eingebettet

Jede Quelle liegt als Ordner unter `crates/skills/quellen/<name>/` im Repo, mit
`LICENSE` und `QUELLE.toml` (URL, Commit, Datum, Lizenz, Urheber). `build.rs`
prüft jede `SKILL.md` mit **demselben** Frontmatter-Leser, den das Programm
benutzt, packt jede Datei mit gzip und schreibt den Index, den
`src/quelle.rs` einbindet.

- **Kein Netz zur Laufzeit.** Ein Skill, den ein Agent liest, ist genau der, den
  das Repository festhält – egal, was upstream inzwischen treibt.
- **Gepackt**, weil der Text sonst dreimal so viel Platz braucht: 232 KB roh
  gegen 107 KB gepackt (31 Skills, 88 Dateien plus die Lizenz). Das Programm wiegt 4,9 MB
  (macOS aarch64, ungestrippt).
- **Erweiterbar:** eine weitere Quelle ist ein weiterer Ordner mit
  `QUELLE.toml`. Bei gleichem Skill-Namen gewinnt die erste Quelle
  (Ordner alphabetisch), und der Build sagt es als Warnung. Ein fehlendes
  `name`/`description`, ein unsicherer Name oder eine Datei über 4 MB **bricht
  den Build ab** – lieber kein Programm als ein kaputter Katalog.
- `crates/skills/anheben.sh <quelle> <commit>` holt einen neuen Stand und zeigt
  den Diff der Dateiliste, damit man vor dem Commit sieht, was kommt und geht.

*Begründung:* Reproduzierbarkeit ohne Dienst, und ein Update ist ein Commit mit
lesbarem Diff. *Preis:* jeder neue Stand vergrößert das Repository und das
Programm; der Abgleich mit upstream ist Handarbeit (`anheben.sh`).

**Nicht dabei:** `skills/in-progress/` (der Autor führt diese Skills selbst als
unfertig) und `deprecated/` (nur ein README). Die `README.md` der Kategorien
entfallen ebenfalls – sie sind keine Skills.

### 3. Installation nur mit Schalter, nur in geprüfte Ordner

`skill_install` und `skill_uninstall` erscheinen **gar nicht** in `tools/list`,
solange das Feld `install` (`SKILLS_INSTALL`) nicht ausdrücklich `true` ist. Sie
sind nicht nur gesperrt, sondern unsichtbar – ein Agent kann nicht auf die Idee
kommen, einen Skill abzulegen.

Angeboten werden nur Ziele, deren Ort geprüft ist: `claude_code`
(`~/.claude/skills/`) und `pi` (`~/.pi/agent/skills/`). **Codex fehlt**, weil auf
dem Prüfgerät kein Codex liegt und sein Skill-Ordner damit nicht nachgesehen
ist; ein ungeprüftes Ziel wird nicht angeboten, sondern abgelehnt
(`~/.agents/skills/` ist zwar die gemeinsame Ablage der Agent-Skills-Spezifikation,
aber für Codex nicht bestätigt).

Ein abgelegter Skill trägt `.quiver-skills.json` mit Quelle, Commit und
Zeitpunkt. Nur ein Ordner mit dieser Markierung (und demselben Namen) darf
ersetzt oder entfernt werden; alles andere ist ein Fehler und bleibt
unangetastet. Ohne `confirm: true` antwortet das Werkzeug nur mit dem Plan.
Mitgeliefert wird die `LICENSE` der Quelle.

*Begründung:* das eine Feld, das in ein fremdes Verzeichnis schreiben darf,
gehört dem User – nicht dem Agenten. *Preis:* wer Skills automatisch verteilen
will, muss den Schalter einmal im quiver-Fenster setzen; und die Liste der Ziele
wächst nur, wenn jemand den Ort eines weiteren Agenten nachsieht.

### 4. Lizenz: MIT bleibt MIT

Die Skills behalten ihre MIT-Lizenz mit dem Copyright von Matt Pocock: die
`LICENSE` der Quelle liegt im Repo, im Programm und im abgelegten Ordner, und
`skills_list` nennt Quelle, Commit, Lizenz und Urheber. `skill_read` gibt sie auf
`file: "LICENSE"` zurück. Das Crate selbst steht wie der Rest unter MIT.

### 5. SEP-2640 kommt später, ohne Umbau

Die Datenstruktur ist schon die der Erweiterung: `quelle::Skill` (Name,
Beschreibung, Kategorie, Quelle, Dateien) und `quelle::Datei` (relativer Pfad,
gepackter Inhalt) bilden ab, was `skills/list` und `skill://<quelle>/<skill>/<datei>`
brauchen. Was fehlt, liegt **nicht** hier: der quiver-Client müsste Resources und
Erweiterungen durchreichen (Server-Capabilities, `notifications`, Resources lesen).
Erst dann kommen `skills/list` und die `skill://`-Resources als zweiter Weg
neben die Werkzeuge.

## Offene Punkte

1. **SEP-2640 / Resources** (siehe 5): braucht einen quiver-Client, der Resources
   und Erweiterungen durchreicht. Dann `skills/list` und `skill://` zusätzlich zu
   den vier Werkzeugen anbieten – die Daten sind dafür schon da.
2. **Codex und andere Agenten**: deren Skill-Ordner prüfen und in `Agent`
   aufnehmen; solange ungeprüft, bleibt das Ziel abgelehnt.
3. **Weitere Quellen**: jede weitere Quelle ist ein Ordner mit `QUELLE.toml`. Bei
   Namensgleichheit gewinnt die erste – wenn das zu eng wird, braucht es einen
   sichtbaren Namensraum (`quelle/skill`) statt des bloßen Namens.
4. **Schreibschutz des Kerns**: `install` ist bewusst **nicht** das Feld
   `schreiben` aus SPEC §2b. Es gibt hier nichts zu „schreiben“ außer einem
   Ordner im Home; der Vertragstest über alle Programme führt das Werkzeug darum
   nicht in seiner Liste, sondern `crates/skills/tests/werkzeuge.rs` prüft
   Schalter, Unsichtbarkeit und Markierung.
