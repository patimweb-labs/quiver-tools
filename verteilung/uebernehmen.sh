#!/usr/bin/env bash
# Fertige Archive eines früheren Laufs übernehmen, statt sie neu zu bauen.
#
#   BAUM=<git-tree> VERSION=<version> PLATTFORMEN="a b c" \
#   REPOSITORY=owner/repo GH_TOKEN=… verteilung/uebernehmen.sh
#
# Warum: gebaut wird heute im Pull Request, auf main und noch einmal im
# Release-Lauf — jedes Mal derselbe Stand auf fünf Läufern. Der Stand ist der
# Git-**Baum**, nicht der Commit: der Merge-Commit eines Release-Pull-Requests
# hat denselben Baum wie dessen Kopf. Also heißt jedes Archiv-Artefakt
# `archiv-<baum>-<plattform>`, und wer bauen will, sucht zuerst danach.
#
# Der Name allein genügt nicht — ein Pull Request schreibt seinen Namen selbst,
# und ein fremdes Archiv dürfte so nicht in ein Release geraten. Deshalb:
#
#   * der Kopf-Commit des erzeugenden Laufs wird nachgeschlagen
#     (`/git/commits/<sha>`) und sein Baum mit unserem verglichen. Bei Push,
#     „Run workflow“ und beim Release-Pull-Request (dessen Zweig den Stand von
#     main enthält) ist der Baum des Kopfs der gebaute Baum. Passt er nicht,
#     wird gebaut;
#   * der erzeugende Zweig muss im **eigenen** Repository liegen
#     (`head_repository_id == repository_id`) — aus einem Fork kommt nichts.
#
# Geprüft wird am Archiv selbst: `LISTE.json` muss zu Version, System und
# Architektur seiner Plattform passen. Die Programme startet weiterhin nur
# `verteilung/pruefen.sh` auf dem bauenden Läufer; fremde Binärdateien lassen
# sich hier nicht starten.
#
# Nichts davon darf scheitern: findet sich nichts, wird gebaut. Deshalb kein
# `set -e` — jeder Weg endet mit der Liste dessen, was noch fehlt.
#
# Ausgabe für `$GITHUB_OUTPUT`:
#
#   uebernommen=<plattformen>     leer, wenn nichts übernommen wurde
#   wiederverwenden=ja|nein       »ja« nur, wenn **alle** Plattformen da sind
#
# »nein« ist der Rückfall: dann baut der Release-Lauf wie bisher. Weil ein
# fehlender Wert dasselbe bedeutet wie »nein«, kann dieser Job scheitern, ohne
# den Bau zu verhindern.
#
# Die übernommenen Archive liegen unter `aus/<plattform>/`.
#
# Alles Erklärliche geht auf die Standardfehlerausgabe.
set -uo pipefail

baum=${BAUM:-}
version=${VERSION:-}
repo=${REPOSITORY:-}
plattformen=${PLATTFORMEN:-}
aus=${AUS:-aus}

sag() { printf '%s\n' "$*" >&2; }

uebernommen=""

# Immer die volle Liste als Rückfall: nur was ausdrücklich übernommen wurde,
# gilt als da. Alles andere wird gebaut.
fertig() {
    fehlend=""
    for p in $plattformen; do
        case " $uebernommen " in
            *" $p "*) ;;
            *) fehlend="$fehlend $p" ;;
        esac
    done
    if [ -z "${fehlend# }" ]; then
        wiederverwenden=ja
    else
        wiederverwenden=nein
    fi
    printf 'uebernommen=%s\n' "${uebernommen# }"
    printf 'wiederverwenden=%s\n' "$wiederverwenden"
    sag "==> Übernommen:${uebernommen:- nichts}"
    sag "==> Wird gebaut:${fehlend:- nichts}"
    [ $# -eq 0 ] || sag "    $*"
    exit 0
}

if [ -z "$plattformen" ]; then
    # Ohne Liste lässt sich nichts zuordnen — dann wird eben gebaut.
    printf 'uebernommen=\nwiederverwenden=nein\n'
    sag "==> Keine Plattformliste — es wird gebaut."
    exit 0
fi

[ -n "$baum" ] || fertig "Kein Git-Baum angegeben."
[ -n "$version" ] || fertig "Keine Version angegeben."
[ -n "$repo" ] && [ -n "${GH_TOKEN:-}" ] || fertig "Repository oder Token fehlt."

for p in $plattformen; do
    name="archiv-$baum-$p"

    kandidaten=$(gh api "repos/$repo/actions/artifacts?name=$name&per_page=20" 2>/dev/null) || {
        sag "    $p: Artefakte nicht lesbar."
        continue
    }

    # Der neueste nicht abgelaufene Kandidat aus dem eigenen Repository.
    lauf=""
    sha=""
    read -r lauf sha <<<"$(printf '%s' "$kandidaten" | python3 -I -c '
import json, sys

daten = json.load(sys.stdin)
for artefakt in daten.get("artifacts") or []:
    lauf = artefakt.get("workflow_run") or {}
    if artefakt.get("expired"):
        continue
    if lauf.get("repository_id") != lauf.get("head_repository_id"):
        continue
    print(str(lauf.get("id")) + " " + str(lauf.get("head_sha")))
    break
')" || true

    if [ -z "${lauf:-}" ] || [ -z "${sha:-}" ]; then
        sag "    $p: kein Artefakt zu diesem Baum."
        continue
    fi

    kbaum=$(gh api "repos/$repo/git/commits/$sha" --jq '.tree.sha' 2>/dev/null) || kbaum=""
    if [ "$kbaum" != "$baum" ]; then
        sag "    $p: Lauf $lauf hat einen anderen Baum (${kbaum:-unbekannt}) — wird gebaut."
        continue
    fi

    mkdir -p "$aus/$p"
    if ! gh run download "$lauf" -R "$repo" -n "$name" -D "$aus/$p" >/dev/null 2>&1; then
        sag "    $p: Herunterladen aus Lauf $lauf ging nicht — wird gebaut."
        rm -rf "${aus:?}/$p"
        continue
    fi

    archiv=$(find "$aus/$p" -type f -name '*.tar.gz' | head -1)
    liste=""
    [ -n "${archiv:-}" ] && liste=$(tar -xzOf "$archiv" LISTE.json 2>/dev/null) || liste=""

    system=${p%-*}
    arch=${p##*-}
    if [ -z "$liste" ] ||
        ! printf '%s' "$liste" | grep -qF "\"version\": \"$version\"" ||
        ! printf '%s' "$liste" | grep -qF "\"system\": \"$system\"" ||
        ! printf '%s' "$liste" | grep -qF "\"arch\": \"$arch\""; then
        sag "    $p: LISTE.json passt nicht zu Version/System/Architektur — wird gebaut."
        rm -rf "${aus:?}/$p"
        continue
    fi

    uebernommen="$uebernommen $p"
    sag "    $p: übernommen aus Lauf $lauf."
done

fertig
