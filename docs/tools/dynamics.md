# Dynamics 365

`quiver-dynamics` works with Microsoft Dynamics 365 Sales (and any other
Dataverse environment) over the Dataverse Web API v9.2: accounts, contacts,
opportunities, leads and their activity history. It can add a note or a task
once the user allowed writing. The sign-in happens **once** with the
“Anmelden” button in the quiver window, never from an agent.

Dynamics 365 is **not** part of Microsoft Graph. The business data lives in
Dataverse, one environment per organisation (`https://<org>/api/data/v9.2`),
and the token has that organisation as its audience. Decisions:
[ADR 0020](../adr/0020-dynamics-ueber-dataverse.md).

## Access

One access, entered in the quiver window under **Tools → Dynamics 365**. The
first three fields are the same for every device of a company, so the admin
sets them in the set (`quelle: server`).

| Field | Environment | Kind | Meaning |
| --- | --- | --- | --- |
| `client_id` | `DYNAMICS_CLIENT_ID` | text, required, server | Client id of the company's app registration in Microsoft Entra (the same one as for Microsoft 365, with the delegated permission `Dynamics CRM → user_impersonation`); not built in |
| `url` | `DYNAMICS_URL` | URL, required, server | The organisation, e.g. `https://contoso.crm4.dynamics.com`. A full app address from the browser (`…/main.aspx?appid=…`) works too: path, query and fragment are dropped |
| `tenant` | `DYNAMICS_TENANT` | text, default `organizations`, server | Tenant id or domain |
| `schreiben` | `DYNAMICS_SCHREIBEN` | switch, default off | Allows the two writing tools |

There are no credentials and nothing goes into quiver's vault. Other variables
the tool reads: `DYNAMICS_AUTHORITY` (default `https://login.microsoftonline.com`),
`DYNAMICS_VAULT` (`memory` keeps the refresh token in memory only; old name
`DYNAMICS_TRESOR`), `DYNAMICS_BROWSER` (`erlaubt` lets a tool call open the
browser, only for running without quiver) and `DYNAMICS_ACCESS_TOKEN` (a ready
token, for special cases).

## Sign-in

Authorization code with PKCE, redirect to `http://127.0.0.1:<port>`, public
client without a secret: the implementation of `crates/m365-anmeldung`, with
the scope `https://<org>/user_impersonation offline_access`.

```bash
quiver-dynamics anmelden   # browser, then WhoAmI (exit 0 = signed in)
quiver-dynamics status     # check without a browser (exit 1 = not signed in)
quiver-dynamics abmelden   # delete the refresh token
quiver-dynamics testen     # “Verbindung testen”: WhoAmI, never a browser
```

The refresh token lives in the program's **own** vault: under quiver in
`<QUIVER_TOOL_DATA>/vault`, encrypted with the key from the client; started on
its own in `<data dir>/quiver-dynamics/vault`. It is **not** shared with
`quiver-m365`: every program has its own folder and key, so the user signs in
to Dynamics 365 separately, and signing out here leaves Microsoft 365 alone.

`testen` prints `OK · <organisation> · <account> · <ms> ms`. Without a sign-in
it prints the hint to press “Anmelden” and exits 1.

One-time setup: add `Dynamics CRM → user_impersonation` (delegated) to the app
registration and grant admin consent. Without it every call answers that the
consent for Dynamics 365 is missing, and no browser opens.

## Tools

Nine tools are read-only (`readOnlyHint`), two change something
(`destructiveHint`). Ids are Dataverse GUIDs (8-4-4-4-12 hex digits); anything
else is refused before a request goes out.

| Tool | Kind | What it does | Parameters |
| --- | --- | --- | --- |
| `dynamics_status` | read | Organisation, Web API address, tenant, writing on/off. No request | – |
| `dynamics_profile` | read | Same as `dynamics_status` | – |
| `dynamics_benutzer` | read | `WhoAmI` and the user record: who is signed in, which organisation | – |
| `dynamics_kunden` | read | Search accounts by name or account number | `suche`, `anzahl` |
| `dynamics_kunde` | read | One account: number, phone, mail, web, address, industry, revenue, owner | `id` |
| `dynamics_kontakte` | read | Search contacts by name, mail or phone, optionally of one account | `suche`, `kunde`, `anzahl` |
| `dynamics_verkaufschancen` | read | Opportunities, open ones by default, ordered by expected close date | `kunde`, `nur_offene`, `suche`, `anzahl` |
| `dynamics_verkaufschance` | read | One opportunity: stage, amount, probability, status | `id` |
| `dynamics_leads` | read | Leads by name, company or mail, open ones by default | `suche`, `nur_offene`, `anzahl` |
| `dynamics_verlauf` | read | Activities regarding an account and/or an opportunity | `kunde`, `verkaufschance`, `anzahl` |
| `dynamics_notiz_anlegen` | write | A note on an account or an opportunity | `titel`, `text`, `zu_kunde` or `zu_verkaufschance` |
| `dynamics_aufgabe_anlegen` | write | A task, optionally regarding an account, due at the end of a day | `titel`, `beschreibung`, `faellig` (`YYYY-MM-DD`), `zu_kunde` |

`anzahl` is 20 by default and at most 100. With writing off, both writing
tools answer with the name of the switch and send **no** request.

## Rules in the client

- The bearer token is fetched per request and only ever sits in the header.
- OData headers on every request, plus
  `Prefer: odata.include-annotations="OData.Community.Display.V1.FormattedValue"`,
  so answers show what the user sees in Dynamics (“12.500,00 €”).
- `401`: the token is discarded **once** and the request repeated; after that
  it is a sign-in error.
- `429`: read requests are repeated at most twice after `Retry-After` (at most
  5 s). A create is never repeated.
- Search text is escaped (`O'Brien` → `O''Brien`); lookups compare a GUID
  without quotes (`_customerid_value eq <guid>`), as Dataverse requires.
- No redirects, so the token only reaches the configured host.

## Limits

Not included: creating or changing accounts, contacts, opportunities and leads;
quotes and invoices; `$batch`; file uploads; Microsoft's own Dataverse MCP
endpoint and Sales Copilot features. Dataverse security roles apply: the agent
sees exactly what the signed-in user sees.
