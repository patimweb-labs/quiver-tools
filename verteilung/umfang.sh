#!/usr/bin/env bash
# Muss dieser Lauf den Code prüfen?
#
#   EREIGNIS=… BASIS=<sha> KOPF=<sha> REPOSITORY=owner/repo GH_TOKEN=… \
#       verteilung/umfang.sh
#
# Schreibt **eine** Zeile auf die Standardausgabe, der Workflow hängt sie an
# `$GITHUB_OUTPUT`:
#
#   code=ja|nein
#
# »nein« heißt: jede geänderte Datei ist Dokumentation oder Beiwerk (`*.md`,
# `docs/**`, `LICENSE`, `.gitignore`, `.gitattributes`) — dann startet keine
# Plattform-Matrix, und der Lauf ist in Sekunden grün. Alles andere — auch ein
# Vergleich, der sich nicht lesen lässt, und ein Vergleich über mehr als 300
# Dateien (weiter kürzt die API die Liste) — heißt »ja«: lieber einmal zu viel
# bauen als einen Fehler übersehen.
#
# Warum nicht `paths:` am Auslöser: dann fiele der Lauf ganz aus, und ein
# Pflicht-Check am Branch-Schutz bliebe „erwartet“ und nie erfüllt. Hier läuft
# der Lauf, und es gibt einen Job, der grün endet.
#
# Alles Erklärliche geht auf die Standardfehlerausgabe.
set -uo pipefail

ereignis=${EREIGNIS:-}
basis=${BASIS:-}
kopf=${KOPF:-}
repo=${REPOSITORY:-}

sag() { printf '%s\n' "$*" >&2; }

ja() {
    printf 'code=ja\n'
    sag "==> Code prüfen: $*"
    exit 0
}

nein() {
    printf 'code=nein\n'
    sag "==> Kein Code zu prüfen: $*"
    exit 0
}

case "$ereignis" in
    push | pull_request) ;;
    *) ja "Ereignis »$ereignis« — der Umfang ist nicht bestimmbar." ;;
esac

case "$basis" in
    "" | 0000000000*) ja "kein Vorgänger-Commit im Ereignis." ;;
esac
[ -n "$kopf" ] || ja "kein Kopf-Commit im Ereignis."
[ -n "$repo" ] && [ -n "${GH_TOKEN:-}" ] || ja "Repository oder Token fehlt."

# Ein Vergleich, der die geänderten Dateien nennt: `compare` nimmt Basis und
# Kopf und vergleicht ab dem gemeinsamen Vorfahren — genau die Änderung, die der
# Pull Request oder der Push mitbringt.
dateien=$(gh api "repos/$repo/compare/$basis...$kopf" --jq '.files[].filename' 2>/dev/null) ||
    ja "die Änderungen ließen sich nicht lesen."

anzahl=$(printf '%s\n' "$dateien" | grep -c . || true)
[ "$anzahl" -eq 0 ] && nein "keine geänderte Datei."
if [ "$anzahl" -ge 300 ]; then
    ja "$anzahl Dateien — die Liste ist gekürzt, also gilt der ganze Lauf."
fi

# Alles, was **nicht** hier hineinpasst, ist Code: eine Datei, die niemand
# erwartet, wird geprüft, nicht übersprungen.
rest=$(printf '%s\n' "$dateien" | grep -vE '^(docs/|.*\.md$|LICENSE$|\.gitignore$|\.gitattributes$)' || true)
if [ -n "$rest" ]; then
    printf '%s\n' "$rest" | head -5 | sed 's/^/    /' >&2
    ja "$anzahl Dateien, darunter Code."
fi

nein "$anzahl Dateien, nur Dokumentation und Beiwerk."
