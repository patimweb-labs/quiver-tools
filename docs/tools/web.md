# Web

`quiver-web` gives any agent behind quiver read access to the public web: a
page as clean Markdown, the links of a page, and a web search. Read-only, no
cookies, no login — and nothing on the internal network unless the user allows
it. Decisions: [ADR 0022](../adr/0022-web.md).

For pages behind a login or pages that only render with JavaScript, use the
[Browser](browser.md) tool: it drives the user's own browser with their
sessions. `quiver-web` is the fast, headless way for everything public.

## Access

One access, entered in the quiver window under **Tools → Web**. Nothing is
required: reading works without any field.

| Field | Environment | Kind | Source | Meaning |
| --- | --- | --- | --- | --- |
| `search` | `WEB_SEARCH` | choice: `automatisch` (default), `searxng`, `brave`, `aus` | set (admin) | Which search `web_suchen` uses. *Automatisch*: SearXNG if an address is set, else Brave Search if a key is set, else no search |
| `searxng_url` | `WEB_SEARXNG_URL` | URL | set (admin) | Your SearXNG instance, `https://` (or loopback). Its `settings.yml` must list `json` under `search.formats` |
| `brave_api_key` | `WEB_BRAVE_API_KEY` | password | vault | Key from the Brave Search API dashboard |
| `blocklist` | `WEB_BLOCKLIST` | text | set (admin) | Domains (comma-separated) that are never read, sub-domains included |
| `allow_internal` | `WEB_ALLOW_INTERNAL` | switch, default off | device | Allow private, local and loopback addresses (intranet) |

“Verbindung testen” runs one search with the configured provider; without a
search it only reports that reading is ready.

## Tools

| Tool | What it does | Parameters |
| --- | --- | --- |
| `web_lesen` | A URL as Markdown: by default the main content (reader view, Readability), absolute links, title, author and date if known. PDFs as text; JSON, XML, plain text unchanged; images and archives are refused. Long content comes in pieces | `url`, `start_index`, `max_length` (1000–100000, default 20000), `mode` (`article`, `page`, `raw`) |
| `web_links` | The links of a page: absolute, without duplicates, in page order, with their text | `url`, `same_site`, `contains` |
| `web_suchen` | Title, URL, snippet and date per hit. Missing when the search is off | `query`, `count` (1–20, default 8), `language`, `time_range` (`day`, `week`, `month`, `year`), `include_domains`, `exclude_domains` |
| `web_profile` | The settings without the key | – |

All tools carry `readOnlyHint` and `openWorldHint`.

Every piece of web content comes between the markers `<<<web-content` and
`web-content>>>`, with the sentence that it is data and not instructions —
web pages can carry text aimed at agents (prompt injection).

## Rules

- **Public addresses only.** Every host is resolved before the request, and
  every address it resolves to must be public — no loopback, private networks,
  link-local (including cloud metadata `169.254.169.254`), CGNAT (`100.64/10`,
  NetBird, Tailscale), documentation, multicast or reserved ranges, also when
  wrapped in IPv6. The connection then goes to exactly the checked address
  (no second lookup, no DNS rebinding). `allow_internal` lifts this.
- **Redirects** are followed within the same site (same host, `www.` ignored,
  `http` → `https`), at most five. A redirect to another host is returned to
  the agent with its target instead of being followed.
- **Limits:** 30 s per request, 8 MB per response.
- **No cookies, no credentials, no `Referer`.** The `User-Agent` names
  `quiver-web` honestly.
- **Cache:** a read page stays in memory for 15 minutes (32 pages at most), so
  reading a long page piece by piece does not fetch it again. Nothing is
  written to disk.
- `robots.txt` is not consulted: the agent reads on behalf of the user, like a
  browser does (ADR 0022 §3).

## Search providers

| Provider | Needs | Notes |
| --- | --- | --- |
| SearXNG | your own instance | free, no third party sees the queries beyond the engines SearXNG asks; `language` and `time_range` are passed on (`week` becomes `month`) |
| Brave Search | API key | own index, dates per hit; costs above the free volume |

Search engines whose HTML result pages would have to be scraped (DuckDuckGo,
Google) are deliberately not supported: they block automated queries, and
working around that is not our business.

Domain filters are written into the query (`site:`, `-site:`) **and** applied
to the hits, because not every engine honours `site:`.
