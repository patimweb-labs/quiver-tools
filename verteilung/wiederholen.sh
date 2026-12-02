#!/usr/bin/env bash
# Einen Lauf wiederholen, in dem nur ein Läufer ohne Schritte abgebrochen ist.
#
#   LAUF=<id> REPOSITORY=owner/repo GH_TOKEN=… verteilung/wiederholen.sh
#
# Hintergrund: Auf `macos-latest` kommt es vor, dass ein Job „cancelled“ meldet,
# ohne dass ein einziger Schritt gelaufen wäre — der Läufer war nicht zu
# bekommen. Im Code ist dann nichts kaputt, der Lauf ist trotzdem rot. Der Lauf
# selbst kann sich nicht wiederholen (die API nimmt nur **abgeschlossene**
# Läufe), deshalb hängt dieses Skript an einem eigenen `workflow_run`-Lauf.
#
# Wiederholt wird **nur**, wenn beides gilt:
#
#   * mindestens ein Job wurde ohne Schritte abgebrochen, **und**
#   * kein Job ist wirklich gescheitert (`failure`, `timed_out`, oder
#     `cancelled` mit gelaufenen Schritten).
#
# Ein Lauf, den `concurrency` abgebrochen hat, ist `cancelled` und wird schon
# vom Aufrufer nicht angefasst; ein echter Testfehler bleibt rot. Höchstens
# einmal: der Aufrufer prüft `run_attempt == 1`.
#
# Beides wird aus den Jobs des Laufs gelesen, nicht geraten. Fehlt der Zugang
# oder antwortet die API nicht, wird nichts wiederholt — ein Wiederholen auf
# Verdacht wäre schlimmer als ein roter Lauf.
set -uo pipefail

lauf=${LAUF:-}
repo=${REPOSITORY:-}

sag() { printf '%s\n' "$*" >&2; }

[ -n "$lauf" ] || {
    printf '::error::LAUF fehlt — es lässt sich nichts wiederholen.\n'
    exit 1
}
[ -n "$repo" ] || {
    printf '::error::REPOSITORY fehlt — es lässt sich nichts wiederholen.\n'
    exit 1
}

seiten=$(gh api --paginate --slurp "repos/$repo/actions/runs/$lauf/jobs?per_page=100" 2>/dev/null) || {
    sag "==> Die Jobs von $lauf ließen sich nicht lesen — kein Wiederholen."
    exit 0
}

urteil=$(printf '%s' "$seiten" | python3 -I -c '
import json, sys

seiten = json.load(sys.stdin)
if isinstance(seiten, dict):
    seiten = [seiten]

ohne_schritte, echte_fehler = [], []
for seite in seiten:
    for job in seite.get("jobs") or []:
        schritte = len(job.get("steps") or [])
        schluss = job.get("conclusion")
        if schluss == "skipped":
            continue
        if schluss == "cancelled" and schritte == 0:
            ohne_schritte.append(str(job.get("name")))
        elif schluss in ("failure", "timed_out") or schluss == "cancelled":
            echte_fehler.append(str(job.get("name")) + " (" + str(schluss) + ")")

for name in ohne_schritte:
    print("abgebrochen ohne Schritte: " + name)
for name in echte_fehler:
    print("gescheitert: " + name)
print("wiederholen=ja" if ohne_schritte and not echte_fehler else "wiederholen=nein")
') || {
    sag "==> Die Jobs von $lauf ließen sich nicht auswerten — kein Wiederholen."
    exit 0
}

sag "$urteil"

case "$urteil" in
    *"wiederholen=ja"*)
        sag "==> $lauf wird wiederholt."
        if ! gh run rerun --failed "$lauf" -R "$repo"; then
            # Kein Grund, den Lauf zusätzlich rot zu machen: der Zustand ist
            # genau der von vorher, und hier steht, warum es nicht ging.
            printf '::warning::%s ließ sich nicht wiederholen — bitte von Hand.\n' "$lauf"
        fi
        ;;
    *)
        sag "==> $lauf bleibt, wie er ist: kein Läufer ohne Schritte oder ein echter Fehler."
        ;;
esac
