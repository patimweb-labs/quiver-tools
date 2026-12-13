# 0021 – Browser-Steuerung: lokale Erweiterung, Native Messaging, sichtbar gesteuert

> Stand: 2026-12-13. Aufgabe: [docs/aufgaben/40-browser.md](../aufgaben/40-browser.md).
> Baut auf [0002-zugang-ueber-quiver-felder.md](0002-zugang-ueber-quiver-felder.md) und
> §7 aus [0020-dynamics-ueber-dataverse.md](0020-dynamics-ueber-dataverse.md) (`anmeldung` im
> Eintrag) auf.

## Kontext

`quiver-browser` soll einem Agenten den **eigenen** Chromium-Browser des Users geben
(Chrome, Edge, Brave, Chromium, Vivaldi), mit dessen Anmeldungen und Cookies. Der User soll
**sehen**, was der Agent tut, und ihn jederzeit anhalten können. Die Einrichtung soll im
quiver-Fenster ein Knopf sein.

Vier Fragen:

1. **Wie kommt das Tool an den Browser?** Remote-Debugging-Port, ein eigener
   Playwright-Browser oder eine Erweiterung?
2. **Wie kommt die Erweiterung in den Browser?** Store, Richtlinie oder lokal?
3. **Wie reden MCP-Prozess und Erweiterung miteinander?**
4. **Wie sieht der User, was passiert?**

## Entscheidung

### 1. Eine Erweiterung im Browser des Users, gesteuert über `chrome.debugger`

- **Kein `--remote-debugging-port`.** Chrome nimmt den Schalter seit 136 für das
  Standardprofil nicht mehr an; ein offener Port wäre außerdem für jeden lokalen Prozess
  eine Fernsteuerung mit allen Sitzungen des Users.
- **Kein eigener Playwright-Browser.** Er hätte weder Anmeldungen noch Erweiterungen des
  Users, und genau die sind der Grund für das Tool.
- **Die Erweiterung (Manifest V3)** steuert über `chrome.debugger` (Chrome DevTools
  Protocol je Tab): echte Maus- und Tastaturereignisse (`Input.dispatch*`, `isTrusted`),
  Screenshots, Konsole, Netzwerk.
- **Gelesen wird mit einem eigenen DOM-Spaziergang**, nicht mit
  `Accessibility.getFullAXTree`: schneller, in allen Chromium-Browsern gleich, und mit
  **stabilen Marken** je Element (WeakMap/WeakRef), sodass `r7` über mehrere Lesevorgänge
  derselbe Knopf bleibt. Preis: was nur im AXTree steht (Live-Regionen, berechnete Rollen
  von Web-Components), sieht der Leser nicht. Dazu `tabs`, `tabGroups`,
  `scripting`, `nativeMessaging`, `storage`.

Eine Erweiterung für alle Chromium-Browser – dieselben APIs. Firefox und Safari sind nicht
Teil dieses Schritts (`chrome.debugger` fehlt dort).

### 2. Lokal geladen („Entpackte Erweiterung laden“), kein Store

Der User lädt die Erweiterung **einmal** selbst: Entwicklermodus an, „Entpackte Erweiterung
laden“, Ordner wählen. Kein Chromium-Browser lässt sich eine Erweiterung still unterschieben
(Schutz gegen Schadsoftware), und `--load-extension` gilt im Marken-Chrome seit 137 nicht
mehr.

quiver übernimmt alles andere (Knopf „Einrichten“, siehe §5): Ordner bereitstellen, Pfad in
die Zwischenablage, die Erweiterungsseite des gewählten Browsers öffnen, warten, bis sich die
Erweiterung meldet.

**Feste Erweiterungs-ID über `key`.** Das Manifest trägt einen öffentlichen Schlüssel; damit
hat die entpackte Erweiterung auf jedem Gerät und nach jedem Update **dieselbe** ID, und das
Native-Messaging-Manifest kann sie in `allowed_origins` fest nennen. Der private Schlüssel
wird nicht gebraucht (nur zum Packen einer `.crx`) und liegt nirgends im Repo.

**Store und Firmenrichtlinie** (`ExtensionInstallForcelist`) bleiben möglich: dieselbe
Erweiterung, dieselbe ID. Sie sind ein späterer Schritt, kein Teil dieser Entscheidung.

### 3. Zwei Prozesse, eine Brücke

Der Browser startet seinen Native-Messaging-Host **selbst**; quiver startet den MCP-Prozess.
Das sind zwei Prozesse desselben Programms:

```
quiver ──stdio/MCP──▶ quiver-browser            (MCP-Server)
                          ▲
                          │ lokaler Socket (Unix-Socket / Named Pipe), 0700, Einmal-Token
                          ▼
Browser ──stdio──▶ quiver-browser native-host   (Native Messaging: 4 Byte Länge + JSON)
                          ▲
                          │ chrome.runtime.connectNative
                          ▼
                    Erweiterung (Service Worker)
```

- **Native-Host-Modus:** Chrome ruft das Programm mit der Herkunft
  `chrome-extension://<id>/` als Argument auf. Der Modus prüft sie gegen die feste ID und
  leitet Nachrichten nur weiter; er trifft keine Entscheidung.
- **Socket** im Datenordner des Tools (`$QUIVER_TOOL_DATA/browser.sock`, unter Windows eine
  Named Pipe mit DACL nur für den User), dazu ein zufälliges Token je MCP-Start in einer
  `0600`-Datei daneben. Der Native Host liest es und muss es als erste Nachricht senden.
- **Kein offener TCP-Port.**

**Das Manifest folgt dem Programm.** quiver legt Programme unter
`tools/<name>/<sha256>/` ab; der Pfad ändert sich mit jedem Update. Darum schreibt jeder
Start des MCP-Prozesses das Native-Messaging-Manifest (Linux/macOS: JSON-Datei je Browser,
Windows: JSON-Datei plus `HKCU`-Schlüssel je Browser) mit `current_exe()` neu, wenn es nicht
mehr stimmt.

### 3a. Flatpak-Browser (Linux) über `flatpak-spawn --host`

Unter Fedora und anderen Distributionen laufen Chrome, Edge und Brave oft als Flatpak
(`com.google.Chrome`, `com.microsoft.Edge`, `com.brave.Browser`, `org.chromium.Chromium`). Ein
Flatpak-Browser liest Native-Messaging-Manifeste nur in seinem eigenen Ordner
(`~/.var/app/<app-id>/config/<browser>/NativeMessagingHosts/`) und darf kein Programm
außerhalb der Sandbox starten.

`einrichten` unterstützt das, **wenn der Schalter `flatpak_freigeben` an ist**:

1. Das Manifest kommt in den Ordner des Flatpaks und zeigt auf ein Startskript
   `$QUIVER_TOOL_DATA/flatpak-host.sh`, das
   `flatpak-spawn --host <current_exe> native-host "$@"` ausführt.
2. Einmalig `flatpak override --user --talk-name=org.freedesktop.Flatpak <app-id>` –
   ohne root, nur für diesen User und diesen Browser. `entfernen` nimmt die Freigabe mit
   `flatpak override --user --reset` **nur** für diesen Schlüssel zurück (die übrigen
   Overrides des Users bleiben).

Ohne den Schalter meldet `einrichten` den Flatpak-Browser mit einem Satz, der Schalter und
Preis nennt. Snap-Browser: erkennen und melden (kein Gegenstück zu `flatpak-spawn`).

### 4. Sichtbar gesteuert

Die Erweiterung zeigt, solange ein Agent arbeitet:

- eine **Tab-Gruppe „quiver“** (eigene Farbe). Der Agent öffnet und steuert **nur** Tabs in
  dieser Gruppe; ein Tab außerhalb wird erst mit `browser_tab_uebernehmen` Teil davon;
- einen **leuchtenden Rahmen** um die Seite (Overlay aus dem Content-Script, Shadow DOM,
  `pointer-events: none`);
- einen **sichtbaren Zeiger**, der zum Ziel gleitet, mit Klick-Puls und kurz markiertem
  Element. Das Werkzeug wartet die Animation ab (höchstens 400 ms), damit man folgen kann;
- eine **Statuszeile** am Rand („quiver: klickt ‚Anmelden‘“) mit **Stopp**. Stopp trennt
  `chrome.debugger`, beendet die laufende Anfrage mit „vom User angehalten“ und sperrt
  weitere Aufrufe, bis der User im Popup der Erweiterung wieder freigibt.

Die Farben kommen aus den Tokens (`tokens/`), nicht aus der Erweiterung (AGENTS.md §2.6):
ein Build-Schritt schreibt sie als CSS-Variablen in die Erweiterung.

**Was sich nicht verbergen lässt:** Solange `chrome.debugger` an einem Tab hängt, zeigt der
Browser den Balken „‚quiver‘ debuggt diesen Browser“. Das ist gut so; die Erweiterung hängt
sich nur für die Dauer eines Aufrufs an und löst sich nach 10 s Ruhe wieder.

### 5. Der Knopf: `anmeldung` als „Einrichten / Status / Entfernen“

Der Eintrag trägt den Block `anmeldung` (ADR 0020 §7), das quiver-Fenster zeigt dafür den
Knopf – ohne Änderung am Client:

| Befehl | Was er tut | Exit |
|---|---|---|
| `einrichten` (als `anmelden`) | Erweiterung nach `$QUIVER_TOOL_DATA/erweiterung/<version>/` entpacken, Manifest für den gewählten Browser schreiben, Pfad in die Zwischenablage, `<browser> chrome://extensions` öffnen, bis zu 5 min warten, bis sich die Erweiterung über die Brücke meldet | 0 = verbunden |
| `status` | meldet sich eine Erweiterung mit passender Version? (ohne Browser zu öffnen) | 0 / 1 |
| `entfernen` (als `abmelden`) | Native-Messaging-Manifeste und Registry-Schlüssel entfernen; die Erweiterung selbst entfernt der User im Browser | 0 |

Ist die Erweiterung **älter** als das Programm (Update von quiver-tools), meldet `status`
Exit 1 mit „Erweiterung neu laden“. Ein Klick auf „Neu laden“ in `chrome://extensions` reicht,
weil der Ordner gleich bleibt (`erweiterung/aktuell` zeigt auf die neue Version).

### 6. Die Erweiterung ist JavaScript ohne Build-Werkzeugkette

Eine Erweiterung ist JavaScript; das ist die Ausnahme von „Tools sind Rust“. Sie bleibt
**klein und ohne npm-Abhängigkeiten**: reines ES-Modul-JavaScript, mit `// @ts-check` und
JSDoc-Typen. Die Logik, die man testen will (Aktionen in CDP-Befehle übersetzen, Baum kürzen,
Referenzen vergeben), steht in reinen Funktionen mit `node --test`. Das Rust-Programm bettet
den Ordner beim Bauen ein (`include_dir`), wie `quiver-rea` sein Archiv.

## Preis

- **Ein Handgriff bleibt.** Entwicklermodus und „Entpackte Erweiterung laden“ macht der User
  einmal je Browser selbst. Chrome erinnert bei entpackten Erweiterungen gelegentlich daran,
  dass der Entwicklermodus an ist.
- **Der Debugger-Balken** ist zu sehen, solange gesteuert wird.
- **Flatpak-Freigabe schwächt die Sandbox.** Mit `--talk-name=org.freedesktop.Flatpak` darf
  der Browser über `flatpak-spawn --host` Befehle auf dem Rechner starten – nicht nur
  `quiver-browser`. Darum ein eigener Schalter (Standard aus) und eine Rücknahme in
  `entfernen`. Snap-Browser bleiben außen vor.
- **Windows-Registry-Pfade von Brave und Vivaldi** sind nicht verifiziert (Chrome und Edge
  sind dokumentiert). Vor der Abnahme einmal am echten Gerät prüfen.
- **Mehr Rechte als jede andere quiver-Erweiterung:** ein Agent mit diesem Tool handelt mit
  den Sitzungen des Users. Darum Schreib-Schalter, Sperrliste und Tab-Gruppe (Aufgabe 40,
  „Sicherheit“).
- **JavaScript im Repo** (§6) – klein gehalten, mit Tests, ohne npm.

## Nachtrag: Umsetzung (2026-12-13)

Wo die Umsetzung vom Plan oben abweicht, und warum:

- **Ein fester eigener Ordner statt `$QUIVER_TOOL_DATA/erweiterung/<version>/`.** Die
  Erweiterung liegt unter `~/.local/share/quiver-browser/erweiterung` (macOS:
  `~/Library/Application Support/…`, Windows: `%LOCALAPPDATA%\…`). Der Pfad bleibt über
  Updates gleich, ohne Verweis `aktuell`; beim MCP-Start zieht `quiver-browser` Dateien und
  Manifest-Pfad nach (`einrichten::auffrischen`), im Browser genügt „Neu laden“.
- **`einrichten` wartet nicht und schreibt nicht in die Zwischenablage.** Es gibt den Ordner
  und die drei Handgriffe aus (quiver zeigt die Ausgabe) und öffnet die Erweiterungsseite;
  ob die Erweiterung geladen ist, sagt `status`. Ein Befehl, der fünf Minuten blockiert,
  passt nicht zum Knopf, und eine Zwischenablage für alle drei Systeme wäre eine eigene
  Abhängigkeit.
- **Treffpunkt:** Unix-Socket (Linux, macOS) bzw. Named Pipe je Host-Prozess (Windows,
  `quiver-browser-<user>-<pid>`); `bruecke.json` nennt den tatsächlichen Namen samt Token.
  Ist ein Socket-Pfad länger als `sun_path` erlaubt, weicht der Host auf einen kurzen Namen im
  Temp-Ordner aus.
- **§6:** klassische Skripte statt ES-Module (Inhaltsskripte können keine Module laden; der
  Service Worker nutzt `importScripts`), eingebettet je Datei mit `include_bytes!` statt
  `include_dir`. Ein Test prüft, dass jede Datei, die Manifest, Popup oder Service Worker
  laden, eingebettet ist.
- **Feldnamen englisch** (Konvention für neue Werkzeuge, `docs/environment.md`):
  `browser`, `write` (im Eintrag `schreiben`), `blocklist`, `javascript`, `record`,
  `script_folder`, `flatpak`.
- **Werkzeuge:** `browser_navigieren` heißt `browser_oeffnen` (plus `browser_tab_neu`),
  `browser_formular` ist `browser_stapel` (beliebige Schritte statt nur Felder).
  `browser_tab_uebernehmen` ist nicht gebaut (`docs/offen.md`).
- **Der Knopf heißt im quiver-Fenster „Anmelden“**, weil der Client den Vertrag `anmeldung`
  so beschriftet. Eine eigene Beschriftung braucht eine Änderung im Client (`docs/offen.md`).

