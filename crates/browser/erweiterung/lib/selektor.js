// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann
// @ts-check

/**
 * Stabile Selektoren für ein Element – das, was in einem Playwright- oder
 * Selenium-Skript stehen soll (Aufgabe 40, Paket B4).
 *
 * Die Marken `r7` des Seitenlesers gelten nur in einer Sitzung. Für ein
 * Skript braucht es etwas, das morgen noch trifft. Die Kandidaten kommen in
 * dieser Reihenfolge, jeder mit `eindeutig`:
 *
 *   1. `testid`      – data-testid / data-test / data-qa / data-cy
 *   2. `rolle`       – Rolle und Name (getByRole)
 *   3. `label`       – Beschriftung eines Feldes
 *   4. `platzhalter` – placeholder
 *   5. `text`        – kurzer sichtbarer Text eines Nicht-Feldes
 *   6. `css`         – #id (nur wenn nicht erzeugt), [name=…], zuletzt ein Pfad
 *
 * Erzeugte IDs (UI5 `__xmlview3--button12`, Ember `ember123`, React `:r1:`,
 * lange Ziffern- oder Hex-Folgen) werden nie benutzt: sie ändern sich beim
 * nächsten Laden.
 *
 * Braucht `lib/seitenleser.js`. API: `globalThis.quiver.selektor`.
 */
(function (global) {
  "use strict";

  const TESTID = ["data-testid", "data-test-id", "data-test", "data-qa", "data-cy"];
  const MAX_TEXT = 60;

  /**
   * Sieht eine ID erzeugt aus? Rein, ohne DOM.
   * @param {string} id
   */
  function erzeugt(id) {
    if (!id) return true;
    return (
      /^__/.test(id) || // UI5, ExtJS
      /--/.test(id) || // UI5 view--control
      /^ember\d+$/i.test(id) ||
      /^:r[0-9a-z]*:$/.test(id) || // React useId
      /^(mui|rc|radix|headlessui)-/i.test(id) ||
      /\d{3,}/.test(id) || // lange Ziffernfolgen
      /[0-9a-f]{8,}/i.test(id) || // Hashes
      /^[a-z]{1,3}\d+$/i.test(id) // gen12, id3
    );
  }

  /**
   * Ein CSS-Attributwert in Anführungszeichen.
   * @param {string} wert
   */
  function cssWert(wert) {
    return `"${wert.replace(/\\/g, "\\\\").replace(/"/g, '\\"')}"`;
  }

  /** @param {Element} el */
  function seitenleser() {
    return /** @type {any} */ (global).quiver.seitenleser;
  }

  /**
   * Alle Elemente des Dokuments, die zu einem Kandidaten passen.
   * @param {Document} doc
   * @param {any} k
   * @returns {Element[]}
   */
  function treffer(doc, k) {
    const sl = seitenleser();
    switch (k.art) {
      case "testid":
        return Array.from(doc.querySelectorAll(`[${k.attribut}=${cssWert(k.wert)}]`));
      case "css":
        try {
          return Array.from(doc.querySelectorAll(k.wert));
        } catch {
          return [];
        }
      case "rolle":
        return alle(doc).filter((el) => {
          const r = sl.rolle(el.tagName, (/** @type {string} */ n) => el.getAttribute(n));
          return r === k.rolle && gleich(sl.name(el, r), k.name);
        });
      case "label":
        return alle(doc).filter((el) => {
          if (!["INPUT", "SELECT", "TEXTAREA"].includes(el.tagName)) return false;
          const r = sl.rolle(el.tagName, (/** @type {string} */ n) => el.getAttribute(n));
          return gleich(sl.name(el, r), k.wert);
        });
      case "platzhalter":
        return Array.from(doc.querySelectorAll(`[placeholder=${cssWert(k.wert)}]`));
      case "text":
        return alle(doc).filter(
          (el) => gleich(sl.textOhneSteuer(el), k.wert) &&
            !Array.from(el.children).some((kind) => gleich(sl.textOhneSteuer(kind), k.wert)),
        );
      default:
        return [];
    }
  }

  /** @param {Document} doc */
  function alle(doc) {
    return Array.from(doc.body ? doc.body.querySelectorAll("*") : []).filter(
      (el) => !el.closest("[data-quiver-overlay]"),
    );
  }

  /** @param {string} a @param {string} b */
  function gleich(a, b) {
    const n = (/** @type {string} */ s) => (s || "").replace(/\s+/g, " ").trim();
    return n(a) === n(b) && n(a) !== "";
  }

  /**
   * Ein CSS-Pfad vom nächsten Vorfahren mit stabiler ID (oder body) her.
   * @param {Element} el
   */
  function cssPfad(el) {
    const teile = [];
    let knoten = /** @type {Element | null} */ (el);
    while (knoten && knoten.tagName !== "BODY" && teile.length < 6) {
      if (knoten.id && !erzeugt(knoten.id)) {
        teile.unshift(`#${CSS.escape(knoten.id)}`);
        break;
      }
      let teil = knoten.tagName.toLowerCase();
      const eltern = knoten.parentElement;
      if (eltern) {
        const gleiche = Array.from(eltern.children).filter((k) => k.tagName === knoten?.tagName);
        if (gleiche.length > 1) teil += `:nth-of-type(${gleiche.indexOf(knoten) + 1})`;
      }
      teile.unshift(teil);
      knoten = knoten.parentElement;
    }
    return teile.join(" > ");
  }

  /**
   * Die Kandidaten für ein Element, beste zuerst.
   * @param {Element} el
   */
  function kandidaten(el) {
    const sl = seitenleser();
    const doc = el.ownerDocument;
    const attr = (/** @type {string} */ n) => el.getAttribute(n);
    const r = sl.rolle(el.tagName, attr);
    const name = sl.name(el, r);
    const feld = ["INPUT", "SELECT", "TEXTAREA"].includes(el.tagName);
    /** @type {any[]} */
    const liste = [];

    for (const a of TESTID) {
      const wert = attr(a);
      if (wert) {
        liste.push({ art: "testid", attribut: a, wert });
        break;
      }
    }
    if (name && r !== "generic") liste.push({ art: "rolle", rolle: r, name });
    if (feld && name) liste.push({ art: "label", wert: name });
    const platzhalter = attr("placeholder");
    if (platzhalter) liste.push({ art: "platzhalter", wert: platzhalter });
    if (!feld) {
      const text = sl.textOhneSteuer(el).replace(/\s+/g, " ").trim();
      if (text && text.length <= MAX_TEXT) liste.push({ art: "text", wert: text });
    }
    if (el.id && !erzeugt(el.id)) liste.push({ art: "css", wert: `#${CSS.escape(el.id)}` });
    const n = attr("name");
    if (n && feld) liste.push({ art: "css", wert: `${el.tagName.toLowerCase()}[name=${cssWert(n)}]` });
    liste.push({ art: "css", wert: cssPfad(el) });

    for (const k of liste) {
      const t = treffer(doc, k);
      k.eindeutig = t.length === 1 && t[0] === el;
    }
    return liste;
  }

  /**
   * Ein Element über seine Kandidaten wiederfinden (Abspielen). Nimmt den
   * ersten Kandidaten mit genau einem Treffer.
   * @param {any[]} liste
   * @param {Document} [doc]
   * @returns {Element | null}
   */
  function finden(liste, doc = document) {
    for (const k of liste) {
      const t = treffer(doc, k);
      if (t.length === 1) return t[0];
    }
    return null;
  }

  /**
   * Was in einem Schritt über das Ziel steht.
   * @param {Element} el
   */
  function beschreiben(el) {
    const sl = seitenleser();
    const r = sl.rolle(el.tagName, (/** @type {string} */ n) => el.getAttribute(n));
    return {
      rolle: r,
      name: sl.name(el, r),
      geheim: sl.geheim(el.tagName, (/** @type {string} */ n) => el.getAttribute(n), stilVon(el)),
      tag: el.tagName.toLowerCase(),
      typ: (el.getAttribute("type") || "").toLowerCase(),
      selektoren: kandidaten(el),
    };
  }

  /** Was `geheim` vom Stil wissen will. @param {Element} el */
  function stilVon(el) {
    const s = /** @type {any} */ (getComputedStyle(el));
    return { textSecurity: s.webkitTextSecurity, fontFamily: s.fontFamily };
  }

  global.quiver = global.quiver || {};
  global.quiver.selektor = { erzeugt, cssWert, kandidaten, finden, beschreiben, stilVon };
})(globalThis);
