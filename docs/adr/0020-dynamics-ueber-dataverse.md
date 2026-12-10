# 0020 – Dynamics 365 über Dataverse: Graph-Token gilt nicht, eigene Audience

> Stand: 2026-12-10. Aufgabe: [docs/aufgaben/39-dynamics.md](../aufgaben/39-dynamics.md).
> Baut auf [0002-zugang-ueber-quiver-felder.md](0002-zugang-ueber-quiver-felder.md) und der
> Anmeldung aus `quiver-m365` auf.

## Kontext

`quiver-dynamics` soll Dynamics 365 Sales bedienen: Kunden, Kontakte, Verkaufschancen, Leads
und den Verlauf. Drei Fragen standen am Anfang:

1. **Welche Schnittstelle?** Microsoft Graph, die Dataverse-Web API – oder der MCP-Endpunkt,
   den Microsoft selbst für Dataverse anbietet (`/api/mcp`)?
2. **Wie meldet sich das Tool an?** Es gibt keine API-Keys; Dynamics hängt an Entra ID.
3. **Wiederverwenden oder nachbauen?** `quiver-m365` hat die Entra-Anmeldung schon.

## Entscheidung

### 1. Dataverse-Web API, nicht Graph

Dynamics 365 Sales ist **keine** Graph-API. Graph enthält Microsoft 365; die Geschäftsdaten
eines CRM liegen in Dataverse und sind je Umgebung über die OData-Web API erreichbar
(`https://<org>/api/data/v9.2`). Microsoft spiegelt Business Central nach Graph, Dataverse
bewusst nicht.

**Warum nicht Microsofts MCP-Endpunkt** (`https://<org>/api/mcp`, Werkzeuge wie
`search_data`, `read_query`, `invoke_api`):

- Er braucht eine **Allowlist in der Power Platform Admin Console** je Umgebung und
  **Copilot-Credits** je Aufruf (kostenfrei nur mit D365-Premium- oder MCP-Lizenz).
- Er gibt dem Modell generische Werkzeuge: `read_query` ist ein SQL-ähnliches `SELECT`. Ein
  Agent muss dann selbst wissen, dass Verkaufschancen in `opportunity` liegen und
  `statecode = 0` offen heißt.
- Der Werkzeug-Zuschnitt ist uns nicht; Microsoft hat die Namen im Juni 2026 schon einmal
  umbenannt.

**Preis der eigenen Werkzeuge:** wir pflegen die Feldlisten selbst (ein `$select` je
Werkzeug), und Sales-Insights (`get_lead_research`, `get_opportunity_health`) haben wir
nicht – die gibt es nur beim Sales-MCP von Microsoft. Die Web API gehört zum
Dynamics-Lizenzumfang; es fallen keine Copilot-Credits an.

### 2. Dieselbe Anmeldung wie quiver-m365, andere Audience

Authorization Code + PKCE, Loopback, öffentlicher Client ohne Secret – die Umsetzung kommt
aus `crates/m365-anmeldung`. Der Unterschied ist ein einziger Wert:

```
Scope: https://<org>/user_impersonation offline_access
```

Die **Audience ist die Organisations-URL**, nicht `graph.microsoft.com`. Ein Graph-Token
wird gegen Dataverse mit `401` abgelehnt.

**Warum gemeinsam statt eigener Code:** Discovery, PKCE, Loopback, Zustimmungsfehler,
Tresor-Verschlüsselung, Rotation und „kein Browser im MCP-Betrieb“ sind fünfhundert Zeilen,
die sich nicht unterscheiden. Was sich unterscheidet, steht in `crates/dynamics`:
Ziel, Scopes, Felder.

### 3. Ein eigener Tresor, eine eigene Anmeldung

Ein Refresh-Token gilt in Entra für Client und Benutzer, nicht für eine Ressource; technisch
könnten Microsoft 365 und Dynamics 365 eines teilen. Der erste Entwurf tat das (gemeinsame
Datei `…/quiver-m365/tresor`). Mit dem Vertrag „Schlüssel vom Client“ (SPEC §2e) geht es nicht
mehr: unter quiver bekommt **jedes Programm** seinen eigenen Datenordner
(`QUIVER_TOOL_DATA`) und einen **eigenen** Schlüssel. Ein Tresor von `quiver-m365` ist für
`quiver-dynamics` nicht lesbar.

Dazu kam eine Falle: `DateiTresor::standard()` übernimmt beim ersten Start den alten Tresor
aus `…/quiver-m365/tresor` und löscht ihn dort. Hätte `quiver-dynamics` diesen Weg benutzt,
hätte es beim ersten Start die Anmeldung von `quiver-m365` an sich gezogen.

Deshalb: `DateiTresor::fuer_programm("quiver-dynamics")` – unter quiver
`<QUIVER_TOOL_DATA>/vault`, allein gestartet `<Datenordner>/quiver-dynamics/vault`, **ohne**
Umzug. Ein Test in `m365-anmeldung` hält fest, dass dieser Ordner nie der von `quiver-m365`
ist.

**Preis:** der User meldet sich für Dynamics 365 **einmal eigens** an, auch wenn er bei
Microsoft 365 schon angemeldet ist. Dafür kein gleichzeitiges Erneuern eines geteilten Tokens
(wer zuletzt schreibt, gewinnt) und kein Abmelden, das das andere Programm mitreißt:
`abmelden` hier lässt Microsoft 365 unberührt und sagt das auch.

### 4. Die Id aus einem Werkzeugaufruf ist ein Pfad, kein Filter

Dataverse-Adressen enthalten die Id in Klammern (`accounts(<id>)`) – dort gibt es kein
Escaping. Deshalb prüft der Client jede Id gegen `8-4-4-4-12` Hexziffern, bevor sie in einen
Pfad kommt; Suchtexte gehen dagegen durch OData-Escaping (Hochkomma verdoppeln).

### 5. Anwendungs-ID, Adresse und Mandant gehören in den Satz, nicht auf jedes Gerät

`quiver-m365` macht es vor: der Mandant ist ein Feld mit `quelle: server` und dem Standard
`organizations` – nicht `client`, und die Anwendungs-ID (`client_id`) ist ein Pflichtfeld vom
Server, nicht im Programm eingebaut. Für Dynamics gilt dasselbe für `client_id`, `url` **und**
`tenant`: App-Registrierung und Organisation sind für alle Geräte einer Firma gleich. Wer sie
pro Gerät eintragen ließe, hätte in jedem Profil eine andere Adresse und damit ein anderes CRM.

Deshalb bekommt `Werkzeug` eine additive Methode `felder_vom_server() -> &'static [&'static str]`
(Vorgabe: leer); `eintrag()` setzt für diese Namen `quelle: server`. Ein Feld `Passwort` bleibt
davon unberührt: es ist immer `geheim`.

**Preis:** die Werte kommen aus dem Satz, sind also für alle Geräte einer Gruppe gleich – wer
zwei Umgebungen (Prod und Sandbox) braucht, bekommt zwei Einträge oder zwei Sätze.

### 6. Keine Zugangsdaten-Felder, keine Netzfelder

Es gibt kein `Passwort`-Feld: die Anmeldung ist der Browser-Ablauf. Und es gibt – anders als
`quiver-devops` oder `quiver-jira` – **kein** `unverschluesselt_erlauben` und kein
`ca_zertifikat`: Dynamics 365 ist ein Cloud-Dienst und immer `https`. Ein Proxy mit eigener
Zertifizierungsstelle ist ein Netzproblem, kein Werkzeugfeld; `quiver-m365` bietet die Felder
aus demselben Grund nicht an.

### 7. `anmeldung` im Bibliothekseintrag (Kern-Erweiterung)

`quiver_domain::Eintrag` kennt seit immer einen Block `anmeldung`; der Kern baute ihn nicht.
`Werkzeug` bekommt darum `fn anmeldung() -> Option<Anmeldung>` mit der Vorgabe `None`, und
`eintrag()` übernimmt den Block. Werkzeuge ohne Anmeldung ändern sich nicht.

**Warum der Kern und nicht der Eintrag von Hand:** `quiver-m365` baut seinen Eintrag noch
selbst (es kam als eigenes Repo); zwei Bauplätze für dasselbe JSON laufen auseinander. Die
Erweiterung ist additiv und mit Vorgabe, also ohne Bruch für die anderen zwölf Werkzeuge.

## Preis

- **Zustimmung je Mandant.** Ohne `Dynamics CRM → user_impersonation` (delegiert, mit
  Admin-Zustimmung) antwortet das Tool „Die Zustimmung … fehlt“; es öffnet keinen Browser.
- **Eine feste Feldliste je Werkzeug.** Ein Kunde, der ein eigenes Feld braucht, braucht eine
  Änderung am Code – nicht nur eine Einstellung.
- **Kein Sales-Insights.** Lead-Recherche, Opportunity-Health und Mail-Entwürfe sind
  Copilot-Funktionen des Sales-MCP; wer sie will, nimmt Microsofts Server dazu (und dessen
  Allowlist und Credits).
- **Dataverse-Sicherheitsrollen gelten.** Der Agent sieht genau, was der angemeldete User
  sieht – das ist gewollt, macht aber „der Agent findet den Datensatz nicht“ zu einer
  Rechtefrage, nicht zu einem Fehler des Tools.
- **Zweite Anmeldung.** Microsoft 365 und Dynamics 365 werden getrennt angemeldet (siehe §3).

### 8. „Verbindung testen“ öffnet keinen Browser

`testen` ist der Knopf „Verbindung testen“ (docs/verbindung.md): der Client wartet 30 s, das
Programm 20 s. Eine Anmeldung im Browser dauert länger und gehört zum Knopf „Anmelden“.
`testen` fragt deshalb nur `WhoAmI` mit der vorhandenen Anmeldung und meldet ohne Anmeldung
den Hinweis auf „Anmelden“ (rote Zeile, Exit 1).

## Grenzen, die bewusst bleiben

Nicht dabei: Anlegen und Ändern von Kunden, Kontakten, Verkaufschancen und Leads (nur Notiz
und Aufgabe), Angebote und Rechnungen, `$batch`, Datei-Upload an Datensätze, Business-Skills
und der MCP-Endpunkt von Microsoft. Ein Kunde, der mehr braucht, bekommt eine Aufgabe.
