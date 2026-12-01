#!/usr/bin/env bash
# Ghidra und das JDK für `quiver-rea ghidra_install` festlegen.
#
#   rea/ghidra-anheben.sh              # die neuesten Fassungen, die 14 Tage alt sind
#   rea/ghidra-anheben.sh 12.2         # eine bestimmte Ghidra-Fassung
#
# Ergebnis ist **`rea/ghidra.lock.json`**: die beiden Versionen und je Ziel
# Dateiname, Quelle, Größe und SHA-256. `ghidra_install` prüft den Download
# gegen **diese** Werte; keine Prüfsumme kommt vom Server.
#
# Woher die Summen stammen:
#   - Ghidra: `digest` des Release-Assets in der GitHub-API (SHA-256, vom
#     GitHub-Dienst zum hochgeladenen Asset berechnet).
#   - JDK (Eclipse Temurin 21): `package.checksum` der Adoptium-API.
#
# Geladen wird hier nichts Großes — nur JSON. Ghidra und das JDK kommen nicht
# ins Paket; sie werden auf Abruf installiert (docs/tools/rea.md).
set -euo pipefail

wurzel=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
sperre="$wurzel/rea/ghidra.lock.json"

# Die Ziele von quiver, wie adoptium sie schreibt.
ziele='{"darwin-aarch64":{"os":"mac","arch":"aarch64","endung":"tar.gz"},"darwin-x86_64":{"os":"mac","arch":"x64","endung":"tar.gz"},"linux-x86_64":{"os":"linux","arch":"x64","endung":"tar.gz"},"linux-aarch64":{"os":"linux","arch":"aarch64","endung":"tar.gz"},"windows-x86_64":{"os":"windows","arch":"x64","endung":"zip"}}'

REA_SPERRE="$sperre" REA_ZIELE="$ziele" node --input-type=module - "${1:-}" <<'JS'
import { writeFileSync } from "node:fs";

const ziele = JSON.parse(process.env.REA_ZIELE);
const sperre = process.env.REA_SPERRE;
const gewuenscht = (process.argv[2] ?? "").trim();
const MIN_TAGE = 14;

const hole = async (adresse, kopf = {}) => {
	const antwort = await fetch(adresse, { headers: kopf });
	if (!antwort.ok) throw new Error(`${adresse}: HTTP ${antwort.status}`);
	return antwort.json();
};
const tage = (datum) => Math.floor((Date.now() - Date.parse(datum)) / 86400000);

// --- Ghidra ---------------------------------------------------------------

const releases = await hole(
	"https://api.github.com/repos/NationalSecurityAgency/ghidra/releases?per_page=20",
	{ accept: "application/vnd.github+json" },
);
const kandidaten = releases.filter((release) => !release.draft && !release.prerelease);
const ghidra = kandidaten.find(
	(release) =>
		tage(release.published_at) >= MIN_TAGE &&
		(gewuenscht === "" || release.tag_name.includes(`_${gewuenscht}_`)),
);
if (ghidra === undefined) {
	const liste = kandidaten.map((r) => `${r.tag_name} (${tage(r.published_at)} Tage)`);
	throw new Error(
		`keine Ghidra-Fassung passt (${gewuenscht || "egal"}): ${liste.join(", ")}`,
	);
}
const archiv = ghidra.assets.find((asset) => asset.name.endsWith(".zip"));
if (archiv === undefined) throw new Error(`${ghidra.tag_name} hat kein ZIP-Asset`);
const summe = (archiv.digest ?? "").replace(/^sha256:/, "");
if (!/^[0-9a-f]{64}$/.test(summe)) {
	throw new Error(
		`${archiv.name}: die GitHub-API nennt keine SHA-256 (digest=${archiv.digest})`,
	);
}
const version = ghidra.tag_name.match(/_([0-9.]+)_/)?.[1];
if (version === undefined) throw new Error(`${ghidra.tag_name}: keine Version im Tag`);
console.log(
	`==> Ghidra ${version} (${ghidra.published_at.split("T")[0]}, ` +
		`${tage(ghidra.published_at)} Tage alt, ${Math.round(archiv.size / 1048576)} MB)`,
);

// --- JDK (Eclipse Temurin 21) ---------------------------------------------

// Je Ziel kann die neueste Fassung eine andere sein; deshalb je Ziel suchen.
const dateien = {};
for (const [ziel, angaben] of Object.entries(ziele)) {
	const assets = await hole(
		"https://api.adoptium.net/v3/assets/feature_releases/21/ga" +
			`?os=${angaben.os}&architecture=${angaben.arch}&image_type=jdk` +
			"&vendor=eclipse&page_size=12&page=0&sort_order=DESC",
	);
	const passend = assets.find((release) => tage(release.timestamp) >= MIN_TAGE);
	if (passend === undefined) {
		throw new Error(`Temurin 21 für ${ziel}: keine Fassung ist ${MIN_TAGE} Tage alt`);
	}
	const paket = passend.binaries[0]?.package;
	if (paket === undefined) {
		throw new Error(`Temurin ${passend.release_name}: kein Paket für ${ziel}`);
	}
	if (!paket.name.endsWith(`.${angaben.endung}`)) {
		throw new Error(
			`Temurin ${passend.release_name}: ${paket.name} ist kein ${angaben.endung}`,
		);
	}
	dateien[ziel] = {
		version: passend.release_name.replace(/^jdk-/, ""),
		name: paket.name,
		url: paket.link,
		bytes: paket.size,
		sha256: paket.checksum,
	};
}
const fassungen = [...new Set(Object.values(dateien).map((eintrag) => eintrag.version))];
console.log(`==> Eclipse Temurin 21: ${fassungen.join(", ")}`);

// --- Lock-Datei -----------------------------------------------------------

const inhalt = {
	hinweis:
		"Erzeugt von rea/ghidra-anheben.sh. ghidra_install prueft jeden Download " +
		"gegen diese Werte; keine Pruefsumme kommt vom Server. SHA-256 von Ghidra: " +
		"digest des GitHub-Release-Assets; SHA-256 des JDK: package.checksum der " +
		"Adoptium-API.",
	ghidra: {
		version,
		tag: ghidra.tag_name,
		freigabe: ghidra.published_at.split("T")[0],
		datei: {
			name: archiv.name,
			url: archiv.browser_download_url,
			bytes: archiv.size,
			sha256: summe,
		},
	},
	jdk: {
		major: 21,
		fassungen,
		dateien,
	},
};

writeFileSync(sperre, `${JSON.stringify(inhalt, null, 2)}\n`);
console.log(`==> ${sperre}`);
console.log(`    Ghidra  ${inhalt.ghidra.datei.name}  ${inhalt.ghidra.datei.sha256.slice(0, 16)}…`);
for (const [ziel, eintrag] of Object.entries(dateien)) {
	console.log(`    JDK     ${ziel.padEnd(15)} ${eintrag.name}  ${eintrag.sha256.slice(0, 16)}…`);
}
JS

echo
echo "Nächste Schritte:"
echo "  cargo test --workspace"
echo "  quiver-rea ghidra_status"
echo "  docs/tools/rea.md und docs/adr/0016-rea.md nachziehen"
