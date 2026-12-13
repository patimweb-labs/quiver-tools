// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann
"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const { laden } = require("./laden");

const { selektor } = laden("lib/seitenleser.js", "lib/selektor.js");

test("erzeugte IDs werden erkannt", () => {
  for (const id of ["__xmlview3--button12", "ember123", ":r1:", "mui-42", "a8f3c9e1b2", "gen12", "id3", "row-12345"]) {
    assert.ok(selektor.erzeugt(id), id);
  }
  for (const id of ["login", "email", "submit-button", "hauptmenue"]) {
    assert.ok(!selektor.erzeugt(id), id);
  }
});

test("CSS-Werte werden sicher gequotet", () => {
  assert.equal(selektor.cssWert('a"b\\c'), '"a\\"b\\\\c"');
});
