// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann
// @ts-check

/**
 * Farben und Zeiten des Overlays – die Werte der quiver-Tokens
 * (`mcp-quiver/tokens`, Türkis und Neutral), als CSS-Variablen.
 *
 * Nur hier stehen Farbwerte; das Overlay nennt ausschließlich Variablen
 * (AGENTS.md §2.6). Der Test `thema.test.js` vergleicht sie mit den
 * Token-Dateien, wenn das mcp-quiver-Repo daneben liegt.
 */
(function (global) {
  "use strict";

  const dunkel = {
    "--qv-akzent": "#2EE6C8", // color.accent.default (tuerkis.400)
    "--qv-akzent-weich": "rgba(46, 230, 200, 0.35)",
    "--qv-akzent-hell": "#7CF0DC", // tuerkis.300
    "--qv-akzent-tief": "#0B8478", // tuerkis.600
    "--qv-rand": "#FFFFFF", // Rand des Zeigers – reines Weiß wie der Systemzeiger
    "--qv-zeiger": "#05070A", // neutral.1000 – Körper des Zeigers
    "--qv-flaeche": "#0E1319", // color.bg.panel (neutral.900)
    "--qv-text": "#E9E5DC", // color.text.default (neutral.100)
    "--qv-text-leise": "#98A3AF", // neutral.300
    "--qv-linie": "#2E3A46", // neutral.600
    "--qv-auf-akzent": "#05070A", // color.text.on-accent (neutral.1000)
  };

  const hell = {
    "--qv-akzent": "#0A6E63", // color.accent.default (tuerkis.700)
    "--qv-akzent-weich": "rgba(10, 110, 99, 0.28)",
    "--qv-akzent-hell": "#16B7A5", // tuerkis.500
    "--qv-akzent-tief": "#062B27", // tuerkis.900
    "--qv-rand": "#FFFFFF", // Rand des Zeigers – reines Weiß wie der Systemzeiger
    "--qv-zeiger": "#05070A", // neutral.1000 – Körper des Zeigers
    "--qv-flaeche": "#FFFDF8", // color.bg.panel (neutral.0)
    "--qv-text": "#0E1319", // color.text.default (neutral.900)
    "--qv-text-leise": "#3E4C5A", // neutral.500
    "--qv-linie": "#C9C3B7", // neutral.200
    "--qv-auf-akzent": "#FFFDF8", // color.text.on-accent (neutral.0)
  };

  const zeiten = {
    "--qv-schnell": "120ms", // duration.fast
    "--qv-normal": "200ms", // duration.normal
  };

  /** @param {Record<string,string>} werte */
  function block(werte) {
    return Object.entries(werte).map(([k, v]) => `${k}: ${v};`).join(" ");
  }

  /**
   * CSS für `:host` (Overlay) oder `:root` (Popup) – hell oder dunkel nach
   * dem System. @param {string} [wurzel]
   */
  function css(wurzel = ":host") {
    return `${wurzel} { ${block(dunkel)} ${block(zeiten)} }
@media (prefers-color-scheme: light) { ${wurzel} { ${block(hell)} } }`;
  }

  global.quiver = global.quiver || {};
  global.quiver.thema = { dunkel, hell, zeiten, css };
})(globalThis);
