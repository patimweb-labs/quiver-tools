// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann
// @ts-check

/**
 * Das Inhaltsskript: läuft in jeder Seite und tut dort, was ohne CDP geht –
 * lesen, Ziele bestimmen, Treffer prüfen, auf Ruhe warten, das Overlay führen.
 *
 * Echte Eingaben (Maus, Tasten) kommen **nicht** von hier, sondern über CDP
 * aus dem Service Worker: synthetische Events aus einem Skript erkennen viele
 * Seiten nicht als Bedienung.
 *
 * Nachrichten: `{ quiver: "<befehl>", args }` → Antwort `{ ok }` oder
 * `{ fehler: { code, text } }`.
 */
(function (global) {
  "use strict";

  const q = /** @type {any} */ (global).quiver;
  if (q.inhalt) return; // schon geladen (Nachladen nach Erweiterungs-Update)
  const sl = q.seitenleser;
  const sel = q.selektor;
  const overlay = q.overlay;

  /** Nach so viel Ruhe verschwindet der Rahmen. */
  const NACHLAUF_MS = 6000;
  /** @type {ReturnType<typeof setTimeout> | undefined} */
  let nachlauf;

  /** @param {string} code @param {string} text */
  function fehler(code, text) {
    const f = /** @type {any} */ (new Error(text));
    f.code = code;
    return f;
  }

  /**
   * Das Element unter einem Punkt, auch durch Shadow Roots hindurch
   * (höchstens 20 Ebenen), ohne unser Overlay.
   * @param {number} x @param {number} y
   * @returns {Element | null}
   */
  function anPunkt(x, y) {
    overlay.verbergen(true);
    try {
      /** @type {Document | ShadowRoot} */
      let wurzel = document;
      let el = wurzel.elementFromPoint(x, y);
      for (let i = 0; i < 20 && el && el.shadowRoot; i++) {
        const tiefer = el.shadowRoot.elementFromPoint(x, y);
        if (!tiefer || tiefer === el) break;
        el = tiefer;
      }
      return el;
    } finally {
      overlay.verbergen(false);
    }
  }

  /** @param {Element} el */
  function rechteck(el) {
    const r = el.getBoundingClientRect();
    return { left: r.left, top: r.top, width: r.width, height: r.height };
  }

  /** Der Text der Seite ohne Overlay, auf 50 000 Zeichen gekürzt. */
  function seitentext(max = 50000) {
    const wurzel = document.querySelector("main, article, [role=main]") || document.body;
    const text = (/** @type {HTMLElement} */ (wurzel).innerText || "").replace(/\n{3,}/g, "\n\n").trim();
    return text.length > max ? `${text.slice(0, max)}\n… gekürzt` : text;
  }

  /**
   * Erfüllt sich, wenn `ms` lang nichts mehr im DOM passiert ist, spätestens
   * nach `max` ms.
   * @param {number} ms @param {number} max
   */
  function ruhe(ms = 300, max = 5000) {
    return new Promise((fertig) => {
      const start = performance.now();
      /** @type {ReturnType<typeof setTimeout>} */
      let zeit;
      const beobachter = new MutationObserver(() => {
        clearTimeout(zeit);
        if (performance.now() - start > max) ende();
        else zeit = setTimeout(ende, ms);
      });
      function ende() {
        beobachter.disconnect();
        clearTimeout(zeit);
        clearTimeout(grenze);
        fertig({ ms: Math.round(performance.now() - start) });
      }
      const grenze = setTimeout(ende, max);
      beobachter.observe(document, { subtree: true, childList: true, attributes: true, characterData: true });
      zeit = setTimeout(ende, ms);
    });
  }

  /** Ist der Text irgendwo sichtbar? @param {string} text */
  function textSichtbar(text) {
    const gesucht = text.replace(/\s+/g, " ").trim();
    if (!gesucht) return false;
    const gang = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    /** @type {Node | null} */
    let knoten;
    // Text kann über mehrere Knoten verteilt sein: erst Knoten, dann Eltern.
    while ((knoten = gang.nextNode())) {
      const el = knoten.parentElement;
      if (!el || el.closest("[data-quiver-overlay]")) continue;
      if ((knoten.textContent || "").includes(gesucht) && sl.sichtbar(el)) return true;
    }
    return (/** @type {HTMLElement} */ (document.body).innerText || "").replace(/\s+/g, " ").includes(gesucht);
  }

  /**
   * Der Wert eines Feldes, Geheimes verborgen. Bei einer Auswahlliste ist das
   * `value` der gewählten Option – denselben Wert vergleicht `toHaveValue` in
   * Playwright.
   * @param {Element} el
   */
  function wertVon(el) {
    const e = /** @type {any} */ (el);
    if (sl.geheim(el.tagName, (/** @type {string} */ n) => el.getAttribute(n), sel.stilVon(el))) {
      return sl.GESPERRT;
    }
    if ("value" in e) return String(e.value);
    return (e.textContent || "").trim();
  }

  /**
   * Die sichtbare Beschriftung eines Feldes – bei einer Auswahlliste der Text
   * der gewählten Optionen, sonst der Wert.
   * @param {Element} el
   */
  function textVon(el) {
    if (el.tagName !== "SELECT") return wertVon(el);
    return Array.from(/** @type {HTMLSelectElement} */ (el).selectedOptions)
      .map((o) => o.textContent?.trim())
      .join(", ");
  }

  // ------------------------------------------------- fremde Erweiterungen

  /**
   * Lädt eine **andere** Erweiterung einen Rahmen in die Seite (das Menü
   * eines Passwortmanagers), hängt Chrome unseren Debugger ab – und jedes
   * neue Anhängen zeigt die Leiste „… hat die Fehlerbehebung gestartet“
   * wieder. Solange quiver den Tab steuert, kommen solche Rahmen sofort
   * wieder heraus, bevor sie laden.
   */
  const WAECHTER_MS = 120000;
  const eigen = `chrome-extension://${chrome.runtime.id}/`;
  /** @param {Element} el */
  const schatten = (el) => {
    const dom = /** @type {any} */ (chrome).dom;
    return dom?.openOrClosedShadowRoot ? dom.openOrClosedShadowRoot(el) : el.shadowRoot;
  };
  /** @param {Element} el */
  const fremderRahmen = (el) => {
    if (!/^(IFRAME|FRAME|EMBED|OBJECT)$/.test(el.tagName)) return false;
    const quelle = el.getAttribute("src") || el.getAttribute("data") || "";
    return /^chrome-extension:\/\//i.test(quelle) && !quelle.startsWith(eigen);
  };

  /**
   * Fremde Rahmen unter `wurzel` entfernen, auch in geschlossenen Shadow
   * Roots; entfernt wird das äußerste Element, das den Rahmen trägt.
   * @param {Document | ShadowRoot | Element} wurzel
   * @returns {number}
   */
  function fremdeEntfernen(wurzel) {
    /** @type {Set<Element>} */
    const weg = new Set();
    /** @param {Document | ShadowRoot | Element} w @param {Element | null} traeger */
    const besuchen = (w, traeger) => {
      const alle = w instanceof Element ? [w, ...Array.from(w.querySelectorAll("*"))] : Array.from(w.querySelectorAll("*"));
      for (const el of alle) {
        if (fremderRahmen(el)) {
          weg.add(traeger || el);
          continue;
        }
        const sr = schatten(el);
        if (sr) besuchen(sr, traeger || el);
      }
    };
    besuchen(wurzel, null);
    for (const el of weg) el.remove();
    return weg.size;
  }

  /** @type {MutationObserver | null} */
  let waechter = null;
  /** @type {ReturnType<typeof setTimeout> | undefined} */
  let waechterEnde;

  /** Den Wächter (wieder) für WAECHTER_MS scharf schalten. */
  function bewachen() {
    if (!waechter) {
      waechter = new MutationObserver((liste) => {
        for (const m of liste) {
          if (m.type === "attributes" && m.target instanceof Element && fremderRahmen(m.target)) {
            m.target.remove();
            continue;
          }
          for (const knoten of Array.from(m.addedNodes)) {
            if (knoten instanceof Element && knoten.isConnected) fremdeEntfernen(knoten);
          }
        }
      });
      waechter.observe(document, { subtree: true, childList: true, attributes: true, attributeFilter: ["src", "data"] });
      fremdeEntfernen(document);
    }
    clearTimeout(waechterEnde);
    waechterEnde = setTimeout(() => {
      waechter?.disconnect();
      waechter = null;
    }, WAECHTER_MS);
  }

  /** @type {Record<string, (args: any) => any>} */
  const befehle = {
    /** Den Wert eines Feldes lesen; Geheimes bleibt verborgen. */
    wert(args) {
      const el = sl.element(args.ref);
      const geheim = sl.geheim(el.tagName, (/** @type {string} */ n) => el.getAttribute(n), sel.stilVon(el));
      return { wert: wertVon(el), geheim };
    },

    /**
     * Einen Wert setzen, den echte Tastatur nicht annimmt – ein Datumsfeld
     * erwartet `JJJJ-MM-TT`. Nimmt der Browser den Wert nicht an, bleibt
     * `value` leer; genau daran wird das Format geprüft.
     */
    wert_setzen(args) {
      const el = /** @type {HTMLInputElement} */ (sl.element(args.ref));
      const vorher = el.value;
      el.value = String(args.wert);
      if (el.value !== String(args.wert)) {
        throw fehler("wert_unpassend", `„${args.wert}“ passt nicht in dieses Feld (type="${el.type}").`);
      }
      el.dispatchEvent(new Event("input", { bubbles: true }));
      el.dispatchEvent(new Event("change", { bubbles: true }));
      return { vorher, nachher: el.value };
    },
    info() {
      return {
        url: location.href,
        titel: document.title,
        breite: innerWidth,
        hoehe: innerHeight,
        dpr: devicePixelRatio,
        bereit: document.readyState,
      };
    },

    lesen(args) {
      return sl.lesen({
        filter: args.filter,
        tiefe: args.tiefe,
        ref: args.ref,
        maxZeichen: args.maxZeichen,
        nurSichtbar: args.nurSichtbar,
      });
    },

    text(args) {
      return { text: seitentext(args.maxZeichen) };
    },

    /** Ziel einer Marke: in die Sicht holen, Rechteck und Beschreibung. */
    ziel(args) {
      const r = sl.ziel(args.ref);
      const el = sl.element(args.ref);
      return { rechteck: r, ziel: sel.beschreiben(el) };
    },

    /** Was liegt an diesem Punkt? Für Klicks auf Koordinaten. */
    punkt(args) {
      const el = anPunkt(args.x, args.y);
      if (!el) return { ziel: null };
      return { ref: sl.markeFuer(el), rechteck: rechteck(el), ziel: sel.beschreiben(el) };
    },

    /**
     * Trifft ein Klick auf (x, y) wirklich das Ziel? Nach dem Gleiten des
     * Zeigers neu gemessen: die Seite kann sich bewegt haben.
     */
    treffer(args) {
      const el = sl.element(args.ref);
      const r = el.getBoundingClientRect();
      const x = r.left + r.width / 2;
      const y = r.top + r.height / 2;
      if (r.width === 0 && r.height === 0) {
        throw fehler("ziel_verdeckt", "Das Ziel ist nicht sichtbar (Größe 0).");
      }
      if (x < 0 || y < 0 || x > innerWidth || y > innerHeight) {
        sl.ziel(args.ref);
        return befehle.treffer(args);
      }
      const oben = anPunkt(x, y);
      const label = el.id ? document.querySelector(`label[for="${CSS.escape(el.id)}"]`) : null;
      const passt = !!oben && (oben === el || el.contains(oben) || (!!label && label.contains(oben)) ||
        (oben.tagName === "LABEL" && /** @type {HTMLLabelElement} */ (oben).control === el));
      if (!passt) {
        const d = oben ? sel.beschreiben(oben) : null;
        throw fehler(
          "ziel_verdeckt",
          d ? `Über dem Ziel liegt ${d.rolle} „${d.name || d.tag}“ – erst das schließen oder wegscrollen.`
            : "Am Zielpunkt liegt nichts.",
        );
      }
      return { x, y, rechteck: rechteck(el) };
    },

    /** Fokus auf ein Feld, auf Wunsch alles markieren (zum Ersetzen). */
    fokus(args) {
      const el = /** @type {HTMLElement} */ (sl.element(args.ref));
      el.focus();
      if (args.ersetzen) {
        const e = /** @type {any} */ (el);
        if (typeof e.select === "function") e.select();
        else if (el.isContentEditable) {
          const bereich = document.createRange();
          bereich.selectNodeContents(el);
          const auswahl = getSelection();
          auswahl?.removeAllRanges();
          auswahl?.addRange(bereich);
        }
      }
      return { ziel: sel.beschreiben(el), fokus: document.activeElement === el };
    },

    /** Optionen eines <select> wählen (nach Wert oder Text). */
    auswaehlen(args) {
      const el = /** @type {HTMLSelectElement} */ (sl.element(args.ref));
      if (el.tagName !== "SELECT") throw fehler("falsches_ziel", "Das Ziel ist keine Auswahlliste.");
      const gesucht = (Array.isArray(args.werte) ? args.werte : [args.werte]).map(String);
      const gewaehlt = [];
      for (const option of Array.from(el.options)) {
        const passt = gesucht.includes(option.value) || gesucht.includes((option.textContent || "").trim());
        if (passt) gewaehlt.push((option.textContent || "").trim());
        if (el.multiple) option.selected = passt;
        else if (passt && !gewaehlt.slice(0, -1).length) el.value = option.value;
      }
      if (!gewaehlt.length) {
        throw fehler("option_fehlt", `Keine Option „${gesucht.join(", ")}“ in dieser Liste.`);
      }
      el.dispatchEvent(new Event("input", { bubbles: true }));
      el.dispatchEvent(new Event("change", { bubbles: true }));
      return { gewaehlt, ziel: sel.beschreiben(el) };
    },

    /** Zustand eines Kästchens. */
    haken(args) {
      const el = /** @type {HTMLInputElement} */ (sl.element(args.ref));
      const an = el.getAttribute("aria-checked");
      return { an: an !== null ? an === "true" : !!el.checked };
    },

    ruhe(args) {
      return ruhe(args.ms, args.max);
    },

    /**
     * Rahmen **anderer** Erweiterungen aus der Seite nehmen (z. B. das Menü
     * eines Passwortmanagers). Solange einer da ist, verweigert Chrome den
     * Debugger. Sucht auch in geschlossenen Shadow Roots und entfernt das
     * äußerste Element, das den Rahmen trägt.
     */
    fremde_entfernen() {
      return { entfernt: fremdeEntfernen(document) };
    },

    /**
     * Ersatz ohne Debugger: Klick per Skript an (x, y). Weniger echt als CDP
     * – nur, wenn Chrome den Debugger verweigert.
     */
    ersatz_klicken(args) {
      const el = /** @type {HTMLElement | null} */ (anPunkt(args.x, args.y));
      if (!el) throw fehler("ziel_verdeckt", "Am Zielpunkt liegt nichts.");
      const basis = { bubbles: true, cancelable: true, composed: true, clientX: args.x, clientY: args.y, button: 0 };
      el.dispatchEvent(new PointerEvent("pointerdown", basis));
      el.dispatchEvent(new MouseEvent("mousedown", basis));
      if (typeof el.focus === "function") el.focus();
      el.dispatchEvent(new PointerEvent("pointerup", basis));
      el.dispatchEvent(new MouseEvent("mouseup", basis));
      el.click();
      return {};
    },

    /** Ersatz ohne Debugger: Text ins fokussierte Feld (wie Tippen: input-Ereignisse). */
    ersatz_text(args) {
      let el = /** @type {any} */ (document.activeElement);
      while (el?.shadowRoot?.activeElement) el = el.shadowRoot.activeElement;
      if (!el || el === document.body) throw fehler("kein_fokus", "Kein Feld hat den Fokus.");
      if (!document.execCommand("insertText", false, args.text)) {
        const proto = el.tagName === "TEXTAREA" ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
        const setzen = Object.getOwnPropertyDescriptor(proto, "value")?.set;
        const start = el.selectionStart ?? el.value.length;
        const ende = el.selectionEnd ?? el.value.length;
        setzen?.call(el, el.value.slice(0, start) + args.text + el.value.slice(ende));
        el.dispatchEvent(new InputEvent("input", { bubbles: true, data: args.text, inputType: "insertText" }));
      }
      el.dispatchEvent(new Event("change", { bubbles: true }));
      return {};
    },

    /** Ersatz ohne Debugger: eine Taste; Enter schickt das Formular ab. */
    ersatz_taste(args) {
      let el = /** @type {any} */ (document.activeElement) || document.body;
      while (el?.shadowRoot?.activeElement) el = el.shadowRoot.activeElement;
      const basis = { key: args.key, code: args.code, bubbles: true, cancelable: true, composed: true,
        ctrlKey: !!args.ctrl, metaKey: !!args.meta, shiftKey: !!args.shift, altKey: !!args.alt };
      const weiter = el.dispatchEvent(new KeyboardEvent("keydown", basis));
      if (weiter && args.key === "Enter" && el.form && el.tagName === "INPUT") el.form.requestSubmit();
      if (weiter && args.key === "a" && (args.ctrl || args.meta) && typeof el.select === "function") el.select();
      el.dispatchEvent(new KeyboardEvent("keyup", basis));
      return {};
    },

    /** Warten, bis ein Text erscheint (oder verschwindet). */
    async warten(args) {
      const ende = performance.now() + Math.min(args.max ?? 10000, 30000);
      while (performance.now() < ende) {
        const da = textSichtbar(args.text);
        if (da !== !!args.weg) return { erfuellt: true };
        await new Promise((w) => setTimeout(w, 150));
      }
      return { erfuellt: false };
    },

    /** Eine Prüfung für Test und Aufzeichnung. */
    pruefen(args) {
      switch (args.art) {
        case "text_sichtbar":
          return { erfuellt: textSichtbar(args.erwartet), ist: null };
        case "url": {
          return { erfuellt: location.href.includes(args.erwartet), ist: location.href };
        }
        case "titel":
          return { erfuellt: document.title.includes(args.erwartet), ist: document.title };
        case "wert": {
          const el = sl.element(args.ref);
          const ist = wertVon(el);
          const text = textVon(el);
          const erwartet = String(args.erwartet);
          // Wert oder sichtbare Beschriftung: bei <select> ist beides üblich,
          // und nur der Wert taugt später für `toHaveValue` im Test.
          return { erfuellt: ist === erwartet || text === erwartet, ist, text, ziel: sel.beschreiben(el) };
        }
        case "sichtbar": {
          const el = sl.element(args.ref);
          return { erfuellt: sl.sichtbar(el), ist: null, ziel: sel.beschreiben(el) };
        }
        case "angehakt": {
          const el = /** @type {HTMLInputElement} */ (sl.element(args.ref));
          const ist = !!el.checked;
          return { erfuellt: ist === (args.erwartet !== false && args.erwartet !== "false"), ist, ziel: sel.beschreiben(el) };
        }
        default:
          throw fehler("falsche_pruefung", `Unbekannte Prüfung „${args.art}“.`);
      }
    },

    /** Ein Element über Selektoren wiederfinden (Abspielen). */
    finden(args) {
      const el = sel.finden(args.selektoren || []);
      if (!el) return { ref: null };
      return { ref: sl.markeFuer(el), ziel: sel.beschreiben(el) };
    },

    /** Overlay führen. */
    async overlay(args) {
      switch (args.aktion) {
        case "an":
          bewachen();
          overlay.einschalten();
          if (args.status) overlay.status(args.status);
          clearTimeout(nachlauf);
          nachlauf = setTimeout(() => overlay.ausschalten(), args.nachlauf ?? NACHLAUF_MS);
          return {};
        case "aus":
          overlay.ausschalten();
          return {};
        case "fahren":
          bewachen();
          overlay.einschalten();
          await overlay.fahren(args.x, args.y);
          return {};
        case "klicken":
          overlay.klicken(args.x, args.y);
          return {};
        case "markieren":
          overlay.markieren(args.rechteck || null);
          return {};
        case "verbergen":
          overlay.verbergen(!!args.an);
          return {};
        default:
          return {};
      }
    },
  };

  overlay.beimStopp(() => {
    // Ohne Empfänger wirft `sendMessage` synchron – der Mensch hat ohnehin
    // gestoppt, also nicht weiter stören.
    try {
      Promise.resolve(chrome.runtime.sendMessage({ quiverStopp: true })).catch(() => {});
    } catch {
      /* kein Empfänger */
    }
  });

  chrome.runtime.onMessage.addListener((nachricht, _absender, antworten) => {
    if (!nachricht || typeof nachricht.quiver !== "string") return false;
    const befehl = Object.prototype.hasOwnProperty.call(befehle, nachricht.quiver) ? befehle[nachricht.quiver] : null;
    if (!befehl) {
      antworten({ fehler: { code: "unbekannt", text: `Unbekannter Befehl ${nachricht.quiver}` } });
      return false;
    }
    let beantwortet = false;
    const einmal = (/** @type {any} */ wert) => {
      if (beantwortet) return;
      beantwortet = true;
      antworten(wert);
    };
    Promise.resolve()
      .then(() => befehl(nachricht.args || {}))
      .then(
        (ok) => einmal({ ok }),
        (f) => einmal({ fehler: { code: f.code || "seite", text: String(f.message || f) } }),
      );
    return true;
  });

  q.inhalt = { befehle, anPunkt, ruhe, textSichtbar };
})(globalThis);
