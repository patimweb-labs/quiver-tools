// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann
// @ts-check

/**
 * Reine Hilfen für echte Eingaben über CDP: Tastenkürzel in CDP-Ereignisse
 * übersetzen und Screenshot-Koordinaten in Seitenpixel umrechnen. Ohne DOM
 * und ohne Chrome-API, darum unter Node getestet.
 *
 * API: `globalThis.quiver.eingabe`.
 */
(function (global) {
  "use strict";

  /** Längste Kante eines Screenshots (Pixel). */
  const MAX_KANTE = 1568;

  /** Modifier-Bits von CDP. */
  const BIT = { Alt: 1, Control: 2, Meta: 4, Shift: 8 };

  /** Benannte Tasten: key, code, keyCode. */
  /** @type {Record<string, [string, string, number]>} */
  const BENANNT = {
    enter: ["Enter", "Enter", 13],
    tab: ["Tab", "Tab", 9],
    escape: ["Escape", "Escape", 27],
    esc: ["Escape", "Escape", 27],
    backspace: ["Backspace", "Backspace", 8],
    delete: ["Delete", "Delete", 46],
    entf: ["Delete", "Delete", 46],
    space: [" ", "Space", 32],
    leer: [" ", "Space", 32],
    arrowup: ["ArrowUp", "ArrowUp", 38],
    up: ["ArrowUp", "ArrowUp", 38],
    arrowdown: ["ArrowDown", "ArrowDown", 40],
    down: ["ArrowDown", "ArrowDown", 40],
    arrowleft: ["ArrowLeft", "ArrowLeft", 37],
    left: ["ArrowLeft", "ArrowLeft", 37],
    arrowright: ["ArrowRight", "ArrowRight", 39],
    right: ["ArrowRight", "ArrowRight", 39],
    home: ["Home", "Home", 36],
    pos1: ["Home", "Home", 36],
    end: ["End", "End", 35],
    ende: ["End", "End", 35],
    pageup: ["PageUp", "PageUp", 33],
    pagedown: ["PageDown", "PageDown", 34],
    insert: ["Insert", "Insert", 45],
  };
  for (let i = 1; i <= 12; i++) BENANNT[`f${i}`] = [`F${i}`, `F${i}`, 111 + i];

  /** Namen der Modifier. Mod = Cmd auf dem Mac, sonst Strg. */
  /** @type {Record<string, keyof typeof BIT | "Mod">} */
  const MODIFIER = {
    mod: "Mod",
    ctrl: "Control",
    control: "Control",
    strg: "Control",
    cmd: "Meta",
    meta: "Meta",
    command: "Meta",
    alt: "Alt",
    option: "Alt",
    shift: "Shift",
    umschalt: "Shift",
  };

  /**
   * Ein Kürzel wie `Mod+Shift+a` oder `Enter` in CDP-Ereignisse übersetzen.
   * @param {string} kuerzel
   * @param {boolean} mac  Mod → Meta (sonst Control)
   * @returns {{modifiers:number, key:string, code:string, keyCode:number, text:string}}
   */
  function taste(kuerzel, mac) {
    const teile = kuerzel.split("+").map((t) => t.trim()).filter(Boolean);
    if (kuerzel.endsWith("++")) teile.push("+");
    if (!teile.length) throw new Error("Leeres Tastenkürzel.");
    let modifiers = 0;
    for (const teil of teile.slice(0, -1)) {
      const m = MODIFIER[teil.toLowerCase()];
      if (!m) throw new Error(`Unbekannter Modifier „${teil}“.`);
      const echt = m === "Mod" ? (mac ? "Meta" : "Control") : m;
      modifiers |= BIT[echt];
    }
    const letzte = teile[teile.length - 1];
    const benannt = BENANNT[letzte.toLowerCase()];
    if (benannt) {
      const [key, code, keyCode] = benannt;
      return { modifiers, key, code, keyCode, text: key === "Enter" ? "\r" : key === " " ? " " : "" };
    }
    if ([...letzte].length !== 1) throw new Error(`Unbekannte Taste „${letzte}“.`);
    const zeichen = letzte;
    const gross = zeichen.toUpperCase();
    const buchstabe = /^[a-z]$/i.test(zeichen);
    const ziffer = /^[0-9]$/.test(zeichen);
    const code = buchstabe ? `Key${gross}` : ziffer ? `Digit${zeichen}` : "";
    const keyCode = buchstabe || ziffer ? gross.charCodeAt(0) : 0;
    // Mit Strg/Cmd/Alt entsteht kein Text, sonst tippt „Strg+a“ ein a.
    const text = modifiers & (BIT.Control | BIT.Meta | BIT.Alt) ? "" : (modifiers & BIT.Shift ? gross : zeichen);
    return { modifiers, key: modifiers & BIT.Shift ? gross : zeichen, code, keyCode, text };
  }

  /**
   * Wie stark ein Screenshot verkleinert wird.
   * @param {{breite:number, hoehe:number, dpr:number}} ansicht  Viewport in CSS-Pixeln
   * @returns {{skala:number, breite:number, hoehe:number, faktor:number}}
   *   `skala` für CDP `clip.scale`, Bildgröße, `faktor` = Bildpixel je CSS-Pixel
   */
  function massstab(ansicht, max = MAX_KANTE) {
    const dpr = ansicht.dpr || 1;
    const kante = Math.max(ansicht.breite, ansicht.hoehe) * dpr;
    const skala = kante > max ? max / kante : 1;
    const faktor = skala * dpr;
    return {
      skala,
      breite: Math.round(ansicht.breite * faktor),
      hoehe: Math.round(ansicht.hoehe * faktor),
      faktor,
    };
  }

  /**
   * Ein Punkt aus dem letzten Screenshot in CSS-Pixel des Viewports – die
   * **einzige** Stelle dieser Umrechnung.
   * @param {number} x @param {number} y
   * @param {{faktor:number, breite:number, hoehe:number}} mass
   * @returns {{x:number, y:number}}
   */
  function inSeite(x, y, mass) {
    if (!(x >= 0 && y >= 0 && x <= mass.breite && y <= mass.hoehe)) {
      const f = /** @type {any} */ (new Error(
        `Punkt (${x}, ${y}) liegt außerhalb des Screenshots (${mass.breite}×${mass.hoehe}).`,
      ));
      f.code = "koordinate_ausserhalb";
      throw f;
    }
    return { x: x / mass.faktor, y: y / mass.faktor };
  }

  /**
   * Text, der in der Leiste steht. Geheimes erscheint nie.
   * @param {string} art @param {{name?:string, geheim?:boolean, text?:string}} d
   */
  function statusText(art, d = {}) {
    const ziel = d.name ? `„${d.name.length > 40 ? d.name.slice(0, 39) + "…" : d.name}“` : "";
    switch (art) {
      case "klicken": return `klickt ${ziel}`.trim();
      case "tippen": return d.geheim ? `tippt in ${ziel} (verborgen)` : `tippt in ${ziel}`.trim();
      case "auswaehlen": return `wählt in ${ziel}`.trim();
      case "lesen": return "liest die Seite";
      case "screenshot": return "schaut auf die Seite";
      case "oeffnen": return `öffnet ${d.text || ""}`.trim();
      case "scrollen": return "scrollt";
      case "taste": return `drückt ${d.text || ""}`.trim();
      case "warten": return "wartet";
      case "pruefen": return "prüft";
      default: return art;
    }
  }

  global.quiver = global.quiver || {};
  global.quiver.eingabe = { taste, massstab, inSeite, statusText, MAX_KANTE };
})(globalThis);
