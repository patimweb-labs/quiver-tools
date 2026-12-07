# ZEP

`quiver-zep` is a **broker**: it does not rebuild ZEP. It is a local stdio MCP
server that talks to the official ZEP MCP (Streamable HTTP, OAuth) and passes its
tools through unchanged — names, schemas and annotations. Its own job is to
**stay signed in**, so an agent never has to ask for a password.

## Access

One access, entered in the quiver window under **Tools → ZEP**.

| Field | Environment today | Kind | Meaning |
| --- | --- | --- | --- |
| `url` | `ZEP_URL` | URL, required | MCP address, e.g. `https://www.zep-online.de/<company>/next/mcp` |
| `login_method` | `ZEP_LOGIN_METHOD` | choice, default `password` | How the tool signs in: `password` = user name and password, `browser` = the ZEP sign-in page in the browser (e.g. Microsoft) |
| `benutzer` | `ZEP_BENUTZER` | text, required for `password` | ZEP user name. May stay empty with `browser` |
| `passwort` | `ZEP_PASSWORT` | password, required for `password` | ZEP password; lives encrypted in the vault and reaches the tool only as this variable. May stay empty with `browser` |
| `unverschluesselt_erlauben` | `ZEP_UNVERSCHLUESSELT_ERLAUBEN` | switch, default off | Allow plain `http` — only for a test environment, credentials then travel unencrypted |
| `schreiben` | `ZEP_SCHREIBEN` | switch, default off | Allows every tool that is not on the read-only list |

The quiver client only knows “required” or “not required” — there are no
conditional requirements. So both user name and password are **optional** in
the entry, and the tool checks by itself: with `password` it names the missing
field (“Im Zugang fehlt „Benutzername“.”), with `browser` neither is needed.

The tool also understands the English names and reads them first (`ZEP_USER`,
`ZEP_PASSWORD`, `ZEP_ALLOW_INSECURE`, `ZEP_WRITE`). See
[environment](../environment.md).

Two variables of its own:

| Variable | Meaning |
| --- | --- |
| `ZEP_VAULT` | `memory` keeps the vault in RAM (tests, development); otherwise the vault file is used |
| `ZEP_STATE` | Folder for the lock state and the last-seen page (tests, special cases) |

Files in the data folder ([environment](../environment.md)):

```
vault/vault.json        refresh token, encrypted with the client key
routine-locked.json     set after a failed sign-in routine
last-page.txt           last page the routine saw
```

## Tools

`tools/list` is exactly what the ZEP server offers, plus `zep_profile` from the
core. A call goes to ZEP unchanged and the answer comes back unchanged; the tool
list is fetched at start, and when ZEP sends `tools/list_changed` the broker
refetches it and forwards the notification.

| Tool | Kind | What it does | Parameters |
| --- | --- | --- | --- |
| `zep_profile` | read | The access that is set, without secrets | – |
| everything else | pass-through | Whatever the ZEP MCP offers — projects, times, reports, customers, tickets, absences, resource planning | as defined by ZEP |

The broker does **not** trust the annotations of the other side. A fixed list of
read-only names lives in the program:

```
analyze_report, describe_data, get_absences, get_attendances,
get_customer_analytics, get_customer_info, get_dynamic_attributes,
get_employee_analytics, get_employee_dossier, get_employee_info,
get_invoice_analytics, get_invoice_info, get_offers, get_project_analytics,
get_project_info, get_receipt_info, get_resource_planning, get_suppliers,
get_tickets, get_work_items, list_tools, search_tools, whoami, zep_profile
```

Anything else counts as writing — including `execute_tools`, which runs other
tools and therefore could run a writing one. When ZEP adds a tool, it is blocked
until the list here is extended; that is deliberate.

## Write switch

**Schreiben erlauben** (`schreiben` → `ZEP_SCHREIBEN`, English `write` →
`ZEP_WRITE`), default off. A name that is not on the read-only list answers with
a hint naming the field and is **not sent** to ZEP. A 401 renews the token and
repeats the call **once**, and only for the read-only tools — a write is never
sent twice.

If nothing works, every tool answers “ZEP-Anmeldung nötig – bitte im
quiver-Fenster unter Tools → ZEP auf „Anmelden“ klicken.” as text, not as an MCP
error.

## Signing in

```bash
quiver-zep eintrag              # library entry with these fields and `anmeldung`
quiver-zep testen               # signs in and names the tools ZEP offers
quiver-zep anmelden             # the way of the access: password routine or browser
quiver-zep anmelden --browser   # always the browser (loopback 127.0.0.1), the emergency
quiver-zep status               # is a session there? (exit 1 if not)
quiver-zep abmelden             # delete the refresh token, lift the lock
quiver-zep routine-pruefen      # run the routine once and report every step
```

### Two equal ways

| `login_method` | What happens | Who signs in |
| --- | --- | --- |
| `password` (default) | The routine runs over HTTP with its own cookie jar — no browser. User name and password are required. | The tool |
| `browser` | The ZEP authorization page opens in the browser (PKCE S256, loopback `127.0.0.1`). On that page the user picks “Sign in with Microsoft” if the company uses Entra SSO. | The user |

**Which one?** If you have a ZEP password, keep `password` — it is the fastest
path and needs no interaction. If your company signs in to ZEP through
Microsoft (Entra SSO) and you have no ZEP password of your own, choose
`browser`. Nothing in the tool depends on Entra: what the ZEP page offers is
ZEP's business.

The browser window is also available with `password`, as `anmelden --browser`.
The command line keeps all four commands; the difference is only which way
`anmelden` takes.

### The button in the quiver window

The library entry carries `anmeldung`:

```json
"anmeldung": {
  "anmelden": ["anmelden"],
  "status": ["status"],
  "abmelden": ["abmelden"]
}
```

`anmelden` opens the browser and waits (exit 0 = signed in), `status` exits 0/1
and prints the account name on the first line (with `browser` there is no name
in the access, then it says “Angemeldet.”), `abmelden` deletes the refresh
token. The client starts these commands with the same environment as the
runtime, so `${url}` etc. apply.

### When the refresh token is gone

ZEP rejected the refresh token (`invalid_grant`) or there is none:

- **`browser`** — no silent fallback. There is no password that could be used,
  so every tool answers “Keine gültige Browser-Anmeldung – bitte im
  quiver-Fenster unter Tools → ZEP erneut auf „Anmelden“ klicken.”, and
  `status` exits 1. The rejected token is deleted.
- **`password`** — as before: the routine tries once. If user name and password
  were actually sent and rejected, the lock applies (see below); errors before
  sending do not lock, they only pause 60 s.

What it does on its own:

- **Client registration (DCR)** once per installation: `client_name
  "quiver-zep"`, `redirect_uris ["http://127.0.0.1"]`,
  `token_endpoint_auth_method "none"`. Everything else — authorization, token and
  registration endpoints, the scope (`mcp:use`), PKCE S256 — comes from the
  `/.well-known` metadata. Only the base address is hard-coded.
- **Tokens:** the rotating refresh token in the encrypted vault, the access token
  in memory only. A rotated refresh token is stored at once.
- **Background renewal:** while the process runs, the access token is renewed at
  80 % of its lifetime, even when no tool is called — the refresh token never
  expires from idleness. This works for both ways: after the browser sign-in
  the tool only ever refreshes.
- **Routine without a browser** (`password` only): the authorize flow runs over HTTP with its own
  cookie jar — load the login form, read its fields (action, hidden fields,
  CSRF), send user name and password, confirm the consent page, intercept the
  redirect to `127.0.0.1` (not followed), exchange code + PKCE verifier. The pages
  are unknown, so a small HTML form reader reads them and the routine reports step
  by step what it sees — form and field **names**, never values. A page it cannot
  classify aborts with that message.
- **Credentials stay on the authorization host.** User name and password are only
  sent to a form whose address is on the same host as the authorization endpoint;
  a redirect to a foreign host aborts the routine instead of carrying the password
  there.
- **Lockout protection** (`password` only): ZEP locks an account after five failed attempts. Every
  failure of the routine is **one** attempt; after it the routine is locked (state
  in `routine-locked.json`, so it survives restarts) until the next successful
  sign-in with the button. It never retries in a loop.

## Connection test

The library entry carries `connectionTest: ["testen"]`, so quiver shows a
**“Verbindung testen”** button for every access in this program. Signs in at the ZEP MCP and asks for its tools; the first line names the account, the number of tools follows below.

```
$ quiver-zep testen
OK · ZEP-MCP · anna · 800 ms
```

The first line is the summary the window shows. A failure ends with exit 1 and puts
cause and remedy in the first line on stderr (certificate → the `ca_certificate`
field, `401` → user, password or token, DNS or timeout → address and VPN). No
password, token or header appears in any line. Background:
[connection test](../verbindung.md).

Decision record: [ADR 0004](../adr/0004-zep-offizieller-mcp.md).
