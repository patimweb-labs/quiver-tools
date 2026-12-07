# Jira

`quiver-jira` works with **Jira Cloud** over REST API v3. It reads issues,
comments, transitions, projects, filters, people and link types, and it changes
issues — but only when the switch “Schreiben erlauben” is on for the site and the
project is inside the `nur` list.

## Access

Jira has **several** accesses, one per site. The user adds them in the quiver
window under **Tools → Jira → Sites**, and quiver passes the whole list as JSON in
`QUIVER_ACCESS` (old name `QUIVER_ZUGAENGE`). The keys of that JSON are the field
names below; the tool reads the English key first (`only`, `allow_insecure`,
`ca_certificate`, `write`) and falls back to the German one.

| Field of one site | Kind | Meaning |
| --- | --- | --- |
| `url` | URL, required | `https://example.atlassian.net` — `https` only, loopback may use `http` |
| `email` | text, required | Mail address of the Atlassian account |
| `api_token` | password, required | API token from `id.atlassian.com`; the entry links to the token page |
| `nur` | text | Comma-separated project keys; empty means “all” |
| `unverschluesselt_erlauben` | switch, default off | Allow plain `http` (loopback and test setups only) |
| `ca_zertifikat` | text | PEM file of the company CA |
| `schreiben` | switch, default off | Allows the five changing tools |

Every tool takes `connection` (name of the site). With exactly one site the name
may be left out; the spelling does not matter.

## Tools

Twelve read-only tools:

| Tool | What it does | Parameters |
| --- | --- | --- |
| `jira_status` | Sites without mail and token, with `nur`, `schreiben` and `verifyCertificate` (always `true`; no certificate switch in this entry), no request | `connection` |
| `jira_testen` | `GET /myself` — who is signed in | `connection` |
| `jira_projekte` | Projects with key, name, type and lead, with paging | `connection`, `limit` |
| `jira_suchen` | `POST /search/jql`; `project`, `status`, `assigned_to_me` and `text` build the JQL | `connection`, `jql`, `project`, `status`, `assigned_to_me`, `text`, `limit`, `page` |
| `jira_vorgang` | One issue with description (ADF → text), links, subtasks, parent | `connection`, `key`, `max_chars` (default 4000) |
| `jira_kommentare` | Comments of an issue, oldest first | `connection`, `key`, `limit`, `max_chars` |
| `jira_uebergaenge` | The transitions the issue allows | `connection`, `key`, `max_chars` |
| `jira_felder_zum_anlegen` | Issue types of a project, or the fields one type needs | `connection`, `project`, `issue_type` |
| `jira_filter_liste` | Saved filters, optionally by name | `connection`, `name`, `limit`, `max_chars` |
| `jira_filter` | One filter with its JQL | `connection`, `id`, `max_chars` |
| `jira_verknuepfungsarten` | Link types with their inward and outward wording | `connection` |
| `jira_person_suchen` | People by name or mail; the `accountId` is what `assigned_to` wants | `connection`, `query`, `limit` |

Five changing tools, all `destructiveHint`, all needing `schreiben`:

| Tool | What it does | Parameters |
| --- | --- | --- |
| `jira_anlegen` | Create an issue; `parent` makes it a subtask, which must be inside `nur` too | `connection`, `project`, `issue_type`, `title`, `description`, `assigned_to`, `parent`, `fields` |
| `jira_aendern` | Change fields; `project` is refused, `parent` only within `nur` | `connection`, `key`, `title`, `description`, `assigned_to`, `fields` |
| `jira_uebergang` | Run one of the allowed transitions, optionally with a comment, then read the new status | `connection`, `key`, `transition`, `comment` |
| `jira_kommentieren` | Add a comment | `connection`, `key`, `text` |
| `jira_verknuepfen` | Link two issues and read the link back to check the direction | `connection`, `issue`, `target`, `link_type`, `comment` |

Plus `jira_profile` (read), which shows the sites without secrets.

## Write switch

**Schreiben erlauben** (`schreiben` → `JIRA_SCHREIBEN`, English `write` →
`JIRA_WRITE`), **per site**, default off. While it is off, the five changing tools
answer “Schreiben ist für <site> aus – im quiver-Fenster einschalten.” and send
**no** request.

`nur` is a second guard: when it is set, the project of the issue is read **from
the server** before any change (`GET issue/{key}?fields=project`) and compared
case-insensitively. Outside the list there is a hint and no changing request — the
same applies to a parent issue. When creating, the project key is always read
(`GET project/{key}`) and exactly that key is sent.

## Behaviour

- **Auth** is HTTP Basic `Authorization: Basic base64(email:api_token)`. Mail and
  token appear only in that header — never in an answer, an error, a log.
- **Addresses:** `https` only (loopback excepted), checked with `url::Url`; an
  address with a user part, query or fragment is refused. No redirects, no
  cookies.
- **Values in paths** are percent-encoded; `.`, `..` and empty values are refused
  **without a request**, and the finished address is compared with the built path.
- **A `next` page** of a list is checked against the configured host before it is
  fetched.
- **Bounded JQL:** `search/jql` requires a bounded query, so a JQL without a
  condition before `order by` is refused with an explanation instead of being sent.
- **Transitions** are executed only if `jira_uebergaenge` named them (id or name;
  an ambiguous name returns the candidates). Afterwards the status is **read**
  again, not assumed.
- **409 / version conflicts, 401, 403:** a rejected token is reported and never
  retried; a missing permission is a hint. **429/503** are retried at most twice
  with `Retry-After` (max 30 s) and **only for reading** calls. A change is never
  repeated — if no answer arrives, the text says “Ausgang unklar – Stand prüfen,
  nicht einfach wiederholen”.
- **204** (empty body) after a change is success, not a read error.
- **ADF:** descriptions and comments are turned into an Atlassian Document; text
  becomes paragraphs, hard line breaks, bullet and numbered lists and code blocks.
  An unknown node is refused before sending.
- Long texts are shortened via `max_chars` (default 4000) **with a note**; lists
  show `limit` entries (default 25, at most 100) and say whether there are more.

## Connection test

The library entry carries `connectionTest: ["testen"]`, so quiver shows a
**“Verbindung testen”** button for every access in this program. Every site is asked for `myself`; the first line names the site and the account behind the token.

```
$ quiver-jira testen
OK · firma · Alex Beispiel · 130 ms
```

The first line is the summary the window shows. A failure ends with exit 1 and puts
cause and remedy in the first line on stderr (certificate → the `ca_certificate`
field, `401` → user, password or token, DNS or timeout → address and VPN). No
password, token or header appears in any line. Background:
[connection test](../verbindung.md).

Decision record: [ADR 0008](../adr/0008-jira.md).
