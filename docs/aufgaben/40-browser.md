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

## Felder im quiver-Fenster

Genau ein Zugang, kein Geheimnis.

| Feld | Art | Standard | Quelle | Zweck |
|---|---|---|---|---|
| `browser` | Auswahl: `chrome`, `edge`, `brave`, `chromium`, `vivaldi` | `chrome` | `client` | welcher Browser eingerichtet und geöffnet wird |
| `schreiben` | Schalter | aus | `client` | klicken, tippen, Formulare; ohne ihn nur lesen und navigieren |
| `sperrliste` | Text (Domains, Komma) | leer | `server` | Seiten, auf denen das Tool nichts tut (z. B. Bank, Admin-Konsolen) |
| `javascript` | Schalter | aus | `client` | `browser_js` (B3) |
| `flatpak_freigeben` | Schalter | aus | `client` | Flatpak-Browser einrichten (ADR §3a): Manifest im Flatpak-Ordner, Startskript mit `flatpak-spawn --host`, `flatpak override --user --talk-name=org.freedesktop.Flatpak <app-id>` |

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
| `browser_lesen` | Barrierefreiheitsbaum des Tabs (CDP `Accessibility.getFullAXTree`), gekürzt, mit Referenzen; optional nur sichtbarer Bereich, `max_zeichen` |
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
- `overlay.js` (Content-Script, Shadow DOM): Rahmen, Zeiger, Statuszeile, Stopp.
- `popup.html`: verbunden ja/nein, Version, „Freigeben“ nach einem Stopp.
- `lib/*.js`: reine Funktionen (Baum kürzen, Referenzen, Aktion → CDP-Befehle), getestet mit
  `node --test`.
- Farben und Maße als CSS-Variablen aus `tokens/` (beim Bauen erzeugt, nicht von Hand).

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
- **JS:** `node --test crates/browser/erweiterung/lib`.
- **Rauchtest (CI, später):** Chromium (nicht Marken-Chrome) mit `--load-extension` headless,
  eine lokale Testseite, `navigieren` → `lesen` → `klicken`.

## Abnahmekriterien

- [ ] Prüfbefehl grün, dazu `node --test` für die Erweiterung.
- [ ] Am echten Gerät: Knopf im quiver-Fenster → Browser öffnet die Erweiterungsseite, Pfad
      liegt in der Zwischenablage, nach „Entpackte Erweiterung laden“ zeigt quiver
      „verbunden“.
- [ ] Ein Agent öffnet eine Seite, liest sie, klickt einen Link – im Browser sichtbar mit
      Tab-Gruppe, Rahmen und Zeiger; Stopp hält ihn an.
- [ ] Dasselbe mit einem Flatpak-Chrome (`com.google.Chrome`) und `flatpak_freigeben`;
      `entfernen` nimmt die Freigabe wieder zurück.
- [ ] Nach einem Update von quiver-tools meldet `status` „Erweiterung neu laden“, und ein
      Klick auf „Neu laden“ genügt.
- [ ] Kein Cookie, Token oder Passwort in Antwort, Log oder Testausgabe.
- [ ] `docs/tools/browser.md`, `README.md` (Tabelle), `docs/offen.md` (Flatpak/Snap,
      Brave/Vivaldi unter Windows) angepasst.
