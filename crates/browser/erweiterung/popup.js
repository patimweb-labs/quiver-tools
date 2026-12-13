// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann
// @ts-check

/** Das Popup zeigt nur, was der Service Worker weiß (render(model)). */
(function () {
  "use strict";
  const thema = /** @type {any} */ (globalThis).quiver.thema;
  const stil = document.createElement("style");
  stil.textContent = thema.css(":root");
  document.head.appendChild(stil);

  const $ = (/** @type {string} */ id) => /** @type {HTMLElement} */ (document.getElementById(id));

  /** @type {Record<string, string>} */
  const TEXT = {
    verbunden: "Mit quiver verbunden.",
    verbinde: "Verbinde mit quiver …",
    getrennt: "Nicht verbunden.",
    host_fehlt: "quiver-browser ist nicht eingerichtet – im quiver-Fenster unter Tools → Browser „Einrichten“.",
  };

  /** @param {{verbindung:{stand:string,text:string}, angehalten:boolean}} m */
  function zeigen(m) {
    const stand = m.angehalten ? "angehalten" : m.verbindung.stand;
    $("punkt").dataset.stand = stand;
    $("stand").textContent = m.angehalten
      ? "Angehalten – der Agent darf nichts mehr tun."
      : TEXT[m.verbindung.stand] || m.verbindung.stand;
    $("hinweis").textContent = m.verbindung.stand === "verbunden" ? "" : m.verbindung.text;
    $("freigeben").hidden = !m.angehalten;
  }

  /** @param {string} was */
  async function fragen(was) {
    zeigen(await chrome.runtime.sendMessage({ popup: was }));
  }

  $("freigeben").addEventListener("click", () => {
    chrome.action.setBadgeText({ text: "" });
    fragen("freigeben");
  });
  $("neu").addEventListener("click", () => fragen("neu_verbinden"));
  fragen("stand");
})();
