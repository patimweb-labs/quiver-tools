# draw.io

`quiver-drawio` reads, changes and draws `.drawio` diagrams in a **working
folder**, and opens a diagram in the browser without uploading it. Pure Rust — the
XML is read and written by the crate itself, the image is drawn by its own
renderer.

## Access

Two fields, no credentials. Entered in the quiver window under **Tools →
draw.io**.

| Field | Environment today | Kind | Meaning |
| --- | --- | --- | --- |
| `ordner` | `DRAWIO_ORDNER` | folder, required | Working folder; a full path, `~` is expanded, the folder is created |
| `schreiben` | `DRAWIO_SCHREIBEN` | switch, default **on** | Allows creating, changing and exporting; reading, drawing and linking always work |

The tool also understands the English names (`DRAWIO_FOLDER`, `DRAWIO_WRITE`).
See [environment](../environment.md).

Everything happens inside `ordner`: no symlinks, no `..`, no absolute paths, no
hidden names, no overwriting, at most 10 MB per file. Changes to an existing file
need the `revision` (SHA-256) the agent read before.

## Tools

| Tool | Kind | What it does | Parameters |
| --- | --- | --- | --- |
| `drawio_status` | read | Working folder, number of files, `schreiben` on/off | – |
| `drawio_liste` | read | Every `.drawio` file with size, subfolders included | – |
| `drawio_seiten` | read | Pages of a file: number, id, name, cells, compressed? | `file` |
| `drawio_lesen` | read | Short description: `revision`, pages, per cell id/kind/style/parent/text; `raw` returns the file text | `file`, `page`, `raw`, `max_chars` (default 4000) |
| `drawio_bild` | read | PNG as MCP image content, plus what was drawn | `file`, `page`, `max_edge` (default 1200, 16–2000) |
| `drawio_link` | read | The `#R` link as text (whole diagram in the fragment) | `file` |
| `drawio_profile` | read | The entry from the environment | – |
| `drawio_oeffnen` | neither | Opens exactly that link in the standard browser (not read-only, not destructive, and not gated by the switch) | `file` |
| `drawio_erstellen` | write | A file from a model; the layout is computed | `file`, `model`, `page` |
| `drawio_aus_quelltext` | write | A file from ready-made XML (`<mxfile>` or `<mxGraphModel>`), checked | `file`, `xml`, `page` |
| `drawio_elemente_aendern` | write | Text, colour, shape, position, `source`/`target` per cell id | `file`, `page`, `revision`, `elements` |
| `drawio_elemente_hinzufuegen` | write | Append nodes or edges; ids are assigned (`n1`, `n2`, …) | `file`, `page`, `revision`, `elements` |
| `drawio_elemente_entfernen` | write | Remove cells; edges and children only with an explicit decision | `file`, `page`, `revision`, `ids`, `edges`, `children` |
| `drawio_seite_hinzufuegen` | write | Append a page (model, `<mxGraphModel>` or empty) | `file`, `revision`, `name`, `id`, `model`, `xml` |
| `drawio_exportieren` | write | SVG or PNG into the working folder (the extension decides) | `file`, `page`, `output`, `max_edge` |

## The model

`drawio_erstellen` and `drawio_seite_hinzufuegen` take a description instead of
coordinates. The older German keys and values (`knoten`, `kanten`, `richtung`,
`raute` …) are still accepted:

```json
{ "direction": "down",
  "nodes": [ { "id": "start", "text": "Request", "shape": "ellipse" },
             { "id": "review", "text": "Review", "shape": "rhombus" },
             { "id": "done", "text": "Done", "color": "green" } ],
  "edges": [ { "from": "start", "to": "review" },
             { "from": "review", "to": "done", "text": "yes" } ] }
```

Ids from the model stay the cell ids; edges become `kante-1`, `kante-2`, … Two
groups with the same id, or a group using a node's id, are refused — draw.io needs
unique cell ids.

## What the format allows — and what not

- **Safe reading.** The XML reader refuses DTDs and entities, limits the depth
  (64) and escapes `& < > "` when writing. CDATA, several roots and foreign
  entities are errors that name the place.
- **Pages.** `mxfile → diagram(id,name) → mxGraphModel → root → mxCell`; cells `0`
  (root) and `1` (layer) are required. `page` takes the **id** or the **name**;
  when a name matches several pages the answer names the candidates instead of
  guessing.
- **Compressed pages** are read (Base64 → raw inflate → percent decoding) and
  **always written uncompressed**; the `compressed` attribute disappears.
- **Kept as it is:** `UserObject`/`object` wrappers with their attributes, HTML
  labels (read only, never rewritten), unknown attributes on `mxfile`, `diagram`
  and `mxGraphModel`, foreign style keys, geometry children (`mxPoint`, `Array`,
  `mxRectangle`) and cells nobody touched.
- **Styles** are changed as a chain of parts: only the shape word, `shape` and the
  keys of the new shape are replaced.
- **New labels are text**, not HTML: `<b>` becomes `&lt;b&gt;`.
- **Edges** may only point at existing nodes, otherwise the file is refused.
  **Links** (`link` on the wrapper or in the style) only `http://`, `https://`,
  `mailto:`.
- **Removing** is careful: edges at a cell need `edges: "remove"` or
  `edges: "detach"`; children need `children: "remove"` or `children: "keep"`.
  Without a decision nothing is written. Cells `0` and `1` are untouchable.

## Image and link

`drawio_bild` and `drawio_exportieren` draw without a browser: rectangle, ellipse,
rhombus, cylinder, note, text, container/swimlane and edges. The font is embedded,
the PNG at most 2000 px per edge. An **unknown shape** (for example
`shape=mxgraph.aws4.lambda`) is drawn as a rectangle and the answer names it; fill
colours are mapped onto the fixed palette.

`drawio_link` builds
`https://app.diagrams.net/?grid=0&pv=0&border=10&edit=_blank#R…`:
`encodeURIComponent(XML)` → raw deflate → Base64 → percent-encoded. **The content
is in the fragment only** and never reaches a server; the link carries at most
1 MB. `drawio_oeffnen` opens exactly that link (never an address from the agent).
Changes made in the browser do **not** land in the local file — save there and put
the file back into the working folder. If the link is longer than 2000 characters
(the limit of the start command) nothing is opened and the answer names the file
path instead.

## Write switch

**Schreiben erlauben** (`schreiben` → `DRAWIO_SCHREIBEN`, English `write` →
`DRAWIO_WRITE`), and for this tool it starts **on**: it only guards a folder the
user chose. While it is off, the seven writing tools answer with a hint and write
nothing. `drawio_oeffnen` is not gated — it only opens a browser.

## Connection test

The library entry carries **no** `connectionTest`, so quiver shows **no** button
for this program. draw.io files live in a folder of this device: no address, no account and no certificate, so a green button would promise a connection that does not exist. `quiver-drawio testen` still checks the one thing that can be wrong – that the folder is set and readable.

```
$ quiver-drawio testen
OK · Arbeitsordner /pfade/zeichnungen · 3 .drawio-Datei(en) · 2 ms
```

The first line is the summary the window shows. A failure ends with exit 1 and puts
cause and remedy in the first line on stderr (certificate → the `ca_certificate`
field, `401` → user, password or token, DNS or timeout → address and VPN). No
password, token or header appears in any line. Background:
[connection test](../verbindung.md).
