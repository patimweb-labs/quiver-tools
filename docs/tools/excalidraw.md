# Excalidraw

`quiver-excalidraw` creates, reads and changes `.excalidraw` files in a **working
folder** and shows the result to the agent as a **PNG image**. Pure Rust — no Node,
no network, no browser running in the background.

## Access

Two fields, no credentials. Entered in the quiver window under **Tools →
Excalidraw**.

| Field | Environment today | Kind | Meaning |
| --- | --- | --- | --- |
| `ordner` | `EXCALIDRAW_ORDNER` | folder, required | Working folder; a full path, `~` is expanded, the folder is created |
| `schreiben` | `EXCALIDRAW_SCHREIBEN` | switch, default **on** | Allows creating, changing and exporting; reading and drawing always work |

The tool also understands the English names (`EXCALIDRAW_FOLDER`,
`EXCALIDRAW_WRITE`). See [environment](../environment.md).

Everything the tool touches lives inside the working folder: relative paths only,
no `..`, no absolute paths, no symlinks, no hidden names, no overwriting, no
deleting; at most 10 MB per file. Changes only happen with the `revision`
(SHA-256) the agent read before.

## Tools

| Tool | Kind | What it does | Parameters |
| --- | --- | --- | --- |
| `excalidraw_status` | read | Working folder, number of files, `schreiben` on/off | – |
| `excalidraw_liste` | read | Every `.excalidraw` file, also in subfolders, with size and time | – |
| `excalidraw_lesen` | read | Per element: id, type, text, position, bindings, plus `revision` | `file`, `raw`, `max_chars` |
| `excalidraw_bild` | read | The scene as a PNG image, and what could not be drawn | `file`, `max_edge` (default 1600, max 2000) |
| `excalidraw_profile` | read | The entry from the environment | – |
| `excalidraw_oeffnen` | neither | Opens `https://excalidraw.com` and names the full path (not read-only, not destructive, not gated by the switch) | `file`, `link_only` |
| `excalidraw_erstellen` | write | A diagram from a model | `file`, `model` |
| `excalidraw_aus_quelltext` | write | A finished file, checked strictly | `file`, `json` |
| `excalidraw_elemente_aendern` | write | Per id: text, colour, shape, position, size; create or drop connections | `file`, `revision`, `elements`, `connections` |
| `excalidraw_elemente_hinzufuegen` | write | New elements: `rectangle`, `diamond`, `ellipse`, `text`, `line`, `arrow`, `frame`, `image` | `file`, `revision`, `elements` |
| `excalidraw_elemente_entfernen` | write | Removes elements and resolves both sides of every binding | `file`, `revision`, `ids` |
| `excalidraw_exportieren` | write | SVG or PNG into the working folder | `file`, `output`, `max_edge` |

`excalidraw_oeffnen` changes nothing: Excalidraw has no link that carries the
content in the fragment only, so nothing is uploaded — the browser opens the empty
page and the answer names the file to drag into it.

## The model

`excalidraw_erstellen` takes a description instead of coordinates; the layout is
computed by the drawing crate (`quiver-diagramm`) — layered, without overlap, with
the text measured in the embedded font. The older German keys and values
(`knoten`, `kanten`, `richtung`, `raute` …) are still accepted:

```json
{ "direction": "down",
  "nodes": [ { "id": "start", "text": "Request", "shape": "ellipse", "color": "blue" },
             { "id": "review", "text": "Review", "shape": "rhombus", "group": "process" } ],
  "edges": [ { "from": "start", "to": "review", "text": "submitted" } ],
  "groups": [ { "id": "process", "title": "Process" } ] }
```

| Model | File |
| --- | --- |
| Node `rectangle` / `rhombus` / `ellipse` | `rectangle` / `diamond` / `ellipse` |
| Node `cylinder`, `note` | `rectangle` (Excalidraw knows neither) |
| Text of a node | `text` with `containerId` **and** the node in `boundElements` |
| Edge `arrow` / `dashed` | `arrow`, `strokeStyle: dashed` when dashed |
| Edge `line` | `line` without arrow head |
| Group | `frame` with `name`; the members carry `frameId` |

Ids: `knoten-<id>`, `kante-<n>`, `gruppe-<id>`, `<element>-text`,
`kante-<n>-beschriftung`.

## What the file must contain

`type "excalidraw"`, `version 2`, `source`, `elements`, `appState`, `files` — and
every element with all **25 required fields** of the format sources. Text in a
shape is bound twice (`containerId` and `boundElements`), an arrow likewise
(`startBinding`/`endBinding` and `boundElements`). `link` only `https`, `http`,
`mailto`. Everything the tool does not understand — images in `files`,
`customData`, whole elements of unknown type — is carried through unchanged.

`excalidraw_aus_quelltext` checks strictly (file parts, required fields per
element, duplicate or empty ids, `opacity` 0–100, `link` scheme, both sides of
every binding) and names the place of an error. `excalidraw_lesen` is more
forgiving: missing fields get the defaults Excalidraw itself assigns on load, so
an old drawing stays readable.

## Drawing and export

`excalidraw_bild` and `excalidraw_exportieren` draw **themselves**, with the
embedded font “IBM Plex Sans”: shapes with their fill colour, `line`/`arrow`/
`freedraw` as a polyline with arrow head, `text` with its alignment, `frame` as a
dashed frame with heading, `image` as a placeholder. Anything else is **not**
drawn and the answer names type and id.

## Write switch

**Schreiben erlauben** (`schreiben` → `EXCALIDRAW_SCHREIBEN`, English `write` →
`EXCALIDRAW_WRITE`), and for this tool it starts **on**: it only guards a folder
the user chose, and reading, drawing and opening need no switch. While it is off,
the six writing tools answer with a hint and write nothing.

## Connection test

The library entry carries **no** `connectionTest`, so quiver shows **no** button
for this program. Excalidraw files live in a folder of this device, for the same reason as draw.io. `quiver-excalidraw testen` checks that the folder is set and readable.

```
$ quiver-excalidraw testen
OK · Arbeitsordner /pfade/zeichnungen · 3 .excalidraw-Datei(en) · 2 ms
```

The first line is the summary the window shows. A failure ends with exit 1 and puts
cause and remedy in the first line on stderr (certificate → the `ca_certificate`
field, `401` → user, password or token, DNS or timeout → address and VPN). No
password, token or header appears in any line. Background:
[connection test](../verbindung.md).
