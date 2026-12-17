# Personio

`quiver-personio` connects to the **official Personio MCP server**
(`https://app.personio.com/mcp`) with a browser sign-in. The tools are Personio's
and are passed through unchanged; everything the server returns follows the
permissions of the signed-in employee in Personio. Decisions:
[ADR 0024](../adr/0024-personio.md).

## Prerequisites (Personio administrator)

1. **Plan Core Pro.** The Personio MCP connector is only available there.
2. **Settings → Account & support → AI features → General access** on, and the
   **Personio MCP** switch on. In the **Tools** list you can turn off single
   tools (compensation, recruiting, …); in **Person attributes** you can hide
   attributes such as address or IBAN.
3. **Writing** is a second switch: *Write access* stays off until an
   administrator turns it on. Today Personio names one write tool: *Create
   absence request*. Requests still go through Personio's approval rules.

## Access

One access, entered in the quiver window under **Tools → Personio**.

| Field | Environment | Kind | Meaning |
| --- | --- | --- | --- |
| `client_id` | `PERSONIO_CLIENT_ID` | text, required | OAuth client id from **Personal settings → Personio MCP → Other clients**; not a secret, no client secret |
| `schreiben` | `PERSONIO_WRITE` | switch, default off | Allows the changing tool (absence request) |

Further variables (not in the entry): `PERSONIO_URL` (MCP address, https only;
default `https://app.personio.com/mcp`), `PERSONIO_SCOPES`,
`PERSONIO_REDIRECT_URIS` (only for mocks; replaces the allowed callbacks) and
`PERSONIO_VAULT` (`memory` keeps the refresh token in memory).

## Sign-in

```bash
quiver-personio anmelden   # browser (exit 0 = signed in)
quiver-personio status     # check without a browser (exit 1 = not signed in)
quiver-personio abmelden   # delete the refresh token
quiver-personio testen     # “Verbindung testen”: fetch the tool list, never a browser
```

The browser opens Personio's authorize page; enter your organisation (the first
part of your Personio address, e.g. `neoimpulse`) and sign in with your usual
Personio account. The callback goes to one of the loopback addresses Personio
allows for manual clients — `http://localhost:5000/callback`,
`http://localhost:5000/oauth/callback`, `http://127.0.0.1:33418`,
`http://localhost:33418` — the first one that is free.

Personio supports no Dynamic Client Registration (DCR), which is why the client
id has to be copied once. The refresh token lives in the program's own vault
(`quiver-personio`), encrypted with the client key; the access token stays in
memory and is renewed by the token endpoint (a rotated refresh token is stored
at once).

## Tools

Personio's tools, passed through unchanged; the list is fetched at runtime.

| Tool | Kind | What it does |
| --- | --- | --- |
| `personio_profile` | read | Access, connection state, write switch — never a token |
| tools of the Personio MCP | read | employees, employments, attribute schema, compensation, absences and balances, absence types, performance reviews and feedback, work anniversaries, departments, teams, workplaces, recruiting positions, applications |
| *Create absence request* | **write switch** | Submits a time-off request on behalf of an employee |

The read/write classification follows Personio's own `read_only_hint`. Without
the switch, anything not marked read-only is answered with a text naming the
switch — and **no request leaves the machine**. A tool Personio adds later
therefore stays locked until Personio marks it read-only. Personio additionally
enforces its own *Write access* switch server-side.

## Limits

Per-user permissions apply: an agent sees and does only what the signed-in
account may see and do in Personio. Rate limits apply. Not a replacement for
integrations — for scheduled syncs use the Personio API. The connector is a
Personio preview, so tool names, schemas and annotations may change. Personio's
sign-in expires after inactivity; then `anmelden` in the quiver window again.
Nobody but the person who signed in is reachable — an administrator's setup does
not sign anybody in.
