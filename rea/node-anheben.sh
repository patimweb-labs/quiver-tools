#!/usr/bin/env bash
# Die eingebettete Node-Laufzeit auf eine neue Fassung heben.
#
#   rea/node-anheben.sh            # die neueste 22-LTS-Fassung, die 14 Tage alt ist
#   rea/node-anheben.sh 22.23.5    # eine bestimmte Fassung
#
# Ergebnis ist **`rea/node.lock.json`**: die Version, das Freigabedatum und je
# Ziel die SHA-256 aus `SHASUMS256.txt` von nodejs.org/dist.
#
# Warum eine Lock-Datei und keine Prüfsumme aus dem Netz: der Bau prüft gegen
# **diese** Werte (verteilung/rea-bauen.sh). Käme die Summe beim Bauen vom
# Server, prüfte man den Download gegen sich selbst.
#
# Die Signatur von `SHASUMS256.txt.asc` wird **hier** geprüft, einmal beim
# Anheben, nicht bei jedem Bau: die Schlüssel liegen bei nodejs/release-keys auf
# GitHub. Das kostet einen Netzaufruf und ein paar Sekunden — dafür steht fest,
# dass die Summen von einem Node-Release-Schlüssel stammen.
#
# Node selbst wird hier **nicht** geladen: nur die Summenliste ist ein paar KB.
set -euo pipefail

wurzel=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
quellig="$wurzel/rea"
sperre="$quellig/node.lock.json"

if [ ! -d "$quellig/node_modules/rea-agents" ]; then
    echo "==> npm ci (für openpgp, das die Signatur prüft)"
    (cd "$quellig" && npm ci --no-audit --no-fund --loglevel=error)
fi

# Die Ziele, die quiver ausliefert, und Nodes Namen dafür.
ziele='{"darwin-aarch64":"darwin-arm64","darwin-x86_64":"darwin-x64","linux-x86_64":"linux-x64","linux-aarch64":"linux-arm64","windows-x86_64":"win-x64"}'

zwischen=$(mktemp -d)
trap 'rm -rf "$zwischen"' EXIT

REA_QUELLE="$quellig" \
    REA_SPERRE="$sperre" \
    REA_ZIELE="$ziele" \
    REA_ZWISCHEN="$zwischen" \
    node --input-type=module - "${1:-}" <<'JS'
import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { createRequire } from "node:module";

const quelle = process.env.REA_QUELLE;
const sperre = process.env.REA_SPERRE;
const zwischen = process.env.REA_ZWISCHEN;
const gewuenscht = (process.argv[2] ?? "").trim();
const ziele = JSON.parse(process.env.REA_ZIELE);

// openpgp liegt als transitive Abhängigkeit von rea-agents im Baum — kein
// eigenes Paket, nur für dieses Skript.
const require = createRequire(join(quelle, "node_modules/rea-agents/package.json"));
const openpgp = require("openpgp");

const hole = async (adresse) => {
	const antwort = await fetch(adresse);
	if (!antwort.ok) throw new Error(`${adresse}: HTTP ${antwort.status}`);
	return antwort.text();
};

// --- 1. Version ------------------------------------------------------------

const MIN_TAGE = 14;
const index = JSON.parse(await hole("https://nodejs.org/dist/index.json"));
const kandidaten = index.filter(
	(eintrag) =>
		eintrag.lts !== false &&
		/^v22\./.test(eintrag.version) &&
		(gewuenscht === "" || eintrag.version === `v${gewuenscht}`),
);
if (kandidaten.length === 0) {
	throw new Error(`Node ${gewuenscht || "22 LTS"}: keine Fassung in index.json`);
}

const tage = (datum) => Math.floor((Date.now() - Date.parse(datum)) / 86400000);
const gewaehlt = kandidaten.find((eintrag) => tage(eintrag.date) >= MIN_TAGE);
if (gewaehlt === undefined) {
	const alter = kandidaten.map((e) => `${e.version} (${tage(e.date)} Tage)`);
	throw new Error(
		`keine Fassung ist mindestens ${MIN_TAGE} Tage alt: ${alter.join(", ")}`,
	);
}

const version = gewaehlt.version.slice(1);
const engines = JSON.parse(
	readFileSync(join(quelle, "node_modules/rea-agents/package.json"), "utf8"),
).engines.node;
console.log(`==> Node ${version} (${gewaehlt.date}, ${tage(gewaehlt.date)} Tage alt)`);
console.log(`    rea verlangt engines.node ${engines}`);

// --- 2. Summenliste und ihre Signatur --------------------------------------

const basis = `https://nodejs.org/dist/v${version}`;
const summen = await hole(`${basis}/SHASUMS256.txt`);
const signiert = await hole(`${basis}/SHASUMS256.txt.asc`);
writeFileSync(join(zwischen, "SHASUMS256.txt"), summen);
writeFileSync(join(zwischen, "SHASUMS256.txt.asc"), signiert);

const schluesselListe = JSON.parse(
	await hole("https://api.github.com/repos/nodejs/release-keys/contents/keys"),
);
const schluesselOrdner = join(zwischen, "keys");
mkdirSync(schluesselOrdner, { recursive: true });
for (const datei of schluesselListe) {
	const inhalt = await hole(datei.download_url);
	writeFileSync(join(schluesselOrdner, datei.name), inhalt);
}

const nachricht = await openpgp.readCleartextMessage({
	cleartextMessage: signiert,
});
const unterzeichner = new Set(
	nachricht.getSigningKeyIDs().map((id) => id.toHex().toUpperCase()),
);

let geprueft = false;
for (const datei of readdirSync(schluesselOrdner)) {
	const schluessel = await openpgp.readKey({
		armoredKey: readFileSync(join(schluesselOrdner, datei), "utf8"),
	});
	const kennung = schluessel.getKeyID().toHex().toUpperCase();
	if (!unterzeichner.has(kennung)) continue;
	const ergebnis = await openpgp.verify({
		message: nachricht,
		verificationKeys: schluessel,
	});
	await ergebnis.signatures[0].verified;
	console.log(
		`==> Signatur von SHASUMS256.txt.asc geprüft: ${schluessel.getFingerprint().toUpperCase()}`,
	);
	geprueft = true;
	break;
}
if (!geprueft) {
	throw new Error(
		`keiner der Schlüssel von nodejs/release-keys passt zu ${[...unterzeichner].join(", ")}`,
	);
}

// --- 3. Lock-Datei ---------------------------------------------------------

const gelesen = new Map();
for (const zeile of summen.split("\n")) {
	const treffer = zeile.match(/^([0-9a-f]{64})  (.+)$/);
	if (treffer !== null) gelesen.set(treffer[2], treffer[1]);
}

const dateien = {};
for (const [ziel, nodeName] of Object.entries(ziele)) {
	const endung = nodeName.startsWith("win-") ? "zip" : "tar.gz";
	const name = `node-v${version}-${nodeName}.${endung}`;
	const sha256 = gelesen.get(name);
	if (sha256 === undefined) throw new Error(`${name} fehlt in SHASUMS256.txt`);
	dateien[ziel] = { name, sha256 };
}

// Die Lizenzdatei der Node-Ausgabe: sie enthält MIT von Node **und** die
// Lizenzen aller eingebündelten Bestandteile (OpenSSL, V8, ICU, npm …).
// `rea/lizenzen.mjs` nimmt sie in THIRD_PARTY_LICENSES.md auf.
const lizenzUrl = `https://raw.githubusercontent.com/nodejs/node/v${version}/LICENSE`;
const lizenzText = await hole(lizenzUrl);
const { createHash } = await import("node:crypto");
const lizenz = {
	url: lizenzUrl,
	sha256: createHash("sha256").update(lizenzText).digest("hex"),
};
console.log(`==> LICENSE der Node-Ausgabe: ${lizenz.sha256.slice(0, 16)}…`);

const inhalt = {
	hinweis:
		"Erzeugt von rea/node-anheben.sh. Die SHA-256 stammen aus SHASUMS256.txt von nodejs.org/dist, deren Signatur (SHASUMS256.txt.asc) beim Anheben geprueft wird.",
	version,
	freigabe: gewaehlt.date,
	engines,
	lizenz,
	dateien,
};
writeFileSync(sperre, `${JSON.stringify(inhalt, null, 2)}\n`);
console.log(`==> ${sperre}`);
for (const [ziel, eintrag] of Object.entries(dateien)) {
	console.log(`    ${ziel.padEnd(15)} ${eintrag.name} ${eintrag.sha256.slice(0, 16)}…`);
}

// Die Fassung muss rea erlauben, sonst startet rea nicht.
const erlaubt = engines
	.split("||")
	.map((teil) => teil.trim().replace(/^\^/, "").split(".").map(Number));
const [major, minor, patch] = version.split(".").map(Number);
const passt = erlaubt.some(
	([eMajor, eMinor, ePatch]) =>
		major === eMajor &&
		(minor > eMinor || (minor === eMinor && patch >= ePatch)),
);
if (!passt) {
	throw new Error(`Node ${version} erfüllt engines.node ${engines} nicht`);
}
console.log("==> Node erfüllt engines.node");
JS

echo
echo "Nächste Schritte:"
echo "  verteilung/rea-bauen.sh dist/quiver-rea"
echo "  verteilung/rea-rauchtest.sh dist/quiver-rea"
echo "  docs/tools/rea.md und docs/adr/0016-rea.md nachziehen"
