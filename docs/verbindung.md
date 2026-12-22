# Verbindung testen

Der Knopf **„Verbindung testen“** im quiver-Fenster kommt aus dem
Bibliothekseintrag. Er ist die eine Stelle, an der ein User sofort sieht, ob
Adresse, Zertifikat, Benutzer und Passwort stimmen – ohne einen Agenten zu
fragen.

Vertrag (mcp-quiver, Aufgabe 42): der Eintrag trägt

```jsonc
"connectionTest": ["testen"]
```

Der Client startet dafür **dasselbe Programm**, das er sonst startet, mit diesen
Argumenten und genau **einem** Zugang in der Umgebung (wie beim Start:
`QUIVER_ACCESS`/`QUIVER_ZUGAENGE` bzw. die Einzelwerte `<NAME>_<FELD>`). Er
zeigt die **ersten drei Zeilen** der Ausgabe: Exit 0 → grün (stdout), sonst rot
(stderr, ersatzweise stdout). Frist: 30 s.

Fehlt das Feld, gibt es keinen Knopf. Ältere Clients kennen es nicht und
überlesen es; in `quiver_domain` steht kein `deny_unknown_fields` im Weg
(Beleg: `crates/kern/src/eintrag.rs`, Test
`ein_eintrag_mit_connection_test_ist_lesbar`).

## Wer den Knopf bekommt

`Werkzeug::verbindungstest()` entscheidet; Standard ist `true`. `false` gilt für
Werkzeuge, die nur auf Dateien dieses Geräts arbeiten: es gibt keine Adresse,
kein Konto, kein Zertifikat, und ein grüner Knopf verspräche eine Verbindung,
die es nicht gibt. Die Entscheidung je Werkzeug hält
`crates/kern/tests/verbindungstest.rs` fest – ein neues Werkzeug ohne Eintrag
dort fällt auf.

| Werkzeug | Knopf | Warum |
| --- | --- | --- |
| `quiver-abap` | an | meldet sich an jedem eingetragenen SAP-System an (Adresse, Mandant, Benutzer, Zertifikat) |
| `quiver-confluence` | an | meldet sich mit Token an jeder Site an |
| `quiver-devops` | an | prüft den PAT an jeder Organisation (`connectionData`) |
| `quiver-email` | an | meldet sich per IMAP **und** SMTP an (Server, Benutzer, Passwort, Zertifikat) |
| `quiver-jira` | an | meldet sich mit Token an jeder Site an (`myself`) |
| `quiver-outline` | an | ruft `auth.info` mit dem API-Schlüssel auf |
| `quiver-ssh` | an | öffnet jede eingetragene Verbindung wirklich |
| `quiver-zep` | an | meldet sich am ZEP-MCP an (Adresse, Konto, Passwort, Anmeldung) |
| `quiver-zephyr` | an | prüft das API-Token an der Basisadresse |
| `quiver-dynamics` | an | fragt `WhoAmI` mit der Anmeldung; öffnet **keinen** Browser, ohne Anmeldung kommt der Hinweis auf „Anmelden“ |
| `quiver-powerbi` | an | holt die Werkzeugliste des lesenden Servers und, mit Schreibschalter, die des Servers zum Bauen; öffnet **keinen** Browser |
| `quiver-personio` | an | holt die Werkzeugliste des Personio-MCP (ohne Browser, Hinweis auf „Anmelden“) |
| `quiver-btp` | an | listet die Subaccount-Destinations mit dem Token aus der Anmeldung (ohne Browser, Hinweis auf „Anmelden“) |
| `quiver-cpi` | an | listet die Integrationspakete mit dem Token aus der Anmeldung (ohne Browser, Hinweis auf „Anmelden“) |
| `quiver-tonfeder` | an | `initialize` und `tools/list` an der laufenden Tonfeder-App (Adresse, Token) |
| `quiver-web` | an | sucht einmal über die eingestellte Suche (SearXNG oder Brave); ist keine eingerichtet, meldet er nur „Lesen bereit“ |
| `quiver-blender` | an | fragt das Add-on im laufenden Blender (Host, Port) |
| `quiver-browser` | **aus** | kein Zugang; „Einrichten“ und „Status“ hängen am Knopf (`anmeldung`), `status` prüft die Verbindung zur Erweiterung |
| `quiver-drawio` | **aus** | Dateien in einem Ordner dieses Geräts, keine Verbindung |
| `quiver-excalidraw` | **aus** | dito |
| `quiver-skills` | **aus** | die Skills sind einbettet; keine Adresse, kein Konto |
| `quiver-rea` | **aus** | rea arbeitet nur auf Dateien dieses Geräts |

`quiver-m365` hat einen eigenen Eintrag (Anmeldevertrag `anmeldung` mit
`anmelden`/`status`/`abmelden`) und keinen Aufruf `testen`; dort gibt es keinen
Knopf (offener Punkt, siehe Bericht zur Aufgabe).

## Was `testen` ausgibt

**Die erste Zeile ist die Zusammenfassung** und passt in eine Zeile im Fenster.
Sie entsteht aus `kern::Bericht` (`crates/kern/src/verbindung.rs`):

```
OK · <was> · <wer> · <ms> ms
```

- `was` ist die Site, das System, die Verbindung – z. B. `A4H Mandant 100`,
  `Firma`, `web-01`, `Arbeitsordner /pfade/zeichnungen`.
- `wer` ist das Konto – z. B. `DEVELOPER`, `Ada`, `anna@web.example.test`. Ohne
  Konto fällt das Feld aus der Zeile.
- Die Dauer ist die des ganzen Tests.

Bei **mehreren** Zugängen nennt die erste Zeile die Anzahl (`OK · 3 Zugänge ·
245 ms`) und darunter steht je Zugang eine Zeile. Ein Zugang je Zeile ist genau
das, was der Client auch einzeln startet: er übergibt **nur** den geprüften
Zugang, also steht in der Regel eine Zeile da.

Beispiele:

```
OK · A4H Mandant 100 · DEVELOPER · 158 ms
OK · Firma · Ada · 12 ms
OK · web-01 · test@127.0.0.1:2222 · 40 ms
OK · IMAP imap.example.test und SMTP smtp.example.test · name@example.test · 120 ms
OK · 31 Skills · Filter keiner · 0 ms
```

Zusätzliche Zeilen (Hinweise, Schalter, Dateien) stehen **darunter**; die ersten
drei Zeilen sind im Fenster sichtbar.

## Was bei einem Fehler passiert

Exit ≠ 0, die Meldung nach **stderr**, und die **erste Zeile nennt Ursache und
Abhilfe** – in Klartext, in einer Zeile. Nie ein Passwort, ein Token oder eine
Kopfzeile.

Den Fehlertext formt der Kern (`verbindung::fehlerzeile`), damit jedes Werkzeug
dieselbe Sprache spricht:

| Fall | Erste Zeile (gekürzt) |
| --- | --- |
| Zertifikat | `Zertifikat nicht anerkannt – bitte im Feld „CA-Zertifikat“ die PEM-Datei der Firma eintragen …` |
| 401 | `Anmeldung abgelehnt – bitte Benutzer und Passwort bzw. Token im quiver-Fenster prüfen.` |
| 403 | `Zugriff verweigert – das Konto darf diesen Aufruf nicht; …` |
| 404 | `Adresse nicht gefunden – bitte Adresse, Port und Pfad im quiver-Fenster prüfen.` |
| DNS | `Name nicht auflösbar – bitte die Adresse … prüfen und das VPN einschalten …` |
| Frist | `Zeitüberschreitung nach 20 s – die Adresse antwortet nicht. …` |
| Verbindung | `Verbindung nicht möglich – bitte Adresse und Port prüfen, das VPN einschalten …` |
| Zugang fehlt | `Zugang fehlt – bitte im quiver-Fenster unter Tools → <Titel> die Angaben eintragen.` (darunter je Feld eine Zeile) |

Hat ein Werkzeug die Abhilfe selbst schon genannt (sein Text enthält „bitte“),
bleibt sein Text stehen: er ist genauer als jede allgemeine Regel. Beispiel ABAP
bei 401:

```
Anmeldung an A4H abgelehnt – bitte Benutzer und Passwort im quiver-Fenster prüfen
(kein Wiederholen, sonst sperrt SAP den Benutzer).
```

## Die Frist im Programm

Der Client bricht nach 30 s ab. Damit eine Zeitüberschreitung als **Meldung**
ankommt und nicht als Abbruch, setzt der Kern die Frist selbst:
`verbindung::FRIST` = **20 s**, für jedes Werkzeug (`start::testen`). Ein Werkzeug
braucht keine eigene Frist; einzelne Aufrufe dürfen kürzer sein.

Ein Werkzeug mit eigenem Befehlssatz (`quiver-rea`, `quiver-zep`) ruft dafür
`quiver_tools_kern::testen(werkzeug)` auf, statt den Weg nachzubauen.

## Ein neues Werkzeug

1. `Werkzeug::testen` so bauen, dass es die erste Zeile aus `Bericht` bildet:
   `bericht.ok("<Site/System>", "<Konto>")` und `bericht.text()` zurückgeben.
2. `verbindungstest()` nur dann auf `false` setzen, wenn es wirklich nichts zu
   verbinden gibt.
3. In `crates/kern/tests/verbindungstest.rs` die Zeile für das Werkzeug
   eintragen (Knopf an/aus mit Begründung).
4. Einen Test gegen die Attrappe: Erfolgszeile, ein Fehlerfall, kein Geheimnis
   in der Ausgabe.
