# Release der Programme

Die Version kommt aus den Conventional Commits: `release-please` führt einen
Release-PR, in dem Version (in `Cargo.toml` und `Cargo.lock`) und `CHANGELOG.md`
stehen. Wird dieser PR gemergt, legt derselbe Workflow-Lauf Tag und Release an,
baut die fünf Archive, prüft sie und hängt sie samt `SHA256SUMS` an. Der Weg über
einen Tag von Hand bleibt daneben bestehen.

Warum Tag und Bau im selben Lauf: einen Tag, den `GITHUB_TOKEN` anlegt, löst
**keinen** neuen Workflow aus. `release-please` erzeugt den Tag also in dem Lauf,
der danach bauen muss.

## Was ein Lauf tut

| Auslöser | Ergebnis |
|---|---|
| Push nach `main` ohne neues Release | nur der Release-PR wird geführt; es wird nichts gebaut |
| Merge des Release-PR (Push nach `main` mit neuem Release) | Tag und Release anlegen, fünf Archive bauen, prüfen, `SHA256SUMS` und Archive anhängen |
| Tag `vX.Y.Z` (von Hand) | dasselbe, Tag und Release kommen von Hand |
| „Run workflow“ | nur bauen; die Archive liegen als Artefakte am Lauf |
| Pull Request | nur bauen, und nur wenn `verteilung/**`, der Workflow oder die Release-Konfiguration sich ändern |

## Einmal bauen

Derselbe Stand wird nicht mehrfach gebaut. Der Stand ist der **Git-Baum**
(`git rev-parse HEAD^{tree}`), nicht der Commit: der Merge-Commit eines
Release-PR trägt denselben Baum wie dessen Kopf. Deshalb heißt jedes
Archiv-Artefakt

```
archiv-<baum>-<system>-<arch>
```

und der Job `uebernehmen` sucht vor dem Bauen nach genau diesen Namen
(`verteilung/uebernehmen.sh`). Findet er alle fünf, ist die Plattform-Matrix
übersprungen und der Lauf veröffentlicht nach einer Minute; fehlt eine, baut
**nur diese** Plattform, und der Rest wird übernommen. Findet er nichts, baut
der Lauf wie bisher.

Der Name allein ist kein Nachweis — ein Pull Request schreibt seinen eigenen
Artefaktnamen. Übernommen wird deshalb nur, wenn zusätzlich gilt:

- der Kopf-Commit des erzeugenden Laufs hat **denselben Baum** (bei Push, „Run
  workflow“ und beim Release-PR, dessen Zweig den Stand von `main` enthält, ist
  das der gebaute Stand),
- der erzeugende Zweig liegt in **diesem** Repository (`head_repository_id ==
  repository_id`), kommt also nicht aus einem Fork,
- `LISTE.json` im Archiv paßt zu Version, System und Architektur der Plattform.

Der Startbeweis (`--version`, `eintrag`, MCP) läuft weiterhin dort, wo gebaut
wird: fremde Programme lassen sich auf einem anderen System nicht starten. Vor
dem Veröffentlichen zählt `veroeffentlichen` die Archive gegen `PLATTFORMEN`
ab — ein fehlendes Archiv fällt auf, statt still mitzugehen.

Woher ein solcher Lauf kommt: „Run workflow“ auf demselben Stand, ein zweiter
Anlauf eines gescheiterten Release-Laufs — und der Release-Pull-Request selbst.
Dessen Läufe hält GitHub allerdings zurück (`action_required`), weil
`GITHUB_TOKEN` den PR angelegt hat, und ein `push` auf den Release-Zweig löst
auch nichts aus (von `GITHUB_TOKEN` ausgelöste Ereignisse starten keine
Workflows). Wer die Archive vorab will, gibt den Lauf am Release-PR einmal in
der Oberfläche frei; ohne Freigabe baut der Release-Lauf selbst. Nachlesen und
nachmessen: [ci-zeiten.md](ci-zeiten.md).

Artefakte liegen sieben Tage (`retention-days`). Ein Release-PR, der länger
offen bleibt, findet seine Archive nicht mehr — dann wird gebaut, wie es vorher
immer war.

Gebaut wird auf fünf Läufern, je System ein Archiv:

| System | Architektur | Läufer |
|---|---|---|
| macOS | `aarch64`, `x86_64` | `macos-latest`, `macos-15-intel` |
| Windows | `x86_64` | `windows-2025` |
| Linux | `x86_64`, `aarch64` | `ubuntu-22.04`, `ubuntu-22.04-arm` |

Der Name ist `quiver-tools-<version>-<system>-<arch>.tar.gz`, also etwa
`quiver-tools-0.1.0-macos-aarch64.tar.gz` (die Aufgabe sagt „arm64/x64“; im Namen
steht die Rust-Schreibweise `aarch64`/`x86_64`, damit er zur Zielplattform passt).

`quiver-rea` ist das einzige Programm, das nicht aus Rust kommt: `rea/` baut es
mit **Bun** aus dem npm-Paket `rea-agents` (`verteilung/rea-bauen.sh`,
[ADR 0016](adr/0016-rea.md)). Der Bau braucht deshalb **Node/npm** (aus
`rea/package-lock.json`, `npm ci`) und **Bun** in der Version aus
`rea/bun-version` — nur zum Bauen; ins Archiv geht das fertige Programm. Beim
ersten Start entpackt es sein npm-Paket in den Zwischenspeicher des Users
(rund 190 MB) und startet von dort.

In jedem Archiv liegen die Programme **flach** nebeneinander und `LISTE.json` mit
Name, Version, Größe und SHA-256 je Programm. Der quiver-Server übernimmt die
Archive und liefert jedem Gerät die zugewiesenen Programme:

```json
{
  "version": "0.1.0",
  "system": "macos",
  "arch": "aarch64",
  "programme": [
    { "name": "quiver-abap", "version": "0.1.0", "groesse": 8123456, "sha256": "…" }
  ]
}
```

Dazu kommt `SHA256SUMS` über **alle** Archive; es liegt neben ihnen am Release,
nicht in ihnen.

## Wer die Version anhebt

`release-please` liest die Commits seit dem letzten Release und schlägt die
nächste Version vor. `bump-minor-pre-major: true` gilt bis 1.0: ein `feat` hebt
die zweite Stelle (0.1.0 → 0.2.0), ein `fix` die dritte (0.1.0 → 0.1.1). Ein
`feat!`/`BREAKING CHANGE` hebt bis 1.0 ebenfalls nur die zweite Stelle, danach
die erste.

| Datei | Rolle |
|---|---|
| `release-please-config.json` | Release-Typ, Tag-Form (`v<version>`, ohne Komponente), Abschnitte des Changelogs, die Dateien mit der Version |
| `.release-please-manifest.json` | der Stand, der zuletzt veröffentlicht wurde — heute `0.1.0` |
| `CHANGELOG.md` | die Historie; von Hand steht hier nur der Eintrag zu `0.1.0` |
| `Cargo.toml` (`[workspace.package] version`) | die eine Version, die alle Kisten erben |
| `Cargo.lock` | dieselbe Version je Kiste, sonst bricht `--locked` |

Die Version wird **nur** über `release-please` angehoben; von Hand ist sie ein
Fehler, weil `Cargo.lock` und `CHANGELOG.md` sonst auseinanderlaufen. Was der
Agent nicht kann: die Läufe zum Release-PR entstehen zwar, GitHub hält sie aber
als `action_required` zurück, weil `GITHUB_TOKEN` den PR angelegt hat — die
Prüfungen aus `pruefen.yml` laufen auf ihm also erst nach einer Freigabe in der
Oberfläche (siehe `docs/offen.md`, „Einmal bauen“ oben).

## Der Tag von Hand

Ein Tag bleibt möglich, etwa für eine Fassung aus einem Stand, der noch nicht
über den Release-PR lief:

1. Version in `Cargo.toml` anheben; ein `cargo build` zieht `Cargo.lock` nach.
   Beides gehört in denselben Commit (und `CHANGELOG.md` mit dem Eintrag).
2. Über Branch und Pull Request nach `main` — `main` bleibt lauffähig.
3. `git tag vX.Y.Z` setzen und den Tag pushen.
4. Der Lauf baut alle Archive, prüft sie und legt das Release an. Passt der Tag
   nicht zur Version, bricht er vor dem ersten Bau ab.

## Eine veröffentlichte Version bleibt, wie sie ist

Vor dem Bau fragt `verteilung/release-ziel.sh`, ob es zu dem Tag schon ein
Release mit Dateien gibt:

- **kein Release** → wird angelegt,
- **Release ohne Dateien** (der Bau ist früher gescheitert) → wird ergänzt,
- **Release mit Dateien** → Abbruch: dieselbe Version ein zweites Mal ist ein
  Fehler. Es wird weder neu gebaut noch mit `--clobber` überschrieben. Für eine
  neue Fassung steigt die Version, und das macht der Release-PR.

Die erste Fassung **`v0.1.0`** ist auf dem Weg vor `release-please` entstanden
und bleibt, wie sie ist: `.release-please-manifest.json` führt sie als
veröffentlicht, `bootstrap-sha` markiert für den ersten Lauf den Commit, bis zu
dem die Historie als veröffentlicht gilt. `gh release upload` läuft ohne
`--clobber`, damit auch ein Fehlgriff am Tag nichts überschreibt.

Was ein Lauf mit Tag und Release vorhat, lässt sich ohne CI durchspielen:
`verteilung/release-ziel.sh` liest die Ereignisumgebung und gibt
`version=`, `tag=` und `veroeffentlichen=` aus (siehe „Lokal“).

## Nativ, nicht über Kreuz

Jedes System baut auf seinem eigenen Läufer. Rust unter Emulation (etwa aarch64 auf
einem x86_64-Läufer) braucht eine Stunde statt Minuten, und ein Cross-Compile von
`aws-lc-sys` und `russh` wäre eine Fehlerquelle ohne Gewinn.

Linux baut auf **22.04** (glibc 2.35): ein Programm, das nur auf dem neuesten Image
läuft, hilft niemandem.

## Strippen, Signieren, Laufzeit

- **Gestrippt** wird mit `strip` (macOS: `strip -x`, damit die dynamischen Symbole
  bleiben). Windows braucht das nicht: dort liegen die Debug-Informationen in einer
  eigenen `.pdb`, das Programm selbst trägt keine.
- **macOS wird ad hoc signiert** (`codesign --force --sign -`, nach dem Strippen,
  weil die Signatur über den Bytes liegt). Es gibt kein Apple-Konto und kein
  Zertifikat; Gatekeeper fragt beim ersten Start nach einer Bestätigung. Das steht
  so im Release-Text.
- **Windows braucht keine zusätzliche Laufzeit**: gebaut mit
  `-C target-feature=+crt-static`, also statischer C-Runtime. Damit hängt das
  Programm weder am VC++-Redistributable noch an MSYS- oder Cygwin-DLLs; es läuft
  allein. Das Subsystem bleibt „Konsole“, weil MCP über stdin/stdout läuft — ein
  `windows`-Subsystem würde beides kappen.
- `--locked`: gebaut wird genau der Stand aus `Cargo.lock`, damit ein Release
  reproduzierbar ist.

## Die Bibliothekseinträge im Release

Neben den Archiven liegt am Release **`ENTRIES.json`**: die Bibliothekseinträge
**aller** Programme in einer Datei, je Eintrag genau das, was
`quiver-<tool> eintrag` ausgibt — nichts umbenannt, nichts ergänzt, nach `id`
sortiert:

```json
{
 "version": "0.9.0",
 "entries": [
  { "id": "abap", "version": "0.9.0", "titel": "ABAP", "laufzeit": { … }, "mehrfach": { … }, "connectionTest": ["testen"] },
  { "id": "blender", "version": "0.9.0", … }
 ]
}
```

Wozu: mcp-quiver hält die Einträge in seiner Datenbank. Ein neues Release ändert
dort nichts — ein neues Feld (etwa der Schalter `execute` bei ABAP) oder
`connectionTest` käme nie an. Mit `ENTRIES.json` gleicht der Server seine
Bibliothek gegen das Release ab, statt die Programme einzeln zu fragen.

Erzeugt wird die Datei von **`verteilung/eintraege.sh <ordner> <version>
[ausgabedatei]`** — damit lokal und im Workflow derselbe Weg gilt:

- Grundlage sind die **gebauten** Programme, nicht `cargo run`: geprüft und
  ausgeliefert wird dasselbe Programm, und der Lauf braucht keinen zweiten Bau.
  Im Release-Lauf ist das der entpackte **Linux-x86_64**-Tarball (die Programme
  laufen auf dem Läufer); der Eintrag ist plattformneutral, denn `laufzeit.befehl`
  ist `quiver-<tool>` und nie ein Pfad.
- Der Lauf bricht ab, wenn ein Programm `eintrag` nicht kann, die Ausgabe kein
  gültiges JSON-Objekt ist, `id` oder `version` fehlt, eine `version` nicht der
  Release-Version entspricht oder eine Kennung doppelt vorkommt.
- Verglichen wird mit den `[[bin]]`-Abschnitten in `crates/*/Cargo.toml`: ein
  Programm, das fehlt, fällt auf, statt still aus der Datei zu verschwinden.
- Die Datei entsteht **vor** den Prüfsummen (`SHA256SUMS` deckt sie mit ab) und
  steht mit im Release-Text.

Derselbe Aufruf läuft im Prüflauf (`pruefen.yml`, Linux): dort entsteht die Datei
aus den frisch gebauten Programmen, und je Werkzeug muss `eintrag` gültiges JSON
mit `id` und `version` gleich der Arbeitsbereichs-Version liefern. Ein Programm,
das den Befehl verliert oder eine falsche Version meldet, fällt dort auf statt
erst beim Veröffentlichen.

## Die Prüfung vor der Veröffentlichung

`verteilung/pruefen.sh` arbeitet auf dem **Archiv**, nicht auf `target/` — geprüft
wird, was ausgeliefert wird:

1. Archiv entpacken, `LISTE.json` gegen die Programme halten (jedes Programm mit
   Name und SHA-256, keine Lücke in beide Richtungen).
2. Je Programm `--version`: Name und Version müssen stimmen.
3. Je Programm `eintrag`: der Bibliothekseintrag kommt als JSON (`name`, `titel`,
   `laufzeit`).
4. Je Programm MCP über Pipes: `initialize` und `tools/list` antworten. Das ist der
   eigentliche Startbeweis — das Programm spricht über stdin/stdout, ohne Konsole
   und ohne Zugang; fehlt der Zugang, antworten die Werkzeuge mit dem Hinweis statt
   mit einem Fehler.

`quiver-rea` wird an dieser Stelle **übersprungen**: sein erster Start schreibt
rund 190 MB in den Zwischenspeicher, und kein Test darf an das echte Zuhause des
Users kommen. Stattdessen prüft `verteilung/rea-rauchtest.sh` dasselbe (dazu
`eintrag`) mit einem temporären `HOME`/`USERPROFILE`; `verteilung/paket.sh` ruft
es direkt nach dem Signieren auf — also auf den Bytes, die ausgeliefert werden.

Ein Wächter bricht nach 30 s ab: ein Programm, das auf ein offenes stdin wartet,
darf den Lauf nicht festhalten (`timeout` gibt es nicht auf jedem System).

## Rechte und Geheimnisse

`permissions` ist oben leer; jeder Job nimmt sich Lesen. Schreiben dürfen nur zwei
Jobs: `release_please` (`contents: write`, `pull-requests: write`, damit er PR, Tag
und Release führt) und `veroeffentlichen` (`contents: write`, damit Archive und
`SHA256SUMS` ans Release kommen). Der Workflow braucht **keine Geheimnisse** —
auch nicht auf Pull Requests, wo keine ausgewertet werden.

Zwei Ausnahmen, beide klein und begründet:

- `uebernehmen` hat `actions: read` (Artefakte fremder Läufe lesen) und
  `continue-on-error` — scheitert er, baut der Lauf wie bisher.
- `Wiederholen` (`.github/workflows/wiederholen.yml`) hat `actions: write`:
  genau das verlangt ein `gh run rerun`. Der Workflow hängt an `workflow_run`,
  wiederholt höchstens einmal (`run_attempt == 1`) und nur, wenn kein Job
  wirklich gescheitert ist (`verteilung/wiederholen.sh`).

## Lokal

Dieselben Schritte, ohne CI:

```bash
verteilung/version.sh                  # Version aus [workspace.package]
verteilung/release-ziel.sh             # was dieser Lauf täte (braucht EREIGNIS, REF, …)
verteilung/paket.sh                    # bauen, strippen, signieren, dist/*.tar.gz
verteilung/pruefen.sh dist/quiver-tools-*.tar.gz
```

`verteilung/eintraege.sh <ordner> <version> [ausgabedatei]` will einen Ordner mit
fertigen Programmen — das Release nimmt dafür den entpackten Linux-x86_64-Tarball,
lokal genügt der Debug-Bau:

```bash
cargo build --workspace --bins
verteilung/eintraege.sh "${CARGO_TARGET_DIR:-target}/debug" "$(verteilung/version.sh)" ENTRIES.json
```
```

`quiver-rea` allein, ohne das ganze Archiv:

```bash
BUN="npx --yes bun@$(cat rea/bun-version)" verteilung/rea-bauen.sh dist/quiver-rea
verteilung/rea-rauchtest.sh dist/quiver-rea
```

Bun wird nicht global installiert; `npx` holt genau die Version aus
`rea/bun-version` in seinen eigenen Zwischenspeicher. Im CI setzt die
Setup-Action dieselbe Version (Commit-SHA in `.github/workflows/release.yml`).

Die Ereignisregeln lassen sich ohne CI prüfen: `release-ziel.sh` liest
`EREIGNIS`, `REF`, `RP_RELEASED`, `RP_TAG` und `REPOSITORY` aus der Umgebung und
fragt `gh api` nach einem bestehenden Release. Mit einer `gh`-Attrappe im `PATH`
spielt man die fünf Fälle (Push nach `main` mit und ohne Release, Tag, Pull
Request, „Run workflow“) durch.

`CARGO_TARGET_DIR` wird beachtet (die Aufgaben bauen nach `target-pi/`), sonst gilt
`target/`. `dist/` steht in `.gitignore`.

`actionlint` prüft den Workflow; die Ergänzung für den Intel-Läufer steht in
`.github/actionlint.yaml`.

## Signierte Herkunftsnachweise

Der Job `vorbereiten` erzeugt die Archive und Listen mit Leserechten.
Der getrennte Veröffentlichungsjob führt keine Tool-Programme aus. Er bildet
die Prüfsummen nach dem Übertragen und attestiert alle darin aufgeführten
Dateien über GitHub Actions. Dafür benötigt er zusätzlich `id-token: write`
und `attestations: write`. Schlägt die Attestierung fehl, entfällt der Upload.

```bash
gh attestation verify PROGRAMME.json --repo patimweb-labs/quiver-tools
gh attestation verify ENTRIES.json --repo patimweb-labs/quiver-tools
```

Derselbe Befehl funktioniert mit einem einzelnen heruntergeladenen Archiv.
Frühere Releases erhalten keine rückwirkende Attestierung.
