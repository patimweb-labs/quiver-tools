// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann
// @ts-check

/**
 * Was der Mensch sieht, während ein Agent den Tab steuert: Leuchtrahmen,
 * Zeiger mit Namensschild, Klick-Ring, Markierung des Ziels und eine Leiste
 * mit dem laufenden Schritt und „Stopp“.
 *
 * Alles liegt in einem Shadow DOM an einem eigenen Host-Element
 * (`data-quiver-overlay`), damit die Seite es weder umstylt noch der
 * Seitenleser es mitliest. Nur die Leiste nimmt Klicks an; alles andere hat
 * `pointer-events: none` und stört die Seite nicht.
 *
 * Braucht `lib/thema.js` und `lib/bewegung.js` (vorher geladen).
 * API: `globalThis.quiver.overlay`.
 */
(function (global) {
  "use strict";

  const q = /** @type {any} */ (global).quiver;
  const bewegung = q.bewegung;

  const STIL = `
${q.thema.css()}
:host { all: initial; }
* { box-sizing: border-box; }
.buehne { position: fixed; inset: 0; pointer-events: none; z-index: 2147483647;
  font: 13px/1.3 system-ui, -apple-system, "Segoe UI", sans-serif; }
.buehne[hidden] { display: none; }

/* Leuchtrahmen: atmet langsam, solange gearbeitet wird. */
.rahmen { position: absolute; inset: 0;
  box-shadow: inset 0 0 0 2px var(--qv-akzent), inset 0 0 32px 4px var(--qv-akzent-weich);
  animation: atmen 2.4s ease-in-out infinite; }
@keyframes atmen { 50% { box-shadow: inset 0 0 0 2px var(--qv-akzent), inset 0 0 52px 10px var(--qv-akzent-weich); } }

/* Zeiger: Pfeil + Schild. Gesetzt wird nur transform. */
.zeiger { position: absolute; left: 0; top: 0; will-change: transform;
  transition: opacity var(--qv-normal); filter: drop-shadow(0 2px 6px rgba(0,0,0,.35)); }
.zeiger svg { display: block; transition: transform var(--qv-schnell) ease-out; transform-origin: 3px 3px; }
.zeiger.drueckt svg { transform: scale(.86); }
.zeiger .pfeil { fill: var(--qv-akzent); stroke: var(--qv-flaeche); stroke-width: 1.5; stroke-linejoin: round; }
.schild { position: absolute; left: 20px; top: 20px; padding: 2px 7px; white-space: nowrap;
  background: var(--qv-akzent); color: var(--qv-auf-akzent); font-weight: 600; font-size: 11px;
  letter-spacing: .02em; }

/* Klick-Ring: wächst aus dem Klickpunkt und verblasst. */
.ring { position: absolute; width: 36px; height: 36px; margin: -18px 0 0 -18px;
  border: 2px solid var(--qv-akzent); border-radius: 50%;
  animation: ring 520ms cubic-bezier(.2,.7,.3,1) forwards; }
@keyframes ring { from { transform: scale(.35); opacity: .95; } to { transform: scale(1.9); opacity: 0; } }

/* Markierung des Ziels. */
.markierung { position: absolute; outline: 2px solid var(--qv-akzent); outline-offset: 2px;
  background: var(--qv-akzent-weich); opacity: 0; transition: opacity var(--qv-normal); }
.markierung.an { opacity: 1; }

/* Leiste unten: Punkt, Schritt, Stopp. */
.leiste { position: absolute; left: 50%; bottom: 18px; transform: translateX(-50%);
  display: flex; align-items: center; gap: 10px; max-width: min(560px, calc(100vw - 32px));
  padding: 7px 7px 7px 12px; pointer-events: auto;
  background: var(--qv-flaeche); color: var(--qv-text); border: 1px solid var(--qv-linie);
  box-shadow: 0 6px 24px rgba(0,0,0,.28); }
.punkt { flex: none; width: 8px; height: 8px; background: var(--qv-akzent); animation: puls 1.2s ease-in-out infinite; }
@keyframes puls { 50% { opacity: .35; } }
.marke { flex: none; font-weight: 700; color: var(--qv-akzent); }
.schritt { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.stopp { flex: none; cursor: pointer; font: inherit; font-weight: 600; padding: 4px 10px;
  color: var(--qv-text); background: transparent; border: 1px solid var(--qv-linie);
  transition: border-color var(--qv-schnell), color var(--qv-schnell); }
.stopp:hover, .stopp:focus-visible { border-color: var(--qv-akzent); color: var(--qv-akzent); outline: none; }
.leiste.angehalten .punkt { animation: none; opacity: .4; }

@media (prefers-reduced-motion: reduce) {
  .rahmen, .punkt { animation: none; }
  .ring { animation-duration: 1ms; }
}`;

  const PFEIL = `<svg width="22" height="24" viewBox="0 0 22 24" aria-hidden="true">
<path class="pfeil" d="M3 2.5 L3 19.5 L7.6 15.4 L10.6 22 L13.7 20.6 L10.8 14.1 L17 13.6 Z"/></svg>`;

  /** @type {null | ReturnType<typeof bauen>} */
  let teile = null;
  /** Wo der Zeiger gerade steht (Viewport-Pixel). */
  let stand = { x: -40, y: -40 };
  /** @type {Array<() => void>} */
  const stoppHoerer = [];

  function bauen() {
    const host = document.createElement("div");
    host.dataset.quiverOverlay = "";
    const wurzel = host.attachShadow({ mode: "closed" });
    wurzel.innerHTML = `<style>${STIL}</style>
<div class="buehne" hidden>
  <div class="rahmen"></div>
  <div class="markierung"></div>
  <div class="zeiger">${PFEIL}<span class="schild">quiver</span></div>
  <div class="leiste" role="status" aria-live="polite">
    <span class="punkt"></span><span class="marke">quiver</span>
    <span class="schritt"></span>
    <button class="stopp" type="button">Stopp</button>
  </div>
</div>`;
    document.documentElement.appendChild(host);
    const $ = (/** @type {string} */ s) => /** @type {HTMLElement} */ (wurzel.querySelector(s));
    const t = {
      host, wurzel,
      buehne: $(".buehne"), zeiger: $(".zeiger"), markierung: $(".markierung"),
      leiste: $(".leiste"), schritt: $(".schritt"), stopp: $(".stopp"),
    };
    t.stopp.addEventListener("click", () => {
      t.leiste.classList.add("angehalten");
      t.schritt.textContent = "Angehalten";
      for (const hoerer of stoppHoerer) hoerer();
    });
    setzen(t, stand);
    return t;
  }

  function sicher() {
    if (!teile || !teile.host.isConnected) teile = bauen();
    return teile;
  }

  /** @param {ReturnType<typeof bauen>} t @param {{x:number,y:number}} p */
  function setzen(t, p) {
    // Die Pfeilspitze liegt bei (3, 2.5) im SVG.
    t.zeiger.style.transform = `translate(${p.x - 3}px, ${p.y - 2.5}px)`;
  }

  function wenigBewegung() {
    return global.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false;
  }

  const overlay = {
    /** Rahmen, Zeiger und Leiste zeigen. */
    einschalten() {
      const t = sicher();
      t.buehne.hidden = false;
      t.leiste.classList.remove("angehalten");
    },

    /** Alles ausblenden (der Agent ist fertig). */
    ausschalten() {
      if (teile) teile.buehne.hidden = true;
    },

    /** Den laufenden Schritt in die Leiste schreiben. @param {string} text */
    status(text) {
      sicher().schritt.textContent = text;
    },

    /**
     * Den Zeiger zum Punkt fahren. Erfüllt sich, wenn er angekommen ist – erst
     * dann darf der echte Klick folgen.
     * @param {number} x @param {number} y
     * @returns {Promise<void>}
     */
    fahren(x, y) {
      const t = sicher();
      const von = { ...stand };
      const nach = { x, y };
      const dauer = wenigBewegung() ? 0 : bewegung.dauer(von, nach);
      if (dauer === 0) {
        stand = nach;
        setzen(t, stand);
        return Promise.resolve();
      }
      return new Promise((fertig) => {
        const start = performance.now();
        const bild = (/** @type {number} */ jetzt) => {
          const anteil = Math.min(1, (jetzt - start) / dauer);
          stand = bewegung.punkt(von, nach, bewegung.weich(anteil));
          setzen(t, stand);
          if (anteil < 1) requestAnimationFrame(bild);
          else fertig();
        };
        requestAnimationFrame(bild);
      });
    },

    /**
     * Klick zeigen: Zeiger drückt, Ring wächst aus dem Punkt.
     * @param {number} x @param {number} y
     */
    klicken(x, y) {
      const t = sicher();
      t.zeiger.classList.add("drueckt");
      setTimeout(() => t.zeiger.classList.remove("drueckt"), 140);
      const ring = document.createElement("div");
      ring.className = "ring";
      ring.style.left = `${x}px`;
      ring.style.top = `${y}px`;
      t.buehne.appendChild(ring);
      ring.addEventListener("animationend", () => ring.remove());
    },

    /**
     * Ein Rechteck hervorheben (oder mit `null` die Markierung nehmen).
     * @param {{left:number,top:number,width:number,height:number}|null} r
     */
    markieren(r) {
      const t = sicher();
      if (!r) {
        t.markierung.classList.remove("an");
        return;
      }
      Object.assign(t.markierung.style, {
        left: `${r.left}px`, top: `${r.top}px`, width: `${r.width}px`, height: `${r.height}px`,
      });
      t.markierung.classList.add("an");
    },

    /** Wird gerufen, wenn der Mensch „Stopp“ drückt. @param {() => void} hoerer */
    beimStopp(hoerer) {
      stoppHoerer.push(hoerer);
    },

    /** Wo der Zeiger steht (für Tests und die Vorführung). */
    stand() {
      return { ...stand };
    },
  };

  q.overlay = overlay;
})(globalThis);
