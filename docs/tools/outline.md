# Outline

`quiver-outline` reads, searches and edits an [Outline](https://www.getoutline.com/)
wiki — cloud or self-hosted — and can export pages as Markdown files. The API key
is only ever read from the environment and never appears in an answer, an error
text or a log.

## Access

One access, entered in the quiver window under **Tools → Outline-Wiki**. The
field names are those `quiver-outline eintrag` prints; quiver turns each of them
into the variable in the second column (`outline` + `url` → `OUTLINE_URL`).

| Field | Environment today | Kind | Meaning |
| --- | --- | --- | --- |
| `url` | `OUTLINE_URL` | URL, required | Workspace address, e.g. `https://wiki.example.test` |
| `api_key` | `OUTLINE_API_KEY` | password, required | API key from **Settings → API & Apps**, starts with `ol_api_` |
| `unverschluesselt_erlauben` | `OUTLINE_UNVERSCHLUESSELT_ERLAUBEN` | switch, default off | Allow plain `http` (see [security](../security.md)) |
| `ca_zertifikat` | `OUTLINE_CA_ZERTIFIKAT` | text | PEM file of the company CA |
| `ordner` | `OUTLINE_ORDNER` | folder | Working folder for `outline_export` |
| `schreiben` | `OUTLINE_SCHREIBEN` | switch, default off | Allows everything that changes something |

The tool also understands the English names and reads them first
(`OUTLINE_FOLDER`, `OUTLINE_ALLOW_INSECURE`, `OUTLINE_CA_CERTIFICATE`,
`OUTLINE_WRITE`); the names in the entry stay German so that stored values and
passwords survive. See [environment](../environment.md).

The address is forgiving: a bare host, a trailing slash, a pasted `/api` base or
the `/mcp` endpoint from Outline's MCP documentation are all normalised to the
workspace root.

## Tools

| Tool | Kind | What it does | Parameters |
| --- | --- | --- | --- |
| `outline_collections` | read | Collections (top-level sections) with their ids | `limit`, `offset` |
| `outline_structure` | read | Nested document tree of one collection | `collection_id` |
| `outline_search` | read | Full-text search with collection, status and date filters | `query`, `collection_id`, `status_filter`, `date_filter`, `document_id`, `limit`, `offset` |
| `outline_list` | read | Documents by recency, collection, parent or own drafts | `collection_id`, `parent_document_id`, `drafts`, `sort`, `direction`, `limit`, `offset` |
| `outline_read` | read | Markdown body of a document, optionally with its children | `id`, `include_children`, `max_chars` |
| `outline_comments` | read | Comment threads of a document, nested by reply | `document_id`, `limit`, `offset` |
| `outline_profile` | read | The access that is set, without secrets, plus `verifyCertificate: true` (this entry has no certificate switch; use `ca_zertifikat`) | – |
| `outline_create` | write | New document in a collection or below a parent | `title`, `text`, `collection_id`, `parent_document_id`, `publish`, `icon`, `template_id` |
| `outline_update` | write | Replace, append or prepend a body; rename; publish a draft | `id`, `text`, `mode`, `title`, `publish`, `icon` |
| `outline_move` | write | Move to another collection or parent | `id`, `collection_id`, `parent_document_id`, `to_top_level`, `index` |
| `outline_archive` | write | Archive, restore or unpublish a document | `id`, `action` |
| `outline_delete` | write | Move to the trash, or delete for good | `id`, `permanent` |
| `outline_comment` | write | Post a comment or a reply | `document_id`, `text`, `parent_comment_id` |
| `outline_export` | write | Write documents or a whole collection as `.md` into the working folder | `document_id`, `collection_id`, `include_children`, `target_dir`, `limit` |

Behaviour an agent can rely on:

- `outline_read` truncates the body after `max_chars` characters (default 8000,
  `0` means no limit) and says how much it left out. It **never writes a file** —
  that is what `outline_export` is for.
- `outline_export` writes into the working folder from the quiver window.
  `target_dir` is an optional **relative** subfolder; absolute paths and `..` are
  refused, existing files are never overwritten, symlinks are never followed.
  File names come from the title, never from the id alone.
- Outline errors become MCP errors with status and text — never with the API key.

## Write switch

Everything that changes something needs **Schreiben erlauben** (`schreiben` →
`OUTLINE_SCHREIBEN`, English `write` → `OUTLINE_WRITE`) for the access,
default off. While it is off, a blocked call answers with a hint naming the field
and **sends no request**. `outline_export` counts as writing because it writes
files.

## Setting it up

1. In Outline: **Settings → API & Apps** → create an API key.
2. In quiver: **Tools → Outline-Wiki** → enter the workspace address and the key.
   The entry carries a link to the token page of that workspace.
3. Check it: `quiver-outline testen` (exit 0 = reachable and signed in).

## Connection test

The library entry carries `connectionTest: ["testen"]`, so quiver shows a
**“Verbindung testen”** button for every access in this program. `auth.info` with the API key; the first line names the workspace and the user the key belongs to.

```
$ quiver-outline testen
OK · Firma · Ada · 12 ms
```

The first line is the summary the window shows. A failure ends with exit 1 and puts
cause and remedy in the first line on stderr (certificate → the `ca_certificate`
field, `401` → user, password or token, DNS or timeout → address and VPN). No
password, token or header appears in any line. Background:
[connection test](../verbindung.md).
