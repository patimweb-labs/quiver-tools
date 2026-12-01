# quiver-blender

Blender as an MCP tool: read the scene, take screenshots, switch workspaces,
render, run Python – plus full-text search over the bundled Blender Python API
reference and user manual. One small Rust program, no Python and no `uv` on the
device.

This crate is a port of the official Blender MCP server
[`blender_mcp`](https://projects.blender.org/lab/blender_mcp) by Blender Lab
(version 1.0.2, commit `dbbf836`). Tool names, descriptions, parameters,
annotations, answers and the TCP protocol are the same, so an agent that worked
with the original keeps working. The Python snippets that run inside Blender are
embedded **unchanged**.

**License:** `GPL-3.0-or-later`, see [LICENSE](LICENSE) and
[ADR 0015](../../docs/adr/0015-blender.md). The rest of quiver-tools stays MIT.

## What is required

Only the Blender side is not ours:

1. Blender **5.1 or newer**.
2. The official add-on **“MCP”** by Blender Lab, installed from Blender's
   extension platform – instructions at
   <https://www.blender.org/lab/mcp-server/>.
3. The add-on's server started (it can auto-start with Blender).

We do **not** ship an add-on. `blender_status` and every error message name the
page above.

## How it talks

```
MCP client ⇐ MCP/stdio ⇒ quiver-blender ⇐ TCP socket ⇒ MCP add-on inside Blender
```

One connection, one request, one answer. Requests and answers are JSON
terminated by a **null byte**, not by a length prefix – a screenshot as base64
does not fit in any send buffer, so the add-on streams the answer and the null
byte says where it ends.

```text
→ {"type": "execute", "code": "<python>", "strict_json": true}\0
← {"status": "ok", "result": {...}}\0
```

Limits: 300 s to the add-on (2 s for `blender_status`), 64 MiB per answer,
120 s for `blender --background`. The original had no answer limit; this one
does.

The `_for_cli` tools need no running Blender: they open the `.blend` file in a
second process and read a marked line from its output:

```text
__BLMCP_RESULT__{"…": …}
__BLMCP_ERROR__"message"
```

If a running Blender has the same file open with unsaved changes, a numbered
copy (`…_mcp_0001.blend`) is saved, used, and deleted afterwards. The original
file is never touched.

## Tools

| Tool | Kind |
| --- | --- |
| `blender_status` | read – answers the add-on?, where is Blender, is the host this machine? |
| `execute_blender_code`, `execute_blender_code_for_cli` | **change** – arbitrary Python (behind the `execute_code` switch) |
| `get_blendfile_summary_datablocks`, `…_missing_files`, `…_of_linked_libraries`, `…_path_info`, `…_usage_guess` | read – each also as `…_for_cli` |
| `get_object_detail_summary`, `get_objects_summary` | read |
| `get_screenshot_of_area_as_image`, `get_screenshot_of_window_as_image`, `get_screenshot_of_window_as_json` | read |
| `jump_to_tab_by_name`, `jump_to_tab_by_space_type`, `jump_to_view3d_object_by_name`, `jump_to_view3d_object_data_by_name` | **change** – workspace and viewport |
| `render_thumbnail_to_path`, `render_viewport_to_path` | **change** / read – write a render to a path |
| `get_python_api_docs`, `search_api_docs`, `search_manual_docs` | read – the bundled docs |
| `blender_profile` | read – the access from the environment, without secrets |

Twenty-six tools are the original's, `blender_status` and `blender_profile` are
additions.

## Fields

| Field | Environment | Default |
| --- | --- | --- |
| `mcp_host` | `BLENDER_MCP_HOST` | `localhost` |
| `mcp_port` | `BLENDER_MCP_PORT` | `9876` |
| `path` | `BLENDER_PATH` | searched |
| `execute_code` | `BLENDER_EXECUTE_CODE` | **on** |

`execute_code` off removes `execute_blender_code` and
`execute_blender_code_for_cli` from the tool list; a call answers with a hint
and sends nothing. The other tools stay: reading, screenshots and rendering are
not arbitrary code.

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

## Security

The add-on has **no authentication**. Whoever reaches the port runs Python in
Blender. This program therefore only ever connects to the configured host, and
`blender_status` warns as soon as that host is not this machine. Details:
[docs/security.md](../../docs/security.md), [ADR 0015](../../docs/adr/0015-blender.md).

## The bundled documentation

`data/api` (2 150 RST files) and `data/manual` (2 358 files) are 16 MB of text.
`build.rs` packs them into one gzip file (about 3.5 MB) that is compiled into the
program and unpacked on first use. The search is a port of
`rst_doc_search.py`: same tokenisation, same stop-words, same TF-IDF, same path
and title bonuses, same hit folding, same drill-in.

Licences of the bundled text: `data/manual` is the Blender Manual, © Blender
Documentation Team, under **CC-BY-SA 4.0** (see `data/manual/copyright.rst`);
`data/api` is the Blender Python API reference, © Blender Authors, generated from
Blender's GPL sources. Both are taken unchanged from Blender Lab's `blender_mcp`
(commit `dbbf836`).

## Tests

```bash
cargo test -p quiver-blender
```

No test talks to a real Blender or to the real `HOME`. The add-on is a TCP mock
in the test process (`tests/attrappe/`), the Blender program is a shell script in
a temporary folder, and every search assertion names a file of the bundled docs.
