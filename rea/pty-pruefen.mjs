// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

// Beweis, dass PTY unter der eingebetteten Node-Laufzeit Ausgabe liefert.
//
//   <laufzeit>/node rea/pty-pruefen.mjs <laufzeit-ordner>
//
// `<laufzeit-ordner>` ist das, was `quiver-rea` beim ersten Start entpackt hat
// (`<QUIVER_TOOL_DATA>/runtime/<version>-<summe>/`). Geprüft wird genau das,
// was unter Bun nicht ging: `@lydell/node-pty` startet einen Prozess, und
// `onData` kommt an. Aufruf: `verteilung/rea-rauchtest.sh`, lokal und in der CI
// je Ziel.
//
// Ausgabe: `PTY-OK <text>` bei Erfolg (Status 0), `PTY-AUS` bei ausgebliebener
// Ausgabe (Status 1), `PTY-FEHLER <grund>` (Status 2).

import { createRequire } from "node:module";
import { join } from "node:path";

const wurzel = process.argv[2];
if (!wurzel) {
	console.error("Aufruf: node rea/pty-pruefen.mjs <laufzeit-ordner>");
	process.exit(2);
}

const bedarf = createRequire(join(wurzel, "rea/node_modules/rea-agents/package.json"));

let pty;
try {
	pty = bedarf("@lydell/node-pty");
} catch (fehler) {
	console.error(`PTY-FEHLER Modul lädt nicht: ${fehler.message}`);
	process.exit(2);
}

const shell = process.platform === "win32" ? "cmd.exe" : "/bin/sh";
const argumente =
	process.platform === "win32" ? ["/c", "echo PTY-OK"] : ["-c", "printf PTY-OK"];

let gesehen = "";
let fertig = false;
const beenden = (status, text) => {
	if (fertig) return;
	fertig = true;
	if (status === 0) {
		console.log(text);
	} else {
		console.error(text);
	}
	process.exit(status);
};

new Promise((erfuellen, ablehnen) => {
	let terminal;
	try {
		terminal = pty.spawn(shell, argumente, {
			name: "xterm-color",
			cols: 80,
			rows: 24,
			cwd: wurzel,
		});
	} catch (fehler) {
		ablehnen(fehler);
		return;
	}
	terminal.onData((daten) => {
		gesehen += daten;
		if (gesehen.includes("PTY-OK")) {
			erfuellen(gesehen.trim());
			try {
				terminal.kill();
			} catch {
				// schon beendet
			}
		}
	});
	terminal.onExit(() => {
		if (!gesehen.includes("PTY-OK")) {
			ablehnen(new Error(`Terminal endete ohne Ausgabe (gesehen: ${JSON.stringify(gesehen)})`));
		}
	});
	const frist = setTimeout(() => {
		const fehler = new Error("nach 20 s keine Ausgabe von onData");
		fehler.ausgeblieben = true;
		ablehnen(fehler);
	}, 20_000);
	frist.unref?.();
})
	.then((text) => beenden(0, `PTY-OK ${text}`))
	.catch((fehler) =>
		fehler.ausgeblieben
			? beenden(1, `PTY-AUS ${fehler.message}`)
			: beenden(2, `PTY-FEHLER ${fehler.message}`),
	);
