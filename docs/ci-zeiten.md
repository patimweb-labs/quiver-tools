# Wie lange die Läufe dauern

Gemessen an den letzten Läufen von „Prüfen“ und „Release“ (Stand: der Lauf zum
Release 0.7.1 am 2. Dezember), mit

```bash
gh run list --limit 40 --json databaseId,workflowName,event,conclusion,createdAt,updatedAt
gh run view <id> --json jobs   # Start/Ende je Job **und** je Schritt
```

Die Zeiten sind je Job die Spanne `startedAt → completedAt`; bei den Plattformen
kommt die Wartezeit auf einen Läufer dazu (die steht im Lauf, nicht im Job).

## Vorher

### Prüfen (Pull Request, `fix/zertifikat-abschalten`, Lauf 46897015984)

| Job | Start nach | Dauer | davon Formatieren | Clippy | Tests | Cache speichern |
|---|---|---|---|---|---|---|
| ubuntu-latest | 0 min | 3,5 min | 2 s | 26 s | 2:29 | 10 s |
| windows-latest | 0 min | 11,9 min | 3 s | 2:21 | 6:52 | 1:37 |
| macos-latest | **31 min** | 5,4 min | 1 s | 35 s | 3:38 | 29 s |

Der Lauf war 36 Minuten „in Arbeit“, die Arbeit selbst 12. Die **Wartezeit auf
einen macOS-Läufer** ist der größte Posten — sie ist nicht steuerbar, aber sie
lässt sich vermeiden (keine Matrix, wenn nur Doku geändert ist) und abschneiden
(Abbruch bei einem neuen Push auf denselben PR).

### Release (Push auf main, veröffentlichend, Lauf 46904164242)

| Job | Dauer | davon Cache holen | Bauen | Prüfen | Cache speichern |
|---|---|---|---|---|---|
| Version und Tag | 10 s | — | — | — | — |
| Archiv macos-aarch64 | 13,8 min | 21 s | 12:40 | 8 s | 22 s |
| Archiv macos-x86_64 | **31,2 min** | 1:27 | **26:35** | 10 s | 2:28 |
| Archiv windows-x86_64 | 17,1 min | 40 s | 15:31 | 13 s | 19 s |
| Archiv linux-x86_64 | 13,2 min | 10 s | 12:31 | 7 s | 8 s |
| Archiv linux-aarch64 | 12,4 min | 15 s | 11:44 | 7 s | 6 s |
| Prüfsummen und Release | 20 s | — | — | — | — |

Der Lauf war 32 Minuten: 31 Minuten warten alle auf `macos-x86_64`, danach 20
Sekunden veröffentlichen.

### Die drei größten Zeitfresser

1. **`macos-x86_64`, 26:35 im Schritt „Bauen, strippen, paketieren“** — und zwar
   in **zwei** Cargo-Läufen: `cargo build --release` braucht 12:50 (davon nur 21
   `Compiling`-Zeilen: die Abhängigkeiten kommen aus dem Cache, es sind die
   eigenen Kisten und das Linken der 15 Programme auf einem 3-Kern-Intel-Mac),
   `verteilung/rea-bauen.sh` danach noch einmal 11:55 für `quiver-rea` allein —
   dort packt `crates/rea/build.rs` die 300-MB-Nutzlast und komprimiert sie mit
   xz. Dieser zweite Bau ist der Grund, warum das Paket auf **allen** Plattformen
   doppelt so lange braucht wie die Tests.
2. **Derselbe Stand wird zweimal gebaut.** Der Release-Lauf baut fünf Archive,
   die es — auf demselben Git-Baum — schon gab (oder beim nächsten Mal geben
   wird). Das sind 30 Minuten Wartezeit für ein Ergebnis, das vorliegt.
3. **Wartezeit auf Läufer** (macOS 10–31 min, in einem Fall 31 min), und
   **Jobs, die ohne einen einzigen Schritt abbrechen**: in den letzten 60 Läufen
   sechsmal `rust (macos-latest) cancelled, steps=0`, davon dreimal als einziger
   Grund für einen roten Lauf. Jedes Mal heißt das: von Hand wiederholen.

Dazu kleinere Posten: `Swatinem/rust-cache` speichert am Ende jedes Laufs
(22 s bis 2:28, auf dem kritischen Pfad), und PR-Läufe schreiben den Cache mit
Ständen voll, die niemand wiederverwendet (10 GB je Repo).

## Was jetzt anders ist

| Stelle | vorher | nachher | erwartete Ersparnis |
|---|---|---|---|
| PR, nur Doku | volle Matrix, 12–36 min | ein Job, der grün endet | ganz |
| PR, Code | 3 Läufe, `cargo test` nacheinander | 3 Läufe, `cargo nextest` parallel | Tests halb so lang (lokal gemessen: 55 s statt 1:43 für 1811 Tests) |
| PR, neuer Push | alter Lauf läuft weiter | alter Lauf wird abgebrochen | eine Warteschlange weniger |
| PR | Cache wird geschrieben | nur auf `main` (`save-if`) | kein Cache-Speichern im PR (~10 s bis 1:37), 10-GB-Budget bleibt für `main` |
| Release, Archive liegen schon | 30 min bauen | übernehmen, veröffentlichen | ~30 min (nur noch ~1 min) |
| Release, keine Archive | 30 min bauen | unverändert | — |
| macOS-Job ohne Schritte | von Hand wiederholen | ein zweiter Anlauf automatisch | ein Handgriff und ~15 min |

Die Zahlen für „nachher“ sind teils gerechnet, nicht gemessen — gemessen ist
erst der nächste Lauf (siehe unten). `cargo nextest` und die Doctests laufen
lokal mit derselben Anzahl Tests durch: 1811 Testeinträge, wie bei `cargo test`
— 1810 laufen, einer ist `#[ignore]`; die Doctests kommen wie bisher dazu (in
diesem Arbeitsbereich: keine).

## Was bewusst nicht geändert wurde

- **`sccache`**: nicht eingebaut. Der Cache von `Swatinem/rust-cache` enthält
  bereits `target/`; ein zweiter Compiler-Cache bringt bei 15 eigenen Kisten
  wenig und kostet einen Dienst mehr. Erst messen, dann ggf. nachziehen.
- **Dynamische Matrix** (`fromJSON`, leere Matrix): nicht verwendet. Eine leere
  Matrix meldet den Job je nach GitHub-Fassung als „übersprungen“; dann hinge
  das Veröffentlichen an einer Eigenheit statt an einer Zusicherung. Deshalb
  `if:` am Job und `if:` je Schritt — nachvollziehbar, und der Rückfall ist
  immer „bauen“.
- **`push` auf den Release-Zweig**: löst nichts aus. `release-please` legt Zweig
  und PR mit `GITHUB_TOKEN` an, und von `GITHUB_TOKEN` ausgelöste Ereignisse
  starten keine Workflows.
- **`repository_dispatch` als Auslöser** (würde von `GITHUB_TOKEN` greifen):
  nicht eingebaut. Er würde bei **jedem** Push auf `main` einen vollen Bau auf
  fünf Läufern starten, weil `release-please` den PR dabei aktualisiert — also
  dieselben Läuferminuten, nur früher, plus einen Auslöser mehr, den niemand
  errät. Wer die Archive vorab will, gibt den Lauf am Release-PR einmal frei
  (siehe „Wiederverwendung prüfen“).
- **Der doppelte Bau von `quiver-rea`** (siehe Zeitfresser 1): bleibt. Ihn
  abzustellen heißt, `crates/rea/build.rs` (Nutzlast nach Inhalt zwischenspeichern
  statt bei jedem Bau neu zu packen) oder `verteilung/paket.sh` (erst alles
  außer `quiver-rea`, dann einmal) zu ändern — das ist nicht CI, sondern der
  Bau selbst, und gehört in eine eigene Änderung. Es ist die größte
  verbleibende Zeit im Release (auf `macos-x86_64` fast die Hälfte).

## Wiederverwendung prüfen (nächster Release)

1. Vor dem Merge des Release-PR: Actions → „Release“ → Lauf des Zweigs
   `release-please--…` → **„Approve and run“**. Er baut die fünf Archive
   (`archiv-<baum>-<plattform>`).
2. Nach dem Merge im Release-Lauf: Job „Fertige Archive übernehmen“ → Log
   `übernommen aus Lauf <id>` für alle fünf Plattformen, `wiederverwenden=ja`.
   Die Jobs „Archiv …“ erscheinen als **übersprungen**.
3. Gegenprobe im Artefakt-Namen: `archiv-$(git rev-parse HEAD^{tree})-<plattform>`
   am Release-PR-Lauf und am Release-Lauf müssen gleich sein.
4. Ohne Freigabe: derselbe Lauf baut wie bisher; „übernommen: nichts“ und
   `wiederverwenden=nein` stehen im Log.

Dieselbe Prüfung ohne Release: auf dem Stand von `main`
„Run workflow“ starten (baut, veröffentlicht nicht), dann `git tag` auf diesen
Stand — der Tag-Lauf übernimmt.
