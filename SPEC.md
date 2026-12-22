# SPEC – quiver-tools

> Stand: Entwurf 1, 2026-11-23 (Aufgabe 03). Jede Festlegung mit Begründung und Preis.

## 1. Zweck

Eigene MCP-Tools für die [mcp-quiver](https://github.com/patimweb-labs/mcp-quiver)-Bibliothek, in Rust,
als Nachfolger der pi-Erweiterungen `pi-outline-wiki`, `pi-email`, `pi-ssh`, `pi-abap-fs` und
`pi-azure-devops`.
Jedes Tool ist ein eigenes Programm (MCP über stdio); alle teilen sich einen Kern.

| Tool | Programm | Vorlage | Reihenfolge |
|---|---|---|---|
| Outline-Wiki | `quiver-outline` | `~/Documents/Workspaces/pi-outline-wiki` | 1 |
| E-Mail (IMAP/SMTP) | `quiver-email` | `~/Documents/Workspaces/pi-email` | 2 |
| SSH/SFTP | `quiver-ssh` | `~/Documents/Workspaces/pi-ssh` | 3 |
| ABAP (SAP ADT) | `quiver-abap` | `~/Documents/Workspaces/pi-abap-fs` | 4 |
| Azure DevOps | `quiver-devops` | `~/Documents/Workspaces/pi-azure-devops` | 5 |
| Dynamics 365 (Dataverse) | `quiver-dynamics` | Dataverse-Web API (neu), Anmeldung aus `crates/m365-anmeldung` | 39 |
| Browser (Chromium) | `quiver-browser` | eigene Erweiterung, Native Messaging, CDP (ADR 0021) | 40 |
| Tonfeder (Gespräche) | `quiver-tonfeder` | Vermittler zum lokalen MCP-Server der Tonfeder-App (`127.0.0.1:29813`), nur lesend | – |
| Web (lesen und suchen) | `quiver-web` | Referenz-Server `fetch` (modelcontextprotocol/servers), Suche über SearXNG oder Brave (ADR 0022) | 41 |
| Power BI | `quiver-powerbi` | Vermittler zu Microsofts MCP-Servern Fabric IQ (lesen) und Power BI Authoring (Modelle bauen, nur mit Schreibschalter), Anmeldung aus `crates/m365-anmeldung` (ADR 0023) | 42 |
| Personio | `quiver-personio` | Vermittler zum offiziellen Personio-MCP (HR: Mitarbeitende, Abwesenheiten, Gehälter, Bewerbungen; Schreiben nur mit Schreibschalter), Anmeldung im Browser mit PKCE (ADR 0024) | 43 |

## 2. Zugangsdaten gehen nie durch den Agenten

**Festlegung (Nutzer, 2026-11-23):** Keine Einrichtung im Browser. Die Felder eines Zugangs trägt der
User **im quiver-Fenster** ein – unter Tools → <Titel>. quiver liest die Feldbeschreibung aus dem
Bibliothekseintrag (`Werkzeug::felder()`), der Client bleibt allgemein.
*Begründung:* Passwörter und API-Keys erreichen nie ein Modell, und das Tool braucht dafür weder Seite
noch Browser. *Preis:* vorerst genau ein Zugang je Tool (siehe unten) – außer bei SSH, ABAP und
DevOps, die eine Liste pflegen (§2a).

- Die Felder eines Zugangs stehen im Bibliothekseintrag. Offene Felder (Quelle `client`, z. B. eine
  Adresse) liegen in der Client-Konfiguration, geheime Felder (`geheim`, Feldart `Passwort`) in der
  Tresor-Datei des Geräts und verlassen es nie.
- quiver setzt beim Start die Umgebung des Werkzeugs: `<NAME>_<FELD>` in Großbuchstaben, z. B.
  `OUTLINE_URL` und `OUTLINE_API_KEY`. Der Kern liest nur diese Umgebung; er kennt weder quiver noch
  die Tresor-Datei.
- **Genau ein Zugang `standard`.** Sind alle Pflichtfelder gesetzt, gibt es dieses eine Profil
  (Geheimes kommt aus der Umgebung, nicht aus einem Tresor). Leere Werte gelten als fehlend.
- Fehlt ein Pflichtfeld, antwortet **jedes** Tool mit dem Text
  „Zugang fehlt – bitte im quiver-Fenster unter Tools → <Titel> die Angaben eintragen.“ (Text, **kein**
  MCP-Fehler). Es gibt keinen `profil`-Parameter mehr.
- Ein Lese-Tool `<tool>_profile` zeigt den Zugang **ohne** Geheimnisse (Name, nicht-geheime Felder wie
  Adresse oder Host) oder denselben Hinweis. Damit weiß der Agent, was es gibt.
- *Preis:* mehrere Wikis, Postfächer oder Hosts je Tool sind nicht möglich; sie kämen als mehrere
  Bibliothekseinträge (eigene Crate-Instanz) oder später als zusätzliche Umgebungsnamen.

### 2a. Ausnahme: mehrere gleichartige Zugänge

`quiver-ssh`, `quiver-abap` und `quiver-devops` pflegen statt eines Zugangs eine Liste
(`Werkzeug::mehrfach` = Titel und Einzahl, z. B. „Organisationen“/„Organisation“). Der Eintrag trägt
die Felder dann unter `mehrfach` und hat selbst keine `felder` und keine `umgebung`; quiver übergibt
alle Zugänge als JSON in `QUIVER_ACCESS` (früher `QUIVER_ZUGAENGE`, gilt weiter). Jedes Werkzeug
nimmt den Namen (`connection` bzw. `system`; früher `verbindung`, gilt weiter); bei genau einem
Zugang darf er fehlen.

*Begründung:* ein Nutzer arbeitet mit mehreren Hosts, SAP-Systemen oder DevOps-Organisationen (eigene
und Kundenorganisationen, oft in fremden Tenants oder auf einem Server). Ein Bibliothekseintrag je
Host wäre unübersichtlich. *Preis:* die Geheimnisse liegen als JSON in **einer** Umgebungsvariablen –
der Kern liest sie also alle, nicht nur die des gewählten Zugangs; kaputtes JSON ist ein Fehler ohne
Inhalt. Ein Feld `schreiben` (Schalter, Standard **aus**) erlaubt verändernde Werkzeuge je Zugang; ist
es aus, antworten sie mit einem Hinweis **ohne** Anfrage.

## 2b. Schreibschutz (Härtung Paket 4)

**Festlegung (Nutzer, 2026-11-24):** Ein Zugang, der etwas ändern darf, hat einen Schalter
`schreiben` (Feldart `Schalter`, Standard **aus**). Bei den Einzelzugängen steht er am Eintrag
(`outline`, `email`, `zep`), bei den Listen je Eintrag (`ssh`, `abap`, `devops`, `jira`,
`confluence`, `zephyr`); Microsoft 365 hat zusätzlich einen Schalter je Bereich (Mail, Kalender,
Dateien, Teams, Planner/To Do, Kontakte, OneNote).

Durchgesetzt wird das **zentral im Kern** über die Werkzeug-Registrierung: Was nicht als
`read_only_hint = true` gekennzeichnet ist, ist ohne Schalter gesperrt – es antwortet mit einem
Text, der das Feld und den Ort im quiver-Fenster nennt, und es geht **keine** Anfrage hinaus.
Ein einzelnes Werkzeug kann die Prüfung nicht vergessen; ein Vertragstest über alle Programme prüft,
dass jedes Werkzeug entweder lesend gekennzeichnet oder über einen Schalter gesperrt ist.

*Begründung:* `destructive_hint` ist laut MCP nur ein Hinweis, den viele Clients nicht durchsetzen.
Ohne Schalter gab es keinen Unterschied zwischen „Werkzeug angeschlossen“ und „Werkzeug darf
schreiben“. *Preis:* Nach dem Update ist Schreiben überall aus; der User muss es je Zugang
einschalten. Damit das nicht still geschieht, nennt jede Sperre das Feld, und der Start nach dem
Update schreibt „Schreiben ist jetzt aus“ ins Log.

Zusätzlich: `<tool>_profile` zeigt nur eine **ausdrückliche Liste harmloser Felder**
(Adressen, Host, Port, Projekt, Ordner, Schalter). Ein Tippfehler in der Feldart kann so kein
Geheimnis drucken.

## 2c. Netz und Zertifikate (Härtung Paket 4)

- **Ein Client für alle** (`quiver_tools_kern::net`): keine Weiterleitung, 60 s Frist,
  höchstens 8 MB je Antwort (stückweise gelesen, Überschreitung ist ein Fehler).
- **Adressen:** `https` immer; `http` nur für `127.0.0.1`, `localhost`, `[::1]` **oder** wenn der
  User das Feld „Unverschlüsselt erlauben“ (`unverschluesselt_erlauben`, Standard aus) einschaltet.
  Unverschlüsselte Adressen nennen eine Warnung im Status und im Log. Ein bestehender Zugang mit
  `http` fällt damit nicht still aus: der Fehler nennt das Feld, das einzuschalten ist.
- **Zertifikat:** die Prüfung ist Standard und gilt für jeden Host. Ein eigenes CA-Zertifikat
  (`ca_zertifikat`, Pfad einer PEM-Datei) geht vor – es ist die Empfehlung für eine interne CA.
  Der Schalter „Zertifikat prüfen“ (`verify_certificate`, Standard an) schaltet die Prüfung
  **für jeden Host** ab (ADR 0018). Auf dem Loopback ist das still; bei einem echten Host steht
  einmal je Prozess eine Warnung in Log und stderr, und Status, Profil und Verbindungstest
  nennen `verifyCertificate: false` samt Warntext. Der Preis ist genannt: ohne Prüfung ist die
  Verbindung nicht gegen Abhören geschützt.
- **Graph:** `@odata.nextLink` und jede absolute Adresse müssen Schema, Host und Port der Basis
  treffen; ein fremder Host ist ein Fehler **ohne** Anfrage.

## 2d. Dateien und Tresor (Härtung Paket 4)

- Schreiben geht über **eine** `Ablage` mit fester Wurzel (Feld `ordner` bzw. `austauschordner`):
  nur relative Namen, kein `..`, keine absoluten Pfade, keine versteckten Namen, keine Symlinks auf
  jeder Ebene, `create_new` statt Überschreiben, 10 MB je Datei.
- `outline_read` schreibt **keine** Datei mehr (der Parameter `save_dir` ist entfallen); Speichern
  gibt es nur über `outline_export` in den Arbeitsordner.
- `ssh_upload`/`ssh_download` gibt es nur mit einem Austauschordner; beide Seiten sind relative
  Namen darin, ein Download überschreibt nie.
- Fehlt in einem vorhandenen Tresor (`m365-anmeldung`, `zep`) die Schlüsseldatei, ist das ein
  Fehler: es wird **kein** neuer Schlüssel erzeugt und keine Datei angefasst.

## 2e. Der Schlüssel vom Client (Vertrag v1)

- Startet quiver ein verteiltes Tool in Version ≥ 0.4.0, setzt es zusätzlich zur gefilterten
  Umgebung `QUIVER_TOOL_DATA=<absoluter Ordner>` und `QUIVER_KEY=stdin` und schreibt
  **als Allererstes** eine Zeile auf stdin: 64 Kleinbuchstaben-Hex (32 Byte), dann `\n`. Danach
  folgt der MCP-Strom. Fremde Befehle und ältere Tools bekommen nichts davon.
- Der Schlüssel je Tool ist aus dem Hauptschlüssel des Clients abgeleitet; der Hauptschlüssel liegt
  im Schlüsselspeicher des Systems. **Preis:** das Tool kann den Schlüssel nicht selbst erzeugen
  oder ändern; es kann ihn nur lesen – und nur, wenn der Client es gestartet hat.
- Das Tool liest die Zeile vor dem Start von rmcp aus `std::io::stdin()` (derselbe gepufferte
  Eingang, den rmcp danach liest – kein Byte des MCP-Stroms geht verloren), höchstens 128 Byte und
  mit 10 s Zeitlimit, prüft 64 Hex und überschreibt den Puffer. Fehlt oder passt sie nicht, endet
  das Programm mit Meldung auf stderr (Exit ≠ 0). **Kein** Rückfall auf einen Dateischlüssel.
- Ablage mit Vertrag: `<QUIVER_TOOL_DATA>/vault/vault.json` (XChaCha20-Poly1305) **ohne**
  `vault.key`; SSH privat unter `<QUIVER_TOOL_DATA>/ssh/keys/…` verschlüsselt, `.pub` und
  `known_hosts` offen. Einmaliger Umzug vom bisherigen Ort: alt entschlüsseln, neu schreiben, neu
  zurücklesen, vergleichen, **erst dann** alt löschen. Scheitert etwas, bleibt alt unangetastet und
  das Tool läuft mit leerem neuen Tresor weiter.
- Passt der Schlüssel nicht zur Datei, wird sie nach `vault.json.unlesbar-<UTC-Zeit>` umbenannt,
  gewarnt und mit leerem Tresor weitergearbeitet. Nie löschen, nie abstürzen. **Preis:** nach einem
  Schlüsselwechsel ist eine neue Anmeldung nötig; die alte Datei bleibt als Beweis liegen.
- Ohne `QUIVER_KEY` (Tool allein gestartet, Entwicklung) bleibt alles wie bisher: eigener
  Ordner, Dateischlüssel. **Preis:** zwei Betriebsarten, die die Tests beide abdecken müssen.

## 2f. Ausnahme: Anmeldung im Browser (Microsoft Entra ID)

`quiver-m365`, `quiver-dynamics`, `quiver-powerbi`, `quiver-personio` und `quiver-zep` haben **keine** Zugangsdaten-Felder für das
Konto: die Anmeldung läuft im Browser (Entra ID: Authorization Code + PKCE, Rückleitung auf
`http://127.0.0.1:<port>`, öffentlicher Client ohne Secret). Der Bibliothekseintrag trägt dafür
den Block `anmeldung` mit drei Unterbefehlen; im Kern kommt er aus `Werkzeug::anmeldung()`:

| Block | Befehl | Exit |
|---|---|---|
| `anmeldung.anmelden` | `["anmelden"]` | 0 = angemeldet |
| `anmeldung.status` | `["status"]` | 0 = angemeldet, 1 = nicht angemeldet |
| `anmeldung.abmelden` | `["abmelden"]` | 0 = abgemeldet |

quiver zeigt dafür den Knopf „Anmelden“; ein **Werkzeugaufruf öffnet nie einen Browser**, und
`testen` („Verbindung testen“) auch nicht. Das Access-Token lebt nur im Arbeitsspeicher, das
Refresh-Token im Tresor **des Programms** (§2e). Programme teilen sich keinen Tresor: unter
quiver hat jedes seinen eigenen Ordner und Schlüssel (ADR 0020 §3).

*Begründung:* Ohne diesen Weg gäbe es für Graph und Dataverse nur Passwörter oder Client-Secrets
im Tresor – beides schlechter als ein delegiertes Token, das der User im Browser freigibt und das
widerrufbar ist. *Preis:* ein Browser-Ablauf je Programm, ein Unterbefehl mehr – und ein Klick im
quiver-Fenster, bevor ein Agent das erste Mal darf.

## 3. Wo die Werte liegen

- Offene Werte: Client-Konfiguration von quiver; sie erscheinen in `<tool>_profile`.
- Geheime Werte: Tresor-Datei des Geräts, gesetzt von quiver. Das Tool sieht sie nur als
  Umgebungsvariable im eigenen Prozess.
- Nie in Log, Fehlertext, Tool-Antwort, Kommandozeile oder einer Datei des Tools. `Debug`-Ausgaben des
  Kerns zeigen Geheimnisse nur als Feldnamen.
- `Werkzeug::testen` bleibt bestehen und ist der Weg des Knopfes **„Verbindung testen“**
  im quiver-Fenster ([docs/verbindung.md](docs/verbindung.md)): `quiver-<tool> testen` prüft
  den Zugang aus der Umgebung, schreibt die Meldung auf stdout und endet mit Exit 0
  (erreichbar) oder 1 (fehlt/fehlgeschlagen). Die erste Zeile ist die Zusammenfassung, ein
  Fehler nennt dort Ursache und Abhilfe. Kein MCP-Weg ruft es auf.

## 4. Das Programm und der Bibliothekseintrag

`quiver-<tool>` ist ein Programm mit diesen Aufrufen:

| Aufruf | Wirkung |
|---|---|
| ohne Argument | MCP über stdio – so startet quiver das Tool |
| `eintrag [--befehl <pfad>]` | der Bibliothekseintrag für mcp-quiver als JSON auf stdout |
| `testen` | Zugang aus der Umgebung prüfen, Meldung, Exit 0/1 |
| `--version` | Version auf stdout |
| `--help` | kurze Hilfe auf stdout |
| `anmelden`, `status`, `abmelden` | nur bei `Werkzeug::anmeldung()`, siehe §2f |
| sonst | Meldung auf stderr, Exit 2 |

Der Eintrag hat das Format von `quiver_domain::Eintrag`:

- `id` = Name des Werkzeugs (`outline`), `titel`, `beschreibung` (`Werkzeug::beschreibung()`),
  `version` = Crate-Version, `herkunft` = `eigen`.
- `laufzeit` = `{ art: "stdio", befehl: <--befehl oder laufendes Programm>, umgebung: { "<NAME>_<FELD>":
  "${<feld>}" … } }`.
- `felder`: je Feld `{ name, titel, beschreibung: nur die Hilfe, art, quelle, pflicht,
  standard }`. `quelle` ist `"geheim"` bei `Passwort`, `"server"` für die Namen aus
  `Werkzeug::felder_vom_server()` (für alle Geräte gleich, der Admin setzt sie im Satz), sonst
  `"client"` (der User am Gerät). `titel` ist die Anzeige, `art` die
  Darstellung: `text`, `passwort`, `zahl`, `schalter`, `url` oder
  `auswahl { optionen: [ { wert, anzeige } ] }` (snake_case, wie `quiver_domain::FeldArt`).
- **Kein `einrichtung`-Feld**: es gibt keine Seite, die quiver öffnen könnte.
- `anmeldung` (optional, nur mit `Werkzeug::anmeldung()`): `{ anmelden: ["anmelden"], status:
  ["status"], abmelden: ["abmelden"] }` – siehe §2f. Fehlt der Block, gibt es keinen Knopf
  „Anmelden“.
- `connectionTest: ["testen"]`: mit diesem Feld bietet der Client je Zugang den Knopf
  **„Verbindung testen“** an. Er startet dasselbe Programm mit diesem Argument und genau
  einem Zugang in der Umgebung und zeigt die ersten drei Zeilen (Exit 0 grün, sonst rot).
  Gesteuert von `Werkzeug::verbindungstest()`; Werkzeuge ohne Verbindung (nur Dateien dieses
  Geräts) tragen das Feld nicht und bekommen keinen Knopf. Die erste Zeile der Ausgabe ist
  die Zusammenfassung (`OK · <Site/System> · <Konto> · <ms> ms`), ein Fehler nennt dort
  Ursache und Abhilfe, und die Frist im Programm (20 s) ist kürzer als die des Clients
  (30 s) – Begründung in [docs/verbindung.md](docs/verbindung.md).

## 5. Aufbau

```
crates/kern       Werkzeug-Trait, Zugang aus der Umgebung, Bibliothekseintrag, MCP-Hilfen, Programm-Gerüst
crates/outline    quiver-outline   (Aufgabe 02)
crates/email      quiver-email     (später)
crates/ssh        quiver-ssh       (Aufgabe 05)
crates/abap       quiver-abap      (Aufgaben 07 und 08)
crates/devops     quiver-devops    (Aufgabe 09)
crates/dynamics   quiver-dynamics  (Aufgabe 39, Anmeldung über crates/m365-anmeldung)
crates/tonfeder   quiver-tonfeder  (Vermittler zum MCP der Tonfeder-App)
crates/browser    quiver-browser   (Aufgabe 40: MCP-Server, Native Host, Erweiterung unter erweiterung/)
crates/web        quiver-web       (Aufgabe 41: Seiten lesen, Links, Suche – nur öffentliche Adressen)
crates/powerbi    quiver-powerbi   (Aufgabe 42: Vermittler zu Fabric IQ und Power BI Authoring)
crates/personio   quiver-personio  (Aufgabe 43: Vermittler zum offiziellen Personio-MCP, Anmeldung im Browser)
assets/           tokens.css und Schriften aus mcp-quiver (für die Oberfläche von quiver, nicht dieses Repos)
```

Richtung: `kern ← <tool>`. Tools kennen einander nicht.

## 6. Tools übernehmen

Semantik, Parameter und Ausgaben folgen der Vorlage (TypeScript-Quelltext lesen), mit diesen Regeln:
- Namen bleiben (`outline_search` usw.), damit bestehende Gewohnheiten und Skills passen.
- `*_setup` entfällt, `*_status`/`*_profile` werden zu einem lesenden `<tool>_profile` (§2).
- Verändernde Tools tragen `destructive_hint = true`, lesende `read_only_hint = true`.
- Antworten knapp (Agenten zahlen Tokens), lange Inhalte mit `max_zeichen` und Kürzungshinweis.

## 7. Tests

Gegen Attrappen (axum) – nie gegen echte Server. Die Attrappen antworten in der Form des
Dienstes: DevOps nach der REST-Spezifikation 7.1 (`count`, `value`, `url`, `_links`, `rev`),
ABAP mit echtem ADT-XML (relative URIs, Versionsverweise) – ein Werkzeug, das absolute
Adressen erwartet, fällt dort auf.

Dazu zwei Tests, die mehr als einen Fall abdecken:

- **Fuzz** (fester Startwert, 20 000 erzeugte Eingaben) über alle Leser: Farben, XML,
  komprimierte Seiten, Excalidraw-JSON. Keine Eingabe darf das Programm beenden.
- **Vertrag über alle Programme**: jedes MCP-Werkzeug ist entweder lesend gekennzeichnet oder
  gehört zu einem Programm mit Schreibschalter (Standard aus). Die Umgebung wird als Paar-Menge übergeben
(`Zugang::mit_umgebung`, kein Prozesszustand), der Kindprozess-Test setzt sie als echte Variablen und
prüft beide Fälle: gesetzte Umgebung und fehlende (Hinweistext). `eintrag` wird gegen eine Kopie von
`quiver_domain::Eintrag` deserialisiert.

## Herkunft der Release-Dateien

GitHub Actions attestiert die Archive und JSON-Listen vor dem Upload. So können
Betreiber Herkunft und Inhalt je Datei prüfen. Der Preis ist ein zusätzlicher
Artefakttransfer zwischen der Ausführung der Tools und dem Veröffentlichungsjob.
Nur der getrennte Veröffentlichungsjob erhält die Berechtigung zum Attestieren.

## SAP Cloud Foundry

Die getrennten Programme `quiver-btp` und `quiver-cpi` verwenden dieselbe Bibliothek
`quiver-sap`. Der bestehende Anmeldevertrag öffnet nur bei `anmelden` eine lokale
Browserseite. Das persönliche Cloud-Foundry-SSO autorisiert einmalig den Abruf
eines bestimmten Service Keys. Ohne feste GUID listet die Anmeldung passende
Schlüssel der Region nach CF-Organisation, Space und Instanz auf. Erst die
Auswahl löst den Abruf der Schlüsseldaten aus. Pro Werkzeug und Region gibt
es eine interaktiv gewählte Sitzung. Die API arbeitet mit dessen technischen Rechten.
Nur das befristete API-Token samt Ziel und Ablauf kommt verschlüsselt in den
Tresor. Dadurch ist nach Ablauf ein neuer Einmalcode nötig. Die Werkzeuge
haben feste API-Pfade und Ausgabefelder. Schreiben ist je Programm separat
gesperrt, bei CPI zusätzlich je iFlow und Parameter. Siehe [SAP](docs/tools/sap.md).
