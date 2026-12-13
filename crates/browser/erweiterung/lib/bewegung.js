// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann
// @ts-check

/**
 * Wie der Zeiger fährt: Dauer, Bahn und Weichheit – reine Funktionen.
 *
 * Der Zeiger fährt **ursächlich**: Der echte Klick (CDP) kommt erst, wenn die
 * Fahrt angekommen ist. Deshalb ist die Dauer kurz genug, dass ein Agent nicht
 * bummelt, und lang genug, dass ein Mensch folgen kann.
 *
 * Klassisches Skript (kein ES-Modul): Content-Scripts können nichts
 * importieren. Alles hängt an `globalThis.quiver.bewegung`.
 */
(function (global) {
  "use strict";

  /** Kürzeste und längste Fahrt in Millisekunden. */
  const DAUER_MIN = 160;
  const DAUER_MAX = 420;
  /** Ab dieser Strecke (CSS-Pixel) gilt die längste Fahrt. */
  const STRECKE_MAX = 1200;
  /** Wie weit die Bahn seitlich ausholt, als Anteil der Strecke. */
  const BOGEN = 0.12;

  /**
   * Dauer einer Fahrt: wächst mit der Wurzel der Strecke (kurze Wege wirken
   * nicht träge, lange nicht endlos).
   * @param {{x:number,y:number}} von
   * @param {{x:number,y:number}} nach
   * @returns {number}
   */
  function dauer(von, nach) {
    const strecke = Math.hypot(nach.x - von.x, nach.y - von.y);
    if (strecke < 1) return 0;
    const anteil = Math.min(1, Math.sqrt(strecke / STRECKE_MAX));
    return Math.round(DAUER_MIN + (DAUER_MAX - DAUER_MIN) * anteil);
  }

  /**
   * Weich anfahren, weich ankommen (ease-in-out, kubisch). `t` ∈ [0, 1].
   * @param {number} t
   * @returns {number}
   */
  function weich(t) {
    const x = Math.min(1, Math.max(0, t));
    return x < 0.5 ? 4 * x * x * x : 1 - Math.pow(-2 * x + 2, 3) / 2;
  }

  /**
   * Der Kontrollpunkt der Bahn: die Mitte, seitlich versetzt – eine Hand
   * fährt nie ganz gerade.
   * @param {{x:number,y:number}} von
   * @param {{x:number,y:number}} nach
   */
  function kontrollpunkt(von, nach) {
    const dx = nach.x - von.x;
    const dy = nach.y - von.y;
    // Senkrecht zur Strecke, immer zur selben Seite (nach „oben“ im Bild).
    const seite = dx >= 0 ? -1 : 1;
    return {
      x: (von.x + nach.x) / 2 + seite * dy * BOGEN,
      y: (von.y + nach.y) / 2 - seite * dx * BOGEN,
    };
  }

  /**
   * Wo der Zeiger zum Zeitpunkt `t` (0…1, schon geglättet) steht: quadratische
   * Bézier-Kurve von `von` über den Kontrollpunkt nach `nach`.
   * @param {{x:number,y:number}} von
   * @param {{x:number,y:number}} nach
   * @param {number} t
   */
  function punkt(von, nach, t) {
    const k = kontrollpunkt(von, nach);
    const u = 1 - t;
    return {
      x: u * u * von.x + 2 * u * t * k.x + t * t * nach.x,
      y: u * u * von.y + 2 * u * t * k.y + t * t * nach.y,
    };
  }

  /**
   * Die Mitte eines Rechtecks – dort wird geklickt.
   * @param {{left:number,top:number,width:number,height:number}} r
   */
  function mitte(r) {
    return { x: r.left + r.width / 2, y: r.top + r.height / 2 };
  }

  global.quiver = global.quiver || {};
  global.quiver.bewegung = { dauer, weich, punkt, kontrollpunkt, mitte, DAUER_MIN, DAUER_MAX };
})(globalThis);
