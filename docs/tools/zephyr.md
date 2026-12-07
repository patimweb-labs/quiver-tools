# Zephyr Scale

`quiver-zephyr` works with **Zephyr Scale Cloud** (REST v2): test cases, test
cycles, executions and their results. It reads eleven kinds of list and detail,
and it creates a test case, puts test cases into a cycle and writes a result.

## Access

Zephyr has **several** accesses, one per Zephyr environment. The user adds them in
the quiver window under **Tools → Zephyr → Zugänge**, and quiver passes the whole
list as JSON in `QUIVER_ACCESS` (old name `QUIVER_ZUGAENGE`). The keys of that JSON
are the field names below; the tool reads the English key first (`base_url`,
`project`, `only`, `allow_insecure`, `ca_certificate`, `write`) and falls back to
the German one.

| Field of one access | Kind | Meaning |
| --- | --- | --- |
| `basis_url` | URL, default `https://api.zephyrscale.smartbear.com/v2` | Base address of REST API v2 |
| `api_token` | password, required | Bearer token; in the Jira profile under “Zephyr API Access Tokens” |
| `projekt` | text | Default project key; empty means: give it per call |
| `nur` | text | Comma-separated project keys that may be written; empty means “all” |
| `unverschluesselt_erlauben` | switch, default off | Allow plain `http` (loopback only) |
| `ca_zertifikat` | text | PEM file of the company CA |
| `schreiben` | switch, default off | Allows the three changing tools |

Every tool takes `connection`; with exactly one access the name may be left out.

## Tools

| Tool | Kind | What it does | Parameters |
| --- | --- | --- | --- |
| `zephyr_status` | read | The accesses: name, base address, project, `nur`, writing, `verifyCertificate` (always `true`; no certificate switch) — no token, no request | `connection` |
| `zephyr_testen` | read | Checks the token with `/projects?maxResults=1` and names the visible projects | `connection` |
| `zephyr_projekte` | read | Projects with key, id and Jira reference | `connection`, `limit`, `offset` |
| `zephyr_testfaelle` | read | Test cases of a project, with status and priority names resolved | `connection`, `project`, `limit`, `offset` |
| `zephyr_testfall` | read | One test case with its steps or its script | `connection`, `key`, `max_chars` (default 4000) |
| `zephyr_testzyklen` | read | Test cycles of a project | `connection`, `project`, `limit`, `offset` |
| `zephyr_testzyklus` | read | One test cycle **with the number of executions per status** | `connection`, `key` |
| `zephyr_ausfuehrungen` | read | Executions of a project, optionally of one cycle | `connection`, `project`, `cycle`, `limit`, `offset` |
| `zephyr_ausfuehrung` | read | One execution with status, period, duration, kind and comment | `connection`, `execution`, `max_chars` |
| `zephyr_status_liste` | read | The allowed statuses of a project | `connection`, `project`, `kind` (`TEST_EXECUTION` default, `TEST_CASE`, `TEST_CYCLE`, `TEST_PLAN`), `limit`, `offset` |
| `zephyr_ordner` | read | Folders | `connection`, `project`, `kind` (`TEST_CASE` default, `TEST_PLAN`, `TEST_CYCLE`), `limit`, `offset` |
| `zephyr_profile` | read | The accesses of the entry, without tokens | – |
| `zephyr_testfall_anlegen` | write | Create a test case | `connection`, `project`, `name`, `objective`, `precondition`, `folder` |
| `zephyr_zyklus_testfaelle_hinzufuegen` | write | Put test cases into a cycle — one execution per test case | `connection`, `cycle`, `test_cases`, `status`, `environment` |
| `zephyr_ergebnis_eintragen` | write | Set status and comment on an execution | `connection`, `execution`, `status`, `comment` |

`limit` is at most 100 (default 25), `offset` starts at 0. Names for statuses,
priorities, projects, environments and cycles are fetched from the endpoints the
OpenAPI names — the links the API returns carry only `id` and `self`, no `key` and
no `name`. Use `zephyr_status_liste` to get the status names a result may use.

## Write switch

**Schreiben erlauben** (`schreiben` → `ZEPHYR_SCHREIBEN`, English `write` →
`ZEPHYR_WRITE`), **per access**, default off. While it is off, the three changing
tools answer with a hint and send **no** request.

`nur` is a second guard: when it is set, the project key is read **from the
server** (`GET /projects/{id}`) and compared before anything is written.

## Behaviour

- **Token** is sent only as `Authorization: Bearer`; it appears in no answer, no
  error, no log and no `Debug` output.
- **`basis_url`** must be `https` (loopback excepted) and is checked with
  `url::Url`; addresses with a user part, query or fragment are refused.
- **No redirects.** A `next` page is refused **without a further request** when
  its origin differs — scheme, host **and** port are compared.
- **Values in paths** are checked and percent-encoded; `.`, `..` and empty values
  are refused before a request, and the finished address is compared with the
  built path.
- **429/503** are retried at most twice, honouring `Retry-After`, and **only for
  reading** calls; a create or update is never repeated.
- Long texts are shortened via `max_chars` with a note.

## Connection test

The library entry carries `connectionTest: ["testen"]`, so quiver shows a
**“Verbindung testen”** button for every access in this program. Asks `projects` with the token; the first line names the access and says that the token is valid.

```
$ quiver-zephyr testen
OK · firma · Token gilt, 3 Projekt(e) sichtbar · 90 ms
```

The first line is the summary the window shows. A failure ends with exit 1 and puts
cause and remedy in the first line on stderr (certificate → the `ca_certificate`
field, `401` → user, password or token, DNS or timeout → address and VPN). No
password, token or header appears in any line. Background:
[connection test](../verbindung.md).

Decision record: [ADR 0010](../adr/0010-zephyr.md).
