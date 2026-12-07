# Blender

Blender as an MCP tool: read the scene, take screenshots, switch workspaces,
render to a path, run Python – plus full-text search over the bundled Blender
Python API reference and user manual.

`quiver-blender` is a port of the official Blender MCP server
[`blender_mcp`](https://projects.blender.org/lab/blender_mcp) by Blender Lab
(version 1.0.2). An agent that worked with the original keeps working: same tool
names, descriptions, parameters, annotations and answers, same TCP protocol.
What is gone is the Python runtime – no `uv`, no PyPI, nothing to install beyond
the program itself.

## Before it works

Only the Blender side is not ours, and it is a prerequisite:

1. **Blender 5.1 or newer.**
2. The official add-on **“MCP”** by Blender Lab, installed from Blender's
   extension platform.
3. The add-on's server running – it can start together with Blender.

Instructions and download: <https://www.blender.org/lab/mcp-server/>.

We ship **no** add-on. `blender_status` says whether the add-on answers, which
Blender version is there and which file is open; every error message names the
page above.

## Fields

The access is entered once in the quiver window under *Tools → Blender*.

| Field | Environment | Default | Meaning |
| --- | --- | --- | --- |
| `mcp_host` | `BLENDER_MCP_HOST` | `localhost` | where the add-on listens |
| `mcp_port` | `BLENDER_MCP_PORT` | `9876` | its port, as set in the add-on |
| `path` | `BLENDER_PATH` | searched | the Blender program for the `_for_cli` tools |
| `execute_code` | `BLENDER_EXECUTE_CODE` | **on** | allows arbitrary Python in Blender |

The names are the original's, so an existing installation that already had
`BLENDER_MCP_HOST` and friends set keeps working.

`path` is only needed when Blender was installed somewhere unusual. Without it
the program looks in the `PATH` and at the usual install locations
(`/Applications/Blender.app/…`, `/usr/bin/blender`, `/snap/bin/blender`,
Flatpak, `…\Blender Foundation\Blender <version>\blender.exe`).

## Finding Blender

The `_for_cli` tools start `blender --background`; they need the program, not
the add-on. Four ways, in this order:

| Way | What |
| --- | --- |
| `path` field | `BLENDER_PATH`, if that file exists – also the way for a portable Zip |
| running Blender | `bpy.app.binary_path`, asked once with a 2 s limit if the add-on answers |
| `PATH` | `blender`, under Windows with the extensions from `PATHEXT` (default `.EXE`) |
| usual places | see below |

Asking the running Blender is a fixed, harmless snippet: it reads a path and
changes nothing. It is **not** `execute_blender_code` and does not need the
`execute_code` switch. The answer is remembered for the lifetime of the process.

The usual places are checked as data, not by asking the operating system, so the
same list works everywhere:

| System | Where |
| --- | --- |
| macOS | `/Applications/Blender.app/…`, `~/Applications/Blender.app/…`, `/opt/homebrew/bin/blender`, `/usr/local/bin/blender` |
| Windows | `…\Blender Foundation\Blender <version>\blender.exe` (newest first, by version number), `%LOCALAPPDATA%\Microsoft\WindowsApps\blender.exe` (Microsoft Store) |
| Linux | `/usr/bin/blender`, `/snap/bin/blender`, the Flatpak exports in `/var/lib/flatpak` and `~/.local/share/flatpak` |
| Steam, all systems | `steamapps/common/Blender/{blender,blender.exe,Blender.app/Contents/MacOS/Blender}` in the main library and in every library listed in `libraryfolders.vdf` |

`blender_status` names the way that worked and the path. When nothing is found
it lists the ways it tried and points at the `path` field; the error of a
`_for_cli` tool says the same in one sentence.

**`execute_code`** is on by default, because `execute_blender_code` is the heart
of the original server. Switching it off removes `execute_blender_code` and
`execute_blender_code_for_cli` from the list of tools; a call answers with a hint
and sends nothing. Reading, screenshots, workspace jumps and rendering stay
available – those are not arbitrary code.

## Tools

`blender_status` is the first thing to call when something does not work. The
other tools are the original's, in the original's order.

| Tool | Kind | What it does |
| --- | --- | --- |
| `execute_blender_code` | change | runs Python in the connected Blender; assign a dict to `result` |
| `execute_blender_code_for_cli` | change | the same in a background Blender that opens `blend_file` |
| `get_blendfile_summary_datablocks` | read | data-block counts, active workspace, render engine |
| `get_blendfile_summary_missing_files` | read | external files that are not on disk |
| `get_blendfile_summary_of_linked_libraries` | read | the tree of linked library files |
| `get_blendfile_summary_path_info` | read | path, save status, age, backups |
| `get_blendfile_summary_usage_guess` | read | what the file is probably used for, 0–100 |
| `get_object_detail_summary` | read | one object: type, transforms, parent, modifiers, materials |
| `get_objects_summary` | read | the collection hierarchy and its objects |
| `get_screenshot_of_area_as_image` | read | one area as PNG |
| `get_screenshot_of_window_as_image` | read | the whole window as PNG |
| `get_screenshot_of_window_as_json` | read | window layout, areas, active object, selection |
| `jump_to_tab_by_name` | change | switch to a workspace |
| `jump_to_tab_by_space_type` | change | switch to a workspace whose main area matches |
| `jump_to_view3d_object_by_name` | change | move the viewport to an object |
| `jump_to_view3d_object_data_by_name` | change | the same, by data-block name |
| `render_thumbnail_to_path` | change | small, low-quality thumbnail to a path |
| `render_viewport_to_path` | read | render with the current settings |
| `get_python_api_docs` | read | the API reference for an identifier, or `*` / `X.*` |
| `search_api_docs` | read | full-text search over the API reference |
| `search_manual_docs` | read | full-text search over the user manual |
| `blender_profile` | read | the access from the environment, without secrets |

Five of the summaries also exist as `…_for_cli`: they need no running Blender
and open the `.blend` file in a second process. When a running Blender has the
same file open with unsaved changes, a numbered copy (`…_mcp_0001.blend`) is
used and deleted afterwards.

Screenshots come back as an image, not as base64 text. `size_limit_in_bytes`
caps the size; zero uses the MCP message limit, and the add-on shrinks the image
until it fits.

## The documentation inside

The API reference (2 150 RST files) and the user manual (2 358 files) travel
**inside** the program: 16 MB of text, gzip-packed to about 3.5 MB, unpacked on
first use. Nothing is downloaded and nothing is written to disk.

The search is the original's and keeps its rules: the query is split on
whitespace, English stop-words are dropped, and **every** remaining word must
appear somewhere in the paragraph, the file path or an enclosing section title.
Rare words weigh more (TF-IDF), a word in the file path adds a bonus, a word in a
section title adds a larger one per nesting level. Hits that overlap in the same
section are folded into one. `index` from an earlier answer widens exactly that
hit to at least three paragraphs, never beyond its section.

```text
search_manual_docs { "query": "how to bake" }     → the Bake Node page first
search_api_docs    { "query": "IntProperty" }     → api/bpy.types.IntProperty.rst
get_python_api_docs { "identifier": "bpy.props.IntProperty" }
                                                  → the function block from bpy.props.rst
```

`get_python_api_docs` answers with a `kind`: `exact`, `namespace`,
`definition`, `partial`, `suggestions` or `missing`. Files above 32 KB come back
as a list of their definitions, so a follow-up can ask for one member.

## Writing and the switch

Two kinds of tool are marked as changing: the two `execute_*`, the four
`jump_*`, and `render_thumbnail_to_path`. The original marks the same ones.

Unlike the other tools in this repository there is **no** `write` switch: the
original has none, and blocking `jump_to_tab_by_name` would change behaviour an
agent relies on. The guard here is `execute_code`, and the destructive hints of
MCP tell a well-behaved client what it is doing. What that means for security is
written down in [security](../security.md) and in
[ADR 0015](../adr/0015-blender.md).

## Security in one paragraph

The add-on has **no authentication**. Whoever reaches its port runs Python in
Blender. This program therefore connects to the configured `mcp_host` and to
nothing else, and `blender_status` warns as soon as that host is not this
machine. Keep the add-on on `localhost` unless you know exactly which network you
are on.

## Trying it

```bash
quiver-blender            # MCP over stdio, the way quiver starts it
quiver-blender testen     # asks the add-on and names the Blender version
quiver-blender eintrag    # the library entry for mcp-quiver (JSON)
```

## Licence

`quiver-blender` is a derivative of GPL code and therefore stands under
**GPL-3.0-or-later**; the rest of quiver-tools stays MIT. It depends only on MIT
and Apache licensed crates, and no MIT crate of this repository depends on it.

## Connection test

The library entry carries `connectionTest: ["testen"]`, so quiver shows a
**“Verbindung testen”** button for every access in this program. Asks the add-on in the running Blender for its version; the first line names Blender and the address. No answer means Blender is not running or the add-on is off.

```
$ quiver-blender testen
OK · Blender 5.1.0 · localhost:9876 · 40 ms
```

The first line is the summary the window shows. A failure ends with exit 1 and puts
cause and remedy in the first line on stderr (certificate → the `ca_certificate`
field, `401` → user, password or token, DNS or timeout → address and VPN). No
password, token or header appears in any line. Background:
[connection test](../verbindung.md).

See [ADR 0015](../adr/0015-blender.md).
