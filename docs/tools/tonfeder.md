# Tonfeder

`quiver-tonfeder` brings the conversations from
[Tonfeder](https://github.com/patimweb-labs/tonfeder) — the local dictation
app that also transcribes calls — to any agent behind quiver. Read-only.

Tonfeder has its own MCP server: while the app runs, it listens on
`http://127.0.0.1:29813/mcp` (loopback only, bearer token, Streamable HTTP with
JSON answers). `quiver-tonfeder` is a **broker** like `quiver-zep`: a stdio MCP
server that passes Tonfeder's tools through unchanged. What it adds: when
Tonfeder is closed or the token is wrong, every tool answers with a sentence
that says what to do — the entry in quiver does not fail.

## Access

One access, entered in the quiver window under **Tools → Tonfeder**.

| Field | Environment | Kind | Meaning |
| --- | --- | --- | --- |
| `url` | `TONFEDER_URL` | URL, required, default `http://127.0.0.1:29813/mcp` | Tonfeder's MCP address. The default fits; Tonfeder shows it under Settings → Data → MCP server |
| `token` | `TONFEDER_TOKEN` | password, required | In Tonfeder: Settings → Data → MCP server → “Token kopieren”. After “Neues Token” in Tonfeder it must be entered again |

Only `https` or a loopback address is accepted (`kern::net::adresse_erlaubt`);
the token never appears in an answer, a log line or `Debug` output.

## Tools

`tools/list` is what Tonfeder offers, plus `tonfeder_profile` from the core. If
Tonfeder is not running when the list is fetched, the broker returns the list it
ships with (`crates/tonfeder/src/werkzeuge.json`), so an agent whose client
fetches the list only once still has the tools once Tonfeder is started.

| Tool | Kind | What it does | Parameters |
| --- | --- | --- | --- |
| `gespraeche_liste` | read | Latest conversations: id, title, start, duration, participants | `anzahl` (1–50, default 20) |
| `gespraech_lesen` | read | One conversation as `[mm:ss] Name: Text` | `id` |
| `gespraeche_suchen` | read | Full-text search in titles and utterances, case-insensitive | `text`, `anzahl` |
| `tonfeder_profile` | read | The access that is set, without the token | – |

There is no write switch: Tonfeder offers nothing that changes data.

## Connection test

`quiver-tonfeder testen` sends `initialize` and `tools/list`:
`OK · Tonfeder 0.4.0 · 3 Werkzeuge · 2 ms`. Failures name the cause — Tonfeder
not running, MCP server switched off, token rejected.
