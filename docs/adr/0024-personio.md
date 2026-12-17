# 0024 – Personio: der offizielle MCP, angemeldet im Browser

> Stand: 2026-12-17. Aufgabe: [docs/aufgaben/43-personio.md](../aufgaben/43-personio.md).
> Baut auf [0004](0004-zep-offizieller-mcp.md) (Vermittler) und
> [0023](0023-powerbi.md) (Vermittler mit Anmeldung) auf.

## Kontext

Personio bietet einen **offiziellen MCP-Server** an: `https://app.personio.com/mcp`
(Streamable HTTP, dieselbe Adresse für jede Organisation). Ein Nachbau über die
Personio-API wäre doppelte Pflege – der offizielle Server bringt die Werkzeuge
für Mitarbeitende, Beschäftigungen, Abwesenheiten, Abteilungen, Teams, Gehälter,
Leistungsbeurteilungen, Jubiläen und Bewerbungen mit, und er sieht nur, was das
angemeldete Konto in Personio sehen darf.

Zwei Eigenheiten, die es bei ZEP und Power BI nicht gibt:

1. **Keine Dynamic Client Registration (DCR).** Personio sagt ausdrücklich, dass
   es weder DCR noch Client-IDs je Organisation unterstützt. Die Client-ID ist
   für alle Organisationen dieselbe und steht in den **persönlichen
   Einstellungen** des Users (Personio MCP → Andere Clients). Es gibt kein
   Secret (öffentlicher Client, `token_endpoint_auth_method = none`).
2. **Feste Rückleitungen.** Für die manuelle Client-ID lässt Personio nur eine
   kurze Liste von Callback-Adressen zu. Darunter sind vier Loopback-Adressen:
   `http://localhost:5000/callback`, `http://localhost:5000/oauth/callback`,
   `http://127.0.0.1:33418` und `http://localhost:33418`.

Dazu kommt die Metadaten-Eigenheit: Der Anmeldedienst (`login.personio.com`,
Auth0) nennt in seinen Metadaten eine Authorize-Adresse **ohne** `audience`;
Personio veröffentlicht am Ursprung der MCP-Adresse eine zweite Fassung mit
`?audience=https://app.personio.com/mcp` und dem Scope `mcp:access`. Ohne diese
Audience stellt der Anmeldedienst ein Token für die falsche Ressource aus.

## Entscheidung

1. **`quiver-personio` ist ein Vermittler.** Ein lokaler stdio-MCP (`rmcp`)
   reicht `list_tools`/`call_tool` des Personio-MCP 1:1 durch; dazu kommt
   `personio_profile` und die Anmeldung.
2. **Anmeldung im Browser** (Authorization Code + PKCE, öffentlicher Client):
   `quiver-personio anmelden` öffnet die Authorize-Adresse, ein Loopback-Lauscher
   nimmt den Code an, `state` wird in Konstantzeit verglichen. Der User wählt im
   Browser seine Organisation und meldet sich mit seinem Personio-Konto an. Kein
   Werkzeugaufruf öffnet je einen Browser.
3. **Die Client-ID trägt der User ein** (`client_id`, Text, Pflichtfeld) – sie
   ist kein Geheimnis und steht in seinen persönlichen Einstellungen. Ein
   `eintrag`-Feld ist sie nicht: sie ist für alle Geräte gleich, aber nicht vom
   Admin gesetzt.
4. **Die Rückleitung kommt aus der festen Liste** ([`anmeldung::UMLEITUNGEN`]).
   Gebunden wird die erste, die frei ist; bei `localhost` auf beiden Stacks
   (127.0.0.1 und ::1), weil ein Browser `localhost` gern zuerst als ::1
   auflöst. Port 5000 ist auf macOS oft vom AirPlay-Empfänger belegt, deshalb
   stehen die beiden 33418-Adressen daneben.
5. **Alles aus den Metadaten, nur die MCP-Adresse fest.** Protected Resource
   Metadata (RFC 9728) und Authorization Server Metadata (RFC 8414) werden
   gelesen, nicht geraten. Nennt der Ursprung der MCP-Adresse denselben
   Token-Endpunkt wie der Authorization Server, geht seine Fassung vor – sie
   trägt `audience` für die Ressource und den Scope `mcp:access`. Fehlt `S256`
   oder erlaubt der Dienst keine öffentlichen Clients, bricht die Anmeldung ab.
6. **Schreibschutz über den Kern** (`kern::schutz::schreibschutz`): Was Personio
   nicht als `read_only_hint = true` kennzeichnet, ist ohne den Schalter
   „Schreiben erlauben“ gesperrt, und es geht **keine** Anfrage hinaus. Personio
   kennzeichnet seine verändernde Aktion selbst (`Create absence request`) und
   schaltet sie serverseitig nur mit „Write access“ frei. Die Werkzeugnamen
   stehen bewusst **nicht** im Code – Personio darf sie ändern.
7. **Refresh-Token im eigenen Tresor** (verschlüsselte Datei, wie Dynamics und
   Power BI: `m365_anmeldung::DateiTresor::fuer_programm("quiver-personio")`,
   Schlüssel ist die MCP-Adresse). Das Access-Token lebt nur im Arbeitsspeicher;
   ein rotiertes Refresh-Token wird sofort gesichert. Die Hintergrund-Erneuerung
   greift bei 80 % der Laufzeit.
8. **401 → erneuern, einmal wiederholen** (im HTTP-Client unter rmcp, wie bei
   Power BI): Ein `401` heißt, dass der Server die Anfrage nicht ausgeführt hat;
   die MCP-Sitzung bleibt dabei bestehen.
9. **Ein Ausfall bleibt Text.** Ohne Anmeldung antwortet jedes Werkzeug mit dem
   Hinweis auf das quiver-Fenster, kein MCP-Fehler; `personio_profile` nennt
   Verbindung und Schreibschalter.

## Verworfen

- **Die Personio-API nachbauen:** doppelte Pflege, eigene Tool-Namen, hinter
  jedem Personio-Update zurück. Personio empfiehlt den MCP-Server selbst.
- **CIMD (Client ID Metadata Documents):** der empfohlene Weg für große
  KI-Werkzeuge, aber er braucht ein öffentlich erreichbares HTTPS-Dokument als
  `client_id`. Ein lokales Programm auf dem Gerät des Users kann das nicht
  anbieten.
- **DCR:** von Personio ausdrücklich nicht unterstützt.
- **Benutzer und Passwort wie bei ZEP:** Personio verlangt die
  Organisationsauswahl und die Anmeldung im Browser (Auth0, MFA möglich) – eine
  Formularroutine gäbe es nicht.
- **Eine feste Liste lesender Werkzeugnamen wie bei ZEP:** die Namen stehen
  nicht in Personios Dokumentation (dort stehen die Namen der Admin-Schalter) und
  dürfen sich ändern; die Kennzeichnung der Gegenseite ist die Wahrheit.

## Preis

- **Personio MCP ist Vorschau** (Tarif Core Pro; ein Admin muss ihn unter
  Einstellungen → Konto & Support → KI-Funktionen einschalten, Schreiben
  zusätzlich unter „Write access“). Namen, Schemas und Kennzeichnungen der
  Werkzeuge kommen von Personio und können sich ändern.
- **Die Client-ID ist Handarbeit:** Der User kopiert sie einmal aus den
  persönlichen Einstellungen in das quiver-Fenster.
- **Feste Ports:** Sind 5000 und 33418 belegt, scheitert `anmelden` mit einer
  Meldung, die die belegten Adressen nennt; ein anderer Port ist nicht erlaubt.
  `PERSONIO_REDIRECT_URIS` kann die Liste ersetzen (nur für Attrappen gedacht).
- **Schreibschutz folgt der Gegenseite:** Kennzeichnet Personio ein neues
  veränderndes Werkzeug fälschlich als lesend, ginge es ohne Schalter durch.
  Personio schaltet Schreiben aber serverseitig frei („Write access“ ist aus,
  bis ein Admin es einschaltet).
- **Kein „Angemeldet als …“:** das Profil-Token nennt keinen Namen; `status`
  sagt nur „Angemeldet“.
- **Ein Zugang je Werkzeug:** zwei Personio-Organisationen brauchen zwei
  Bibliothekseinträge (SPEC §2).
