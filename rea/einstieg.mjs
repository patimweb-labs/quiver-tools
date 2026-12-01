// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

// quiver-rea — rea (rea-agents, MIT) als MCP-Server über stdio.
//
// Das Programm ist ein einzelnes, eigenständiges Binary: die Bun-Laufzeit plus
// das vollständige npm-Paket `rea-agents` als eingebettetes Archiv. Am Gerät
// gibt es weder Node noch npm noch einen Download zur Laufzeit.
//
// Beim ersten Start wird das Archiv einmal in den Zwischenspeicher des Users
// entpackt, benannt nach Version und Inhaltssumme; jeder weitere Start lädt rea
// von dort. **Warum nicht reas JS direkt in das Binary kompilieren:** rea löst
// Katalogdateien, Brücken-Skripte, Worker und `.node`-Dateien über
// `import.meta.url` auf. In einem Bun-Bündel zeigt das auf das eingebettete
// `$bunfs`, wo weder `readFileSync` noch ein Kindprozess hinkommt; starten
// lässt sich rea so noch, arbeiten nicht. Erst der entpackte Baum macht alle
// Pfade echt. Siehe docs/adr/0016-rea.md.
//
// Der Einstieg kennt nur, was quiver und die Release-Prüfung brauchen: MCP über
// stdio (ohne Argument), `eintrag`, `testen`, `--version`, `--help`. reas eigene
// Befehle `setup` und `update` sind von hier aus **nicht** erreichbar.

import { createHash } from "node:crypto";
import {
	existsSync,
	mkdirSync,
	readFileSync,
	renameSync,
	rmSync,
	writeFileSync,
} from "node:fs";
import { homedir, tmpdir } from "node:os";
import { join } from "node:path";
import { spawn } from "node:child_process";

import paket from "./package.json" with { type: "json" };
// Beim Bau erzeugt (`verteilung/rea-bauen.sh`) und danach wieder gelöscht: das
// npm-Paket für genau dieses Ziel als tar.gz. Es liegt neben diesem Einstieg,
// damit Bun es einbetten kann.
import archiv from "./paket.tgz" with { type: "file" };

// Die Version der Werkzeuge steht in `Cargo.toml` ([workspace.package]); der
// Bau reicht sie als festen Wert herein (`verteilung/rea-bauen.sh`, `--define`).
// Ohne Bau bleibt der Platzhalter — so lässt sich der Einstieg auch direkt
// starten, und die Umgebung kann den Wert nicht überschreiben.
const WERKZEUG_VERSION = process.env.QUIVER_TOOLS_VERSION ?? "0.0.0-dev";

/** Die Version von rea selbst — die eine Stelle ist `rea/package.json`. */
const REA_VERSION = paket.dependencies["rea-agents"];

const NAME = "rea";
const TITEL = "Reverse Engineering";
const BESCHREIBUNG =
	"rea als MCP-Server: native Programme, Electron- und Web-Bundles, " +
	"JavaScript, Android-Pakete und Datenträger untersuchen. Alles lokal auf " +
	"diesem Gerät; für native Programme müssen Hopper, Ghidra, IDA oder Kuna " +
	"installiert sein. Kein Zugang, keine Anmeldung.";

/** Was auf der Kommandozeile stand. */
const aufrufAus = (args) => {
	const [erster] = args;
	switch (erster) {
		case undefined:
		case "mcp":
			return "mcp";
		case "eintrag":
			return "eintrag";
		case "testen":
			return "testen";
		case "--version":
		case "-V":
		case "version":
			return "version";
		case "--help":
		case "-h":
		case "help":
			return "hilfe";
		default:
			return "unbekannt";
	}
};

/** Der Bibliothekseintrag für quiver, im Format von `quiver_domain::Eintrag`. */
const eintrag = () => ({
	id: NAME,
	version: WERKZEUG_VERSION,
	titel: TITEL,
	beschreibung: BESCHREIBUNG,
	herkunft: "eigen",
	laufzeit: { art: "stdio", befehl: `quiver-${NAME}`, umgebung: {} },
	// Kein Zugang: rea arbeitet auf Dateien, die der Agent im Werkzeugaufruf
	// nennt. Also keine Felder im quiver-Fenster.
	felder: [],
});

const hilfe = () => `quiver-${NAME} — ${TITEL}

  quiver-${NAME}              MCP über stdin/stdout (so startet quiver es)
  quiver-${NAME} eintrag      der Bibliothekseintrag für quiver (JSON)
  quiver-${NAME} testen       prüfen, ob der Server startet
  quiver-${NAME} --version    Name und Version
  quiver-${NAME} --help       diese Hilfe

rea ${REA_VERSION} (rea-agents, MIT), eingebaut in quiver-tools ${WERKZEUG_VERSION}.
Der volle Baum wird beim ersten Start einmal entpackt, nach ${zwischenspeicher()}.
Weitere Argumente reicht quiver-${NAME} nicht durch; reas eigener Befehlssatz
(\`setup\`, \`update\`, \`doctor\`) ist hier nicht erreichbar.
`;

/** Wo das entpackte Paket liegt — je System der Ort für Zwischenspeicher. */
function zwischenspeicher() {
	const umgebung = process.env;
	if (process.platform === "win32") {
		const basis = umgebung.LOCALAPPDATA ?? join(homedir(), "AppData", "Local");
		return join(basis, "quiver-rea");
	}
	if (process.platform === "darwin") {
		return join(homedir(), "Library", "Caches", "quiver-rea");
	}
	const basis = umgebung.XDG_CACHE_HOME || join(homedir(), ".cache");
	return join(basis, "quiver-rea");
}

/**
 * Den entpackten Baum bereitstellen und seinen Pfad zurückgeben.
 *
 * Der Ordnername trägt Version und Inhaltssumme: ein anderes Archiv bekommt
 * einen anderen Ordner, ein alter Ordner bleibt liegen und stört nicht. Entpackt
 * wird in einen temporären Ordner mit anschließendem Umbenennen, damit ein
 * abgebrochener Start keinen halben Baum hinterlässt, den der nächste Start für
 * vollständig hält.
 */
async function bereitstellen() {
	const bytes = readFileSync(archiv);
	const summe = createHash("sha256").update(bytes).digest("hex").slice(0, 16);
	const kennung = `${REA_VERSION}-${summe}`;

	for (const basis of [zwischenspeicher(), join(tmpdir(), "quiver-rea")]) {
		const ziel = join(basis, kennung);
		const marke = join(ziel, "node_modules", "rea-agents", "package.json");
		if (existsSync(marke)) return ziel;
		try {
			mkdirSync(basis, { recursive: true });
			const vorlaeufig = `${ziel}.tmp-${process.pid}-${Date.now()}`;
			// `extract` ist asynchron: erst danach existiert der Ordner.
			await new Bun.Archive(bytes).extract(vorlaeufig);
			// Die Marke liegt **im** Baum: erst danach ist er als vollständig
			// erkennbar — und sie entsteht vor dem Umbenennen, nie halb.
			writeFileSync(join(vorlaeufig, ".bereit"), `${kennung}\n`);
			try {
				renameSync(vorlaeufig, ziel);
			} catch {
				// Ein anderer Start war schneller (Windows: das Ziel existiert).
				rmSync(vorlaeufig, { recursive: true, force: true });
				if (!existsSync(marke)) throw new Error(`${ziel} ließ sich nicht anlegen`);
			}
			return ziel;
		} catch (fehler) {
			// Ein nicht schreibbarer Zwischenspeicher ist kein Grund aufzugeben:
			// der nächste Ort ist ein temporärer Ordner.
			if (basis !== join(tmpdir(), "quiver-rea")) {
				process.stderr.write(
					`quiver-${NAME}: ${basis} nicht nutzbar (${fehler.message}), weiche auf ${tmpdir()} aus.\n`,
				);
				continue;
			}
			throw fehler;
		}
	}
	throw new Error("kein Ort zum Entpacken gefunden");
}

/**
 * Die Startdatei für rea in den entpackten Baum schreiben und ihren Pfad
 * zurückgeben.
 *
 * Warum eine eigene Datei und ein eigener Prozess: In einem Bun-Binary, das
 * seinen eingebetteten Einstieg ausführt, findet Bun die Abhängigkeiten eines
 * von der Platte geladenen Pakets nur zum Teil (einige Namen lösen auf, andere
 * nicht — obwohl die Verzeichnisse da sind). Als gewöhnlicher `bun`-Befehl
 * (`BUN_BE_BUN=1`) löst Bun alles wie erwartet. Also startet dieses Programm
 * sich selbst noch einmal als Bun-Laufzeit mit dieser Datei.
 */
function startdatei(wurzel) {
	const pfad = join(wurzel, "quiver-rea-start.mjs");
	writeFileSync(
		pfad,
		`// Von quiver-rea erzeugt — bitte nicht ändern. Startet rea als MCP-Server.
` +
			`process.env.REA_PACKAGE_VERSION = ${JSON.stringify(REA_VERSION)};\n` +
			`const { runEntrypoint } = await import("./node_modules/rea-agents/dist/mcp/main.js");\n` +
			"await runEntrypoint();\n",
	);
	return pfad;
}

async function mcp() {
	const wurzel = await bereitstellen();
	const pfad = startdatei(wurzel);

	// `BUN_BE_BUN=1` macht aus diesem Binary den gewöhnlichen `bun`-Befehl: er
	// führt die übergebene Datei aus und löst dabei Abhängigkeiten wie eine
	// normale Installation. Die Variable erbt auch jeder Kindprozess — rea
	// startet Worker über `process.execPath`, also über dieses Programm; ohne
	// die Variable liefen sie wieder in diesen Einstieg.
	const laufzeit = spawn(process.execPath, [pfad], {
		env: { ...process.env, BUN_BE_BUN: "1" },
		stdio: "inherit",
	});

	// quiver beendet das Programm über ein Signal; das muss den Prozess treffen,
	// der das MCP-Protokoll spricht.
	const weiterreichen = (signal) => () => {
		if (laufzeit.exitCode === null && laufzeit.signalCode === null) {
			laufzeit.kill(signal);
		}
	};
	for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) {
		process.on(signal, weiterreichen(signal));
	}

	const status = await new Promise((fertig) => {
		laufzeit.on("error", (fehler) => {
			process.stderr.write(`quiver-${NAME}: rea startet nicht: ${fehler.message}\n`);
			fertig(1);
		});
		laufzeit.on("exit", (code, signal) => fertig(code ?? (signal ? 1 : 0)));
	});
	process.exitCode = status;
}

async function testen() {
	// Es gibt keinen Zugang zu prüfen. Geprüft wird der Start selbst: der Baum
	// muss sich entpacken lassen und reas Serverteil da sein.
	const wurzel = await bereitstellen();
	const hauptteil = join(wurzel, "node_modules", "rea-agents", "dist", "mcp", "main.js");
	if (!existsSync(hauptteil)) {
		process.stderr.write(`quiver-${NAME}: ${hauptteil} fehlt.\n`);
		return 1;
	}
	process.stdout.write(
		`quiver-${NAME} ist bereit (rea ${REA_VERSION}, entpackt in ${wurzel}).\n` +
			"Kein Zugang nötig: rea arbeitet nur auf Dateien dieses Geräts.\n",
	);
	return 0;
}

const aufruf = aufrufAus(process.argv.slice(2));

switch (aufruf) {
	case "version":
		// Wie jedes quiver-Programm: Name und Version der Werkzeuge, aus einer
		// Quelle (`Cargo.toml`). Die rea-Version steht in `--help`.
		process.stdout.write(`${NAME} ${WERKZEUG_VERSION}\n`);
		break;
	case "hilfe":
		process.stdout.write(hilfe());
		break;
	case "eintrag":
		process.stdout.write(`${JSON.stringify(eintrag(), null, 2)}\n`);
		break;
	case "testen":
		process.exitCode = await testen();
		break;
	case "mcp":
		try {
			await mcp();
		} catch (fehler) {
			process.stderr.write(
				`quiver-${NAME} startet nicht: ${fehler instanceof Error ? fehler.message : String(fehler)}\n`,
			);
			process.exitCode = 1;
		}
		break;
	default:
		process.stderr.write(
			`quiver-${NAME} kennt nur: (ohne Argument) mcp, eintrag, testen, --version, --help.\n` +
				`Den Befehl \`${process.argv[2]}\` gibt es hier nicht.\n`,
		);
		process.exitCode = 2;
		break;
}
