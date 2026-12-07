# Confluence

`quiver-confluence` works with **Confluence Cloud**: spaces, pages, child pages,
comments, attachments and labels, search over CQL, and creating or changing pages.
Email and API token never reach an agent.

## Access

Confluence has **several** accesses, one per site. The user adds them in the
quiver window under **Tools → Confluence → Sites**, and quiver passes the whole
list as JSON in `QUIVER_ACCESS` (old name `QUIVER_ZUGAENGE`). The keys of that JSON
are the field names below; the tool reads the English key first (`only`,
`allow_insecure`, `ca_certificate`, `write`) and falls back to the German one.

| Field of one site | Kind | Meaning |
| --- | --- | --- |
| `url` | URL, required | `https://example.atlassian.net` — **without** `/wiki` |
| `email` | text, required | Mail address of the Atlassian account |
| `api_token` | password, required | API token from `id.atlassian.com` (valid for all Atlassian products); the entry links to the token page |
| `nur` | text | Comma-separated space keys that may be written; empty means “all” |
| `unverschluesselt_erlauben` | switch, default off | Allow plain `http` (loopback only) |
| `ca_zertifikat` | text | PEM file of the company CA |
| `schreiben` | switch, default off | Allows the four changing tools |

Every tool takes `connection`; with exactly one site the name may be left out
(case does not matter).

## Tools

| Tool | Kind | What it does | Parameters |
| --- | --- | --- | --- |
| `confluence_status` | read | The sites — without token and mail, without a request; `verifyCertificate: true` (no switch for the certificate in this entry) | `connection` |
| `confluence_testen` | read | Who is signed in (older API) | `connection` |
| `confluence_bereiche` | read | Spaces with key, name, id and kind | `connection`, `keys` (e.g. `ENG,OPS`), `limit` |
| `confluence_suchen` | read | CQL search, or `text` and `space` built into a CQL query | `connection`, `cql`, `text`, `space`, `limit` |
| `confluence_seite` | read | A page by `id` or by `space` and `title`; content as text, `as_storage` for the original | `connection`, `id`, `space`, `title`, `as_storage`, `max_chars` (default 4000) |
| `confluence_unterseiten` | read | Child pages with id, title and state | `connection`, `id`, `limit` |
| `confluence_kommentare` | read | Footer comments with author id, date and text | `connection`, `id`, `limit`, `max_chars` |
| `confluence_anhaenge` | read | Attachments: name, media type, size, version — the list only, nothing is downloaded | `connection`, `id`, `limit` |
| `confluence_labels` | read | Labels of a page with prefix and name | `connection`, `id`, `limit` |
| `confluence_profile` | read | The sites of the entry, without token and mail | – |
| `confluence_seite_anlegen` | write | Create a page in a space, optionally below a parent | `connection`, `space`, `title`, `text`, `storage`, `parent` |
| `confluence_seite_aendern` | write | Change title and content; `version` is required, `append` appends | `connection`, `id`, `version`, `title`, `text`, `storage`, `status`, `append` |
| `confluence_kommentieren` | write | Write a footer comment | `connection`, `id`, `text`, `storage` |
| `confluence_label_hinzufuegen` | write | Add a global label (older API) | `connection`, `id`, `label` |

Exactly one of `text` and `storage` is required for content: `text` is
HTML-escaped and put into paragraphs, `storage` is passed on unchanged.

## Write switch

**Schreiben erlauben** (`schreiben` → `CONFLUENCE_SCHREIBEN`, English `write` →
`CONFLUENCE_WRITE`), **per site**, default off. While it is off, the four changing
tools answer with a hint and send **no** request.

`nur` is a second guard: when it is set, the space key is read **from the server**
(the space of the page, or `spaces?keys=…`) and compared case-insensitively. A
write outside those spaces is refused without a changing request.

## Changing loses nothing

`confluence_seite_aendern` reads the page first (version, title, state, content),
compares the `version` the agent passed with the one on the server and writes only
when they match, with `version.number + 1`. If they differ, or the server answers
`409`, the answer is “Seite wurde inzwischen geändert – neu lesen” and **nothing**
is overwritten.

Four cases abort **without** a `PUT`, because they would lose data:

- `append: true` but the answer carries no `body.storage.value` — appending to an
  empty old content would replace the page.
- No `title` in the answer and none in the call — “(ohne Titel)” is never sent.
- No `status` in the answer — the status is required in the `PUT` body.
- `version` is not an integer ≥ 1, or `version.number + 1` overflows.

`status` is sent only as the specification allows (`current` or `draft`); without
it the state read stays, so a published page never turns into a draft by accident.
`parent` on create is read: a parent in another space is refused with a message and
**no** `POST`.

## Behaviour

- **Auth** is HTTP Basic with mail and token; both appear only in that header.
- **Only https** (loopback excepted), checked with `url::Url`; no redirects; a
  `_links.next` page is only fetched when scheme, host and port match the site.
- **Values in paths** are encoded; empty values, `.`, `..` and `...` are refused
  **without a request**, and the finished address is compared with the built path.
- **An unreadable body is an error, never “empty”**: after a change with 2xx the
  text says “ausgeführt, Antwort nicht lesbar”; when no answer arrives at all it
  says “Ausgang unklar – Stand prüfen, nicht einfach wiederholen”.
- **401/403/429/503:** a rejected token is reported and never retried; a missing
  permission is a hint. `429` and `503` are retried at most twice (`Retry-After`,
  max 30 s) and **only for `GET`**.
- **204 is success.** Lists show `limit` entries (default 25, at most 100) and say
  whether there are more; long texts are shortened via `max_chars` with a note.

## Connection test

The library entry carries `connectionTest: ["testen"]`, so quiver shows a
**“Verbindung testen”** button for every access in this program. Every site in the list is logged on; the first line names the site and the account behind the token.

```
$ quiver-confluence testen
OK · Firma · Ada · 120 ms
```

The first line is the summary the window shows. A failure ends with exit 1 and puts
cause and remedy in the first line on stderr (certificate → the `ca_certificate`
field, `401` → user, password or token, DNS or timeout → address and VPN). No
password, token or header appears in any line. Background:
[connection test](../verbindung.md).

Decision record: [ADR 0009](../adr/0009-confluence.md).
