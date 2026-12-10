# 39 – quiver-dynamics (Dynamics 365 über die Dataverse-Web API)

Neues Crate `crates/dynamics`, Programm `quiver-dynamics`. Vorlage zum **Ablesen**, nicht
zum Übersetzen: `crates/m365` (Anmeldung, Unterbefehle, Tresor), `crates/devops` und
`crates/jira` (Struktur: `werkzeug`, `client`, `daten`, `fehler`, `format`, `server`,
Attrappe). Die Schnittstelle ist die **Dataverse-Web API v9.2**
(`https://learn.microsoft.com/power-apps/developer/data-platform/webapi/overview`).

Entscheidungen: [docs/adr/0020-dynamics-ueber-dataverse.md](../adr/0020-dynamics-ueber-dataverse.md).

## Felder im quiver-Fenster

Genau ein Zugang (kein `mehrfach`). Felder in dieser Reihenfolge:

| Feld | Art | Pflicht | Quelle | Hilfe |
|---|---|---|---|---|
| `client_id` | Text | ja | `server` | Anwendungs-ID der App-Registrierung (wie `quiver-m365`), nicht eingebaut |
| `url` | Url | ja | `server` | die Organisations-URL; die App-Adresse aus dem Browser darf hinein (Pfad, Abfrage, Fragment fallen weg) |
| `tenant` | Text | nein | `server`, Standard `organizations` | Tenant-ID; `organizations` heißt „der Mandant des Kontos“ |
| `schreiben` | Schalter, **Standard aus** | nein | `client` | erlaubt Notiz und Aufgabe |

`url` und `tenant` sind für alle Geräte gleich: sie kommen über
`Werkzeug::felder_vom_server()` in den Satz (Quelle `server`, wie das Feld `tenant` in
`quiver-m365`), nicht in die Konfiguration jedes Users. `schreiben` bleibt beim User.

**Kein Feld ist ein Geheimnis** – es gibt keine Zugangsdaten. Der Eintrag trägt darum
`anmeldung = { anmelden: ["anmelden"], status: ["status"], abmelden: ["abmelden"] }`
(Kern-Erweiterung, siehe ADR §7).

## Anmeldung

`crates/m365-anmeldung` wiederverwenden, **nicht** nachbauen. Nötig ist eine kleine
Erweiterung dort:

- `EntraAnmeldung::mit_praefix(konfig, tresor, browser, "DYNAMICS")` – liest
  `DYNAMICS_ACCESS_TOKEN` statt `M365_ACCESS_TOKEN`. `neu()` ruft es mit `"M365"`.

In `crates/dynamics` liegt nur die Festlegung, **wofür** angemeldet wird
(`anmeldung::Ziel` aus `url` + `tenant`) und **welche Scopes** gelten:

```
https://<org>/user_impersonation
offline_access
```

Regeln wie bei m365: kein Browser im MCP-Betrieb (`ohne_browser`), **eigener** Tresor
`DateiTresor::fuer_programm("quiver-dynamics")` (ohne Umzug vom alten Ort von `quiver-m365`,
ADR 0020 §3), `DYNAMICS_VAULT=memory` (alt `DYNAMICS_TRESOR=speicher`) für Tests,
`DYNAMICS_BROWSER=erlaubt` für den Handbetrieb.

Unterbefehle wie bei m365: `anmelden` (5 min Wartezeit, danach `WhoAmI`), `status` (ohne
Browser, Exit 1 wenn nicht angemeldet), `abmelden`. Exit 2 ist ein Fehler, der Text nennt nie
ein Token.

## Client (`src/client.rs`) – der einzige Ort mit Netz

- `net::client("quiver-dynamics")` aus dem Kern: keine Weiterleitung, 60 s Frist.
- Kopfzeilen: `Authorization: Bearer <token>`, `Accept: application/json`,
  `OData-MaxVersion: 4.0`, `OData-Version: 4.0` und
  `Prefer: odata.include-annotations="OData.Community.Display.V1.FormattedValue"`.
- `401` → **einmal** `anmeldung.verwerfen()` und wiederholen; danach Anmeldefehler.
- `429` → nur lesend, höchstens zweimal, `Retry-After` (höchstens 5 s).
- `204`/leerer Rumpf → `Value::Null`, kein Fehler.
- Fehlerform von Dataverse: `{"error":{"code","message"}}` → ein Satz, ohne HTML, gekürzt.
- Adressen `…/api/data/v9.2/<pfad>`; Abfragen über `odata::Abfrage` (`$select`, `$filter`,
  `$top`, `$orderby`, `$expand`), Werte escaped.

## Werkzeuge

Lesend (`read_only_hint`):

| Werkzeug | Endpunkt / Regel |
|---|---|
| `dynamics_status` | keine Anfrage: Organisation, Web-API, Mandant, `schreiben` |
| `dynamics_benutzer` | `GET WhoAmI`, dann `systemusers(<UserId>)` für Name und Mail |
| `dynamics_kunden` | `GET accounts?$filter=(contains(name,'x') or contains(accountnumber,'x'))`, `$top` |
| `dynamics_kunde` | `GET accounts(<id>)` mit Feldern |
| `dynamics_kontakte` | `GET contacts`, Suche über `fullname`/`emailaddress1`/`telephone1`, optional `_parentcustomerid_value eq <id>` |
| `dynamics_verkaufschancen` | `GET opportunities`, `nur_offene` (Standard) → `statecode eq 0`, `$orderby=estimatedclosedate asc` |
| `dynamics_verkaufschance` | `GET opportunities(<id>)` |
| `dynamics_leads` | `GET leads`, `nur_offene` → `statecode eq 0` |
| `dynamics_verlauf` | `GET activitypointers?$filter=_regardingobjectid_value eq <id>`; ohne Bezug ein Hinweis **ohne** Anfrage |

Verändernd (`destructive_hint`, nur mit `schreiben`):

| Werkzeug | Endpunkt |
|---|---|
| `dynamics_notiz_anlegen` | `POST annotations` mit `objectid_account@odata.bind` bzw. `objectid_opportunity@odata.bind` |
| `dynamics_aufgabe_anlegen` | `POST tasks`, optional `regardingobjectid_account@odata.bind` und `scheduledend` (`JJJJ-MM-TT` → `…T23:59:00Z`) |

Dazu `dynamics_profile` aus dem Kern. Ids müssen GUIDs sein, sonst `invalid_params` ohne
Anfrage.

## Abnahmekriterien

- [ ] `cargo fmt --all --check && cargo clippy --all-targets -- -D warnings && cargo test --workspace` grün
- [ ] `quiver-dynamics eintrag` liefert `id: "dynamics"`, die drei Felder (zwei `quelle: server`),
      Umgebung `DYNAMICS_*` auf `${feld}` und den Block `anmeldung` mit den drei Unterbefehlen
- [ ] `--help` nennt `anmelden`, `status`, `abmelden`, `testen`, `eintrag`
- [ ] Attrappe in `tests/attrappe`: unbekannter Pfad `404` mit Dataverse-Fehler, falscher
      Token `401`, `$top > 100` `400`
- [ ] Tests für: Suche mit Escaping, Id-Prüfung (kein Pfad-Ausbruch), 401-Erneuerung (zwei
      Anfragen), 429-Wiederholung (nur lesend), Schreibschutz (kein Aufruf bei `schreiben` aus)
- [ ] kein Token in Antwort, Fehler, Log oder Testausgabe
- [ ] README-Abschnitt, `crates/dynamics/README.md`, SPEC §1/§2f/§4/§5, ADR 0020, `docs/tools/dynamics.md`
