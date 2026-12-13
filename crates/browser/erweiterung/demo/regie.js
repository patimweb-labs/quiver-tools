// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann
// @ts-check

/**
 * Spielt einen Agenten nach, damit man das Overlay ohne Erweiterung und ohne
 * MCP ansehen kann. In der Erweiterung macht der Service Worker dasselbe –
 * nur kommt der Klick dort über CDP (`Input.dispatchMouseEvent`), hier über
 * `element.click()`.
 *
 * `?schleife=0` spielt nur einmal.
 */
(async function () {
  "use strict";
  const q = /** @type {any} */ (globalThis).quiver;
  const { overlay, seitenleser } = q;
  const schlafen = (/** @type {number} */ ms) => new Promise((r) => setTimeout(r, ms));
  let angehalten = false;
  overlay.beimStopp(() => { angehalten = true; });

  /** Die Marke des Elements mit dieser ID (aus dem gelesenen Baum). */
  function markeVon(/** @type {string} */ id) {
    const el = /** @type {Element} */ (document.getElementById(id));
    const m = /** @type {any} */ (globalThis).__quiverMarken;
    for (const [marke, ref] of m.vor) if (ref.deref() === el) return marke;
    throw new Error(`keine Marke für #${id}`);
  }

  /** Hinfahren, markieren, klicken – in dieser Reihenfolge. */
  async function klick(/** @type {string} */ id, /** @type {string} */ text) {
    if (angehalten) throw new Error("angehalten");
    overlay.status(text);
    const r = seitenleser.ziel(markeVon(id));
    overlay.markieren(r);
    const p = q.bewegung.mitte(r);
    await overlay.fahren(p.x, p.y);
    overlay.klicken(p.x, p.y);
    await schlafen(90);
    const el = /** @type {HTMLElement} */ (document.getElementById(id));
    el.focus();
    el.click();
    await schlafen(260);
    overlay.markieren(null);
  }

  async function tippen(/** @type {string} */ id, /** @type {string} */ text) {
    await klick(id, `tippt in „${id}“`);
    const el = /** @type {HTMLInputElement} */ (document.getElementById(id));
    overlay.status(`tippt „${text}“`);
    for (const zeichen of text) {
      if (angehalten) throw new Error("angehalten");
      el.value += zeichen;
      await schlafen(35);
    }
  }

  async function durchlauf() {
    angehalten = false;
    /** @type {HTMLFormElement} */ (document.getElementById("anfrage")).reset();
    document.querySelector(".ergebnis")?.classList.remove("da");
    overlay.einschalten();
    overlay.status("liest die Seite");
    const gelesen = seitenleser.lesen({ filter: "alle" });
    /** @type {HTMLElement} */ (document.getElementById("baum")).textContent = gelesen.text;
    await schlafen(700);
    await tippen("name", "Kim Berger");
    await tippen("mail", "kim@beispiel.de");
    await klick("ziel", "wählt das Reiseziel");
    /** @type {HTMLSelectElement} */ (document.getElementById("ziel")).value = "Triest";
    await tippen("wunsch", "Mai, eine Woche");
    await klick("agb", "setzt den Haken");
    await klick("senden", "klickt „Anfrage senden“");
    overlay.status("fertig");
    await schlafen(1200);
  }

  const einmal = new URLSearchParams(location.search).get("schleife") === "0";
  do {
    try {
      await durchlauf();
    } catch {
      // Stopp: stehen lassen, bis der Mensch neu lädt.
      return;
    }
  } while (!einmal);
  overlay.ausschalten();
})();
