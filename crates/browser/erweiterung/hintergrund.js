// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann
// @ts-check

/**
 * Der Service Worker der Erweiterung: Verbindung zu quiver (Native
 * Messaging), Tab-Gruppe „quiver“, echte Eingaben über CDP
 * (`chrome.debugger`) und die Stabilität aus Aufgabe 40.
 *
 * Nachrichten vom Host: `{ id, befehl, args }` → `{ id, ok }` oder
 * `{ id, fehler: { code, text } }`. Fehlercodes sind ein fester Wortschatz
 * (Aufgabe 40, „Stabilität“), damit der Agent sinnvoll reagieren kann.
 */
importScripts("lib/eingabe.js", "lib/verbindung.js");

const E = /** @type {any} */ (globalThis).quiver.eingabe;
const V = /** @type {any} */ (globalThis).quiver.verbindung;
const HOST = "quiver_browser";
const GRUPPE = "quiver";
const CDP_VERSION = "1.3";
const CDP_FRIST_MS = 5000;
const LADEN_FRIST_MS = 15000;
const PUFFER = 500;
const INHALT_DATEIEN = [
  "lib/thema.js", "lib/bewegung.js", "lib/seitenleser.js", "lib/selektor.js", "overlay.js", "inhalt.js",
];

/** @type {chrome.runtime.Port | null} */
let port = null;
/** Wie oft das Verbinden in Folge gescheitert ist (bestimmt die Wartezeit). */
let versuche = 0;
/** Zustand für das Popup. */
let verbindung = { stand: "getrennt", text: "" };
/** Der Mensch hat „Stopp“ gedrückt: bis zur Freigabe im Popup gilt nichts. */
let angehalten = false;
/** Die zuletzt mitgeschickten Regeln (Sperrliste). */
let regeln = { sperrliste: /** @type {string[]} */ ([]) };
/** @type {number | undefined} */
let letzterTab;

/**
 * Was wir je Tab wissen.
 * @typedef {{angehaengt:boolean, mass?:any, domain?:string, dialog?:any,
 *   konsole:any[], netz:Map<string,any>, laeuft:boolean}} TabZustand
 * @type {Map<number, TabZustand>}
 */
const zustaende = new Map();

/** @param {number} tabId */
function zustand(tabId) {
  let z = zustaende.get(tabId);
  if (!z) {
    z = { angehaengt: false, konsole: [], netz: new Map(), laeuft: false, ohneDebugger: false };
    zustaende.set(tabId, z);
  }
  return z;
}

/** @param {string} code @param {string} text */
function fehler(code, text) {
  const f = /** @type {any} */ (new Error(text));
  f.code = code;
  return f;
}

/** @param {number} ms */
const schlafen = (ms) => new Promise((w) => setTimeout(w, ms));

/**
 * Ein Versprechen mit Frist.
 * @template T
 * @param {Promise<T>} versprechen @param {number} ms @param {string} code @param {string} text
 * @returns {Promise<T>}
 */
function mitFrist(versprechen, ms, code, text) {
  /** @type {ReturnType<typeof setTimeout>} */
  let zeit;
  return Promise.race([
    versprechen.finally(() => clearTimeout(zeit)),
    new Promise((_, nein) => { zeit = setTimeout(() => nein(fehler(code, text)), ms); }),
  ]);
}

// ---------------------------------------------------------------- Verbindung

function verbinden() {
  if (port) return;
  /** @type {chrome.runtime.Port} */
  let eigener;
  try {
    eigener = chrome.runtime.connectNative(HOST);
  } catch (f) {
    verbindung = { stand: "host_fehlt", text: String(f) };
    return;
  }
  port = eigener;
  verbindung = { stand: "verbinde", text: "" };
  eigener.onMessage.addListener((nachricht) => empfangen(nachricht, eigener));
  eigener.onDisconnect.addListener(() => {
    const grund = chrome.runtime.lastError?.message || "";
    if (port !== eigener) return; // schon durch einen neuen Port ersetzt
    port = null;
    verbindung = /not found|nicht gefunden/i.test(grund)
      ? { stand: "host_fehlt", text: grund }
      : { stand: "getrennt", text: grund };
    // Gleich wieder verbinden; der Wecker (30 s) bleibt als Netz, falls der
    // Service Worker vorher einschläft.
    setTimeout(verbinden, V.wartezeit(versuche++));
  });
  eigener.postMessage({
    art: "hallo",
    version: chrome.runtime.getManifest().version,
    browser: navigator.userAgent,
  });
}

/**
 * Die Antwort geht an den Port, von dem der Befehl kam: ein neuer Host kennt
 * die IDs des alten nicht und vergibt dieselben Nummern neu.
 * @param {any} nachricht @param {chrome.runtime.Port} von
 */
async function empfangen(nachricht, von) {
  /** @param {any} antwort */
  const antworten = (antwort) => { if (port === von) von.postMessage(antwort); };
  if (nachricht?.art === "willkommen") {
    versuche = 0;
    verbindung = { stand: "verbunden", text: nachricht.version || "" };
    return;
  }
  const { id, befehl, args } = nachricht || {};
  if (id === undefined) return;
  try {
    if (args?.regeln) regeln = { sperrliste: args.regeln.sperrliste || [] };
    const ok = await ausfuehren(befehl, args || {});
    antworten({ id, ok });
  } catch (f) {
    const e = /** @type {any} */ (f);
    antworten({ id, fehler: { code: e.code || "browser", text: String(e.message || e) } });
  }
}

chrome.runtime.onStartup.addListener(verbinden);
chrome.runtime.onInstalled.addListener(verbinden);
chrome.alarms.create("quiver-verbinden", { periodInMinutes: 0.5 });
chrome.alarms.onAlarm.addListener((a) => { if (a.name === "quiver-verbinden") verbinden(); });
verbinden();

// Popup und Overlay.
chrome.runtime.onMessage.addListener((nachricht, absender, antworten) => {
  if (nachricht?.quiverStopp) {
    anhalten("Stopp in der Seite");
    return false;
  }
  if (absender.tab) return false; // nur das Popup darf weiter unten etwas
  if (nachricht?.popup === "stand") {
    antworten({ verbindung, angehalten });
  } else if (nachricht?.popup === "freigeben") {
    angehalten = false;
    antworten({ verbindung, angehalten });
  } else if (nachricht?.popup === "neu_verbinden") {
    port?.disconnect();
    port = null;
    verbinden();
    antworten({ verbindung, angehalten });
  }
  return false;
});

/** @param {string} grund */
function anhalten(grund) {
  angehalten = true;
  verbindung = { ...verbindung, text: grund };
  chrome.action.setBadgeText({ text: "■" }).catch(() => {});
}

// ---------------------------------------------------------------------- CDP

chrome.debugger.onDetach.addListener((ziel, grund) => {
  if (ziel.tabId === undefined) return;
  zustand(ziel.tabId).angehaengt = false;
  // Der Mensch hat in der Leiste des Browsers „Abbrechen“ geklickt.
  if (grund === "canceled_by_user") anhalten("Debugger im Browser abgebrochen");
});

chrome.debugger.onEvent.addListener((ziel, methode, params) => {
  if (ziel.tabId === undefined) return;
  const z = zustand(ziel.tabId);
  const p = /** @type {any} */ (params);
  switch (methode) {
    case "Runtime.consoleAPICalled":
      puffern(z.konsole, {
        art: p.type,
        text: (p.args || []).map(/** @param {any} a */ (a) => a.value ?? a.description ?? "").join(" "),
        zeit: Date.now(),
      });
      break;
    case "Runtime.exceptionThrown":
      puffern(z.konsole, {
        art: "exception",
        text: p.exceptionDetails?.exception?.description || p.exceptionDetails?.text || "",
        zeit: Date.now(),
      });
      break;
    case "Network.requestWillBeSent":
      if (z.netz.size >= PUFFER) z.netz.delete(z.netz.keys().next().value);
      z.netz.set(p.requestId, { methode: p.request.method, url: p.request.url, art: p.type, zeit: Date.now() });
      break;
    case "Network.responseReceived": {
      const e = z.netz.get(p.requestId);
      if (e) Object.assign(e, { status: p.response.status, mime: p.response.mimeType });
      break;
    }
    case "Network.loadingFailed": {
      const e = z.netz.get(p.requestId);
      if (e) Object.assign(e, { fehler: p.errorText || "fehlgeschlagen" });
      break;
    }
    case "Page.javascriptDialogOpening":
      z.dialog = { art: p.type, text: p.message, vorgabe: p.defaultPrompt };
      // beforeunload während einer eigenen Navigation: weiter.
      if (p.type === "beforeunload" && z.laeuft) {
        senden(ziel.tabId, "Page.handleJavaScriptDialog", { accept: true }).catch(() => {});
      }
      break;
    case "Page.javascriptDialogClosed":
      z.dialog = undefined;
      break;
  }
});

/** @param {any[]} liste @param {any} eintrag */
function puffern(liste, eintrag) {
  liste.push(eintrag);
  if (liste.length > PUFFER) liste.splice(0, liste.length - PUFFER);
}

/**
 * Debugger anhängen, wenn er es nicht (mehr) ist.
 * @param {number} tabId
 */
async function anhaengen(tabId) {
  const z = zustand(tabId);
  if (z.angehaengt) return;
  /** @returns {Promise<string | null>} */
  const versuchen = () => /** @type {Promise<void>} */ (chrome.debugger.attach({ tabId }, CDP_VERSION))
    .then(() => null, (f) => {
      const text = String(/** @type {any} */ (f).message || f);
      return /already attached/i.test(text) ? null : text;
    });
  let text = await versuchen();
  // Eine andere Erweiterung hat einen Rahmen in der Seite (Passwortmanager):
  // Chrome verweigert dann den Debugger. Rahmen entfernen, noch einmal.
  if (text && /different extension|chrome-extension:\/\//i.test(text)) {
    await inhalt(tabId, "fremde_entfernen").catch(() => {});
    text = await versuchen();
    if (text) {
      throw fehler("fremde_erweiterung", "Eine andere Erweiterung (z. B. ein Passwortmanager) blendet sich in die Seite ein; " +
        "Chrome lässt den Debugger dann nicht zu.");
    }
  }
  if (text) throw fehler("cdp", `Debugger nicht angehängt: ${text}`);
  z.angehaengt = true;
  for (const domain of ["Page.enable", "Runtime.enable", "Network.enable"]) {
    await mitFrist(
      /** @type {Promise<any>} */ (chrome.debugger.sendCommand({ tabId }, domain, {})),
      CDP_FRIST_MS, "cdp_zeitueberschreitung", `${domain} ohne Antwort.`,
    ).catch(() => {});
  }
}

/**
 * Anhängen nur, wenn wirklich nicht angehängt ist. Jedes `attach` blendet im
 * Browser die Leiste „… hat die Fehlerbehebung für diesen Browser gestartet“
 * ein; nach einem Neustart des Service Workers ist der Zustand im Speicher
 * weg, die Sitzung in Chrome aber nicht. Deshalb erst fragen.
 * @param {number} tabId
 */
async function sicherAnhaengen(tabId) {
  const z = zustand(tabId);
  if (z.angehaengt) return;
  try {
    // Mit Frist: steht die Seite (offener Dialog, Dauerschleife), antwortet die
    // Probe nie und blockierte sonst jeden weiteren Aufruf.
    await mitFrist(
      /** @type {Promise<any>} */ (chrome.debugger.sendCommand({ tabId }, "Runtime.evaluate", { expression: "1", returnByValue: true })),
      CDP_FRIST_MS, "cdp_zeitueberschreitung", "Die Seite antwortet dem Debugger nicht.",
    );
    z.angehaengt = true;
    return;
  } catch (f) {
    // Keine Antwort heißt: angehängt, aber die Seite steht (sonst käme sofort
    // „not attached“). Der eigentliche Befehl hat seine eigene Frist – und
    // `browser_dialog` muss gerade dann durchkommen.
    if (/** @type {any} */ (f).code === "cdp_zeitueberschreitung") {
      z.angehaengt = true;
      return;
    }
    // Nicht angehängt – oder aus einem anderen Grund nicht nutzbar. `anhaengen`
    // entscheidet und übersetzt eine fremde Erweiterung in `fremde_erweiterung`.
  }
  await anhaengen(tabId);
}

/**
 * Ein CDP-Befehl mit Frist. Vorher wird nur geprüft, ob der Debugger schon
 * hängt (`sicherAnhaengen`); angehängt wird erst, wenn es nicht anders geht –
 * so bleibt die Leiste des Browsers bei einem Durchlauf einmalig statt bei
 * jedem Schritt.
 * @param {number} tabId @param {string} methode @param {object} [params] @param {number} [frist]
 * @returns {Promise<any>}
 */
async function senden(tabId, methode, params = {}, frist = CDP_FRIST_MS) {
  await sicherAnhaengen(tabId);
  const einmal = () => mitFrist(
    /** @type {Promise<any>} */ (chrome.debugger.sendCommand({ tabId }, methode, params)),
    frist, "cdp_zeitueberschreitung", `${methode} hat nicht innerhalb von ${frist / 1000} s geantwortet.`,
  );
  try {
    return await einmal();
  } catch (f) {
    // Zwischen Prüfung und Befehl abgehängt (Navigation in einen anderen
    // Prozess): einmal neu anhängen und wiederholen.
    if (!/not attached|detached/i.test(String(/** @type {any} */ (f).message))) throw f;
    zustand(tabId).angehaengt = false;
    await anhaengen(tabId);
    return einmal();
  }
}

/**
 * Erst über CDP (echte Eingaben); verweigert Chrome den Debugger wegen einer
 * fremden Erweiterung, der Ersatz aus dem Inhaltsskript.
 * @template T @param {number} tabId @param {() => Promise<T>} cdp @param {() => Promise<T>} ersatz
 * @returns {Promise<T>}
 */
async function cdpOderErsatz(tabId, cdp, ersatz) {
  try {
    return await cdp();
  } catch (f) {
    if (/** @type {any} */ (f).code !== "fremde_erweiterung") throw f;
    zustand(tabId).ohneDebugger = true;
    return ersatz();
  }
}

// ------------------------------------------------------------- Inhaltsskript

/**
 * Einen Befehl im Inhaltsskript ausführen; lädt es nach, wenn es fehlt
 * (Tabs, die vor der Erweiterung offen waren).
 * @param {number} tabId @param {string} befehl @param {object} [args]
 * @returns {Promise<any>}
 */
async function inhalt(tabId, befehl, args = {}) {
  /** @returns {Promise<any>} */
  const fragen = () => mitFrist(
    chrome.tabs.sendMessage(tabId, { quiver: befehl, args }),
    befehl === "warten" ? 35000 : 15000, "seite_antwortet_nicht", "Die Seite antwortet nicht.",
  );
  let antwort;
  try {
    antwort = await fragen();
  } catch (f) {
    if (!/Receiving end does not exist|Could not establish connection/i.test(String(/** @type {any} */ (f).message))) throw f;
    await nachladen(tabId);
    antwort = await fragen();
  }
  // Ein Tab, der vor dem Update der Erweiterung offen war, kennt neue Befehle
  // nicht. Inhaltsskript nachladen und einmal wiederholen, statt den Agenten
  // mit „Unbekannter Befehl“ allein zu lassen.
  if (antwort && antwort.fehler && antwort.fehler.code === "unbekannt") {
    await nachladen(tabId);
    antwort = await fragen();
  }
  if (!antwort) throw fehler("seite_antwortet_nicht", "Keine Antwort aus der Seite.");
  if (antwort.fehler) throw fehler(antwort.fehler.code, antwort.fehler.text);
  return antwort.ok;
}

/** Das Inhaltsskript (neu) in den Tab spielen. @param {number} tabId */
async function nachladen(tabId) {
  await chrome.scripting.executeScript({ target: { tabId }, files: INHALT_DATEIEN });
}

/** Overlay an, mit Text in der Leiste. @param {number} tabId @param {string} status */
function zeigen(tabId, status) {
  return inhalt(tabId, "overlay", { aktion: "an", status }).catch(() => {});
}

// ------------------------------------------------------------------ Tabs

/** @returns {Promise<number | undefined>} */
async function gruppe() {
  const gruppen = await chrome.tabGroups.query({ title: GRUPPE });
  return gruppen[0]?.id;
}

/** Die Tabs der Gruppe „quiver“. */
async function unsereTabs() {
  const id = await gruppe();
  if (id === undefined) return [];
  return chrome.tabs.query({ groupId: id });
}

/** @param {string} [url] */
async function tabNeu(url) {
  const tab = await chrome.tabs.create({ url: url || "about:blank", active: true });
  if (tab.id === undefined) throw fehler("browser", "Tab nicht angelegt.");
  const id = await gruppe();
  if (id === undefined) {
    const neu = await chrome.tabs.group({ tabIds: [tab.id] });
    await chrome.tabGroups.update(neu, { title: GRUPPE, color: "cyan" });
  } else {
    await chrome.tabs.group({ tabIds: [tab.id], groupId: id });
  }
  letzterTab = tab.id;
  return tab;
}

/**
 * Den Tab für einen Befehl: angegeben, sonst der letzte, sonst der erste der
 * Gruppe, sonst ein neuer. Nur Tabs der Gruppe sind erlaubt.
 * @param {any} args
 * @returns {Promise<chrome.tabs.Tab>}
 */
async function tabFuer(args) {
  const tabs = await unsereTabs();
  const wahl = args.tab ?? letzterTab;
  let tab = tabs.find((t) => t.id === wahl) || (args.tab === undefined ? tabs[0] : undefined);
  if (args.tab !== undefined && !tab) {
    throw fehler("tab_fremd", `Tab ${args.tab} gehört nicht zur Gruppe „quiver“ – browser_tabs zeigt die erlaubten.`);
  }
  if (!tab) tab = await tabNeu();
  letzterTab = tab.id;
  return tab;
}

/** @param {string} url */
function hostVon(url) {
  try {
    return new URL(url).hostname.toLowerCase();
  } catch {
    return "";
  }
}

/** @param {string} url */
function gesperrt(url) {
  const host = hostVon(url);
  return !!host && regeln.sperrliste.some((d) => host === d || host.endsWith(`.${d}`));
}

/**
 * Darf auf diesem Tab etwas passieren?
 * @param {chrome.tabs.Tab} tab
 */
function seitePruefen(tab) {
  const url = tab.url || tab.pendingUrl || "";
  if (gesperrt(url)) {
    throw fehler("seite_gesperrt", `${hostVon(url)} steht auf der Sperrliste – dort tut quiver nichts.`);
  }
  if (/^(chrome|edge|brave|vivaldi|about|chrome-extension|devtools):/i.test(url) && url !== "about:blank") {
    throw fehler("seite_gesperrt", "Browser-interne Seiten lassen sich nicht steuern.");
  }
}

/**
 * Hat die Seite die Domain gewechselt, seit der Agent sie zuletzt gelesen
 * hat? Dann soll er erst neu lesen, statt blind weiterzuklicken.
 * @param {chrome.tabs.Tab} tab
 */
function domainPruefen(tab) {
  const z = zustand(/** @type {number} */ (tab.id));
  const jetzt = hostVon(tab.url || "");
  if (z.domain && jetzt && z.domain !== jetzt) {
    const vorher = z.domain;
    z.domain = undefined;
    throw fehler("domain_gewechselt", `Die Seite ist von ${vorher} nach ${jetzt} gewechselt – erst neu lesen (browser_lesen oder browser_screenshot).`);
  }
}

/** @param {chrome.tabs.Tab} tab */
function domainMerken(tab) {
  zustand(/** @type {number} */ (tab.id)).domain = hostVon(tab.url || "") || undefined;
}

/**
 * Eine Aktion, die eine Navigation auslösen kann: warten, bis sie durch ist.
 * @param {number} tabId @param {() => Promise<any>} ausloesen
 */
async function mitNavigation(tabId, ausloesen) {
  const z = zustand(tabId);
  let geladen = false;
  let laedt = false;
  /** @type {(v?: any) => void} */
  let fertig = () => {};
  const ende = new Promise((w) => { fertig = w; });
  /** @param {number} id @param {chrome.tabs.TabChangeInfo} info */
  const hoerer = (id, info) => {
    if (id !== tabId) return;
    if (info.status === "loading") laedt = true;
    if (info.status === "complete" && laedt) { geladen = true; fertig(); }
  };
  chrome.tabs.onUpdated.addListener(hoerer);
  z.laeuft = true;
  try {
    const ergebnis = await ausloesen();
    await Promise.race([ende, schlafen(400)]);
    if (laedt && !geladen) await Promise.race([ende, schlafen(LADEN_FRIST_MS)]);
    await inhalt(tabId, "ruhe", { ms: 300, max: 5000 }).catch(() => {});
    return ergebnis;
  } finally {
    z.laeuft = false;
    chrome.tabs.onUpdated.removeListener(hoerer);
  }
}

// -------------------------------------------------------------- Eingaben

/**
 * Den Zeiger sichtbar zum Punkt fahren und dort echt klicken.
 * @param {number} tabId @param {number} x @param {number} y @param {any} args
 */
async function klickenBei(tabId, x, y, args) {
  await inhalt(tabId, "overlay", { aktion: "fahren", x, y });
  await inhalt(tabId, "overlay", { aktion: "klicken", x, y }).catch(() => {});
  const knopf = { links: "left", rechts: "right", mitte: "middle" }[/** @type {"links"} */ (args.knopf || "links")] || "left";
  const anzahl = Math.max(1, Math.min(3, args.anzahl || 1));
  const modifiers = modifierBits(args.tasten);
  await cdpOderErsatz(tabId, async () => {
    await senden(tabId, "Input.dispatchMouseEvent", { type: "mouseMoved", x, y, modifiers });
    for (let i = 1; i <= anzahl; i++) {
      await senden(tabId, "Input.dispatchMouseEvent", { type: "mousePressed", x, y, button: knopf, clickCount: i, modifiers });
      await senden(tabId, "Input.dispatchMouseEvent", { type: "mouseReleased", x, y, button: knopf, clickCount: i, modifiers });
    }
  }, () => inhalt(tabId, "ersatz_klicken", { x, y }));
}

/** @param {string | undefined} tasten */
function modifierBits(tasten) {
  if (!tasten) return 0;
  return E.taste(`${tasten}+a`, istMac).modifiers;
}

/** „14.03.2026“ → „2026-03-14“; was nicht passt, bleibt, wie es ist. @param {string} text */
function datumIso(text) {
  const m = /^(\d{1,2})[.\-/](\d{1,2})[.\-/](\d{2,4})$/.exec(text.trim());
  if (!m) return text.trim();
  const [, tag, monat, jahr] = m;
  const j = jahr.length === 2 ? `20${jahr}` : jahr;
  return `${j}-${monat.padStart(2, "0")}-${tag.padStart(2, "0")}`;
}

/** „17.30“ oder „1730“ → „17:30“; was nicht passt, bleibt. @param {string} text */
function zeitHm(text) {
  const m = /^(\d{1,2})[.:]?(\d{2})$/.exec(text.trim());
  return m ? `${m[1].padStart(2, "0")}:${m[2]}` : text.trim();
}

let istMac = false;
chrome.runtime.getPlatformInfo().then((info) => { istMac = info.os === "mac"; });

/**
 * Ein Element sichtbar anfahren, Treffer prüfen, klicken.
 * @param {number} tabId @param {string} ref @param {any} args
 */
async function klickenAuf(tabId, ref, args) {
  const z = await inhalt(tabId, "ziel", { ref });
  await inhalt(tabId, "overlay", { aktion: "markieren", rechteck: z.rechteck }).catch(() => {});
  const mitte = { x: z.rechteck.left + z.rechteck.width / 2, y: z.rechteck.top + z.rechteck.height / 2 };
  await inhalt(tabId, "overlay", { aktion: "fahren", x: mitte.x, y: mitte.y });
  // Neu messen: die Seite kann sich während des Gleitens bewegt haben.
  const t = await inhalt(tabId, "treffer", { ref });
  await inhalt(tabId, "overlay", { aktion: "markieren", rechteck: null }).catch(() => {});
  await klickenBei(tabId, t.x, t.y, args);
  return z.ziel;
}

/** @param {number} tabId @param {string} kuerzel */
async function tasteDruecken(tabId, kuerzel) {
  const t = E.taste(kuerzel, istMac);
  const basis = { modifiers: t.modifiers, key: t.key, code: t.code, windowsVirtualKeyCode: t.keyCode };
  await cdpOderErsatz(tabId, async () => {
    await senden(tabId, "Input.dispatchKeyEvent", { type: t.text ? "keyDown" : "rawKeyDown", ...basis, text: t.text || undefined });
    await senden(tabId, "Input.dispatchKeyEvent", { type: "keyUp", ...basis });
  }, () => inhalt(tabId, "ersatz_taste", {
    key: t.key, code: t.code,
    alt: !!(t.modifiers & 1), ctrl: !!(t.modifiers & 2), meta: !!(t.modifiers & 4), shift: !!(t.modifiers & 8),
  }));
}

// ------------------------------------------------------------ Screenshot

/** @param {ArrayBuffer} puffer */
function base64(puffer) {
  const bytes = new Uint8Array(puffer);
  let s = "";
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(s);
}

/** @param {chrome.tabs.Tab} tab */
async function screenshot(tab) {
  const tabId = /** @type {number} */ (tab.id);
  const info = await inhalt(tabId, "info");
  const mass = E.massstab(info);
  await inhalt(tabId, "overlay", { aktion: "verbergen", an: true }).catch(() => {});
  let roh;
  try {
    // Ohne Debugger (fremde Erweiterung): das sichtbare Bild des Fensters.
    const sichtbar = async () => {
      await chrome.tabs.update(tabId, { active: true });
      const url = await chrome.tabs.captureVisibleTab(/** @type {number} */ (tab.windowId), { format: "png" });
      return { data: url.slice(url.indexOf(",") + 1) };
    };
    const holen = () => cdpOderErsatz(tabId,
      () => senden(tabId, "Page.captureScreenshot", { format: "png" }, CDP_FRIST_MS), sichtbar);
    try {
      roh = await holen();
    } catch (f) {
      // Hintergrund-Tabs malen oft nicht: nach vorn holen und noch einmal.
      if (/** @type {any} */ (f).code !== "cdp_zeitueberschreitung") throw f;
      await chrome.tabs.update(tabId, { active: true });
      if (tab.windowId !== undefined) await chrome.windows.update(tab.windowId, { focused: true });
      await schlafen(150);
      roh = await holen();
    }
  } finally {
    await inhalt(tabId, "overlay", { aktion: "verbergen", an: false }).catch(() => {});
  }
  const blob = await (await fetch(`data:image/png;base64,${roh.data}`)).blob();
  const bild = await createImageBitmap(blob);
  const leinwand = new OffscreenCanvas(mass.breite, mass.hoehe);
  const ctx = /** @type {OffscreenCanvasRenderingContext2D} */ (leinwand.getContext("2d"));
  ctx.drawImage(bild, 0, 0, mass.breite, mass.hoehe);
  const jpeg = await leinwand.convertToBlob({ type: "image/jpeg", quality: 0.75 });
  zustand(tabId).mass = mass;
  domainMerken(tab);
  return {
    daten: base64(await jpeg.arrayBuffer()),
    mime: "image/jpeg",
    breite: mass.breite,
    hoehe: mass.hoehe,
    url: info.url,
    titel: info.titel,
  };
}

// --------------------------------------------------------------- Befehle

/** Befehle, die keinen Tab brauchen. */
const OHNE_TAB = new Set(["hallo", "tabs", "tab_neu", "tab_schliessen"]);
/** Befehle, die die Seite verändern (Domain-Prüfung, Overlay). */
const AENDERND = new Set(["klicken", "tippen", "auswaehlen", "haken", "taste"]);

/**
 * @param {string} befehl @param {any} args
 * @returns {Promise<any>}
 */
async function ausfuehren(befehl, args) {
  if (befehl === "hallo") {
    return { version: chrome.runtime.getManifest().version, browser: navigator.userAgent, angehalten };
  }
  if (angehalten) {
    throw fehler("angehalten", "Der Mensch hat „Stopp“ gedrückt. Aufhören und nachfragen – weiter geht es erst, wenn im Popup der Erweiterung „Wieder erlauben“ geklickt wurde.");
  }
  if (OHNE_TAB.has(befehl)) return ohneTab(befehl, args);

  const tab = await tabFuer(args);
  const tabId = /** @type {number} */ (tab.id);
  const z = zustand(tabId);
  if (befehl !== "oeffnen") seitePruefen(tab);
  if (z.dialog && befehl !== "dialog") {
    throw fehler("dialog_offen", `Die Seite zeigt einen ${z.dialog.art}-Dialog: „${z.dialog.text}“ – mit browser_dialog annehmen oder ablehnen.`);
  }
  if (AENDERND.has(befehl)) domainPruefen(tab);

  z.ohneDebugger = false;
  const ergebnis = await mitMitte(tab, befehl, args);
  const jetzt = await chrome.tabs.get(tabId).catch(() => tab);
  return { tab: tabId, url: jetzt.url, titel: jetzt.title, ...ergebnis, ohne_debugger: z.ohneDebugger || undefined };
}

/** @param {string} befehl @param {any} args */
async function ohneTab(befehl, args) {
  switch (befehl) {
    case "tabs": {
      const tabs = await unsereTabs();
      return {
        tabs: tabs.map((t) => ({ id: t.id, titel: t.title, url: t.url, aktiv: t.active, letzter: t.id === letzterTab })),
      };
    }
    case "tab_neu": {
      if (args.url && gesperrt(args.url)) throw fehler("seite_gesperrt", `${hostVon(args.url)} steht auf der Sperrliste.`);
      const tab = await tabNeu(args.url);
      if (tab.id === undefined) throw fehler("browser", "Tab nicht angelegt.");
      if (args.url) await mitNavigation(tab.id, async () => {});
      const jetzt = await chrome.tabs.get(tab.id);
      domainMerken(jetzt);
      return { tab: tab.id, url: jetzt.url, titel: jetzt.title };
    }
    case "tab_schliessen": {
      const tabs = await unsereTabs();
      if (!tabs.some((t) => t.id === args.tab)) throw fehler("tab_fremd", `Tab ${args.tab} gehört nicht zur Gruppe „quiver“.`);
      await chrome.tabs.remove(args.tab);
      zustaende.delete(args.tab);
      return { geschlossen: args.tab };
    }
  }
  throw fehler("unbekannt", befehl);
}

/**
 * Die Befehle auf einem Tab.
 * @param {chrome.tabs.Tab} tab @param {string} befehl @param {any} args
 */
async function mitMitte(tab, befehl, args) {
  const tabId = /** @type {number} */ (tab.id);
  const z = zustand(tabId);
  switch (befehl) {
    case "oeffnen": {
      const ziel = args.url;
      if (ziel && gesperrt(ziel)) throw fehler("seite_gesperrt", `${hostVon(ziel)} steht auf der Sperrliste.`);
      await zeigen(tabId, E.statusText("oeffnen", { text: ziel ? hostVon(ziel) : args.wohin }));
      await mitNavigation(tabId, async () => {
        if (args.wohin === "zurueck") await chrome.tabs.goBack(tabId);
        else if (args.wohin === "vor") await chrome.tabs.goForward(tabId);
        else if (args.wohin === "neu") await chrome.tabs.reload(tabId);
        else await chrome.tabs.update(tabId, { url: ziel });
      });
      const jetzt = await chrome.tabs.get(tabId);
      seitePruefen(jetzt);
      domainMerken(jetzt);
      return { url: jetzt.url, titel: jetzt.title, schritt: { art: "oeffnen", url: jetzt.url } };
    }

    case "lesen": {
      await zeigen(tabId, E.statusText("lesen"));
      const ergebnis = await inhalt(tabId, "lesen", args);
      domainMerken(tab);
      return { url: tab.url, titel: tab.title, ...ergebnis };
    }

    case "text": {
      await zeigen(tabId, E.statusText("lesen"));
      const ergebnis = await inhalt(tabId, "text", args);
      domainMerken(tab);
      return { url: tab.url, titel: tab.title, ...ergebnis };
    }

    case "screenshot":
      await zeigen(tabId, E.statusText("screenshot"));
      return screenshot(tab);

    case "klicken": {
      let ziel;
      await zeigen(tabId, "klickt");
      await mitNavigation(tabId, async () => {
        if (args.ref) {
          ziel = await klickenAuf(tabId, args.ref, args);
        } else {
          if (!z.mass) throw fehler("screenshot_fehlt", "Für Koordinaten erst browser_screenshot – die Punkte beziehen sich auf dieses Bild.");
          const p = E.inSeite(args.x, args.y, z.mass);
          const d = await inhalt(tabId, "punkt", p).catch(() => null);
          ziel = d?.ziel || null;
          await klickenBei(tabId, p.x, p.y, args);
        }
      });
      await zeigen(tabId, E.statusText("klicken", ziel || {}));
      return { ziel, schritt: { art: "klicken", ziel, anzahl: args.anzahl || 1, knopf: args.knopf || "links" } };
    }

    case "tippen": {
      let ziel = null;
      let vorher = null;
      if (args.ref) {
        const z0 = await inhalt(tabId, "ziel", { ref: args.ref });
        await zeigen(tabId, E.statusText("tippen", z0.ziel));
        await klickenAuf(tabId, args.ref, {});
        const f = await inhalt(tabId, "fokus", { ref: args.ref, ersetzen: !!args.ersetzen });
        ziel = f.ziel;
        vorher = await inhalt(tabId, "wert", { ref: args.ref }).catch(() => null);
      } else {
        await zeigen(tabId, E.statusText("tippen", {}));
      }
      if (args.ersetzen && !args.ref) await tasteDruecken(tabId, "Mod+a");
      if (args.text) {
        const text = String(args.text);
        await cdpOderErsatz(tabId, () => senden(tabId, "Input.insertText", { text }),
          () => inhalt(tabId, "ersatz_text", { text }));
      }
      if (args.absenden) await mitNavigation(tabId, () => tasteDruecken(tabId, "Enter"));
      else await inhalt(tabId, "ruhe", { ms: 200, max: 2000 }).catch(() => {});
      // Nicht jedes Feld nimmt getippten Text an: ein Datumsfeld erwartet
      // JJJJ-MM-TT und schluckt Tastaturtext ohne Meldung. Statt Erfolg zu
      // behaupten, wird der Wert passend gesetzt – und der Schritt mit dem
      // Wert aufgezeichnet, den das Feld wirklich hat.
      let geschrieben = args.text ? String(args.text) : "";
      if (args.ref && args.text && vorher && !vorher.geheim) {
        const nachher = await inhalt(tabId, "wert", { ref: args.ref }).catch(() => null);
        if (nachher && nachher.wert === vorher.wert) {
          const typ = (ziel && ziel.typ) || "";
          const passend = typ === "date" || typ === "month" ? datumIso(String(args.text))
            : typ === "time" ? zeitHm(String(args.text))
              : String(args.text);
          const gesetzt = await inhalt(tabId, "wert_setzen", { ref: args.ref, wert: passend }).catch(() => null);
          if (!gesetzt) {
            throw fehler("nicht_uebernommen",
              `Das Feld (type="${typ || "?"}") hat den Text nicht angenommen. ` +
              (typ === "date" || typ === "month" ? "Es erwartet JJJJ-MM-TT, z. B. 2026-03-14. "
                : typ === "time" ? "Es erwartet HH:MM. " : "") +
              "Der Schritt wird nicht aufgezeichnet.");
          }
          geschrieben = passend;
          zustand(tabId).ohneDebugger = true;
        }
      }
      return {
        ziel,
        text: geschrieben || undefined,
        schritt: { art: "fuellen", ziel, ersetzen: !!args.ersetzen, absenden: !!args.absenden },
      };
    }

    case "auswaehlen": {
      const z0 = await inhalt(tabId, "ziel", { ref: args.ref });
      await zeigen(tabId, E.statusText("auswaehlen", z0.ziel));
      const r = z0.rechteck;
      await inhalt(tabId, "overlay", { aktion: "fahren", x: r.left + r.width / 2, y: r.top + r.height / 2 });
      await inhalt(tabId, "overlay", { aktion: "klicken", x: r.left + r.width / 2, y: r.top + r.height / 2 });
      const a = await inhalt(tabId, "auswaehlen", { ref: args.ref, werte: args.werte });
      await inhalt(tabId, "ruhe", { ms: 200, max: 2000 }).catch(() => {});
      return { gewaehlt: a.gewaehlt, schritt: { art: "auswaehlen", ziel: a.ziel, werte: a.gewaehlt } };
    }

    case "haken": {
      const ist = await inhalt(tabId, "haken", { ref: args.ref });
      const soll = args.an !== false;
      let ziel = (await inhalt(tabId, "ziel", { ref: args.ref })).ziel;
      await zeigen(tabId, E.statusText("klicken", ziel));
      if (ist.an !== soll) {
        await mitNavigation(tabId, async () => { ziel = await klickenAuf(tabId, args.ref, {}); });
      }
      const danach = await inhalt(tabId, "haken", { ref: args.ref });
      return { an: danach.an, schritt: { art: "haken", ziel, an: soll } };
    }

    case "taste": {
      await zeigen(tabId, E.statusText("taste", { text: args.tasten }));
      if (args.ref) await inhalt(tabId, "fokus", { ref: args.ref, ersetzen: false });
      const wiederholen = Math.max(1, Math.min(50, args.wiederholen || 1));
      await mitNavigation(tabId, async () => {
        for (let i = 0; i < wiederholen; i++) await tasteDruecken(tabId, args.tasten);
      });
      return { schritt: { art: "taste", taste: args.tasten, wiederholen } };
    }

    case "scrollen": {
      await zeigen(tabId, E.statusText("scrollen"));
      if (args.ref) {
        await inhalt(tabId, "ziel", { ref: args.ref });
        return {};
      }
      const info = await inhalt(tabId, "info");
      let x = info.breite / 2;
      let y = info.hoehe / 2;
      if (args.x !== undefined && z.mass) ({ x, y } = E.inSeite(args.x, args.y, z.mass));
      const betrag = Math.max(0.1, Math.min(10, args.betrag ?? 0.8));
      const richtung = args.richtung || "runter";
      const dy = richtung === "runter" ? info.hoehe * betrag : richtung === "hoch" ? -info.hoehe * betrag : 0;
      const dx = richtung === "rechts" ? info.breite * betrag : richtung === "links" ? -info.breite * betrag : 0;
      await senden(tabId, "Input.dispatchMouseEvent", { type: "mouseWheel", x, y, deltaX: dx, deltaY: dy });
      await inhalt(tabId, "ruhe", { ms: 200, max: 2000 }).catch(() => {});
      return {};
    }

    case "warten": {
      await zeigen(tabId, E.statusText("warten"));
      if (args.text) {
        const w = await inhalt(tabId, "warten", { text: args.text, weg: !!args.weg, max: (args.sekunden ?? 10) * 1000 });
        return { erfuellt: w.erfuellt };
      }
      await schlafen(Math.min(30, Math.max(0, args.sekunden ?? 1)) * 1000);
      return { erfuellt: true };
    }

    case "pruefen": {
      await zeigen(tabId, E.statusText("pruefen"));
      const p = await inhalt(tabId, "pruefen", args);
      // Nur eine erfüllte Prüfung gehört in den Test; eine gescheiterte war
      // ein Irrweg und würde den erzeugten Code beim Abspielen umwerfen.
      // Bei `wert` zählt der beobachtete Wert: bei <select> ist `erwartet`
      // womöglich die Beschriftung, `toHaveValue` vergleicht aber den Wert.
      const schritt = p.erfuellt === true
        ? {
          art: "pruefen",
          pruefung: {
            art: args.art,
            erwartet: args.art === "wert" ? String(p.ist) : args.erwartet,
            ziel: p.ziel || null,
          },
        }
        : undefined;
      return { erfuellt: p.erfuellt, ist: p.ist, schritt };
    }

    case "finden":
      return inhalt(tabId, "finden", args);

    case "js": {
      await zeigen(tabId, "führt JavaScript aus");
      const r = await senden(tabId, "Runtime.evaluate", {
        expression: String(args.code), awaitPromise: true, returnByValue: true, userGesture: true,
      }, 15000);
      if (r.exceptionDetails) {
        throw fehler("js_fehler", r.exceptionDetails.exception?.description || r.exceptionDetails.text || "Fehler im Skript");
      }
      return { wert: r.result?.value ?? r.result?.description ?? null };
    }

    case "konsole": {
      await sicherAnhaengen(tabId);
      let liste = z.konsole;
      if (args.nur_fehler) liste = liste.filter((e) => e.art === "error" || e.art === "exception");
      if (args.muster) liste = liste.filter((e) => new RegExp(args.muster, "i").test(e.text));
      const ergebnis = liste.slice(-(args.anzahl || 100));
      if (args.leeren) z.konsole = [];
      return { eintraege: ergebnis };
    }

    case "netzwerk": {
      await sicherAnhaengen(tabId);
      let liste = Array.from(z.netz.values());
      if (args.muster) liste = liste.filter((e) => new RegExp(args.muster, "i").test(e.url));
      const ergebnis = liste.slice(-(args.anzahl || 100));
      if (args.leeren) z.netz.clear();
      return { anfragen: ergebnis };
    }

    case "dialog": {
      if (!z.dialog) return { offen: false };
      const d = z.dialog;
      await senden(tabId, "Page.handleJavaScriptDialog", { accept: args.annehmen !== false, promptText: args.text });
      z.dialog = undefined;
      return { offen: false, war: d };
    }

    case "groesse": {
      if (tab.windowId === undefined) throw fehler("browser", "Kein Fenster.");
      await chrome.windows.update(tab.windowId, { state: "normal", width: args.breite, height: args.hoehe });
      z.mass = undefined;
      return { breite: args.breite, hoehe: args.hoehe };
    }
  }
  throw fehler("unbekannt", `Unbekannter Befehl ${befehl}`);
}

chrome.tabs.onRemoved.addListener((tabId) => {
  zustaende.delete(tabId);
  if (letzterTab === tabId) letzterTab = undefined;
});
