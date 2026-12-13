// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann
// @ts-check

/**
 * Der Seitenleser: ein Spaziergang durch das DOM, eine Zeile je Element,
 * Einrückung = Tiefe, bedienbare Elemente mit stabiler Marke `r<N>`.
 *
 *     button "Anmelden" [r3]
 *     textbox "E-Mail" [r4] type=email placeholder="name@firma.de"
 *
 * Die Marken bleiben je Element gleich (WeakMap Element → Marke), über mehrere
 * Lesevorgänge hinweg. Die Seite wird nicht festgehalten (WeakRef); eine
 * Marke, deren Element verschwunden ist, meldet `ref_veraltet`.
 *
 * Läuft im Seitenkontext (über `chrome.scripting.executeScript`). Klassisches
 * Skript; alles hängt an `globalThis.quiver.seitenleser`. Die reinen
 * Hilfsfunktionen sind ohne DOM testbar.
 */
(function (global) {
  "use strict";

  const GRENZE_ELEMENTE = 10000;
  const GRENZE_ZEICHEN = 50000;
  const GRENZE_TIEFE = 15;
  const GRENZE_NAME = 100;
  const GRENZE_OPTIONEN = 300;
  const GESPERRT = "[Wert verborgen]";

  /** Elemente, die man bedienen kann (Filter „bedienbar“). */
  const BEDIENBAR =
    "a[href],button,input,select,textarea,details,summary,[onclick],[tabindex]:not([tabindex='-1'])," +
    "[role=button],[role=link],[role=checkbox],[role=radio],[role=tab],[role=menuitem],[role=switch]," +
    "[role=option],[role=combobox],[role=textbox],[contenteditable=''],[contenteditable=true]";

  /** Was nie gelesen wird. */
  const UEBERSPRINGEN = new Set(["SCRIPT", "STYLE", "NOSCRIPT", "TEMPLATE", "META", "LINK", "HEAD"]);

  /** `autocomplete`-Werte, deren Feldinhalt nie in die Antwort gehört. */
  const GEHEIME_AUTOCOMPLETE = new Set([
    "current-password", "new-password", "one-time-code",
    "cc-number", "cc-csc", "cc-exp", "cc-exp-month", "cc-exp-year",
  ]);

  /**
   * Die Rolle eines Elements: `role=` gewinnt, sonst aus Tag und Typ.
   * @param {string} tag  Großbuchstaben, wie `Element.tagName`
   * @param {(name:string)=>string|null} attr
   * @returns {string}
   */
  function rolle(tag, attr) {
    const explizit = attr("role");
    if (explizit) return explizit.split(/\s+/)[0];
    switch (tag) {
      case "A": return attr("href") !== null ? "link" : "generic";
      case "BUTTON": return "button";
      case "INPUT": {
        const typ = (attr("type") || "text").toLowerCase();
        if (typ === "checkbox" || typ === "radio") return typ;
        if (["button", "submit", "reset", "image"].includes(typ)) return "button";
        if (typ === "range") return "slider";
        if (typ === "hidden") return "hidden";
        return "textbox";
      }
      case "TEXTAREA": return "textbox";
      case "SELECT": return "combobox";
      case "OPTION": return "option";
      case "IMG": return "image";
      case "NAV": return "navigation";
      case "MAIN": return "main";
      case "HEADER": return "banner";
      case "FOOTER": return "contentinfo";
      case "ASIDE": return "complementary";
      case "FORM": return "form";
      case "UL": case "OL": return "list";
      case "LI": return "listitem";
      case "TABLE": return "table";
      case "TR": return "row";
      case "TD": return "cell";
      case "TH": return "columnheader";
      case "DIALOG": return "dialog";
      case "SUMMARY": return "button";
      case "LABEL": return "label";
      case "P": return "paragraph";
      case "H1": case "H2": case "H3": case "H4": case "H5": case "H6": return "heading";
      default: return "generic";
    }
  }

  /**
   * Text kürzen und Leerraum zusammenziehen.
   * @param {string|null|undefined} text
   * @param {number} [max]
   */
  function kuerzen(text, max = GRENZE_NAME) {
    const sauber = (text || "").replace(/\s+/g, " ").trim();
    return sauber.length > max ? sauber.slice(0, max - 1) + "…" : sauber;
  }

  /**
   * Muss der Wert dieses Feldes verborgen bleiben?
   * @param {string} tag
   * @param {(name:string)=>string|null} attr
   * @param {{textSecurity?:string, fontFamily?:string}} [stil]
   */
  function geheim(tag, attr, stil = {}) {
    if (tag !== "INPUT" && tag !== "TEXTAREA") return false;
    const typ = (attr("type") || "").toLowerCase();
    if (typ === "password" || typ === "hidden") return true;
    const auto = (attr("autocomplete") || "").toLowerCase().split(/\s+/);
    if (auto.some((teil) => GEHEIME_AUTOCOMPLETE.has(teil))) return true;
    if (stil.textSecurity && stil.textSecurity !== "none") return true;
    if (stil.fontFamily && /text-security/i.test(stil.fontFamily)) return true;
    return false;
  }

  /**
   * Eine Zeile der Ausgabe.
   * @param {{tiefe:number, rolle:string, name:string, marke?:string, extras?:Record<string,string>}} z
   */
  function zeile(z) {
    const teile = ["  ".repeat(z.tiefe) + z.rolle];
    if (z.name) teile.push(JSON.stringify(z.name));
    if (z.marke) teile.push(`[${z.marke}]`);
    for (const [schluessel, wert] of Object.entries(z.extras || {})) {
      if (wert !== "" && wert !== null && wert !== undefined) {
        teile.push(`${schluessel}=${JSON.stringify(kuerzen(wert, 200))}`);
      }
    }
    return teile.join(" ");
  }

  /**
   * Zeilen zu Text, an der letzten Zeilengrenze vor `max` abgeschnitten – mit
   * Hinweis statt stummem Ende.
   * @param {string[]} zeilen
   * @param {number} [max]
   */
  function zusammenfuegen(zeilen, max = GRENZE_ZEICHEN) {
    const voll = zeilen.join("\n");
    if (voll.length <= max) return voll;
    const schnitt = voll.lastIndexOf("\n", max);
    const teil = voll.slice(0, schnitt > 0 ? schnitt : max);
    return `${teil}\n… gekürzt: ${voll.length} Zeichen insgesamt, ${max} gezeigt. ` +
      "Mit `ref` einen Teilbaum lesen oder `filter: bedienbar` nehmen.";
  }

  // --------------------------------------------------------------- DOM-Teil

  /** Die Marken leben am Fenster, damit sie Lesevorgänge überdauern. */
  function marken() {
    const g = /** @type {any} */ (global);
    if (!g.__quiverMarken) {
      g.__quiverMarken = { zaehler: 0, vor: new Map(), rueck: new WeakMap() };
    }
    return g.__quiverMarken;
  }

  /** @param {Element} el */
  function markeFuer(el) {
    const m = marken();
    const alt = m.rueck.get(el);
    if (alt && m.vor.get(alt)?.deref() === el) return alt;
    const neu = `r${++m.zaehler}`;
    m.vor.set(neu, new WeakRef(el));
    m.rueck.set(el, neu);
    return neu;
  }

  /** Tote Einträge wegräumen. */
  function aufraeumen() {
    const m = marken();
    for (const [marke, ref] of m.vor) {
      const el = ref.deref();
      if (!el || !el.isConnected) m.vor.delete(marke);
    }
  }

  /**
   * Das Element zu einer Marke – oder ein Fehler mit festem Code.
   * @param {string} marke
   * @returns {Element}
   */
  function element(marke) {
    const el = marken().vor.get(marke)?.deref();
    if (!el || !el.isConnected) {
      const fehler = new Error(`${marke} gibt es nicht mehr – Seite neu lesen`);
      /** @type {any} */ (fehler).code = "ref_veraltet";
      throw fehler;
    }
    return el;
  }

  /** @param {Element} el */
  function sichtbar(el) {
    const r = el.getBoundingClientRect();
    if (r.width === 0 && r.height === 0) return false;
    const s = getComputedStyle(el);
    return s.visibility !== "hidden" && s.display !== "none" && s.opacity !== "0";
  }

  /** Rollen, die nur einen ausdrücklichen Namen tragen (sonst wäre es der ganze Inhalt). */
  const NUR_AUSDRUECKLICH = new Set([
    "main", "navigation", "banner", "contentinfo", "complementary", "form", "list",
    "table", "row", "dialog", "region", "group", "generic",
  ]);
  /** Bedienelemente, deren Text nicht zum Namen eines Labels gehört. */
  const STEUER = new Set(["INPUT", "SELECT", "TEXTAREA", "BUTTON"]);

  /**
   * Text eines Elements ohne den Text darin liegender Bedienelemente und ohne
   * Verborgenes. `aria-hidden="true"` zählt nicht zum Namen – so wie im
   * accname-Algorithmus, der verborgene Teilbäume überspringt.
   * @param {Node} knoten
   */
  function textOhneSteuer(knoten) {
    if (knoten.nodeType === 3) return knoten.textContent || "";
    if (knoten.nodeType !== 1) return "";
    const el = /** @type {Element} */ (knoten);
    if (STEUER.has(el.tagName) || UEBERSPRINGEN.has(el.tagName)) return "";
    if (el.getAttribute("aria-hidden") === "true" || el.hasAttribute("hidden")) return "";
    let text = "";
    for (const kind of Array.from(el.childNodes)) text += " " + textOhneSteuer(kind);
    return text;
  }

  /**
   * Der zugängliche Name (vereinfacht nach accname): aria-label →
   * aria-labelledby → bei Bedienelementen <label for> / umgebendes <label> →
   * title/placeholder/alt → bei Inhaltsrollen der Text.
   * @param {Element} el
   * @param {string} r  die Rolle
   */
  function name(el, r) {
    const attr = (/** @type {string} */ n) => el.getAttribute(n);
    const direkt = attr("aria-label");
    if (direkt) return kuerzen(direkt);
    const verweis = attr("aria-labelledby");
    if (verweis) {
      const text = verweis.split(/\s+/)
        .map((id) => el.ownerDocument.getElementById(id)?.textContent || "")
        .join(" ");
      if (text.trim()) return kuerzen(text);
    }
    if (NUR_AUSDRUECKLICH.has(r)) return "";
    if (STEUER.has(el.tagName)) {
      if (el.id) {
        const label = el.ownerDocument.querySelector(`label[for="${CSS.escape(el.id)}"]`);
        const text = label && kuerzen(textOhneSteuer(label));
        if (text) return text;
      }
      const umgebend = el.closest("label");
      const text = umgebend && kuerzen(textOhneSteuer(umgebend));
      if (text) return text;
    }
    if (el.tagName === "INPUT" && r === "button") {
      const wert = attr("value") || attr("alt");
      if (wert) return kuerzen(wert);
    }
    for (const n of ["title", "placeholder", "alt"]) {
      const wert = attr(n);
      if (wert) return kuerzen(wert);
    }
    if (el.tagName === "BUTTON" || !STEUER.has(el.tagName)) {
      // Der eigene Inhalt zählt; nur darin liegende Bedienelemente nicht.
      let text = "";
      for (const kind of Array.from(el.childNodes)) text += " " + textOhneSteuer(kind);
      return kuerzen(text);
    }
    return "";
  }

  /**
   * Die Seite lesen.
   * @param {{filter?:"alle"|"bedienbar", tiefe?:number, ref?:string, maxZeichen?:number, nurSichtbar?:boolean}} [optionen]
   */
  function lesen(optionen = {}) {
    aufraeumen();
    const filter = optionen.filter || "alle";
    const tiefeMax = optionen.tiefe ?? GRENZE_TIEFE;
    const wurzel = optionen.ref ? element(optionen.ref) : document.body;
    /** @type {string[]} */
    const zeilen = [];
    let anzahl = 0;
    let abgebrochen = false;

    /** @param {Element} el @param {number} tiefe */
    function besuchen(el, tiefe) {
      if (abgebrochen) return;
      if (++anzahl > GRENZE_ELEMENTE) {
        abgebrochen = true;
        zeilen.push(`… mehr als ${GRENZE_ELEMENTE} Elemente – mit \`ref\` einen Teil lesen`);
        return;
      }
      if (UEBERSPRINGEN.has(el.tagName)) return;
      if (/** @type {HTMLElement} */ (el).dataset?.quiverOverlay !== undefined) return;
      const attr = (/** @type {string} */ n) => el.getAttribute(n);
      const r = rolle(el.tagName, attr);
      if (r === "hidden") return;
      const bedienbar = el.matches(BEDIENBAR);
      const istSichtbar = sichtbar(el);
      if (optionen.nurSichtbar && !istSichtbar) return;

      const zeigen = filter === "alle"
        ? (r !== "generic" || bedienbar || hatEigenenText(el))
        : bedienbar;
      let naechsteTiefe = tiefe;
      if (zeigen) {
        /** @type {Record<string,string>} */
        const extras = {};
        if (r === "link") extras.href = attr("href") || "";
        if (el.tagName === "INPUT") extras.type = attr("type") || "text";
        const eigenName = name(el, r);
        if (attr("placeholder") && eigenName !== kuerzen(attr("placeholder"))) {
          extras.placeholder = attr("placeholder") || "";
        }
        if (el.tagName === "INPUT" || el.tagName === "TEXTAREA") {
          const stil = getComputedStyle(el);
          const verborgen = geheim(el.tagName, attr, {
            textSecurity: stil.getPropertyValue("-webkit-text-security"),
            fontFamily: stil.fontFamily,
          });
          const wert = /** @type {HTMLInputElement} */ (el).value;
          if (wert) extras.wert = verborgen ? GESPERRT : wert;
          const typ = (attr("type") || "").toLowerCase();
          if (typ === "checkbox" || typ === "radio") {
            extras.zustand = /** @type {HTMLInputElement} */ (el).checked ? "an" : "aus";
            delete extras.wert;
          }
        }
        if (/^H[1-6]$/.test(el.tagName)) extras.ebene = el.tagName.slice(1);
        if (attr("disabled") !== null || attr("aria-disabled") === "true") extras.gesperrt = "ja";
        if (!istSichtbar) extras.sichtbar = "nein";
        zeilen.push(zeile({
          tiefe,
          rolle: r,
          name: r === "generic" ? kuerzen(eigenerText(el)) : eigenName,
          marke: bedienbar ? markeFuer(el) : undefined,
          extras,
        }));
        naechsteTiefe = tiefe + 1;
        if (el.tagName === "SELECT") {
          optionenZeilen(/** @type {HTMLSelectElement} */ (el), naechsteTiefe);
          return;
        }
      }
      if (naechsteTiefe > tiefeMax) return;
      for (const kind of Array.from(el.children)) besuchen(kind, naechsteTiefe);
    }

    /** @param {HTMLSelectElement} auswahl @param {number} tiefe */
    function optionenZeilen(auswahl, tiefe) {
      const alle = Array.from(auswahl.options);
      for (const option of alle.slice(0, GRENZE_OPTIONEN)) {
        zeilen.push(zeile({
          tiefe,
          rolle: "option",
          name: kuerzen(option.textContent),
          extras: option.selected ? { gewaehlt: "ja" } : {},
        }));
      }
      if (alle.length > GRENZE_OPTIONEN) {
        zeilen.push(`${"  ".repeat(tiefe)}… ${alle.length - GRENZE_OPTIONEN} weitere Optionen`);
      }
    }

    besuchen(wurzel, 0);
    return {
      text: zusammenfuegen(zeilen, optionen.maxZeichen ?? GRENZE_ZEICHEN),
      ansicht: { breite: innerWidth, hoehe: innerHeight, dpr: devicePixelRatio },
    };
  }

  /** Der Text direkt in diesem Element (ohne Kinder-Elemente). @param {Element} el */
  function eigenerText(el) {
    let text = "";
    for (const knoten of Array.from(el.childNodes)) {
      if (knoten.nodeType === 3) text += knoten.textContent;
    }
    return text;
  }

  /** @param {Element} el */
  function hatEigenenText(el) {
    return eigenerText(el).trim().length > 0;
  }

  /**
   * Wohin ein Klick auf diese Marke geht: die Mitte im Viewport, nachdem das
   * Element in die Sicht gescrollt wurde.
   * @param {string} marke
   */
  function ziel(marke) {
    const el = element(marke);
    el.scrollIntoView({ block: "center", inline: "center", behavior: "instant" });
    const r = el.getBoundingClientRect();
    return { left: r.left, top: r.top, width: r.width, height: r.height };
  }

  global.quiver = global.quiver || {};
  global.quiver.seitenleser = {
    rolle, kuerzen, geheim, zeile, zusammenfuegen, lesen, element, ziel, GESPERRT,
    name, markeFuer, sichtbar, textOhneSteuer,
  };
})(globalThis);
