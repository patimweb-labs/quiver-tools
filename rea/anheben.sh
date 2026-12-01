#!/usr/bin/env bash
# rea-agents auf eine neue Version heben.
#
#   rea/anheben.sh <version>
#
# Die Version steht an **einer** Stelle: `rea/package.json` (`dependencies`
# `rea-agents`). Dieses Skript schreibt sie dort hinein, zieht Lockfile und
# Abhängigkeiten nach und erzeugt `rea/THIRD_PARTY_LICENSES.md` neu.
#
# Danach von Hand:
#   1. `verteilung/rea-bauen.sh dist/quiver-rea` und
#      `verteilung/rea-rauchtest.sh dist/quiver-rea` — startet die neue Fassung?
#   2. `docs/tools/rea.md` (Abschnitt „Version“) und die Zeile in
#      `docs/adr/0016-rea.md` nachziehen.
#   3. Die Lizenzliste im Bericht prüfen: steht dort eine Lizenz, die nicht MIT,
#      Apache-2.0, BSD oder ISC ist?
#
# Warum nicht die neueste: eine Version, die weniger als zwei Wochen alt ist,
# haben andere noch nicht benutzt. Das Skript warnt, wenn sie jünger ist.
set -euo pipefail

wurzel=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
quellig="$wurzel/rea"

neu=${1:?Version fehlt (z. B. rea/anheben.sh 6.10.1)}
if ! printf '%s' "$neu" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+$'; then
    echo "FEHLER: »$neu« ist keine Version der Form X.Y.Z." >&2
    exit 1
fi

alt=$(node -p "require('$quellig/package.json').dependencies['rea-agents']")
if [ "$alt" = "$neu" ]; then
    echo "==> rea-agents ist schon $neu"
    exit 0
fi

echo "==> rea-agents $alt → $neu"

# Gibt es die Version, und wie alt ist sie?
alter=$(curl -sSf "https://registry.npmjs.org/rea-agents" |
    node -e '
        let text = "";
        process.stdin.on("data", (teil) => (text += teil));
        process.stdin.on("end", () => {
            const daten = JSON.parse(text);
            const zeit = daten.time?.[process.argv[1]];
            if (zeit === undefined) {
                console.error(`FEHLER: rea-agents ${process.argv[1]} gibt es auf npm nicht.`);
                process.exit(1);
            }
            const tage = Math.floor((Date.now() - Date.parse(zeit)) / 86400000);
            console.log(tage);
        });
    ' "$neu")

if [ "$alter" -lt 14 ]; then
    echo "WARNUNG: $neu ist erst $alter Tage alt — Vorgabe sind mindestens 14." >&2
fi
echo "==> $neu ist $alter Tage alt"

# Version schreiben, Abhängigkeiten und Lockfile nachziehen, Lizenzen erzeugen.
(
    cd "$quellig"
    node -e '
        const fs = require("node:fs");
        const datei = process.argv[1];
        const paket = JSON.parse(fs.readFileSync(datei, "utf8"));
        paket.dependencies["rea-agents"] = process.argv[2];
        fs.writeFileSync(datei, `${JSON.stringify(paket, null, 2)}\n`);
    ' "$quellig/package.json" "$neu"

    npm install --no-audit --no-fund --loglevel=error
    node lizenzen.mjs
)

# Der Lockfile muss die Version tragen und für jedes Paket eine Prüfsumme haben.
node -e '
    const sperre = require(process.argv[1]);
    const eintrag = sperre.packages["node_modules/rea-agents"];
    if (eintrag?.version !== process.argv[2]) {
        console.error(`FEHLER: package-lock.json trägt ${eintrag?.version} statt ${process.argv[2]}.`);
        process.exit(1);
    }
    const ohne = Object.entries(sperre.packages)
        .filter(([pfad, paket]) => pfad !== "" && paket.resolved && !paket.integrity)
        .map(([pfad]) => pfad);
    if (ohne.length > 0) {
        console.error(`FEHLER: ohne integrity: ${ohne.join(", ")}`);
        process.exit(1);
    }
    console.log(`==> package-lock.json: rea-agents ${eintrag.version}, ${Object.keys(sperre.packages).length - 1} Pakete mit Prüfsumme`);
' "$quellig/package-lock.json" "$neu"

echo
echo "Nächste Schritte:"
echo "  BUN=\"npx --yes bun@$(cat "$quellig/bun-version")\" verteilung/rea-bauen.sh dist/quiver-rea"
echo "  verteilung/rea-rauchtest.sh dist/quiver-rea"
echo "  docs/tools/rea.md und docs/adr/0016-rea.md nachziehen"
