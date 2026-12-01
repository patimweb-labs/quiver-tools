#!/usr/bin/env bash
# quiver-rea bauen — rea als eigenständiges Programm (Aufgabe 20).
#
#   verteilung/rea-bauen.sh <ausgabedatei>
#
# Ergebnis ist **ein** Programm: die Bun-Laufzeit plus das npm-Paket
# `rea-agents` als eingebettetes Archiv. Am Gerät braucht es weder Node noch npm
# noch einen Download. Was das Programm tut, steht in `rea/einstieg.mjs`; warum
# es ein Archiv entpackt statt reas JS zu bündeln, in `docs/adr/0016-rea.md`.
#
# Die Schritte:
#
#   1. `npm ci` in `rea/` — genau der Stand aus `rea/package-lock.json`
#      (Integrität je Paket). Die Version steht allein in `rea/package.json`.
#   2. Den Baum auf **dieses** Ziel kürzen: fremde Plattform-Binaries und das
#      optionale, 94 MB große `frida` fliegen raus (siehe unten).
#   3. Den Baum als `rea/paket.tgz` neben den Einstieg legen, damit Bun ihn
#      einbettet.
#   4. `bun build --compile --target=bun-<system>-<arch>`; danach ist
#      `rea/paket.tgz` wieder weg.
#
# Gebaut wird **nativ** auf dem jeweiligen Läufer, wie die Rust-Programme: die
# nativen Teile (`@lydell/node-pty-*`) müssen zu System und CPU passen.
#
# Bun wird nicht global installiert. Entweder liegt `bun` im PATH, oder `$BUN`
# nennt den Aufruf, etwa:
#
#   BUN="npx --yes bun@1.4.5" verteilung/rea-bauen.sh dist/quiver-rea
#
# Die feste Bun-Version steht in `rea/bun-version`; der Workflow setzt dieselbe.
set -euo pipefail

wurzel=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$wurzel"

ausgabe=${1:?Zieldatei fehlt (z. B. dist/quiver-rea)}
version=$(verteilung/version.sh)

quellig="$wurzel/rea"
archiv="$quellig/paket.tgz"

# --- Bun ------------------------------------------------------------------

soll_bun=$(cat "$quellig/bun-version")

# `$BUN` darf ein ganzer Aufruf sein (`npx --yes bun@1.4.5`); Worttrennung ist
# hier Absicht.
bun_aufruf=()
if [ -n "${BUN:-}" ]; then
    read -r -a bun_aufruf <<<"$BUN"
elif command -v bun >/dev/null 2>&1; then
    bun_aufruf=(bun)
else
    echo "FEHLER: kein bun gefunden." >&2
    echo "        Bun liegt nicht global, sondern z. B. hinter npx:" >&2
    echo "        BUN=\"npx --yes bun@$soll_bun\" $0 $ausgabe" >&2
    exit 1
fi

ist_bun=$("${bun_aufruf[@]}" --version)
if [ "$ist_bun" != "$soll_bun" ]; then
    echo "FEHLER: bun $ist_bun statt $soll_bun (rea/bun-version)." >&2
    echo "        Dieselbe Version bauen, sonst weicht das Programm vom Release ab." >&2
    exit 1
fi
echo "==> bun $ist_bun"

# --- System und Architektur ------------------------------------------------

case "$(uname -s)" in
    Darwin) system=macos ;;
    Linux) system=linux ;;
    MINGW* | MSYS* | CYGWIN*) system=windows ;;
    *)
        echo "FEHLER: unbekanntes System: $(uname -s)" >&2
        exit 1
        ;;
esac

case "$(uname -m)" in
    arm64 | aarch64) arch=aarch64 ;;
    x86_64 | amd64) arch=x86_64 ;;
    *)
        echo "FEHLER: unbekannte Architektur: $(uname -m)" >&2
        exit 1
        ;;
esac

# Buns Namen für die Ziele; die Plattform-Kürzel der npm-Pakete heißen anders
# (`darwin`/`linux`/`win32`).
case "$system-$arch" in
    macos-aarch64) bun_ziel=bun-darwin-arm64; npm_os=darwin; npm_arch=arm64 ;;
    macos-x86_64) bun_ziel=bun-darwin-x64; npm_os=darwin; npm_arch=x64 ;;
    linux-aarch64) bun_ziel=bun-linux-arm64; npm_os=linux; npm_arch=arm64 ;;
    linux-x86_64) bun_ziel=bun-linux-x64; npm_os=linux; npm_arch=x64 ;;
    windows-x86_64) bun_ziel=bun-windows-x64; npm_os=win32; npm_arch=x64 ;;
    *)
        echo "FEHLER: kein Bun-Ziel für $system-$arch." >&2
        exit 1
        ;;
esac

exe=
[ "$system" = windows ] && exe=.exe

echo "==> $system-$arch ($bun_ziel), quiver-rea $version"

# --- 1. Abhängigkeiten ----------------------------------------------------

echo "==> npm ci (rea/package-lock.json)"
(
    cd "$quellig"
    npm ci --no-audit --no-fund --loglevel=error
)

# --- 2. Kürzen ------------------------------------------------------------

# `@lydell/node-pty` bringt seine Binaries für **alle** Systeme mit und
# deklariert kein `os`/`cpu`, npm installiert also auch die fremden (zusammen
# rund 40 MB). Gebraucht wird genau eines.
for paket in "$quellig"/node_modules/rea-agents/node_modules/@lydell/node-pty-*; do
    [ -d "$paket" ] || continue
    name=$(basename "$paket")
    case "$name" in
        "node-pty-$npm_os-$npm_arch") ;;
        *)
            rm -rf "$paket"
            echo "    weggelassen: @lydell/$name (anderes Ziel)"
            ;;
    esac
done

# `frida` ist eine **optionale** Abhängigkeit (dynamische Instrumentierung von
# Mobil-Apps) und liegt als 94 MB großes `.node` bei — mehr als ein Drittel des
# ganzen Archivs. quiver-rea liefert sie nicht mit; rea kommt ohne sie aus, weil
# sie optional ist. Was das kostet, steht in docs/tools/rea.md.
if [ -d "$quellig/node_modules/rea-agents/node_modules/frida" ]; then
    rm -rf "$quellig/node_modules/rea-agents/node_modules/frida"
    echo "    weggelassen: frida (optional, 94 MB)"
fi

# Die `.bin`-Ordner sind Verweise für die Kommandozeile (`npm exec`). Sie werden
# hier nicht gebraucht, und Verweise mitten im Archiv sind auf Windows ein
# eigener Ärger.
rm -rf "$quellig/node_modules/.bin" "$quellig/node_modules/rea-agents/node_modules/.bin"

# --- 3. Archiv ------------------------------------------------------------

echo "==> rea/paket.tgz"
rm -f "$archiv"
(
    cd "$quellig"
    tar -czf "$archiv" node_modules
)
echo "    $(du -h "$archiv" | cut -f1)"

# --- 4. Kompilieren -------------------------------------------------------

mkdir -p "$(dirname "$ausgabe")"
echo "==> bun build --compile ($bun_ziel)"
"${bun_aufruf[@]}" build --compile \
    --target="$bun_ziel" \
    --outfile "$ausgabe" \
    --define "process.env.QUIVER_TOOLS_VERSION=\"$version\"" \
    "$quellig/einstieg.mjs"

rm -f "$archiv"

# `ausgabe` ist ein Pfad, den `paket.sh` gleich in das Archiv legt. Zur Sicherheit
# prüfen, dass wirklich ein Programm entstanden ist.
if [ ! -s "$ausgabe" ]; then
    echo "FEHLER: $ausgabe wurde nicht gebaut." >&2
    exit 1
fi

echo "==> $ausgabe ($(du -h "$ausgabe" | cut -f1))"
