# 41 – quiver-web (das öffentliche Web lesen und durchsuchen)

Neues Crate `crates/web`, Programm `quiver-web`. Entscheidungen:
[docs/adr/0022-web.md](../adr/0022-web.md). Vorlage zum **Ablesen**: `crates/skills` (Server mit
eigenen Werkzeugen), `crates/tonfeder` (schlankes Programm).

## Umfang

| Modul | Inhalt |
|---|---|
| `ziel` | Adresse prüfen (http/https, kein Benutzerteil), Sperrliste, auflösen, jede Adresse öffentlich (ADR §3) |
| `abruf` | Abruf mit festgehaltener Adresse, Weiterleitungen nur auf derselben Website, 8 MB, 30 s |
| `umwandeln` | HTML → Markdown (Readability, ganze Seite, roh), PDF → Text, Zeichensatz, Links |
| `suche` | SearXNG (JSON), Brave Search (API), Domainfilter |
| `speicher` | 15 Minuten, 32 Dokumente, nur im Speicher |
| `werkzeug` | fünf Felder, `testen` |
| `server` | `web_lesen`, `web_links`, `web_suchen`, `web_profile` |

Neue Abhängigkeiten: `dom_smoothie`, `dom_query`, `htmd`, `pdf-extract`, `encoding_rs`.

## Abnahme

- [x] Interne Adressen (v4, v6, verpackt, NAT64) gesperrt; Loopback nur mit `allow_internal`
      (Unit + Attrappe)
- [x] Sperrliste trifft Domain und Unterdomains
- [x] Artikel als Markdown ohne Skripte, mit absoluten Links; Rückfall auf die ganze Seite
- [x] Stücke mit `start_index`, Gesamtlänge und Fortsetzung in der Antwort
- [x] Weiterleitung auf derselben Website verfolgt, auf fremden Host gemeldet
- [x] Bild → Fehler mit Inhaltsart, HTTP 404 → Fehler
- [x] Links: absolut, eindeutig, nur http(s), filterbar
- [x] SearXNG mit Sprache, Zeitraum und Domainfiltern (Attrappe); Brave-JSON gelesen
- [x] `web_suchen` fehlt, wenn keine Suche eingerichtet ist
- [x] alle Werkzeuge `read_only_hint`; Eintrag in den Kern-Verträgen (`alle_programme`,
      `eintrag_namen`, `verbindungstest`)
- [x] Prüfbefehl grün

## Offen

- [ ] SearXNG-Instanz auf hera (Landscape-Repo) und Adresse im Satz Basis.
- [ ] Brave-Antworten nur gegen festes JSON geprüft, nicht gegen die echte API.
- [ ] PDF nur auf Fehlerfall geprüft; ein echtes PDF als Testdatei fehlt.
