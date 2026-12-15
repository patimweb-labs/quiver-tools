// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann
// Der Service Worker gegen ein nachgebautes `chrome`: Wiederverbinden und die
// Frist der Debugger-Probe. Die Uhr stellt der Test.
"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const { laden } = require("./laden");

const ORDNER = path.join(__dirname, "..");
const ruhe = () => new Promise((w) => setImmediate(w));

/** @param {(methode: string) => Promise<any>} [cdp] */
function worker(cdp = async () => ({})) {
  const ports = [];
  const uhren = new Map();
  let nummer = 0;
  const ereignis = () => ({ addListener() {} });
  const chrome = {
    runtime: {
      connectNative() {
        const p = { gesendet: [], postMessage(n) { p.gesendet.push(n); }, disconnect() {},
          onMessage: { addListener(f) { p.empfangen = f; } }, onDisconnect: { addListener(f) { p.trennen = f; } } };
        ports.push(p);
        return p;
      },
      getManifest: () => ({ version: "0" }),
      getPlatformInfo: async () => ({ os: "mac" }),
      onStartup: ereignis(), onInstalled: ereignis(), onMessage: ereignis(),
    },
    alarms: { create() {}, onAlarm: ereignis() },
    debugger: { onDetach: ereignis(), onEvent: ereignis(), sendCommand: (_z, m) => cdp(m), attach: async () => {} },
    tabs: new Proxy({}, { get: () => ereignis() }),
    tabGroups: new Proxy({}, { get: () => ereignis() }),
    webNavigation: new Proxy({}, { get: () => ereignis() }),
    action: { setBadgeText: async () => {} },
  };
  const umgebung = vm.createContext({
    chrome, navigator: { userAgent: "Attrappe" }, console, URL,
    setTimeout(f, ms) { uhren.set(++nummer, { f, ms }); return nummer; },
    clearTimeout(n) { uhren.delete(n); },
  });
  const skript = (datei) => vm.runInContext(fs.readFileSync(path.join(ORDNER, datei), "utf8"), umgebung, { filename: datei });
  umgebung.importScripts = (...dateien) => dateien.forEach(skript);
  skript("hintergrund.js");
  /** Alle laufenden Uhren ablaufen lassen; gibt ihre Zeiten zurück. */
  const ablaufen = () => {
    const faellig = [...uhren.values()];
    uhren.clear();
    faellig.forEach((u) => u.f());
    return faellig.map((u) => u.ms);
  };
  return { ports, ablaufen, umgebung };
}

test("die Wartezeit wächst und bleibt dann stehen", () => {
  const { verbindung } = laden("lib/verbindung.js");
  assert.deepEqual([0, 1, 2, 3, 4, 5, 99].map(verbindung.wartezeit), [500, 1000, 2000, 5000, 10000, 10000, 10000]);
});

test("nach einem Abriss wird gleich neu verbunden, nicht erst beim Wecker", () => {
  const w = worker();
  assert.equal(w.ports.length, 1);
  w.ports[0].trennen();
  assert.deepEqual(w.ablaufen(), [500]);
  assert.equal(w.ports.length, 2);
  w.ports[1].trennen();
  assert.deepEqual(w.ablaufen(), [1000], "Rückoff");
  w.ports[2].empfangen({ art: "willkommen" });
  w.ports[2].trennen();
  assert.deepEqual(w.ablaufen(), [500], "nach Erfolg wieder von vorn");
});

test("die Antwort auf einen alten Befehl geht nicht an den neuen Host", async () => {
  const w = worker();
  const alt = w.ports[0];
  alt.empfangen({ id: 7, befehl: "gibt_es_nicht", args: {} });
  alt.trennen();
  w.ablaufen();
  await ruhe();
  assert.equal(w.ports.length, 2);
  assert.deepEqual(w.ports[1].gesendet.map((n) => n.art), ["hallo"]);
});

test("eine stehende Seite blockiert den Debugger nicht endlos", async () => {
  const w = worker((methode) => (methode === "Page.handleJavaScriptDialog" ? Promise.resolve("durch") : new Promise(() => {})));
  const befehl = vm.runInContext('senden(1, "Page.handleJavaScriptDialog", { accept: true })', w.umgebung);
  await ruhe();
  assert.deepEqual(w.ablaufen(), [5000], "die Probe hat eine Frist");
  assert.equal(await befehl, "durch", "der Dialog lässt sich trotzdem schließen");

  const js = vm.runInContext('senden(1, "Runtime.evaluate", {}, 15000)', w.umgebung);
  await ruhe();
  assert.deepEqual(w.ablaufen(), [15000]);
  await assert.rejects(js, { code: "cdp_zeitueberschreitung" });
});
