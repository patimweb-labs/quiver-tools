# quiver-dynamics

`quiver-dynamics` ist das MCP-Tool für **Microsoft Dynamics 365 Sales** (und jedes andere
Modellgetriebene App-Modul in Dataverse). Es liest Kunden, Kontakte, Verkaufschancen, Leads
und den Verlauf und legt Notizen und Aufgaben an – aber nur, wenn der Schalter „schreiben“
an ist.

Das Programm ist ein eigener Prozess (MCP über stdio), kein Teil von quiver. Es hat **keine**
Zugangsdaten-Felder: die Anmeldung läuft über Microsoft Entra ID im Browser, ausgelöst im
quiver-Fenster unter **Tools → Dynamics 365** über den Knopf „Anmelden“. Ein Werkzeugaufruf
öffnet nie einen Browser.

## Warum Dataverse und nicht Microsoft Graph

Dynamics 365 Sales ist **keine** Graph-API. Graph enthält Microsoft 365 (Benutzer, Mail,
Kalender, Teams, Dateien); die Geschäftsdaten eines CRM liegen in **Dataverse** und sind über
die OData-Web API je Umgebung erreichbar:

```
https://crm-neoimpulse.crm4.dynamics.com/api/data/v9.2
```

Das Token kommt aus demselben Entra-Tenant wie Graph, hat aber eine andere **Audience**: die
Organisations-URL, nicht `graph.microsoft.com`. Ein Graph-Token wird gegen Dataverse
abgelehnt. Die Web API gehört zum Dynamics-Lizenzumfang; Abrechnung nach Copilot-Credits
gilt für den **MCP-Endpunkt** `/api/mcp` von Microsoft, nicht für diesen Weg.

## Felder

Genau ein Zugang. Wie bei `quiver-m365` gibt es **keine** Zugangsdaten – deshalb steht
auch nichts in der Tresor-Datei von quiver. Vier Felder:

| Feld | Art | Pflicht | Quelle | Standard | Bedeutung |
|---|---|---|---|---|---|
| `client_id` | Text | ja | `server` | – | Anwendungs-ID der App-Registrierung der Firma (dieselbe wie bei Microsoft 365, mit dem Recht `Dynamics CRM → user_impersonation`); nicht eingebaut |
| `url` | Url | ja | `server` | – | die Organisation, z. B. `https://crm-neoimpulse.crm4.dynamics.com`; die App-Adresse aus dem Browser darf hineinkopiert werden (Pfad, Abfrage und Fragment fallen weg) |
| `tenant` | Text | nein | `server` | `organizations` | Tenant-ID; `organizations` heißt „der Mandant des Kontos, das sich anmeldet“ |
| `schreiben` | Schalter | nein | `client` | `aus` | erlaubt Notizen und Aufgaben |

**`client_id`, `url` und `tenant` stehen auf `quelle: server`** (`Werkzeug::felder_vom_server`):
sie sind für alle Geräte einer Firma gleich, also setzt sie der Admin im Satz – nicht jeder User
an seinem Rechner. `schreiben` bleibt eine Entscheidung des Users am Gerät.

Dazu ohne Feld, nur über die Umgebung: `DYNAMICS_AUTHORITY`, `DYNAMICS_VAULT` (`memory`; alter
Name `DYNAMICS_TRESOR`), `DYNAMICS_BROWSER` (`erlaubt`) und für Sonderfälle
`DYNAMICS_ACCESS_TOKEN`.

## Anmeldung

Authorization Code + **PKCE**, Rückleitung auf `http://127.0.0.1:<port>`, öffentlicher Client
ohne Secret – dieselbe Umsetzung wie `quiver-m365` (`crates/m365-anmeldung`), nur mit einem
anderen Ziel. quiver setzt die Felder beim Start als Umgebung (`DYNAMICS_CLIENT_ID`,
`DYNAMICS_URL`, `DYNAMICS_TENANT`, `DYNAMICS_SCHREIBEN`).

```
Scope: https://<org>/user_impersonation offline_access
```

Drei Unterbefehle, die quiver im Fenster als Knopf „Anmelden“ anbietet:

```bash
quiver-dynamics anmelden   # Browser, danach WhoAmI (Exit 0 = angemeldet)
quiver-dynamics status     # ohne Browser prüfen (Exit 1 = nicht angemeldet)
quiver-dynamics abmelden   # Refresh-Token löschen
```

Das Refresh-Token liegt in einem **eigenen** Tresor: unter quiver in
`<QUIVER_TOOL_DATA>/vault`, verschlüsselt mit dem Schlüssel vom Client (SPEC §2e), allein
gestartet in `<Datenordner>/quiver-dynamics/vault`. **Nicht** im Tresor von `quiver-m365`:
jedes Programm hat unter quiver seinen eigenen Ordner und Schlüssel, ein geteilter Tresor wäre
für das andere nicht lesbar. Der User meldet sich für Dynamics 365 deshalb **einmal eigens**
an; `abmelden` lässt Microsoft 365 unberührt (ADR 0020 §3).

`quiver-dynamics testen` ist der Knopf **„Verbindung testen“**: er öffnet **keinen** Browser,
fragt `WhoAmI` mit der vorhandenen Anmeldung und schreibt
`OK · <Organisation> · <Konto> · <ms> ms`. Ohne Anmeldung kommt die rote Zeile mit dem
Hinweis auf „Anmelden“.

### Einrichtung, einmalig

1. **App-Registrierung** (dieselbe wie für Microsoft 365) um die delegierte Berechtigung
   `Dynamics CRM → user_impersonation` erweitern, danach **Admin-Zustimmung** (für neoimpulse
   erteilt am 2026-12-10, siehe `docs/m365/entra-app.md`).
2. In der Verwaltung beim Eintrag „Dynamics 365“ im Satz `client_id` und `url` vorgeben.

Fehlt die Zustimmung, antwortet das Tool „Die Zustimmung für Dynamics 365 fehlt in diesem
Mandanten“ – und öffnet keinen Browser.

## Werkzeuge

Lesend (`read_only_hint`):

| Werkzeug | Was es tut |
|---|---|
| `dynamics_status` | Organisation, Web-API-Adresse, Mandant und ob „schreiben“ an ist; ohne Verbindung |
| `dynamics_benutzer` | `WhoAmI` + Benutzerdatensatz: wer angemeldet ist und in welcher Organisation |
| `dynamics_kunden` | Kunden (`account`) über Name oder Kundennummer suchen; mit Id |
| `dynamics_kunde` | ein Kunde mit Nummer, Telefon, Web, Ort, Branche, Umsatz, Besitzer |
| `dynamics_kontakte` | Kontakte (`contact`) über Name, Mail oder Telefon, optional je Kunde |
| `dynamics_verkaufschancen` | Verkaufschancen (`opportunity`); `nur_offene` ist Standard |
| `dynamics_verkaufschance` | eine Verkaufschance mit Phase, Betrag, Wahrscheinlichkeit |
| `dynamics_leads` | Leads (`lead`) über Name, Firma oder Mail |
| `dynamics_verlauf` | Verlauf (`activitypointer`) zu einem Kunden oder einer Verkaufschance |
| `dynamics_profile` | der Zugang aus der Umgebung, ohne Geheimnisse |

Verändernd (`destructive_hint`, brauchen `schreiben`):

| Werkzeug | Was es tut |
|---|---|
| `dynamics_notiz_anlegen` | Notiz (`annotation`) an einem Kunden oder einer Verkaufschance |
| `dynamics_aufgabe_anlegen` | Aufgabe (`task`), optional am Kunden und mit Fälligkeitsdatum |

Ist `schreiben` aus, antworten beide mit „‚…‘ ändert etwas in Dynamics 365 …“ und schicken
**keine** Anfrage.

## Regeln im Client

- **Bearer-Token** je Anfrage frisch aus der Anmeldung; es steht nur in der Kopfzeile.
  Kein Token in Antwort, Fehler, Log oder Datei.
- **OData-Köpfe** an jeder Anfrage (`OData-MaxVersion`, `OData-Version`, `Accept`) und
  `Prefer: odata.include-annotations="OData.Community.Display.V1.FormattedValue"` – so
  kommt der Wert, den der User in Dynamics sieht („12.500,00 €“, „31.12.2026“).
- **401** heißt: Token erneuern. Es wird **einmal** verworfen und wiederholt; danach ist es
  ein Anmeldefehler.
- **429** (Dynamics-Schutzgrenze) wird bei lesenden Aufrufen höchstens zweimal mit
  `Retry-After` wiederholt (höchstens 5 s). Ein Anlegen wird nie wiederholt.
- **Ids** aus einem Werkzeugaufruf müssen GUIDs sein (8-4-4-4-12), sonst kommt keine
  Anfrage hinaus: ein Pfad ist kein Filter.
- **Suchtexte** werden escaped (`O'Brien` → `O''Brien`); ein Agent kann den OData-Filter
  mit einem Hochkomma nicht umbauen.
- **`$top`** ist auf 100 begrenzt, Standard 20.

## Tests

`tests/attrappe` ist ein kleines axum-Programm, das die benutzten Endpunkte beantwortet und
jeden Aufruf mitschreibt: unbekannter Pfad → `404` mit Dataverse-Fehlermeldung, falscher
`Authorization`-Kopf → `401`, `$top > 100` → `400`. Sie kann `429` mit `Retry-After` melden
und ein Token ablehnen, damit die Erneuerung prüfbar ist. Kein Test spricht mit einem echten
Dynamics 365.

```bash
cargo test -p quiver-dynamics
quiver-dynamics eintrag        # der Bibliothekseintrag als JSON
quiver-dynamics testen         # WhoAmI mit der vorhandenen Anmeldung, ohne Browser
```

## Entscheidung

[docs/adr/0020-dynamics-ueber-dataverse.md](../../docs/adr/0020-dynamics-ueber-dataverse.md),
Aufgabe: [docs/aufgaben/39-dynamics.md](../../docs/aufgaben/39-dynamics.md).
