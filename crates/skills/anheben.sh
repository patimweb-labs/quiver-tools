#!/usr/bin/env bash
# Einen neuen Stand einer eingebetteten Skill-Quelle holen (ADR 0017).
#
#   crates/skills/anheben.sh <quelle> <commit>
#
# Beispiel:
#
#   crates/skills/anheben.sh mattpocock 5863806dd4e15c63174bee4e7515a4256792ecfa
#
# Was passiert:
#   1. Die Adresse kommt aus `quellen/<quelle>/QUELLE.toml` (`url`).
#   2. Der Commit wird in einen temporären Ordner geklont und ausgecheckt.
#   3. Der Skills-Baum ersetzt `quellen/<quelle>/skills/`; `in-progress/` und
#      `deprecated/` bleiben draußen (die Vorlage führt sie selbst als unfertig
#      bzw. veraltet), ebenso die READMEs der Kategorien.
#   4. Die `LICENSE` der Quelle wird mitkopiert, `commit` und `datum` in der
#      `QUELLE.toml` werden neu geschrieben.
#   5. Der **Diff der Dateiliste** wird ausgegeben (dazu `git status`), damit
#      man vor dem Commit sieht, welche Skills kommen, gehen oder sich ändern.
#
# Das Skript committet nichts und ruft `git add -A` nirgends auf. Danach:
# `cargo test -p quiver-skills`, Diff lesen, committen.
set -euo pipefail

if [ "$#" -ne 2 ]; then
    echo "Aufruf: $0 <quelle> <commit>" >&2
    echo "Beispiel: $0 mattpocock 5863806dd4e15c63174bee4e7515a4256792ecfa" >&2
    exit 2
fi

quelle=$1
commit=$2

case "$quelle" in
    */* | . | ..)
        echo "FEHLER: „$quelle“ ist kein Ordnername." >&2
        exit 2
        ;;
esac

hier=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ziel="$hier/quellen/$quelle"
kennung="$ziel/QUELLE.toml"

if [ ! -f "$kennung" ]; then
    echo "FEHLER: $kennung fehlt." >&2
    echo "Eine neue Quelle beginnt mit einem Ordner quellen/<name>/ und einer QUELLE.toml" >&2
    echo "(url, commit, datum, lizenz, urheber; siehe quellen/mattpocock/QUELLE.toml)." >&2
    exit 1
fi

wert() {
    sed -n "s/^[[:space:]]*$1[[:space:]]*=[[:space:]]*\"\(.*\)\"[[:space:]]*$/\1/p" "$kennung" | head -1
}

url=$(wert url)
if [ -z "$url" ]; then
    echo "FEHLER: in $kennung fehlt „url“." >&2
    exit 1
fi

echo "==> $quelle: $url @ $commit"

temp=$(mktemp -d)
trap 'rm -rf "$temp"' EXIT

git clone --quiet --filter=blob:none --no-checkout "$url" "$temp/repo"
git -C "$temp/repo" checkout --quiet "$commit"

datum=$(git -C "$temp/repo" show -s --format=%cs "$commit")
if [ -z "$datum" ]; then
    echo "FEHLER: der Commit $commit hat kein Datum." >&2
    exit 1
fi

if [ ! -d "$temp/repo/skills" ]; then
    echo "FEHLER: $url hat keinen Ordner „skills“." >&2
    exit 1
fi

# Der Baum, wie er eingebettet wird: ohne in-progress, ohne deprecated, ohne
# die READMEs der Kategorien (die sind keine Skills).
neu="$temp/neu"
mkdir -p "$neu"
cp -R "$temp/repo/skills" "$neu/skills"
rm -rf "$neu/skills/in-progress" "$neu/skills/deprecated"
rm -f "$neu"/skills/*/README.md

if [ ! -f "$temp/repo/LICENSE" ]; then
    echo "FEHLER: $url hat keine LICENSE." >&2
    exit 1
fi

# Die alte und die neue Dateiliste, relativ zur Quelle.
alt_liste="$temp/alt.txt"
neu_liste="$temp/neu.txt"
( cd "$ziel" && find skills -type f 2>/dev/null | sort ) >"$alt_liste"
( cd "$neu" && find skills -type f | sort ) >"$neu_liste"

rm -rf "$ziel/skills"
cp -R "$neu/skills" "$ziel/skills"
cp "$temp/repo/LICENSE" "$ziel/LICENSE"

# `commit` und `datum` ersetzen; alle anderen Zeilen bleiben, wie sie sind.
awk -v commit="$commit" -v datum="$datum" '
    /^[[:space:]]*commit[[:space:]]*=/ { print "commit = \"" commit "\""; next }
    /^[[:space:]]*datum[[:space:]]*=/  { print "datum = \"" datum "\"";  next }
    { print }
' "$kennung" >"$kennung.neu"
mv "$kennung.neu" "$kennung"

echo
echo "==> Dateiliste: alt -> neu"
diff -u --label "alt/$quelle" --label "neu/$quelle" "$alt_liste" "$neu_liste" || true

echo
echo "==> Skills:"
( cd "$ziel" && find skills -name SKILL.md | sort | sed 's|/SKILL.md$||' )

echo
echo "==> Geändert:"
( cd "$hier/../.." && git status --short -- "crates/skills/quellen/$quelle" )

cat <<HINWEIS

Nächster Schritt:
  cargo test -p quiver-skills      (prüft Frontmatter, Namen und den Katalog)
  git diff crates/skills/quellen/$quelle | head
  committen (kein „git add -A“): nur crates/skills/ und die Doku.
HINWEIS
