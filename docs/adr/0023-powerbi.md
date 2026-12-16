# 0023 – Power BI: zwei offizielle MCP-Server hinter einem Schreibschalter

> Stand: 2026-12-16. Aufgabe: [docs/aufgaben/42-powerbi.md](../aufgaben/42-powerbi.md).
> Baut auf [0004](0004-zep-offizieller-mcp.md) (Vermittler) und
> [0020](0020-dynamics-ueber-dataverse.md) (Entra-Anmeldung, eigener Tresor) auf.

## Kontext

Agenten sollen Berichte und Semantikmodelle in Power BI lesen **und** Modelle bauen. Microsoft
bietet dafür zwei gehostete MCP-Server:

| | Fabric IQ | Power BI Authoring |
|---|---|---|
| Zweck | Berichte und Modelle finden, Schema, DAX | Tabellen, Measures, Beziehungen anlegen und ändern |
| Ändert etwas | nie | ja, sofort im Dienst |
| Stand | allgemein verfügbar | Vorschau |
| Voraussetzung | Leserecht auf Bericht oder Modell | Mandanteneinstellung, Schreibrecht auf dem Modell |

Beide nennen in ihren Metadaten (RFC 9728) dieselbe Audience `https://api.fabric.microsoft.com`.

## Entscheidung

1. **Ein Programm, zwei Server.** `quiver-powerbi` vermittelt beide und führt die Werkzeuglisten
   zusammen. Namen, Schemas und Antworten bleiben. Trägt ein Bau-Werkzeug einen lesenden Namen,
   bekommt es den Vorsatz `authoring_`.
2. **Bauen hängt am Schalter „Schreiben erlauben“**, wie überall (Standard aus, setzt der User am
   Gerät). Aus heißt: der Authoring-Server wird nicht angesprochen, und vom lesenden Server geht
   nur durch, was in der festen Liste `server::LESEND` steht. Die Kennzeichnung der Gegenseite
   zählt dafür nicht (Härtung Paket 4).
3. **Anmeldung wie Dynamics 365:** Entra, PKCE, eigener Tresor; Scope
   `https://api.fabric.microsoft.com/.default offline_access`.
4. **Das Token wechselt, die Sitzung bleibt.** Der Authoring-Server merkt sich das verbundene
   Modell in der MCP-Sitzung. Ein eigener HTTP-Client unter rmcp (`transport`) setzt deshalb je
   Anfrage ein gültiges Token ein, statt nach Ablauf neu zu verbinden.
5. **401 wird auch bei ändernden Aufrufen einmal wiederholt** (Abweichung von ZEP): der Server hat
   die Anfrage dann abgelehnt, nicht ausgeführt. Andere Fehler werden nie wiederholt.
6. **Ein Ausfall bleibt auf seiner Seite.** Ist das Bauen nicht freigeschaltet, geht das Lesen
   weiter; `powerbi_profile` nennt den Grund. Fehlende Listen werden im Hintergrund nachgeholt.

## Verworfen

- **Nur Fabric IQ:** Modelle bauen gehört zum Auftrag.
- **Der lokale Authoring-Server** (`npx @microsoft/powerbi-modeling-mcp`): läuft nicht unter macOS
  und bräuchte Node auf jedem Gerät.
- **Zwei Programme:** zwei Anmeldungen und zwei Einträge für dieselbe Audience.
- **Die REST-API selbst nachbauen:** sie kann Modelle nicht im Einzelnen ändern; dafür wäre der
  XMLA-Endpunkt nötig.

## Preis

- Die Werkzeuge zum Bauen gehören Microsoft und sind Vorschau: Namen und Verhalten können sich
  ändern. Deshalb steht keiner dieser Namen im Code.
- `.default` verlangt alles, was der App-Registrierung für den Power BI Service zugestimmt ist. Das
  Token kann also auch bei ausgeschaltetem Schalter mehr, als das Programm damit tut.
- Eine abgelaufene MCP-Sitzung (404) baut rmcp neu auf; das Modell ist dann getrennt, und der Agent
  muss es neu verbinden.
- Eine direkte Abhängigkeit von `reqwest` 0.13, weil rmcp diese Fassung benutzt.
