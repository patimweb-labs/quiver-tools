# Tools

One page per program. Each page lists the access fields as `quiver-<tool> eintrag`
prints them, the tools the program offers with their parameters, the switch that
allows writing, and what is special about that tool.

| Tool | Program | Page |
| --- | --- | --- |
| Microsoft 365 | `quiver-m365` | [m365.md](m365.md) — mail, calendar, files, SharePoint, Teams, Planner, To Do, contacts, OneNote over Graph |
| Dynamics 365 | `quiver-dynamics` | [dynamics.md](dynamics.md) — accounts, contacts, opportunities, leads, history over the Dataverse Web API |
| Power BI | `quiver-powerbi` | [powerbi.md](powerbi.md) — query reports and semantic models, build models; through Microsoft's MCP servers |
| Personio | `quiver-personio` | [personio.md](personio.md) — employees, absences, departments, pay, recruiting; through Personio's MCP server, signed in in the browser |
| E-mail | `quiver-email` | [email.md](email.md) — IMAP and SMTP, Gmail, Proton Bridge, any server |
| Outline | `quiver-outline` | [outline.md](outline.md) — pages, search, comments, export |
| Confluence | `quiver-confluence` | [confluence.md](confluence.md) — spaces, pages, comments, attachments, labels, CQL |
| Jira | `quiver-jira` | [jira.md](jira.md) — issues, search, transitions, links |
| Zephyr Scale | `quiver-zephyr` | [zephyr.md](zephyr.md) — test cases, cycles, executions, results |
| Azure DevOps | `quiver-devops` | [devops.md](devops.md) — work items, repositories, pull requests, pipelines |
| ZEP | `quiver-zep` | [zep.md](zep.md) — time tracking through the official ZEP MCP |
| SSH / SFTP | `quiver-ssh` | [ssh.md](ssh.md) — commands, file transfer, keys |
| ABAP | `quiver-abap` | [abap.md](abap.md) — source, tables, tests, ATC, transports over SAP ADT |
| draw.io | `quiver-drawio` | [drawio.md](drawio.md) — `.drawio` files in a working folder |
| Excalidraw | `quiver-excalidraw` | [excalidraw.md](excalidraw.md) — `.excalidraw` files in a working folder |
| rea | `quiver-rea` | [rea.md](rea.md) — reverse engineering: native binaries, bundles, JavaScript, Android packages, disk images, all local |
| Blender | `quiver-blender` | [blender.md](blender.md) — scene, screenshots, Python and the bundled API and manual; port of the official Blender Lab server |
| Browser | `quiver-browser` | [browser.md](browser.md) — your own Chromium browser, visibly driven; recording as Playwright/Selenium code |
| Web | `quiver-web` | [web.md](web.md) — read pages as Markdown, list links, search via SearXNG or Brave; public web only |
| Tonfeder | `quiver-tonfeder` | [tonfeder.md](tonfeder.md) — conversations transcribed by the local Tonfeder app, read-only |
| Skills | `quiver-skills` | [skills.md](skills.md) — agent skills from embedded sources, read and installed on request |

Background: [access and environment](../environment.md) (all variables, migration
between old and new names), [security](../security.md) (write switches, network,
files and vault), [architecture](../architektur.md).

`quiver-blender` is the one program that is **not** MIT: it is a port of the
official Blender Lab MCP server and therefore stands under `GPL-3.0-or-later`
([ADR 0015](../adr/0015-blender.md)). No other crate of this repository depends
on it.

Every program can be started on its own:

```bash
quiver-<tool> eintrag    # the library entry for mcp-quiver (JSON)
quiver-<tool> testen     # check the access from the environment (exit 0 = ok)
quiver-<tool>            # MCP over stdio
```

`testen` is also what the **“Verbindung testen”** button in the quiver window runs. The
entry carries `connectionTest: ["testen"]` for every program that has something to
connect to, and nothing for the ones that only work on local files. How the output is
shaped, why, and which program gets a button: [connection test](../verbindung.md).
