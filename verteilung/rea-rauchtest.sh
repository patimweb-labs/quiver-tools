#!/usr/bin/env bash
# quiver-rea startet und antwortet auf MCP (Aufgabe 20).
#
#   verteilung/rea-rauchtest.sh <pfad zu quiver-rea>
#
# Geprüft wird das gebaute Programm, nicht die Quelle: `--version`, `eintrag`
# und ein MCP-Handschlag über stdin (`initialize`, `tools/list`), danach Ende
# über das Dateiende. Das ist derselbe Beweis wie in `pruefen.sh`, nur mit dem
# Unterschied, den quiver-rea braucht: **ein eigenes Zuhause**.
#
# quiver-rea entpackt beim ersten Start rund 190 MB in den Zwischenspeicher des
# Users. Kein Test darf dabei an das echte Zuhause kommen — deshalb zeigen HOME,
# USERPROFILE und die Zwischenspeicher-Variablen aller Systeme auf einen
# temporären Ordner, der danach wieder verschwindet. Ein Test analysiert kein
# Programm des Users; gestartet wird nur der Server.
set -euo pipefail

wurzel=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$wurzel"

programm=${1:?Pfad zu quiver-rea fehlt}
programm=$(cd "$(dirname "$programm")" && pwd)/$(basename "$programm")

if [ ! -x "$programm" ] && [ "${programm##*.}" != exe ]; then
    echo "FEHLER: $programm ist kein Programm." >&2
    exit 1
fi

# Frist für den MCP-Teil: der erste Start entpackt den Baum, das dauert auf
# einem kalten Läufer ein paar Sekunden. `timeout` gibt es nicht überall, also
# ein eigener Wächter wie in `pruefen.sh`.
frist=${REA_RAUCHTEST_FRIST:-180}

zu_hause=$(mktemp -d)
aufraeumen() {
    rm -rf "$zu_hause"
}
trap aufraeumen EXIT

# Alle Orte, an denen ein Programm dieser drei Systeme etwas ablegt.
umgebung=(
    "HOME=$zu_hause"
    "USERPROFILE=$zu_hause"
    "APPDATA=$zu_hause/appdata"
    "LOCALAPPDATA=$zu_hause/localappdata"
    "XDG_CACHE_HOME=$zu_hause/cache"
    "XDG_CONFIG_HOME=$zu_hause/config"
    "XDG_DATA_HOME=$zu_hause/data"
    "TMPDIR=$zu_hause/tmp"
    "TEMP=$zu_hause/tmp"
    "TMP=$zu_hause/tmp"
)
mkdir -p "$zu_hause/tmp"

echo "==> $programm (Zuhause: $zu_hause)"

# 1. Version
if ! version_ausgabe=$(env "${umgebung[@]}" "$programm" --version 2>&1); then
    echo "FEHLER: --version scheitert: $version_ausgabe" >&2
    exit 1
fi
gemeldet=${version_ausgabe%% *}
if [ "$gemeldet" != "rea" ]; then
    echo "FEHLER: --version meldet sich als: $version_ausgabe" >&2
    exit 1
fi

# 2. Bibliothekseintrag
if ! eintrag=$(env "${umgebung[@]}" "$programm" eintrag 2>&1); then
    echo "FEHLER: eintrag scheitert: $eintrag" >&2
    exit 1
fi
for feld in '"id"' '"titel"' '"laufzeit"'; do
    case "$eintrag" in
        *"$feld"*) ;;
        *)
            echo "FEHLER: im Eintrag fehlt $feld:" >&2
            echo "$eintrag" >&2
            exit 1
            ;;
    esac
done

# 3. MCP über Pipes
anfragen=$(mktemp)
ausgabe=$(mktemp)
fehler=$(mktemp)
marke=$(mktemp)
rm -f "$marke"
aufraeumen() {
    rm -rf "$zu_hause" "$anfragen" "$ausgabe" "$fehler" "$marke"
}
trap aufraeumen EXIT

cat >"$anfragen" <<'ANFRAGEN'
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"rauchtest","version":"0"}}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":2,"method":"tools/list"}
ANFRAGEN

env "${umgebung[@]}" "$programm" <"$anfragen" >"$ausgabe" 2>"$fehler" &
pid=$!
(
    sleep "$frist"
    : >"$marke"
    kill -9 "$pid" 2>/dev/null
) &
waechter=$!

status=0
wait "$pid" || status=$?

kill "$waechter" 2>/dev/null || true
wait "$waechter" 2>/dev/null || true

if [ -f "$marke" ]; then
    echo "FEHLER: quiver-rea antwortet nach $frist s nicht auf MCP." >&2
    exit 1
fi
if [ "$status" -ne 0 ]; then
    echo "FEHLER: quiver-rea endet beim MCP-Start mit $status:" >&2
    cat "$fehler" >&2
    exit 1
fi

# `case` statt `grep -q` in einer Pipe: mit `pipefail` gilt ein früh
# abbrechendes `grep -q` als Fehler.
for muster in '"serverInfo":{"name":"rea"' '"tools":[{'; do
    case "$(cat "$ausgabe")" in
        *"$muster"*) ;;
        *)
            echo "FEHLER: quiver-rea antwortet nicht wie erwartet (\"$muster\" fehlt):" >&2
            head -c 2000 "$ausgabe" >&2
            cat "$fehler" >&2
            exit 1
            ;;
    esac
done

# Ein paar Werkzeuge müssen es sein, nicht nur eine leere Liste.
anzahl=$(grep -o '"inputSchema"' "$ausgabe" | wc -l | tr -d ' ')
if [ "$anzahl" -lt 10 ]; then
    echo "FEHLER: tools/list liefert nur $anzahl Werkzeuge." >&2
    exit 1
fi

echo "==> rea meldet \"$version_ausgabe\", $anzahl Werkzeuge, MCP antwortet"
