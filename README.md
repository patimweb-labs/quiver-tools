<h1 align="center">quiver-tools</h1>

<p align="center">
  <strong>Twenty-three MCP tools for real work — mail, calendar, CRM, BI, wiki, tickets, servers, SAP, diagrams, 3D, reverse engineering, call transcripts.</strong><br>
  Pure Rust, one small program each, distributed and configured by
  <a href="https://github.com/patimweb-labs/mcp-quiver">mcp-quiver</a>.
</p>

<p align="center">
  <a href="https://github.com/patimweb-labs/quiver-tools/releases/latest"><img alt="Release" src="https://img.shields.io/github/v/release/patimweb-labs/quiver-tools"></a>
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-blue"></a>
</p>

## What you get

| Tool | What an agent can do with it |
| --- | --- |
| [**Microsoft 365**](docs/tools/m365.md) | mail, calendar, files, Teams, Planner, To Do, contacts, OneNote — over Microsoft Graph |
| [**Dynamics 365**](docs/tools/dynamics.md) | accounts, contacts, opportunities, leads and history in Dynamics 365 Sales; add notes and tasks — over the Dataverse Web API |
| [**Power BI**](docs/tools/powerbi.md) | find and query reports and semantic models with DAX; build and change models once writing is allowed — through Microsoft's official MCP servers |
| [**Personio**](docs/tools/personio.md) | read employees, absences, departments, teams, pay and applications; request time off once writing is allowed — through Personio's official MCP server, signed in in the browser |
| [**SAP BTP**](docs/tools/sap.md) | list subaccount destinations and create HTTP destinations without authentication |
| [**SAP Integration Suite**](docs/tools/sap.md) | inspect packages, iFlows and parameter names and change approved string parameters without deploying |
| [**E-mail**](docs/tools/email.md) | read, search, send and sort mail over IMAP and SMTP (Gmail, Proton Bridge, any server) |
| [**Outline**](docs/tools/outline.md) | read, search, write, move and comment pages in an Outline wiki |
| [**Confluence**](docs/tools/confluence.md) | spaces, pages, comments, attachments, labels and CQL search |
| [**Jira**](docs/tools/jira.md) | read, search, create, change and link issues |
| [**Zephyr Scale**](docs/tools/zephyr.md) | test cases, cycles, executions and results |
| [**Azure DevOps**](docs/tools/devops.md) | work items, repositories, pull requests and pipelines across organisations |
| [**ZEP**](docs/tools/zep.md) | time tracking through the official ZEP MCP, signed in permanently |
| [**SSH / SFTP**](docs/tools/ssh.md) | run commands, move files, set up keys — per connection |
| [**ABAP**](docs/tools/abap.md) | read, search and check ABAP code over SAP ADT, across several systems |
| [**draw.io**](docs/tools/drawio.md) | read, change and draw `.drawio` diagrams, open them in the browser |
| [**Excalidraw**](docs/tools/excalidraw.md) | create, read and change Excalidraw files, export them as images |
| [**rea**](docs/tools/rea.md) | reverse engineering: disassemble and decompile native binaries, unpick Electron and web bundles, JavaScript, Android packages and disk images — all on your own machine |
| [**Blender**](docs/tools/blender.md) | read a scene, screenshot it, switch workspaces, render, run Python — plus full-text search over the bundled API and manual (port of the official Blender Lab server) |
| [**Browser**](docs/tools/browser.md) | drive your own Chrome, Edge, Brave, Chromium or Vivaldi visibly — read, click, type, screenshots in the tab group “quiver”, with cursor, glowing frame and stop; record the steps as Playwright or Selenium code |
| [**Web**](docs/tools/web.md) | read web pages as Markdown (main content, PDFs too), list links, search the web via SearXNG or Brave — read-only, no cookies, internal addresses blocked |
| [**Tonfeder**](docs/tools/tonfeder.md) | list, read and search conversations transcribed by the local Tonfeder app — read-only, nothing leaves the machine |
| [**Skills**](docs/tools/skills.md) | hand tested working methods (TDD, code review, bug diagnosis …) to any agent: list, read, and install into an agent's skill folder on request |

Everything here is MIT — except **Blender**. That program is a port of GPL code
from Blender Lab and therefore stands under `GPL-3.0-or-later`
([ADR 0015](docs/adr/0015-blender.md)). It depends only on MIT and Apache
crates, and no other program of this repository depends on it. Prebuilt Blender
is only the server: the Blender add-on comes from Blender Lab, and Blender 5.1
or newer is required.

## Why these tools

- **Credentials never pass through an agent.** You enter them once in the quiver
  window. quiver keeps them in its vault and hands each tool only what it needs
  when it starts it. The agent only ever sees tools.
- **Writing is off until you switch it on.** Every tool that changes something
  has a switch in the quiver window that starts as *off*. A blocked call sends
  no request and answers with the name of the switch, instead of failing
  silently.
- **Safe on the network.** `https` only (plain `http` just for loopback or when
  you allow it explicitly), no redirects, size and time limits, pinned hosts
  for Microsoft Graph.
- **Encrypted at rest.** Sign-ins (Microsoft 365, Dynamics 365, ZEP) and SSH private keys are
  encrypted with a key derived from the client's key in the system key store
  (macOS Keychain, Windows Credential Manager, Linux Secret Service).
- **Tested without the real world.** Every test runs against stand-ins: local
  mock servers, an in-process SSH server, and a fuzzer for every file reader.
  No test touches a real service or your home directory.
- **One binary per tool.** No runtime, no `npx`, no Python — macOS and Linux on
  x64 and arm64, Windows on x64. `quiver-rea` bundles rea (MIT) and its npm tree
  as one program; the first start unpacks it into the user's cache.

## Getting the tools

You normally don't install anything by hand. The
[mcp-quiver](https://github.com/patimweb-labs/mcp-quiver) server ships every
release of these tools. An admin adds a tool to a set, and the quiver client on
each device downloads the program, checks it against this repository's
`PROGRAMME.json`, asks for the access details and starts it.

Every program also works on its own, for development or as a plain stdio MCP
server:

```bash
quiver-outline eintrag     # the library entry for mcp-quiver (JSON)
quiver-outline testen      # check the access from the environment (exit 0 = ok)
quiver-outline             # MCP over stdio
```

Archives per system and `SHA256SUMS` are on the
[releases page](https://github.com/patimweb-labs/quiver-tools/releases/latest).
Next to them lies `ENTRIES.json`: the library entries of **all** programs in one
file (`{ "version", "entries" }`, each entry exactly what `quiver-<tool> eintrag`
prints, sorted by `id`). The quiver server compares its library against it, so a
new field or `connectionTest` reaches existing setups with the next release
instead of waiting for someone to re-enter it by hand
([Releases](docs/release.md)).

## Documentation

| | |
| --- | --- |
| [Tools](docs/tools/) | one page per tool: access fields, tools, switches |
| [Access and environment](docs/environment.md) | how quiver passes access details, all variables |
| [Security](docs/security.md) | write switches, network rules, files and vault |
| [Development](docs/development.md) | building, testing, the demo tool |
| [Releases](docs/release.md) | how versions and archives are built |
| [Architecture](docs/architektur.md) · [Decisions](docs/adr/) | building blocks and data flow |

## License

[MIT](LICENSE)

### Verify release provenance

For releases built with attestations, run
`gh attestation verify PROGRAMME.json --repo patimweb-labs/quiver-tools`.
Replace the file name with a downloaded archive or `ENTRIES.json` to check
that file. See [release verification](docs/release.md#signierte-herkunftsnachweise).
