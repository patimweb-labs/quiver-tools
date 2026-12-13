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

/* Leuchtrahmen: ein Verlauf fließt ringsum, innen atmet ein Schein –
   „hier hat gerade der Computer übernommen“. */
.rahmen { position: absolute; inset: 0;
  box-shadow: inset 0 0 40px 6px var(--qv-akzent-weich);
  animation: atmen 2.4s ease-in-out infinite; }
@keyframes atmen { 50% { box-shadow: inset 0 0 72px 16px var(--qv-akzent-weich); } }
.kante { position: absolute; inset: 0; padding: 3px;
  background: linear-gradient(90deg, var(--qv-akzent), var(--qv-akzent-hell), var(--qv-akzent-tief),
    var(--qv-akzent), var(--qv-akzent-hell), var(--qv-akzent));
  background-size: 300% 100%;
  -webkit-mask: linear-gradient(#000 0 0) content-box, linear-gradient(#000 0 0);
  -webkit-mask-composite: xor; mask-composite: exclude;
  filter: drop-shadow(0 0 6px var(--qv-akzent));
  animation: fliessen 3.2s linear infinite; }
@keyframes fliessen { to { background-position: 300% 0; } }

/* Schild oben: wer gerade steuert. */
.uebernahme { position: absolute; top: 0; left: 50%; transform: translateX(-50%);
  display: flex; align-items: center; gap: 8px; padding: 5px 14px 6px;
  background: var(--qv-akzent); color: var(--qv-auf-akzent);
  font-weight: 600; font-size: 12px; letter-spacing: .02em; white-space: nowrap;
  box-shadow: 0 0 18px var(--qv-akzent-weich); }
.uebernahme::before { content: ""; width: 7px; height: 7px; background: var(--qv-auf-akzent);
  animation: puls 1.2s ease-in-out infinite; }

/* Zeiger: abgerundeter Pfeil mit hellem Rand und weichem Schatten, dazu
   das Schild. Gesetzt wird nur transform. */
.zeiger { position: absolute; left: 0; top: 0; will-change: transform; transition: opacity var(--qv-normal); }
.zeiger svg { display: block; overflow: visible; transition: transform var(--qv-schnell) ease-out;
  transform-origin: 4px 3px; filter: drop-shadow(.6px 1.2px 1.4px rgba(0,0,0,.35)) drop-shadow(1px 2.5px 4px rgba(0,0,0,.2)); }
.zeiger.drueckt svg { transform: scale(.86); }
/* Wie der Systemzeiger: schwarzer Körper, weißer Rand – auf jeder Seite lesbar. */
.zeiger .rand { fill: var(--qv-rand); stroke: var(--qv-rand); stroke-width: 1.9; stroke-linejoin: round; }
.zeiger .koerper { fill: var(--qv-zeiger); }
/* Schild ohne Fläche: Schrift wie der Pfeil – schwarz mit weißem Rand. */
.schild { position: absolute; left: 20px; top: 22px; white-space: nowrap;
  color: var(--qv-zeiger); font-weight: 700; font-size: 12px; letter-spacing: .02em;
  -webkit-text-stroke: 3px var(--qv-rand); paint-order: stroke fill;
  filter: drop-shadow(.5px 1px 1.2px rgba(0,0,0,.3)); }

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
  .rahmen, .punkt, .kante, .uebernahme::before { animation: none; }
  .ring { animation-duration: 1ms; }
}`;

  /**
   * Eigener Pfeil nach der Bauart des KDE-Systemzeigers (24er Raster): gerade
   * Kanten, breiter Körper, kurzer schräger Stiel mit rundem Ende. Spitze bei
   * 4/3. Der weiße Rand ist ein runder Strich um dieselbe Form.
   */
  const PFEIL_D = "M4 3 L4 18.5 L7.3 16.9 L9.4 19.9 A1.3 1.3 0 0 0 11.75 19 L11.5 15 L15 13.95 Z";
  const PFEIL = `<svg width="26" height="26" viewBox="0 0 24 24" aria-hidden="true">
<path class="rand" d="${PFEIL_D}"/><path class="koerper" d="${PFEIL_D}"/></svg>`;
  /** Wo die Spitze im gezeichneten Pfeil liegt (26 px für 24er Raster). */
  const SPITZE = { x: 4 * 26 / 24, y: 3 * 26 / 24 };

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
  <div class="kante"></div>
  <div class="uebernahme">quiver steuert diesen Tab</div>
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
    t.zeiger.style.transform = `translate(${p.x - SPITZE.x}px, ${p.y - SPITZE.y}px)`;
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

    /**
     * Für einen Screenshot kurz unsichtbar machen: der Agent soll die Seite
     * sehen, nicht unseren Rahmen. @param {boolean} an
     */
    verbergen(an) {
      if (teile) teile.host.style.visibility = an ? "hidden" : "";
    },

    /** Ist die Bühne gerade zu sehen? */
    aktiv() {
      return !!teile && !teile.buehne.hidden;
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
