#!/usr/bin/env bash
# quiver-rea startet und antwortet auf MCP (Aufgabe 20).
#
#   verteilung/rea-rauchtest.sh <pfad zu quiver-rea>
#
# Geprüft wird das gebaute Programm, nicht die Quelle:
#
#   1. `--version`, `eintrag` und ein MCP-Handschlag über stdin (`initialize`,
#      `tools/list`) — die Werkzeuge müssen da sein, darunter die Ghidra-Werkzeuge.
#   2. **Ablage:** der erste Start entpackt rund 300 MB und rea legt seine Daten
#      ab. Mit `QUIVER_TOOL_DATA` muss das **dort** landen; unter dem temporären
#      Zuhause darf nichts entstehen.
#   3. **PTY:** die eingebettete Node-Laufzeit startet `@lydell/node-pty` und
#      bekommt Ausgabe (`rea/pty-pruefen.mjs`) — das war unter Bun der Punkt, an
#      dem es nicht ging.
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
frist=${REA_RAUCHTEST_FRIST:-300}

arbeitsordner=$(mktemp -d)
daten="$arbeitsordner/daten"
zu_hause="$arbeitsordner/zuhause"
mkdir -p "$daten"

anfragen="$arbeitsordner/anfragen.jsonl"
ausgabe="$arbeitsordner/ausgabe.jsonl"
fehler="$arbeitsordner/fehler.txt"
marke="$arbeitsordner/marke"

aufraeumen() {
    rm -rf "$arbeitsordner"
}
trap aufraeumen EXIT

# Alle Orte, an denen ein Programm dieser drei Systeme etwas ablegt — außer dem
# Datenordner, den quiver sonst stellt.
umgebung=(
    "QUIVER_TOOL_DATA=$daten"
    "HOME=$zu_hause"
    "USERPROFILE=$zu_hause"
    "APPDATA=$zu_hause/appdata"
    "LOCALAPPDATA=$zu_hause/localappdata"
    "XDG_CACHE_HOME=$zu_hause/cache"
    "XDG_CONFIG_HOME=$zu_hause/config"
    "XDG_DATA_HOME=$zu_hause/data"
    "XDG_STATE_HOME=$zu_hause/state"
    "TMPDIR=$zu_hause/tmp"
    "TEMP=$zu_hause/tmp"
    "TMP=$zu_hause/tmp"
)

echo "==> $programm (Daten: $daten)"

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
for feld in '"id"' '"titel"' '"laufzeit"' '"mcp_tool_families"'; do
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
cat >"$anfragen" <<'ANFRAGEN'
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"rauchtest","version":"0"}}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":2,"method":"tools/list"}
ANFRAGEN

env "${umgebung[@]}" "$programm" <"$anfragen" >"$ausgabe" 2>"$fehler" &
pid=$!
# Der Wächter endet von selbst, sobald das Programm fertig ist — kein
# stehengebliebenes `sleep`, das eine Pipe offen hält. `>/dev/null`, damit ein
# doch noch laufender Wächter nicht die Ausgabe des Skripts blockiert.
(
    ende=$((SECONDS + frist))
    while [ "$SECONDS" -lt "$ende" ]; do
        kill -0 "$pid" 2>/dev/null || exit 0
        sleep 1
    done
    : >"$marke"
    kill -9 "$pid" 2>/dev/null
) >/dev/null 2>&1 &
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

# Ein paar Werkzeuge müssen es sein, nicht nur eine leere Liste — und die drei
# Ghidra-Werkzeuge kommen von quiver-rea, nicht von rea.
anzahl=$(grep -o '"inputSchema"' "$ausgabe" | wc -l | tr -d ' ')
if [ "$anzahl" -lt 10 ]; then
    echo "FEHLER: tools/list liefert nur $anzahl Werkzeuge." >&2
    exit 1
fi
for werkzeug in ghidra_status ghidra_install ghidra_uninstall; do
    case "$(cat "$ausgabe")" in
        *"\"$werkzeug\""*) ;;
        *)
            echo "FEHLER: tools/list nennt $werkzeug nicht." >&2
            exit 1
            ;;
    esac
done

# 4. Ablage: alles im Datenordner, nichts im Zuhause.
laufzeit=$(find "$daten/runtime" -maxdepth 1 -mindepth 1 -type d | head -1)
if [ -z "$laufzeit" ]; then
    echo "FEHLER: nichts nach $daten/runtime entpackt." >&2
    exit 1
fi
if [ ! -d "$laufzeit/rea/node_modules/rea-agents" ]; then
    echo "FEHLER: in $laufzeit fehlt rea." >&2
    exit 1
fi
# Das Zuhause legt das Skript nicht an: entsteht es, hat das Programm es getan.
if [ -d "$zu_hause" ]; then
    im_zuhause=$(find "$zu_hause" -mindepth 1 | head -5)
    if [ -n "$im_zuhause" ]; then
        echo "FEHLER: quiver-rea hat außerhalb von QUIVER_TOOL_DATA angelegt:" >&2
        echo "$im_zuhause" >&2
        exit 1
    fi
fi

# 5. PTY: die eingebettete Node-Laufzeit muss onData liefern.
case "$(uname -s)" in
    MINGW* | MSYS* | CYGWIN*) node_datei="$laufzeit/node.exe" ;;
    *) node_datei="$laufzeit/node" ;;
esac
if [ ! -x "$node_datei" ] && [ ! -f "$node_datei" ]; then
    echo "FEHLER: $node_datei fehlt im entpackten Baum." >&2
    exit 1
fi
if ! pty=$("$node_datei" "$wurzel/rea/pty-pruefen.mjs" "$laufzeit" 2>&1); then
    echo "FEHLER: PTY-Ausgabe bleibt aus: $pty" >&2
    exit 1
fi
case "$pty" in
    PTY-OK*) ;;
    *)
        echo "FEHLER: unerwartete PTY-Ausgabe: $pty" >&2
        exit 1
        ;;
esac

echo "==> rea meldet \"$version_ausgabe\", $anzahl Werkzeuge, MCP antwortet"
echo "==> Ablage: $laufzeit ($(du -sh "$laufzeit" | cut -f1 | tr -d ' ')), nichts im Zuhause"
echo "==> $pty"
