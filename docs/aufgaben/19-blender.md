# 19 – quiver-blender

ADR [0015](../adr/0015-blender.md). Vorlage (nur gelesen):
`blender_mcp` von Blender Lab, <https://projects.blender.org/lab/blender_mcp>,
Version 1.0.2, Commit `dbbf836`.

- **Portierung statt `uv`-Bundle.** MCP über stdio wie die anderen Programme;
  kein Python, kein `uv`, nichts von PyPI auf dem Gerät.
- **Alle Werkzeuge des Originals** (26) mit denselben Namen, Beschreibungen,
  Parametern und Kennzeichnungen, dazu `blender_status` (was fehlt, wo Blender
  liegt, warnt bei fremdem Host) und `blender_profile` aus dem Kern. Vertragstest
  gegen den Abzug `EXPECTED_TOOLS` der Vorlage.
- **Die `*_toolcode.py` und `_template_*.py` unverändert eingebettet**
  (`include_str!`), mit Einfügen und Aufrufform wie in der Vorlage; die
  Parameter als `repr()`-gleiche `Params(...)`.
- **Protokoll wie das Original:** TCP zum Add-on, JSON mit Null-Byte als Ende,
  dieselben Anfrage- und Antwortformen; dazu 64 MiB je Antwort, 300 s zum
  Add-on (2 s für `blender_status`), 120 s für `blender --background` und
  englische Meldungen wie im Original.
- **Doku-Suche:** API (2 150 RST) und Handbuch (2 358 RST) gzip-gepackt im
  Programm. `rst_parse_docs.py` und `rst_doc_search.py` portiert: dieselbe
  Zerlegung, dieselben Füllwörter, dieselbe TF-IDF, dieselben Zuschläge für
  Pfad und Abschnittstitel, dasselbe Zusammenfassen und Vertiefen.
- **Felder:** `BLENDER_MCP_HOST`, `BLENDER_MCP_PORT`, `BLENDER_PATH`,
  `BLENDER_EXECUTE_CODE` (Standard **an**; aus blendet die beiden
  `execute_*`-Werkzeuge aus).
- **Add-on:** Das offizielle Add-on von Blender Lab (Blender ab 5.1) bringt der
  User mit; wir liefern keines aus. Jede Meldung nennt
  <https://www.blender.org/lab/mcp-server/>.
- **Lizenz:** `GPL-3.0-or-later` für diese Kiste, MIT für den Rest; keine
  MIT-Kiste hängt an ihr (geprüft in `tests/lizenz.rs`).
- **Tests:** Mock-Add-on im Testprozess, Fake-`BLENDER_PATH`, kein echtes
  Blender, kein echtes HOME.

## Was nur ein echtes Blender zeigt

Ob die Python-Schnipsel in der jeweiligen Blender-Version laufen, ob eine
Antwort des Add-ons so aussieht wie erwartet und ob das Add-on auf
`localhost:9876` lauscht.
