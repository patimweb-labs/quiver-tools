# 43 – quiver-personio (Personio über den offiziellen MCP)

Neues Crate `crates/personio`, Programm `quiver-personio`. Entscheidungen:
[docs/adr/0024-personio.md](../adr/0024-personio.md). Vorlagen: `crates/zep`
(Vermittler, Metadaten, PKCE, Loopback), `crates/powerbi` (Anmeldung, Transport,
Schreibschalter).

## Abnahme

- [x] Schalter aus: nur Werkzeuge, die der Personio-MCP als lesend kennzeichnet;
      alles andere antwortet mit dem Hinweis und stellt **keine** Anfrage
- [x] Schalter an: auch das verändernde Werkzeug geht durch
- [x] Anmeldung im Browser (Authorization Code + PKCE, Loopback), `anmelden`,
      `status`, `abmelden`, `testen`; kein Werkzeugaufruf öffnet einen Browser
- [x] `audience` und Scope `mcp:access` kommen aus den Metadaten am Ursprung der
      MCP-Adresse (der Anmeldedienst nennt sie nicht)
- [x] Token läuft ab: 401 → erneuern → einmal wiederholen, dieselbe Sitzung
      (Attrappe)
- [x] ohne Anmeldung ein Hinweis, keine Anfrage, kein Browser
- [x] Hermes-Format: jede durchgereichte Antwort trägt `resultType`, jedes
      Eingabeschema `"type": "object"`
- [x] kein Token in Antworten und Ausgaben
- [x] Einträge in den Kern-Verträgen, Start als Kindprozess über stdio

## Offen

- [ ] **Anmeldung mit echtem Konto:** Die Metadaten sind gegen den echten Dienst
      geprüft (`cargo test -p quiver-personio --test echt -- --ignored`), der
      Browser-Ablauf nur gegen die Attrappe. Danach: `quiver-personio anmelden`,
      Werkzeugliste holen, ein lesendes Werkzeug aufrufen.
- [ ] **Schreiben mit echtem Konto:** `Create absence request` mit
      eingeschaltetem „Write access“ in Personio; danach prüfen, wie Personio
      seine Werkzeuge kennzeichnet (`personio_profile`, `tools/list`).
- [ ] Eintrag in der Bibliothek des quiver-servers.
