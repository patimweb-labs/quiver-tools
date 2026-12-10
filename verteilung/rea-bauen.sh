#!/usr/bin/env bash
# quiver-rea bauen — rea als eigenständiges Programm (Aufgabe 20).
#
#   verteilung/rea-bauen.sh <ausgabedatei>
#
# Ergebnis ist **ein** Programm je Ziel: ein kleines Rust-Programm
# (`crates/rea`) mit einem eingebetteten Archiv aus
#
#   - **Node 22 LTS** (offiziell, unverändert, Fassung und SHA-256 in
#     `rea/node.lock.json`),
#   - **`node_modules` von rea** aus `rea/package-lock.json` (`npm ci`, für genau
#     dieses Ziel gekürzt),
#   - den Lizenzdateien (`NODE-LICENSE`, `THIRD_PARTY_LICENSES.md`).
#
# Am Gerät braucht es weder Node noch npm noch einen Download. Was das Programm
# tut, steht in `crates/rea/src/`; warum Node und nicht Bun in
# `docs/adr/0016-rea.md`.
#
# Die Schritte:
#
#   1. Node für dieses Ziel laden (`nodejs.org/dist`), gegen die SHA-256 aus
#      `rea/node.lock.json` prüfen — kein Download ohne Prüfsumme.
#   2. `npm ci` in `rea/`: genau der Stand aus `rea/package-lock.json`.
#   3. Den Baum auf **dieses** Ziel kürzen: fremde Plattform-Binaries und das
#      optionale, 94 MB große `frida` fliegen raus.
#   4. Die Nutzlast nach `rea/nutzlast/` legen und stempeln; `crates/rea` packt
#      und komprimiert sie beim Bauen (`build.rs`).
#   5. `cargo build --release --locked -p quiver-rea`.
#
# Gebaut wird **nativ** auf dem jeweiligen Läufer, wie die Rust-Programme: die
# nativen Teile (`@lydell/node-pty-*`) müssen zu System und CPU passen.
#
# Anheben: `rea/node-anheben.sh <version>` (Version, Lockfile, Prüfsumme) und
# `rea/anheben.sh <version>` (rea selbst).
set -euo pipefail

wurzel=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$wurzel"

ausgabe=${1:?Zieldatei fehlt (z. B. dist/quiver-rea)}
version=$(verteilung/version.sh)

quellig="$wurzel/rea"
nutzlast="$quellig/nutzlast"
sperre="$quellig/node.lock.json"
abholung="$wurzel/target/rea-abholung"

# --- System und Architektur ------------------------------------------------

case "$(uname -s)" in
    Darwin) system=darwin ;;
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

ziel="$system-$arch"

# npm kennt für dieselben Ziele andere Namen (`darwin-arm64`, `win32-x64`);
# `uname` und Rust schreiben `aarch64`/`x86_64`.
case "$arch" in
    aarch64) npm_arch=arm64 ;;
    x86_64) npm_arch=x64 ;;
    *)
        echo "FEHLER: keine npm-Architektur für $arch." >&2
        exit 1
        ;;
esac
case "$system" in
    darwin | linux) npm_os=$system ;;
    windows) npm_os=win32 ;;
    *)
        echo "FEHLER: kein Ziel für $ziel (crates/rea kennt es nicht)." >&2
        exit 1
        ;;
esac

echo "==> $ziel, quiver-rea $version"

# --- 1. Node ---------------------------------------------------------------

# Node unter Windows versteht keine Git-Bash-Pfade (`/d/a/…`): den Pfad mit
# `cygpath -m` umschreiben und als Argument übergeben, nicht in den Code einbauen.
if command -v cygpath >/dev/null 2>&1; then
    sperre_node=$(cygpath -m "$sperre")
else
    sperre_node=$sperre
fi
sperre_lesen() {
    node -e 'const d = require(process.argv[1]); process.stdout.write(String(eval(process.argv[2])))' \
        "$sperre_node" "$1"
}
node_version=$(sperre_lesen "d.version")
node_datei=$(sperre_lesen "d.dateien['$ziel'].name")
node_summe=$(sperre_lesen "d.dateien['$ziel'].sha256")

mkdir -p "$abholung"
gepackt="$abholung/$node_datei"

if [ ! -f "$gepackt" ]; then
    echo "==> lade $node_datei"
    curl -sSfL --retry 3 --retry-delay 2 \
        -o "$gepackt.teil" "https://nodejs.org/dist/v$node_version/$node_datei"
    mv "$gepackt.teil" "$gepackt"
fi

ist_summe=$(verteilung/summe.sh "$gepackt")
if [ "$ist_summe" != "$node_summe" ]; then
    echo "FEHLER: $node_datei hat eine andere Prüfsumme als rea/node.lock.json." >&2
    echo "        erwartet $node_summe" >&2
    echo "        erhalten $ist_summe" >&2
    rm -f "$gepackt"
    exit 1
fi
echo "==> Node $node_version, Prüfsumme stimmt"

woerz=$(basename "$node_datei" .tar.gz)
woerz=${woerz%.zip}

roh="$abholung/entpackt"
rm -rf "$roh"
mkdir -p "$roh"
case "$node_datei" in
    *.tar.gz)
        tar -xzf "$gepackt" -C "$roh" "$woerz/bin/node" "$woerz/LICENSE"
        ;;
    *.zip)
        # ZIP kann bsdtar – unter Windows `System32/tar.exe`. Ein `tar` im PATH
        # ist dort oft das GNU-tar der Git-Bash, das kein ZIP liest. Dann
        # `unzip`, dann `7z` (beide fehlen je nach Läufer-Abbild).
        entpackt=nein
        for kandidat in /c/Windows/System32/tar.exe "${SYSTEMROOT:-${WINDIR:-}}/System32/tar.exe" tar; do
            if command -v "$kandidat" >/dev/null 2>&1 &&
                "$kandidat" -xf "$gepackt" -C "$roh" "$woerz/node.exe" "$woerz/LICENSE" 2>/dev/null; then
                entpackt=ja
                break
            fi
        done
        if [ "$entpackt" = nein ] && command -v unzip >/dev/null 2>&1; then
            unzip -q -o "$gepackt" "$woerz/node.exe" "$woerz/LICENSE" -d "$roh" && entpackt=ja
        fi
        if [ "$entpackt" = nein ] && command -v 7z >/dev/null 2>&1; then
            7z x -y -bd -o"$roh" "$gepackt" "$woerz/node.exe" "$woerz/LICENSE" >/dev/null && entpackt=ja
        fi
        if [ "$entpackt" = nein ]; then
            echo "FEHLER: $node_datei ließ sich nicht entpacken (weder bsdtar noch unzip noch 7z)." >&2
            exit 1
        fi
        ;;
    *)
        echo "FEHLER: unbekanntes Archivformat: $node_datei" >&2
        exit 1
        ;;
esac

# --- 2. Abhängigkeiten ----------------------------------------------------

echo "==> npm ci (rea/package-lock.json)"
(
    cd "$quellig"
    npm ci --no-audit --no-fund --loglevel=error
)

# --- 3. Kürzen ------------------------------------------------------------

# `@lydell/node-pty` bringt seine Binaries für **alle** Systeme mit und
# deklariert kein `os`/`cpu`, npm installiert also auch die fremden. Gebraucht
# wird genau eines.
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
# Mobil-Apps) und liegt als 94 MB großes `.node` bei. quiver-rea liefert sie
# nicht mit; rea kommt ohne sie aus, weil sie optional ist.
if [ -d "$quellig/node_modules/rea-agents/node_modules/frida" ]; then
    rm -rf "$quellig/node_modules/rea-agents/node_modules/frida"
    echo "    weggelassen: frida (optional, 94 MB)"
fi

# Die `.bin`-Ordner sind Verweise für die Kommandozeile (`npm exec`). Sie werden
# hier nicht gebraucht, und Verweise mitten im Archiv sind auf Windows ein
# eigener Ärger.
rm -rf "$quellig/node_modules/.bin" "$quellig/node_modules/rea-agents/node_modules/.bin"

# --- 4. Nutzlast ----------------------------------------------------------

echo "==> Nutzlast (rea/nutzlast/)"
rm -rf "$nutzlast"
mkdir -p "$nutzlast/rea"

if [ "$system" = windows ]; then
    cp "$roh/$woerz/node.exe" "$nutzlast/node.exe"
else
    cp "$roh/$woerz/bin/node" "$nutzlast/node"
    chmod +x "$nutzlast/node"
fi
cp "$roh/$woerz/LICENSE" "$nutzlast/NODE-LICENSE"
cp "$quellig/THIRD_PARTY_LICENSES.md" "$nutzlast/THIRD_PARTY_LICENSES.md"
cp "$quellig/package.json" "$nutzlast/rea/package.json"
cp -R "$quellig/node_modules" "$nutzlast/rea/node_modules"

# Die Lizenzliste muss die eingebettete Node-Fassung nennen — sonst ist sie
# nicht nachgezogen.
if ! grep -q "Node.js $node_version" "$nutzlast/THIRD_PARTY_LICENSES.md"; then
    echo "FEHLER: rea/THIRD_PARTY_LICENSES.md nennt Node.js $node_version nicht." >&2
    echo "        Nachziehen: (cd rea && node lizenzen.mjs)" >&2
    exit 1
fi

# Der Stempel sagt `build.rs`, dass die Nutzlast neu ist.
date >"$nutzlast/.stempel"

du -sh "$nutzlast" | sed 's/^/    /'

# --- 5. Bauen -------------------------------------------------------------

echo "==> cargo build --release --locked -p quiver-rea"
cargo build --release --locked -p quiver-rea

mkdir -p "$(dirname "$ausgabe")"
cp "$wurzel/target/release/quiver-rea$([ "$system" = windows ] && echo .exe)" "$ausgabe"

if [ ! -s "$ausgabe" ]; then
    echo "FEHLER: $ausgabe wurde nicht gebaut." >&2
    exit 1
fi

echo "==> $ausgabe ($(du -h "$ausgabe" | cut -f1 | tr -d ' '))"
