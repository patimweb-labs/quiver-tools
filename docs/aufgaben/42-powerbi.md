# 42 – quiver-powerbi (Berichte lesen, Semantikmodelle bauen)

Neues Crate `crates/powerbi`, Programm `quiver-powerbi`. Entscheidungen:
[docs/adr/0023-powerbi.md](../adr/0023-powerbi.md). Vorlagen: `crates/zep` (Vermittler),
`crates/dynamics` (Anmeldung).

## Abnahme

- [x] Schalter aus: nur Werkzeuge aus der festen Liste, keine Anfrage an den Authoring-Server
- [x] Schalter an: beide Listen; ein Werkzeug ohne Kennzeichnung gilt als verändernd
- [x] Token läuft mitten im Bauen ab: dieselbe Sitzung, genau eine Ausführung (Attrappe)
- [x] Bauen nicht freigeschaltet: Lesen geht weiter, der Grund steht in `powerbi_profile`
- [x] ohne Anmeldung ein Hinweis, keine Anfrage, kein Browser
- [x] Hermes-Format: jede durchgereichte Antwort trägt `resultType`, jedes Eingabeschema
      `"type": "object"` (`kern::mcp::durchgereicht`, `fremdes_werkzeug`; auch ZEP und Tonfeder);
      mit der MCP-Bibliothek von Hermes (`mcp` 2.0.0) auf beiden Protokollwegen geprüft
- [x] kein Token in Antworten und Ausgaben
- [x] Einträge in den Kern-Verträgen, Start als Kindprozess über stdio

## Offen

- [x] Lesen mit echter Anmeldung: Verbindung und Werkzeugliste (2026-12-16). Dabei gefunden: Fabric IQ
      lehnt die MCP-Fassung `2026-07-28` beim Handschlag ab; der Client nennt jetzt `2025-11-25`.
- [ ] **Bauen mit echter Anmeldung:** bisher nur `FeatureNotAvailable` (Mandanteneinstellung, siehe
      [docs/tools/powerbi.md](../tools/powerbi.md)). Danach prüfen, wie der Authoring-Server seine
      Werkzeuge kennzeichnet.
- [ ] Eine echte DAX-Abfrage.
- [ ] Eintrag in der Bibliothek des quiver-Servers.
