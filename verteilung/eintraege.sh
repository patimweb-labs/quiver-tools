#!/usr/bin/env bash
# Die Bibliothekseinträge aller Programme als **eine** Datei.
#
#   verteilung/eintraege.sh <ordner-mit-programmen> <version> [ausgabedatei]
#
# Schreibt
#
#   { "version": "<version>", "entries": [ <quiver-<tool> eintrag>, … ] }
#
# — je Programm, das den Befehl `eintrag` kennt, **genau** dessen Ausgabe
# (nichts umbenannt, nichts ergänzt), nach `id` sortiert. Ohne Ausgabedatei
# entsteht `ENTRIES.json` im aktuellen Ordner.
#
# Warum als Datei: mcp-quiver hält die Bibliothekseinträge in seiner Datenbank.
# Ohne diese Datei käme ein neues Feld (etwa der Schalter `execute` bei ABAP)
# oder `connectionTest` dort nie an — der Server müsste die Programme einzeln
# fragen. Mit `ENTRIES.json` am Release gleicht er ab, was er hat, gegen das,
# was das Release mitbringt.
#
# Erzeugt wird aus den **gebauten** Programmen, nicht aus `cargo run`: geprüft
# und ausgeliefert wird dasselbe Programm, und der Lauf braucht keinen zweiten
# Bau. Lokal ist das `target/release` (oder `$CARGO_TARGET_DIR/release`), in der
# CI der entpackte Linux-x86_64-Tarball (`verteilung/release.yml`).
#
# Abgebrochen wird, wenn
#   - ein erwartetes Programm fehlt (Abgleich mit den `[[bin]]`-Abschnitten in
#     `crates/*/Cargo.toml` — ein Programm, das nicht `quiver-` heißt, fiele
#     hier sonst still heraus),
#   - ein Programm `eintrag` nicht kann (Exit ≠ 0),
#   - die Ausgabe kein gültiges JSON-Objekt ist oder `id`/`version` fehlt,
#   - die `version` eines Eintrags nicht der übergebenen Version entspricht
#     (dann stimmt etwas zwischen Bau und Release nicht),
#   - eine Kennung doppelt vorkommt.
#
# JSON wird mit `python3` gelesen — dasselbe Werkzeug, das `release.yml` schon
# für `PROGRAMME.json` und `verteilung/uebernehmen.sh` für die Suche nach
# fertigen Archiven benutzt; es ist auf jedem Läufer und auf macOS da. Ein
# Abhängigkeits-Paket kommt damit nicht dazu.
set -euo pipefail

wurzel=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)

ordner=${1:?Ordner mit den Programmen fehlt (z. B. target/release)}
version=${2:?Version fehlt (z. B. die aus verteilung/version.sh)}
ziel=${3:-ENTRIES.json}

if [ ! -d "$ordner" ]; then
    echo "FEHLER: $ordner gibt es nicht." >&2
    exit 1
fi
ordner=$(cd "$ordner" && pwd)

zwischen=$(mktemp -d)
trap 'rm -rf "$zwischen"' EXIT

# --- Je Programm `eintrag` -------------------------------------------------

anzahl=0
for programm in "$ordner"/quiver-*; do
    [ -f "$programm" ] || continue
    # Cargo legt Zwischendateien neben die Programme (`*.d`); sie sind kein
    # Programm und haben kein `eintrag`.
    case "$programm" in
        *.d) continue ;;
    esac
    if [ ! -x "$programm" ] && [ "${programm##*.}" != exe ]; then
        continue
    fi

    name=$(basename "$programm" .exe)
    if ! "$programm" eintrag >"$zwischen/$name.json" 2>"$zwischen/$name.err"; then
        echo "FEHLER: $name kann den Befehl eintrag nicht:" >&2
        cat "$zwischen/$name.err" >&2
        exit 1
    fi
    anzahl=$((anzahl + 1))
done

if [ "$anzahl" -eq 0 ]; then
    echo "FEHLER: in $ordner liegt kein Programm." >&2
    exit 1
fi

# Der Abgleich mit dem Arbeitsbereich: `cargo build` baut je `[[bin]]` ein
# Programm, also müssen es genau so viele sein. `grep -l` über die
# Kisten-Manifeste zählt sie, ohne dass hier eine zweite Liste gepflegt wird.
erwartet=$(grep -l '^\[\[bin\]\]' "$wurzel"/crates/*/Cargo.toml | wc -l | tr -d ' ')
if [ "$anzahl" -ne "$erwartet" ]; then
    echo "FEHLER: $anzahl Programme in $ordner, $erwartet im Arbeitsbereich erwartet." >&2
    echo "        Fehlt eines (nicht gebaut, falscher Ordner)? Dann fehlte es auch im Release." >&2
    exit 1
fi

# --- Prüfen und zusammensetzen --------------------------------------------

VERSION="$version" ZIEL="$ziel" python3 -I - "$zwischen" <<'PY'
import glob
import json
import os
import sys

ordner = sys.argv[1]
ziel = os.environ["ZIEL"]
version = os.environ["VERSION"]

eintraege = []
for pfad in sorted(glob.glob(os.path.join(ordner, "quiver-*.json"))):
    name = os.path.basename(pfad)[: -len(".json")]
    with open(pfad, encoding="utf-8") as datei:
        roh = datei.read()
    try:
        eintrag = json.loads(roh)
    except json.JSONDecodeError as fehler:
        raise SystemExit(f"FEHLER: {name}: „eintrag“ liefert kein gültiges JSON: {fehler}")
    if not isinstance(eintrag, dict):
        raise SystemExit(f"FEHLER: {name}: „eintrag“ liefert kein Objekt, sondern {type(eintrag).__name__}")

    kennung = eintrag.get("id")
    if not isinstance(kennung, str) or not kennung.strip():
        raise SystemExit(f"FEHLER: {name}: im Eintrag fehlt „id“")
    if eintrag.get("version") != version:
        raise SystemExit(
            f"FEHLER: {name}: der Eintrag nennt Version {eintrag.get('version')!r}, "
            f"erwartet ist {version!r} — passen Bau und Release zusammen?"
        )
    eintraege.append(eintrag)

if not eintraege:
    raise SystemExit("FEHLER: kein Eintrag gefunden.")

# Nach Kennung sortiert, damit dieselbe Version zweimal dieselbe Datei ergibt.
eintraege.sort(key=lambda eintrag: eintrag["id"])
kennungen = [eintrag["id"] for eintrag in eintraege]
doppelt = sorted({k for k in kennungen if kennungen.count(k) > 1})
if doppelt:
    raise SystemExit(f"FEHLER: doppelte Kennung: {', '.join(doppelt)}")

with open(ziel, "w", encoding="utf-8") as datei:
    json.dump({"version": version, "entries": eintraege}, datei, indent=1, ensure_ascii=False)
    datei.write("\n")

print(f"==> {len(eintraege)} Einträge in {ziel}: {', '.join(kennungen)}")
PY

echo "==> $ziel"
