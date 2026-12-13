// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann
"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const { laden } = require("./laden");

const { eingabe } = laden("lib/eingabe.js");

test("Mod ist Cmd auf dem Mac und Strg sonst", () => {
  assert.equal(eingabe.taste("Mod+a", true).modifiers, 4);
  assert.equal(eingabe.taste("Mod+a", false).modifiers, 2);
  const t = eingabe.taste("Mod+a", false);
  assert.equal(t.text, "", "Strg+a tippt kein a");
  assert.equal(t.code, "KeyA");
});

test("benannte Tasten und Umschalt", () => {
  const enter = eingabe.taste("Enter", false);
  assert.deepEqual([enter.key, enter.keyCode, enter.text], ["Enter", 13, "\r"]);
  const gross = eingabe.taste("Shift+b", false);
  assert.deepEqual([gross.key, gross.text, gross.modifiers], ["B", "B", 8]);
  assert.equal(eingabe.taste("F5", false).key, "F5");
  assert.throws(() => eingabe.taste("Hyper+x", false));
  assert.throws(() => eingabe.taste("Bla", false));
});

test("Screenshots werden auf 1568 px verkleinert, Punkte zurückgerechnet", () => {
  const m = eingabe.massstab({ breite: 1920, hoehe: 1080, dpr: 2 });
  assert.equal(m.breite, 1568);
  assert.equal(m.hoehe, 882);
  const p = eingabe.inSeite(784, 441, m);
  assert.ok(Math.abs(p.x - 960) < 0.01 && Math.abs(p.y - 540) < 0.01);
  const klein = eingabe.massstab({ breite: 800, hoehe: 600, dpr: 1 });
  assert.equal(klein.faktor, 1);
  assert.throws(() => eingabe.inSeite(900, 10, klein), (f) => f.code === "koordinate_ausserhalb");
});

test("Status zeigt Geheimes nie", () => {
  assert.equal(eingabe.statusText("tippen", { name: "Passwort", geheim: true }), "tippt in „Passwort“ (verborgen)");
  assert.equal(eingabe.statusText("klicken", { name: "Senden" }), "klickt „Senden“");
});
