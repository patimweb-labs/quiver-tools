// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann
// @ts-check

/** Wiederverbinden mit dem Native Host – reine Funktionen. */
(() => {
  const STUFEN_MS = [500, 1000, 2000, 5000, 10000];

  /**
   * Wartezeit vor dem nächsten Versuch; ab der letzten Stufe gleichbleibend.
   * @param {number} versuch gescheiterte Versuche in Folge, ab 0
   */
  function wartezeit(versuch) {
    return STUFEN_MS[Math.min(Math.max(0, versuch), STUFEN_MS.length - 1)];
  }

  const g = /** @type {any} */ (globalThis);
  g.quiver = g.quiver || {};
  g.quiver.verbindung = { wartezeit };
})();
