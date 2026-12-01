// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

// rea/THIRD_PARTY_LICENSES.md aus dem Lockfile erzeugen.
//
//   node rea/lizenzen.mjs          (nach `npm ci` in rea/)
//
// Gelesen wird `rea/package-lock.json`: je Eintrag stehen dort Name, Version und
// die Quelle mit Prüfsumme. Die Lizenz selbst steht im `package.json` des
// installierten Pakets, der Text in seiner Lizenzdatei. Beides landet in einer
// Tabelle plus den **einmaligen** Texten (nach Inhalt zusammengefasst), damit
// das Ergebnis nicht 30-mal dieselbe MIT-Seite enthält.
//
// Was nicht mitgeliefert wird (`frida`, siehe `verteilung/rea-bauen.sh`), steht
// nicht in der Liste. Lizenzen außerhalb von MIT, Apache-2.0, BSD und ISC
// meldet das Skript am Ende und im Bericht.

import { createHash } from "node:crypto";
import { existsSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const hier = dirname(fileURLToPath(import.meta.url));
const sperrdatei = join(hier, "package-lock.json");
const ziel = join(hier, "THIRD_PARTY_LICENSES.md");

/** Nicht mitgeliefert — siehe `verteilung/rea-bauen.sh`. */
const NICHT_MITGELIEFERT = new Set(["frida"]);

/** Lizenzen, die hier niemanden überraschen. */
const UNVERFAENGLICH = /^(MIT|Apache-2\.0|ISC|BSD-[23]-Clause|0BSD|BlueOak-1\.0\.0|CC0-1\.0|Unlicense|Python-2\.0|WTFPL)/;

const sperre = JSON.parse(readFileSync(sperrdatei, "utf8"));

/** Die Lizenzangabe aus einem `package.json`, so gut sie dort steht. */
function lizenzAus(paket) {
	if (typeof paket.license === "string") return paket.license;
	if (paket.license && typeof paket.license.type === "string") {
		return paket.license.type;
	}
	if (Array.isArray(paket.licenses)) {
		const arten = paket.licenses
			.map((eintrag) => (typeof eintrag === "string" ? eintrag : eintrag.type))
			.filter(Boolean);
		if (arten.length > 0) return arten.join(" OR ");
	}
	return "unbekannt";
}

/** Den Lizenztext eines installierten Pakets finden (die erste passende Datei). */
function textAus(ordner) {
	if (!existsSync(ordner)) return undefined;
	const kandidaten = readdirSync(ordner).filter((name) =>
		/^(licen[cs]e|copying|copyright)(\.[a-z]+)?$/i.test(name),
	);
	kandidaten.sort((a, b) => a.length - b.length || a.localeCompare(b));
	for (const name of kandidaten) {
		// Zeilenenden vereinheitlichen: sonst schreibt der eine Rechner CRLF
		// und der nächste LF, und dieselbe Lizenz steht zweimal in der Liste.
		const inhalt = readFileSync(join(ordner, name), "utf8").replace(/\r\n/g, "\n").trim();
		if (inhalt.length > 0) return { name, inhalt };
	}
	return undefined;
}

const pakete = [];
const texte = new Map(); // Inhalts-Hash → { inhalt, pakete: [] }
const auffaellig = [];

for (const [schluessel, eintrag] of Object.entries(sperre.packages)) {
	if (schluessel === "") continue; // das eigene Paket
	const name = eintrag.name ?? schluessel.slice(schluessel.lastIndexOf("node_modules/") + "node_modules/".length);
	if (NICHT_MITGELIEFERT.has(name)) continue;

	const ordner = join(hier, schluessel);
	const paketJson = existsSync(join(ordner, "package.json"))
		? JSON.parse(readFileSync(join(ordner, "package.json"), "utf8"))
		: {};
	const version = eintrag.version ?? paketJson.version ?? "?";
	const lizenz = lizenzAus(paketJson);

	pakete.push({ name, version, lizenz, quelle: eintrag.resolved ?? "" });

	const text = textAus(ordner);
	if (text !== undefined) {
		const summe = createHash("sha256").update(text.inhalt).digest("hex").slice(0, 12);
		if (!texte.has(summe)) texte.set(summe, { inhalt: text.inhalt, pakete: [] });
		texte.get(summe).pakete.push(`${name}@${version}`);
	}

	if (!UNVERFAENGLICH.test(lizenz)) auffaellig.push(`${name}@${version}: ${lizenz}`);
}

pakete.sort((a, b) => a.name.localeCompare(b.name) || a.version.localeCompare(b.version));

const zeilen = [
	"# Lizenzen der Bestandteile von `quiver-rea`",
	"",
	"Erzeugt von `rea/lizenzen.mjs` aus `rea/package-lock.json` — nicht von Hand ändern.",
	"Nach einer neuen rea-Version: `rea/anheben.sh <version>` (siehe dort).",
	"",
	"`quiver-rea` ist das npm-Paket `rea-agents` (MIT, © morluto und Mitwirkende)",
	"mit seinen Abhängigkeiten, eingebettet in ein Programm. Diese Liste nennt",
	"jedes Paket, das im Programm steckt, mit Lizenz und Quelle.",
	"",
	`Pakete: ${pakete.length}; verschiedene Lizenztexte: ${texte.size}.`,
	"",
	"## Pakete",
	"",
	"| Paket | Version | Lizenz | Quelle |",
	"| --- | --- | --- | --- |",
	...pakete.map(
		(p) => `| \`${p.name}\` | ${p.version} | ${p.lizenz} | ${p.quelle.replace(/\|/g, "\\|")} |`,
	),
	"",
	"## Lizenztexte",
	"",
];

const sortiert = [...texte.entries()].sort((a, b) => a[1].pakete[0].localeCompare(b[1].pakete[0]));
for (const [summe, text] of sortiert) {
	zeilen.push(`### ${[...new Set(text.pakete)].sort()[0]} u. a. (\`${summe}\`)`, "");
	zeilen.push("<details><summary>Text anzeigen</summary>", "");
	zeilen.push("```", text.inhalt, "```", "");
	zeilen.push("</details>", "");
	zeilen.push(`Gilt für: ${text.pakete.sort().join(", ")}`, "");
}

writeFileSync(ziel, `${zeilen.join("\n").trimEnd()}\n`);

console.log(`==> ${ziel}: ${pakete.length} Pakete, ${texte.size} Lizenztexte`);
if (auffaellig.length > 0) {
	console.log("\nLizenzen außer MIT, Apache-2.0, BSD und ISC:");
	for (const eintrag of auffaellig) console.log(`  ${eintrag}`);
	process.exitCode = 0;
}
