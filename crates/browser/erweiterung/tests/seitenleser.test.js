// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann
// Die reinen Teile des Seitenlesers. Der DOM-Spaziergang selbst läuft im
// Browser-Test (`tests/browser.test.js`).
"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const { seitenleser: s } = require("./laden").laden("lib/seitenleser.js");

const attrs = (werte) => (name) => (name in werte ? werte[name] : null);

test("role= gewinnt vor dem Tag", () => {
  assert.equal(s.rolle("DIV", attrs({ role: "button" })), "button");
  assert.equal(s.rolle("A", attrs({ role: "tab other" })), "tab");
});

test("Rollen aus Tag und Typ", () => {
  assert.equal(s.rolle("A", attrs({ href: "/" })), "link");
  assert.equal(s.rolle("A", attrs({})), "generic");
  assert.equal(s.rolle("INPUT", attrs({})), "textbox");
  assert.equal(s.rolle("INPUT", attrs({ type: "Checkbox" })), "checkbox");
  assert.equal(s.rolle("INPUT", attrs({ type: "submit" })), "button");
  assert.equal(s.rolle("INPUT", attrs({ type: "hidden" })), "hidden");
  assert.equal(s.rolle("SELECT", attrs({})), "combobox");
  assert.equal(s.rolle("H3", attrs({})), "heading");
});

test("Passwörter, Einmalcodes und Kartennummern bleiben verborgen", () => {
  assert.ok(s.geheim("INPUT", attrs({ type: "password" })));
  assert.ok(s.geheim("INPUT", attrs({ autocomplete: "one-time-code" })));
  assert.ok(s.geheim("INPUT", attrs({ autocomplete: "billing cc-number" })));
  assert.ok(s.geheim("INPUT", attrs({}), { textSecurity: "disc" }));
  assert.ok(s.geheim("INPUT", attrs({}), { fontFamily: "text-security-disc" }));
  assert.ok(!s.geheim("INPUT", attrs({ type: "email" })));
  assert.ok(!s.geheim("DIV", attrs({ type: "password" })));
});

test("kürzen zieht Leerraum zusammen und schneidet mit Auslassung", () => {
  assert.equal(s.kuerzen("  a \n\t b  "), "a b");
  assert.equal(s.kuerzen("x".repeat(10), 5), "xxxx…");
  assert.equal(s.kuerzen(null), "");
});

test("eine Zeile: Rolle, Name, Marke, Extras; leere Extras fallen weg", () => {
  assert.equal(
    s.zeile({ tiefe: 2, rolle: "link", name: "Start", marke: "r4", extras: { href: "/", leer: "" } }),
    '    link "Start" [r4] href="/"',
  );
});

test("zu lang: an einer Zeilengrenze abgeschnitten, mit Hinweis", () => {
  const zeilen = Array.from({ length: 50 }, (_, i) => `zeile ${i}`);
  const text = s.zusammenfuegen(zeilen, 60);
  const [vorne] = text.split("\n…");
  assert.ok(vorne.length <= 60);
  assert.ok(!vorne.endsWith("zeil"), "keine halbe Zeile");
  assert.match(text, /gekürzt: \d+ Zeichen insgesamt/);
  assert.equal(s.zusammenfuegen(["a", "b"], 60), "a\nb");
});

test("der Name überspringt Verborgenes: aria-hidden und hidden", () => {
  const text = (t) => ({ nodeType: 3, textContent: t });
  const el = (tagName, kinder = [], attr = {}) => ({
    nodeType: 1,
    tagName,
    childNodes: kinder,
    getAttribute: (n) => (n in attr ? attr[n] : null),
    hasAttribute: (n) => n in attr,
  });
  const label = el("LABEL", [
    el("SPAN", [text("Hotel")]),
    el("SMALL", [text("mit Frühstück")], { "aria-hidden": "true" }),
    el("SPAN", [text("auch nicht")], { hidden: "" }),
    el("INPUT", []),
  ]);
  assert.equal(s.textOhneSteuer(label).replace(/\s+/g, " ").trim(), "Hotel");
  assert.equal(s.textOhneSteuer(text(" direkt ")), " direkt ");
});
