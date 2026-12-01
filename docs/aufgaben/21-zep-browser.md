# 21 – ZEP: Anmeldung im Browser als gleichwertige Wahl

Crate: `crates/zep`, Programm `quiver-zep`.

## Befund

`quiver-zep` meldete sich mit **Benutzer und Passwort** an (Routine ohne
Browser). Den Browser gab es nur als Notfall (`anmelden --browser`). Viele
melden sich bei ZEP aber über **Microsoft (Entra-SSO)** an und haben gar kein
ZEP-Passwort.

## Ziel

Beide Wege sind gleichwertig, gewählt im quiver-Fenster.

| Feld | Umgebung | Art | Standard |
|---|---|---|---|
| `login_method` | `ZEP_LOGIN_METHOD` | Auswahl: `password`, `browser` | `password` |

Die Namen `url`, `benutzer`, `passwort` und `schreiben` bleiben gleich – daran
hängen die gespeicherten Werte (`kern/tests/eintrag_namen.rs`).

## Bedingte Pflichtfelder

Der quiver-Client kennt nur „Pflicht“ oder „nicht Pflicht“ (`Feld::pflicht`,
geprüft in `fenster/src/logik.rs`: `eingabe.pflicht && leer`). Eine Bedingung
(„Pflicht nur bei Anmeldeweg X“) gibt es nicht. Darum:

- `benutzer` und `passwort` sind **optional**.
- Das Werkzeug prüft selbst und nennt das fehlende Feld beim Namen
  (`ZepKonfig::aus_profil`): bei `password` „Im Zugang fehlt „Benutzername“.“,
  bei `browser` ist beides nicht nötig.

## Eintrag

Der Eintrag trägt den Anmeldevertrag wie `quiver-m365` (die Feldnamen kommen aus
`quiver_domain::Anmeldung`; der Auftrag nennt sie `login`/`status`/`logout`):

```json
"anmeldung": {
  "anmelden": ["anmelden"],
  "status": ["status"],
  "abmelden": ["abmelden"]
}
```

`quiver-zep eintrag` druckt ihn (`crate::werkzeug::eintrag`), weil der Kern nur
die Felder kennt.

## Verhalten je Weg

- **`browser`:** `anmelden` öffnet die ZEP-Anmeldeseite (OAuth-Authorize mit
  PKCE S256, Loopback `127.0.0.1`). Dort wählt der User „Mit Microsoft anmelden“
  – das ist Sache von ZEP, nicht von uns. Danach liegt das Refresh-Token im
  Tresor, und die Hintergrund-Erneuerung hält die Anmeldung frisch. Wird das
  Refresh-Token abgelehnt, gibt es **keinen** stillen Versuch mit Passwort: das
  Werkzeug meldet „Keine gültige Browser-Anmeldung – bitte im quiver-Fenster
  unter Tools → ZEP erneut auf „Anmelden“ klicken.“ (`AnmeldeFehler::NeuAnmelden`).
- **`password`:** alles wie bisher, inklusive Sperrschutz nach einem echten
  Fehlversuch. Läuft das Refresh-Token ab, versucht es die Routine wie bisher.
- **`anmelden --browser`** bleibt in beiden Wegen der Notfall über den Browser.
- `status` und `abmelden` sind unverändert; `status` sagt ohne Benutzernamen im
  Zugang „Angemeldet.“ (erste Zeile bleibt der Kontoname, wenn es einen gibt).

Kein Token und kein Passwort in Meldung, Log oder Antwort.

## Tests

Gegen die ZEP-Attrappe, nie gegen echtes ZEP, nie gegen das echte `HOME`:

- `browser` ohne Benutzer und Passwort: Status nicht angemeldet → `login` mit
  Fake-Browser (löst die Rückleitung aus) → angemeldet → Werkzeugaufruf geht.
- abgelehntes Refresh-Token bei `browser`: klare Meldung, genau ein Login-POST,
  keine Sperre, kein Routine-Versuch, danach meldet der Knopf wieder an.
- `password` unverändert: Routine ohne Browser, `invalid_grant` führt zur
  Routine.
- Feldbeschreibung und Eintrag als Vertrag (`crates/zep`, `kern/tests/eintrag_namen.rs`).

## Doku

`docs/tools/zep.md`: beide Wege, Microsoft-SSO, wann welcher.
