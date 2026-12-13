// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann
// Lädt ein klassisches Skript der Erweiterung in eine eigene Umgebung und gibt
// `globalThis.quiver` daraus zurück.
"use strict";
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

/** @param {...string} dateien relativ zum Ordner der Erweiterung */
function laden(...dateien) {
  const umgebung = vm.createContext({});
  for (const datei of dateien) {
    const code = fs.readFileSync(path.join(__dirname, "..", datei), "utf8");
    vm.runInContext(code, umgebung, { filename: datei });
  }
  return umgebung.quiver;
}
module.exports = { laden };
