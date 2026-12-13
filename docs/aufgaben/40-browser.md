# 40 – quiver-browser (den eigenen Chromium-Browser sichtbar steuern)

Neues Crate `crates/browser`, Programm `quiver-browser`, dazu die Erweiterung unter
`crates/browser/erweiterung/`. Vorlage zum **Ablesen**: `crates/rea` (eingebetteter Ordner,
Entpacken, Datenordner), `crates/m365` (Unterbefehle als `anmeldung`), `crates/devops`
(Struktur, Attrappe).

Entscheidungen: [docs/adr/0021-browser-steuerung.md](../adr/0021-browser-steuerung.md).
Zum Vergleich: „Claude in Chrome“ hat denselben Aufbau (Store-Erweiterung + Native-Messaging-
Host); wir laden lokal (ADR §2).

## Schnitt (SIMPLE)

Drei Pakete, jedes für sich lauffähig und abnehmbar:

- **B1 – Brücke:** Native Messaging, Socket, Einrichten/Status/Entfernen, `browser_tabs`,
  `browser_navigieren`, `browser_lesen`, `browser_screenshot`. Noch ohne Overlay.
- **B2 – Handeln und sichtbar:** klicken, tippen, Tasten, scrollen, Formular; Tab-Gruppe,
  Leuchtrahmen, Zeiger, Statuszeile mit Stopp; Schreib-Schalter und Sperrliste.
- **B3 – Diagnose:** Konsole, Netzwerk, `browser_warten`, `browser_js` (hinter eigenem
  Schalter).
- **B4 – Aufzeichnen und ausgeben:** jeder Schritt wird mitgeschrieben; auf Wunsch als
  Playwright- oder Selenium-Code (Test oder Skript) ausgegeben.

## Felder im quiver-Fenster

Genau ein Zugang, kein Geheimnis.

| Feld | Art | Standard | Quelle | Zweck |
|---|---|---|---|---|
| `browser` | Auswahl: `automatisch`, `chrome`, `edge`, `brave`, `chromium`, `vivaldi` | `automatisch` | `client` | welcher Browser geöffnet wird; eingetragen wird quiver in jeden installierten Chromium-Browser |
| `write` (Eintrag: `schreiben`) | Schalter | aus | `client` | klicken, tippen, Formulare; ohne ihn nur lesen und navigieren |
| `blocklist` | Text (Domains, Komma) | leer | `server` | Seiten, auf denen das Tool nichts tut (z. B. Bank, Admin-Konsolen) |
| `javascript` | Schalter | aus | `client` | `browser_js` (B3) |
| `record` | Schalter | an | `client` | Schritte der Sitzung im Speicher mitschreiben (B4) |
| `script_folder` | Ordner | leer | `client` | wohin `browser_skript_speichern` schreibt; `browser_als_skript` gibt den Code immer als Antwort |
| `flatpak` | Schalter | aus | `client` | Flatpak-Browser einrichten (ADR §3a): Manifest im Flatpak-Ordner, Startskript mit `flatpak-spawn --host`, `flatpak override --user --talk-name=org.freedesktop.Flatpak <app-id>` |

Eintrag mit `anmeldung = { anmelden: ["einrichten"], status: ["status"], abmelden: ["entfernen"] }`
und `verbindungstest = false`.

## Programm

Unterbefehle:

- *(ohne)* – MCP über stdio. Beim Start: Manifest für den gewählten Browser prüfen und mit
  `current_exe()` neu schreiben, Socket öffnen, Token schreiben.
- `native-host <herkunft>` – vom Browser gestartet. Herkunft gegen die feste ID prüfen
  (sonst Exit 1 ohne Ausgabe), mit dem Socket verbinden, Token senden, Nachrichten in beide
  Richtungen weiterreichen. Rahmen: 4 Byte Länge (native Byte-Reihenfolge) + UTF-8-JSON,
  höchstens 1 MiB vom Host zum Browser.
- `einrichten`, `status`, `entfernen` – wie ADR §5.
- `eintrag` – wie jedes Tool.

Orte der Manifeste (Name `quiver_browser`), als **Datentabelle** in `src/orte.rs`, nicht als
verstreute `cfg`:

| Browser | Linux | macOS | Windows (`HKCU\…\NativeMessagingHosts\quiver_browser`) |
|---|---|---|---|
| chrome | `~/.config/google-chrome/NativeMessagingHosts` | `~/Library/Application Support/Google/Chrome/NativeMessagingHosts` | `Software\Google\Chrome` |
| edge | `~/.config/microsoft-edge/NativeMessagingHosts` | `~/Library/Application Support/Microsoft Edge/NativeMessagingHosts` | `Software\Microsoft\Edge` |
| brave | `~/.config/BraveSoftware/Brave-Browser/NativeMessagingHosts` | `~/Library/Application Support/BraveSoftware/Brave-Browser/NativeMessagingHosts` | **prüfen** |
| chromium | `~/.config/chromium/NativeMessagingHosts` | `~/Library/Application Support/Chromium/NativeMessagingHosts` | `Software\Chromium` |
| vivaldi | `~/.config/vivaldi/NativeMessagingHosts` | `~/Library/Application Support/Vivaldi/NativeMessagingHosts` | **prüfen** |

Flatpak (Linux): erst nativ suchen, dann `flatpak info <app-id>` (`com.google.Chrome`,
`com.microsoft.Edge`, `com.brave.Browser`, `org.chromium.Chromium`,
`com.vivaldi.Vivaldi`). Ist nur das Flatpak da, gilt ADR §3a: Manifest unter
`~/.var/app/<app-id>/config/<browser-ordner>/NativeMessagingHosts/`, Startskript, Override –
nur mit `flatpak_freigeben`, sonst ein Satz mit Schalter und Preis. Geöffnet wird der Browser
mit `flatpak run <app-id> chrome://extensions`. Snap (`/snap/…`): erkennen und melden.

## Werkzeuge

Jede Seite bekommt beim Lesen **Referenzen** (`r12`) für ihre bedienbaren Elemente; klicken
und tippen nehmen eine Referenz oder Koordinaten. Antworten sind Text, gekürzt, mit dem
Tab-Namen davor.

Lesend (`read_only_hint`):

| Werkzeug | Was |
|---|---|
| `browser_status` | Browser, Erweiterung verbunden?, Version, Schalter |
| `browser_tabs` | Tabs der Gruppe „quiver“ (ID, Titel, URL, aktiv) |
| `browser_lesen` | eigener DOM-Spaziergang im Seitenkontext (`erweiterung/lib/seitenleser.js`): eine Zeile je Element, stabile Marken `r<N>`, verborgene Geheimfelder; `filter` (`alle`/`bedienbar`), `tiefe`, `ref` (Teilbaum), `max_zeichen` |
| `browser_text` | Seitentext (lesbarer Inhalt), `max_zeichen` |
| `browser_screenshot` | PNG (MCP-Bildinhalt), optional ein Element |
| `browser_konsole` (B3) | Konsolenmeldungen seit dem letzten Aufruf, Filter Stufe/Text |
| `browser_netzwerk` (B3) | Anfragen (Methode, URL, Status, Dauer), ohne Rümpfe und ohne `Cookie`/`Authorization` |

Verändernd (`destructive_hint`):

| Werkzeug | Was | Schalter |
|---|---|---|
| `browser_navigieren` | URL im Tab der Gruppe öffnen, neuen Tab anlegen, zurück/vor | – |
| `browser_tab_uebernehmen` | einen Tab des Users in die Gruppe holen (Titel muss passen) | – |
| `browser_klicken` | Referenz oder x/y; Zeiger-Animation, dann `Input.dispatchMouseEvent` | `schreiben` |
| `browser_tippen` | Text in Referenz; `Input.insertText` / Tastenereignisse | `schreiben` |
| `browser_taste` | Tasten und Kürzel (`Enter`, `Mod+A`) | `schreiben` |
| `browser_scrollen` | Seite oder Element | – |
| `browser_formular` | mehrere Felder auf einmal; **schickt nicht ab** | `schreiben` |
| `browser_warten` (B3) | auf Text, Element oder Navigation, höchstens 30 s | – |
| `browser_js` (B3) | Ausdruck im Tab auswerten | `javascript` |

## Erweiterung (`crates/browser/erweiterung/`)

- `manifest.json` (MV3): `key` (fest, ADR §2), Berechtigungen `debugger`, `tabs`, `tabGroups`,
  `scripting`, `nativeMessaging`, `storage`, Host-Berechtigung `<all_urls>`.
- `hintergrund.js` (Service Worker): Verbindung zum Native Host halten (MV3 beendet Worker:
  `connectNative` hält ihn wach; nach Abbruch neu verbinden mit Rückoff), Anfragen
  ausführen, `chrome.debugger` nur für die Dauer eines Aufrufs + 10 s anhängen.
- `overlay.js` (Content-Script, Shadow DOM, **fertig als Prototyp**): Rahmen, Zeiger mit
  Schild, Klick-Ring, Markierung, Leiste mit Stopp. Der Zeiger fährt **ursächlich**:
  `overlay.fahren()` erfüllt sich erst bei Ankunft, dann folgt der CDP-Klick.
  Vorführung ohne Erweiterung: `erweiterung/demo/index.html`.
- `popup.html`: verbunden ja/nein, Version, „Freigeben“ nach einem Stopp.
- `lib/*.js`: reine Funktionen (Baum kürzen, Referenzen, Aktion → CDP-Befehle), getestet mit
  `node --test`.
- Farben und Maße als CSS-Variablen aus `tokens/` (beim Bauen erzeugt, nicht von Hand).

## B4 – Aufzeichnen und als Test oder Skript ausgeben

**Immer mitschreiben, nur auf Wunsch ausgeben.** Oft merkt man erst hinterher, dass ein
Ablauf gut war. Darum schreibt jede Sitzung ihre Schritte mit (Schalter `aufzeichnen`,
Standard an):

- **Nur im Speicher** des MCP-Prozesses, Ringpuffer mit höchstens 500 Schritten. Keine
  Datei; Ende der Sitzung oder „Stopp“ leert ihn. Gespeichert wird nur, was ausgegeben wird.
- **Geheimes wird nie gemerkt:** Eingaben in Felder, die der Seitenleser verbirgt (Passwort,
  Einmalcode, Karte), stehen schon im Puffer als Platzhalter (`PASSWORT_1`).
- **Die KI erfährt es aus den `instructions` des MCP-Servers:** „Jeder Schritt wird
  mitgeschrieben; mit `browser_als_skript` gibst du ihn als Playwright- oder Selenium-Code
  aus. Mit `browser_pruefen` setzt du Prüfungen, mit `browser_abschnitt` den Anfang eines
  sauberen Ablaufs.“

Ein Schritt im Puffer:

```json
{ "art": "fuellen", "url": "https://…/anfrage", "wert": "Kim Berger",
  "ziel": { "testid": null, "rolle": "textbox", "name": "Name", "label": "Name",
            "platzhalter": "Vor- und Nachname", "css": "#name", "eindeutig": true } }
```

Arten: `oeffnen`, `klicken`, `fuellen`, `auswaehlen`, `haken`, `taste`, `pruefen`, `abschnitt`.

**Selektor nach Güte** (bestimmt beim Klick, im Seitenkontext; `eindeutig` heißt: passt auf
genau ein Element):

1. `data-testid` / `data-test` / `data-cy`
2. Rolle + Name (`getByRole`)
3. Label, dann Platzhalter
4. CSS – aber **nie** erzeugte IDs (Muster wie `__xmlview3--button12`, `ember123`,
   `:r1:`, lange Hex-/Zahlenfolgen; UI5/BTP!), dann lieber ein Pfad aus stabilen Attributen.

Ist der beste Selektor nicht eindeutig, steht im Code ein Kommentar `// TODO: nicht eindeutig`.

Werkzeuge:

| Werkzeug | Was | Hinweis |
|---|---|---|
| `browser_pruefen` | Prüfung setzen und **sofort** prüfen: Text sichtbar, Element sichtbar, URL enthält, Feld hat Wert | `read_only_hint` |
| `browser_abschnitt` | benannter Anfang; Ausgabe nimmt standardmäßig den letzten Abschnitt | – |
| `browser_aufzeichnung` | die Schritte als Liste (zum Nachsehen) | `read_only_hint` |
| `browser_als_skript` | `format`: `playwright` \| `selenium`; `art`: `test` \| `skript`; `name`; `ab_abschnitt` | schreibt nur mit `skript_ordner` |
| `browser_skript_abspielen` | die Aufzeichnung im Browser erneut abspielen, sichtbar mit Zeiger | `destructive_hint`, `schreiben` |

Ausgabe:

| `art` | Playwright (TypeScript) | Selenium (Python) |
|---|---|---|
| `test` | `@playwright/test`, Prüfungen als `expect(…)` | `pytest`, Prüfungen als `assert`, explizite Waits (`WebDriverWait`) |
| `skript` | eigenständiges Node-Skript; getippte Werte werden **Parameter** (Umgebung oder `--name wert`); stoppt beim ersten Fehler | eigenständiges Python-Skript, `argparse`, ebenso |

Geheime Platzhalter werden zu `process.env.PASSWORT_1` bzw. `os.environ["PASSWORT_1"]`; der
Kopf des Skripts listet, welche Variablen es braucht.

**Grenzen:** eine lineare Aufzeichnung wie `playwright codegen` – keine Schleifen oder
Bedingungen. Für BTP und andere Plattformen mit CLI/API (`btp`-CLI) ist das Skript der Weg
für das, was es dort nicht gibt, nicht der Ersatz für die Schnittstelle.

**Tests:** Ausgeber als reine Funktionen (Schritte → Code) mit festen Erwartungsdateien je
Format/Art; Selektor-Güte mit Seiten-Attrappen (testid, Rolle, UI5-ID); der erzeugte
Playwright-Test läuft im Rauchtest gegen die Vorführseite.

## Stabilität (CDP-Schicht im Service Worker)

Hier liegt der eigentliche Aufwand. Jeder Punkt hat einen Test gegen die Attrappe.

| Problem | Verhalten |
|---|---|
| Debugger wird abgehängt (DevTools, andere Erweiterung) | `senden_mit_wiederanhaengen`: erkennt „not attached“/„detached while handling“, hängt **einmal** neu an (parallele Anhänge zusammengefasst), sendet genau einmal erneut |
| Seite wechselt mitten in der Aktion die Domain | Domain vor und nach jedem Befehl vergleichen; sonst `domain_gewechselt` mit „könnte schon ausgeführt sein“ |
| Hintergrund-Tab rendert nicht | vor dem Screenshot wecken (`Emulation.setFocusEmulationEnabled`, notfalls Mini-Screenshot), höchstens drei Versuche |
| Hänger/Absturz | jede CDP-Anfrage mit Frist (5 s), Meldung nennt Befehl und Tab: `cdp_zeitueberschreitung` |
| `alert`/`confirm`/`prompt` blockiert Eingaben | `Page.javascriptDialogOpening` beobachten; offener Dialog wird gemeldet (`dialog_offen` mit Text) und nur auf Anweisung beantwortet |
| `beforeunload` | gemeldet wie ein Dialog, Frist, Ergebnis `abgelehnt`/`verlassen` |
| Element verschwunden | `ref_veraltet` mit „Seite neu lesen“ (Seitenleser, WeakRef) |
| Seite bewegt sich vor dem Klick | Zeiger fährt, dann Ziel **neu** berechnen (`seitenleser.ziel`), bei Abweichung nachfahren; erst dann `Input.dispatchMouseEvent` |
| Klick trifft etwas anderes | Treffer-Prüfung mit `elementFromPoint` (durch offene Shadow-Roots, höchstens 20 Ebenen): stimmt das Ziel nicht, `ziel_verdeckt` statt Klick |
| Koordinaten außerhalb | Koordinaten gelten im Rahmen des **letzten Screenshots**; Umrechnung an genau einer Stelle (`screenshot → viewport`), außerhalb: `koordinate_ausserhalb` |

**Fester Fehlerwortschatz:** `ref_veraltet`, `domain_gewechselt`, `cdp_zeitueberschreitung`,
`dialog_offen`, `ziel_verdeckt`, `koordinate_ausserhalb`, `seite_gesperrt`,
`schreiben_aus`, `angehalten`, `erweiterung_fehlt`. Jede Antwort mit Fehler beginnt mit dem
Code; der Agent kann darauf reagieren, statt zu raten.

**Nach jeder Aktion warten statt schlafen:** bis die Navigation steht oder 300 ms keine
DOM-Änderung (MutationObserver), höchstens 5 s; die Antwort sagt, was passiert ist
(`navigiert`, `geaendert`, `unveraendert`).

**Screenshots:** JPEG, Güte 75, verkleinert auf höchstens 1568 px Kantenlänge; der Rahmen
(`viewport` und `screenshot`-Größe, `dpr`) wird je Tab gemerkt.

**`browser_stapel`:** mehrere Aufrufe in einem, nacheinander, Abbruch beim ersten Fehler;
Koordinaten beziehen sich auf den Screenshot **vor** dem Stapel.

## Sicherheit

- Der Agent sieht und steuert **nur** Tabs der Gruppe „quiver“.
- `sperrliste`: navigieren dorthin wird abgelehnt; ein Tab, der dorthin weiterleitet, wird
  nicht gelesen und nicht bedient. Prüfung im Programm **und** in der Erweiterung.
- Ohne `schreiben` lehnt das Programm verändernde Aufrufe ab, bevor sie die Erweiterung
  erreichen.
- Keine Cookies, keine `Authorization`-Köpfe, keine Passwortfelder (`type=password` wird im
  Baum als `[Passwort]` ohne Wert gezeigt) in Antworten oder Log.
- Socket und Token: siehe ADR §3. Die Herkunft im Native-Host-Modus ist Pflicht.

## Tests

- **Unit:** Native-Messaging-Rahmen (Länge, Grenzen, kaputte Eingabe), Manifest-Orte je
  Plattform (als Daten), Sperrliste, Schalter, Kürzen.
- **Integration gegen eine Attrappe:** ein Test-Peer spielt die Erweiterung am Socket und
  beantwortet CDP-artige Anfragen; geprüft werden die Werkzeuge vom MCP-Aufruf bis zur
  Antwort. Ein zweiter Test startet `quiver-browser native-host` als Kindprozess und spricht
  das Rahmenformat über stdin/stdout.
- **JS:** `node --test crates/browser/erweiterung/tests/*.test.js` (auch in der CI).
- **Rauchtest (CI, später):** Chromium (nicht Marken-Chrome) mit `--load-extension` headless,
  eine lokale Testseite, `navigieren` → `lesen` → `klicken`.

## Stand (2026-12-13)

B1–B4 sind gebaut (`crates/browser`). Abweichungen vom Plan: ADR 0021, „Nachtrag“.
Geprüft: Prüfbefehl, `node --test`, Integration (echter Host als Prozess mit einer Attrappe
der Erweiterung; Server mit Attrappen-Kanal) und ein Durchlauf von Hand mit Chromium 158
headless, geladener Erweiterung und echtem Native Host: öffnen, lesen, tippen (auch
Passwort), auswählen, anhaken, Screenshot, klicken, prüfen, Playwright- und Selenium-Code,
Abspielen. Nicht geprüft: Windows, macOS, Flatpak, sichtbares Fenster mit Stopp – siehe
unten und `docs/offen.md`.

## Abnahmekriterien

- [x] Prüfbefehl grün, dazu `node --test` für die Erweiterung.
- [ ] Am echten Gerät: Knopf im quiver-Fenster → Browser öffnet die Erweiterungsseite, Pfad
      liegt in der Zwischenablage, nach „Entpackte Erweiterung laden“ zeigt quiver
      „verbunden“.
- [ ] Ein Agent öffnet eine Seite, liest sie, klickt einen Link – im Browser sichtbar mit
      Tab-Gruppe, Rahmen und Zeiger; Stopp hält ihn an.
- [ ] Dasselbe mit einem Flatpak-Chrome (`com.google.Chrome`) und `flatpak_freigeben`;
      `entfernen` nimmt die Freigabe wieder zurück.
- [ ] B4: Ein Agent füllt die Vorführseite aus, setzt eine Prüfung und gibt einen
      Playwright-Test aus, der ohne Änderung grün läuft; dasselbe als Selenium-Skript mit
      Parametern. Kein Passwort im erzeugten Code. *(Code erzeugt und auf Syntax geprüft,
      kein Passwort darin; ein Lauf mit installiertem Playwright/Selenium steht aus.)*
- [ ] Nach einem Update von quiver-tools meldet `status` „Erweiterung neu laden“, und ein
      Klick auf „Neu laden“ genügt.
- [x] Kein Cookie, Token oder Passwort in Antwort, Log oder Testausgabe (Tests prüfen das
      Passwort in Aufzeichnung, Code und Abspielbericht).
- [x] `docs/tools/browser.md`, `README.md` (Tabelle), `docs/offen.md` (Flatpak/Snap,
      Brave/Vivaldi unter Windows) angepasst.
