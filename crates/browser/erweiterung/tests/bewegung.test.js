// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann
"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const { bewegung: b } = require("./laden").laden("lib/bewegung.js");

test("kein Weg, keine Fahrt", () => {
  assert.equal(b.dauer({ x: 5, y: 5 }, { x: 5, y: 5 }), 0);
});

test("die Dauer bleibt in ihren Grenzen und wächst mit der Strecke", () => {
  const kurz = b.dauer({ x: 0, y: 0 }, { x: 10, y: 0 });
  const mittel = b.dauer({ x: 0, y: 0 }, { x: 400, y: 0 });
  const weit = b.dauer({ x: 0, y: 0 }, { x: 5000, y: 0 });
  assert.ok(kurz >= b.DAUER_MIN && kurz < mittel && mittel < weit);
  assert.equal(weit, b.DAUER_MAX);
});

test("weich beginnt bei 0, endet bei 1 und steigt", () => {
  assert.equal(b.weich(0), 0);
  assert.equal(b.weich(1), 1);
  assert.equal(b.weich(-1), 0);
  assert.equal(b.weich(2), 1);
  let vorher = 0;
  for (let t = 0.05; t <= 1; t += 0.05) {
    assert.ok(b.weich(t) >= vorher);
    vorher = b.weich(t);
  }
});

test("die Bahn beginnt am Start, endet am Ziel und holt seitlich aus", () => {
  const von = { x: 0, y: 0 };
  const nach = { x: 200, y: 0 };
  assert.deepEqual({ ...b.punkt(von, nach, 0) }, { ...von });
  assert.deepEqual({ ...b.punkt(von, nach, 1) }, { ...nach });
  assert.notEqual(b.punkt(von, nach, 0.5).y, 0, "eine Hand fährt nie ganz gerade");
});

test("geklickt wird in die Mitte", () => {
  assert.deepEqual({ ...b.mitte({ left: 10, top: 20, width: 100, height: 40 }) }, { x: 60, y: 40 });
});
