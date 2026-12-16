# Power BI

`quiver-powerbi` connects to Microsoft's two hosted Power BI MCP servers with
one sign-in: **Fabric IQ** for finding and querying reports and semantic models,
and **Power BI Authoring** for building semantic models. Building is behind the
usual write switch. Decisions: [ADR 0023](../adr/0023-powerbi.md).

## Access

One access, entered in the quiver window under **Tools → Power BI**.

| Field | Environment | Kind | Meaning |
| --- | --- | --- | --- |
| `client_id` | `POWERBI_CLIENT_ID` | text, required, server | Client id of the company's app registration in Microsoft Entra; not built in |
| `tenant` | `POWERBI_TENANT` | text, default `organizations`, server | Tenant id or domain |
| `schreiben` | `POWERBI_WRITE` (old name `POWERBI_SCHREIBEN`) | switch, default off | Allows building and changing semantic models |

There are no credentials. Other variables: `POWERBI_AUTHORITY`,
`POWERBI_READ_URL` and `POWERBI_AUTHORING_URL` (the Microsoft addresses, https
only), `POWERBI_VAULT` (`memory` keeps the refresh token in memory) and
`POWERBI_ACCESS_TOKEN` (a ready token, for special cases).

## One-time setup (administrator)

1. **App registration → API permissions → Power BI Service → delegated**, then
   grant admin consent:

   | Permission | Needed for |
   | --- | --- |
   | `Item.Read.All`, `Item.Execute.All` | reading |
   | `SemanticModel.ReadWrite.All`, `Workspace.Read.All` | building |

   The redirect `http://127.0.0.1` (public client) is the same as for Microsoft 365.
2. **For building only:** Fabric admin portal → tenant settings → *Users can use
   the Power BI Model Context Protocol server endpoint*.
3. Whoever builds needs **Write** permission on the semantic model; for models in
   a Fabric workspace the capacity's XMLA endpoint must be *Read Write*.

## Sign-in

```bash
quiver-powerbi anmelden   # browser (exit 0 = signed in)
quiver-powerbi status     # check without a browser (exit 1 = not signed in)
quiver-powerbi abmelden   # delete the refresh token
quiver-powerbi testen     # “Verbindung testen”: fetch the tool lists, never a browser
```

The refresh token lives in the program's own vault, so the user signs in to
Power BI separately from Microsoft 365 and Dynamics 365.

## Tools

The tools are Microsoft's, passed through unchanged; the list is fetched at
runtime.

| Tool | Kind | What it does |
| --- | --- | --- |
| `DiscoverArtifacts` | read | Find reports and semantic models by name |
| `ResolveFabricItem` | read | Resolve the browser address of a report or model |
| `GetReportMetadata` | read | Metadata of a report |
| `GetSemanticModelSchema` | read | Tables, columns and measures of a model |
| `ValueSearch` | read | Find stored values in a model |
| `ExecuteQuery` | read | Run a DAX query (250 rows unless `maxRows` is set) |
| `powerbi_profile` | read | Access, state of both servers, reason if one is not ready |
| tools of the Authoring server | **write switch** | Connect to a model; create and change tables, columns, measures, relationships … |

With the switch off, the Authoring server is never contacted, and only the six
reading tools above go through. A tool Microsoft adds to Fabric IQ later stays
locked until it has been checked and added here.

**Changes take effect in the Power BI service at once and cannot always be
undone.** Back up the model first.

## Limits

No dashboards, paginated reports or Power BI apps; report pages and model
diagrams cannot be changed. Power BI Desktop and local PBIP files are out of
reach: both servers run in the cloud. Fabric IQ is not available in
Power-BI-only regions and sovereign clouds. Permissions and row-level security
of the signed-in user apply. The Authoring server is a Microsoft preview.
