// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann
// Die Farben des Overlays sind die der quiver-Tokens. Liegt das mcp-quiver-Repo
// daneben (wie in der Entwicklung), wird gegen die Token-Dateien geprüft.
"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const { thema } = require("./laden").laden("lib/thema.js");

const TOKENS = path.join(__dirname, "../../../../../mcp-quiver/tokens/primitives.tokens.json");

test("dunkel und hell haben dieselben Variablen", () => {
  assert.deepEqual(Object.keys(thema.dunkel).sort(), Object.keys(thema.hell).sort());
});

test("das CSS nennt jede Variable und folgt dem System", () => {
  const css = thema.css();
  for (const name of Object.keys(thema.dunkel)) assert.ok(css.includes(name));
  assert.match(css, /prefers-color-scheme: light/);
});

test("Akzent und Flächen stimmen mit den Tokens überein", { skip: !fs.existsSync(TOKENS) }, () => {
  const farbe = JSON.parse(fs.readFileSync(TOKENS, "utf8")).color;
  const wert = (gruppe, stufe) => farbe[gruppe][stufe].$value.toUpperCase();
  assert.equal(thema.dunkel["--qv-akzent"], wert("tuerkis", "400"));
  assert.equal(thema.hell["--qv-akzent"], wert("tuerkis", "700"));
  assert.equal(thema.dunkel["--qv-flaeche"], wert("neutral", "900"));
  assert.equal(thema.hell["--qv-flaeche"], wert("neutral", "0"));
  assert.equal(thema.dunkel["--qv-text"], wert("neutral", "100"));
  assert.equal(thema.hell["--qv-text"], wert("neutral", "900"));
});
