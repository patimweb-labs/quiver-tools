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
- [x] kein Token in Antworten und Ausgaben
- [x] Einträge in den Kern-Verträgen, Start als Kindprozess über stdio

## Offen

- [ ] **Nur gegen die Attrappe geprüft**, noch nicht mit einer echten Anmeldung. Zu prüfen: gilt ein
      Token für beide Server, und wie kennzeichnet der Authoring-Server seine Werkzeuge?
- [ ] Rechte in der App-Registrierung, Zustimmung und Mandanteneinstellung
      ([docs/tools/powerbi.md](../tools/powerbi.md)).
- [ ] Eintrag in der Bibliothek des quiver-Servers.
