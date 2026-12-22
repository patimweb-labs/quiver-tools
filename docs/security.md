# Security

Everything below is enforced by code and tests, not by documentation. The
sections follow the four things that decide whether a call is safe: the write
switch, the network, the files and the vault.

## Writing is off

Every tool that changes something has a switch in the quiver window. It is
**off** by default and lives next to the access it belongs to:

| Tool | Switch | Notes |
| --- | --- | --- |
| `outline`, `email`, `zep`, `powerbi`, `personio`, `btp` | `schreiben` | one access, one switch |
| `cpi` | `schreiben` plus `parameters` | only the listed iFlow parameters may be written |
| `ssh`, `abap`, `devops`, `jira`, `confluence`, `zephyr` | `schreiben` | per entry of the list (connection, system, organisation, site, access) |
| `microsoft-365` | `M365_WRITE` plus one per area | mail, calendar, files, Teams, Planner/To Do, contacts, OneNote |
| `drawio`, `excalidraw` | `schreiben` | **on** by default: these two only write inside the working folder the user chose |

The check sits in front of the dispatcher (for most tools in the core, for
Microsoft 365 in the program itself), so it cannot be forgotten by a single tool:
anything that is not annotated `read_only_hint = true` is blocked. The answer is a
plain text hint that names the field to switch on — for example *„outline_create“
ändert etwas. … bitte im quiver-Fenster … das Feld „Schreiben erlauben“
einschalten.* — and **no request leaves the machine**. An access that worked before
therefore never fails silently after an update: it says what to switch on. On
every start with writing switched off the program also writes “Schreiben ist
jetzt aus …” to stderr (the log quiver shows).

The field names are the German ones from the entry (`schreiben`,
`M365_SCHREIBEN_MAIL`, …); the English names (`write`, `M365_WRITE_MAIL`, …) are
read first, see [environment](environment.md).

The ZEP broker does not simply trust the annotations of the remote side: a fixed
list of read-only tool names lives in the program (`analyze_report`, `get_tickets`,
`whoami`, `zep_profile`, … — see [ZEP](tools/zep.md)). Everything else needs the
switch. A 401 is retried **only** for those read-only tools — a write is never sent
twice.

The Power BI broker works the same way for Microsoft's reading server. With the
switch off, the server that builds models is not contacted at all. There a 401 is
answered with a fresh token and one repeat, for writes too: a 401 means the request
was refused, not carried out ([ADR 0023](adr/0023-powerbi.md)).

The Personio broker goes by the central rule: anything the Personio MCP does not
mark as `read_only_hint = true` needs the switch, and with the switch off no
request leaves the machine. The tool names are not written into our code because
Personio may change them; Personio itself gates its one changing tool behind a
second, server-side *Write access* switch
([ADR 0024](adr/0024-personio.md)).

`<tool>_profile` prints only an explicit allowlist of harmless fields (addresses,
host, port, project, folder, switches). A typo in a field type can no longer print
a secret.

## Network

- One shared HTTP client (`quiver_tools_kern::net`): **no redirects**, a 60 s
  deadline and a hard **8 MB** limit per response (read in chunks, abort as an
  error).
- Addresses: `https` always. `http` only for `127.0.0.1`, `localhost`, `[::1]` —
  or when the user switches on **„Unverschlüsselt erlauben“**
  (`unverschluesselt_erlauben` → `<TOOL>_UNVERSCHLUESSELT_ERLAUBEN`, English
  `allow_insecure` → `<TOOL>_ALLOW_INSECURE`, default off). Plain `http` is named
  as a warning in the status text and in the log.
- TLS: **„Zertifikat prüfen“** (`zertifikat_pruefen` → `<TOOL>_VERIFY_CERTIFICATE`,
  English `verify_certificate`, default on) is on for every host. A company CA
  that is not in the system store is best solved with **„CA-Zertifikat“**
  (`ca_zertifikat` → `<TOOL>_CA_ZERTIFIKAT`, English `ca_certificate` →
  `<TOOL>_CA_CERTIFICATE`, a PEM file); it wins over everything else.
- Switching the check **off** applies to **every host** — the user decides that
  for their own access (ADR 0018). The tool then accepts any certificate, so
  the connection is **not** protected against eavesdropping: passwords and data
  can be read on the way. For loopback (`127.0.0.1`, `localhost`, `[::1]`) that
  is expected (local bridge, test double) and silent. For a real host the tool
  logs one warning per process (log **and** stderr), and the status, the profile
  and the connection test carry it: `verifyCertificate: false` plus a line
  starting with `Achtung:` that names the host and the field `CA-Zertifikat`.
  Without the switch off, every status line says `verifyCertificate: true`.
- `zertifikat_pruefen` exists in the entries of `abap` and `email`; the other
  tools have no such switch and always verify (optionally against the CA file).
- Addresses from an answer are checked before they are fetched: `@odata.nextLink`
  and every absolute address of Microsoft Graph are pinned to the Graph host
  (scheme, host, port); a foreign host is an error and is never fetched. The same
  rule applies to `next`/`_links.next` pages of DevOps, Jira, Confluence and Zephyr.
- Values an agent puts into a path are percent-encoded; empty values, `.` and `..`
  are refused **before** a request, and the finished address is compared with the
  built path.

## Files, vault

- All writing goes through one `Ablage` (`quiver_tools_kern::ablage` with a fixed
  root: relative names only, no `..`, no absolute paths, no hidden names, no
  symlinks on any level, `create_new` (no overwriting), no deleting, 10 MB per
  file.
- **Key from the client.** When quiver starts a distributed tool (version ≥ 0.4.0)
  it sets `QUIVER_TOOL_DATA=<folder of this entry>` and `QUIVER_KEY=stdin` and
  writes one line to stdin before the MCP stream: 64 lowercase hex characters, the
  key for this entry. The client keeps the master key in the system key store and
  derives one key per entry; the tool never sees the master key, and the key itself
  never appears in an environment variable, an argument, a log or a file.
- With that contract the vault lives in `<QUIVER_TOOL_DATA>/vault/vault.json`,
  encrypted with the client key and **without** a `vault.key` file next to it; SSH
  private keys live in `<QUIVER_TOOL_DATA>/ssh/keys/<name>_ed25519.enc` and are
  encrypted too, while `*.pub` and `known_hosts` stay readable.
- Without the contract (tool started by hand, development) nothing changes: own
  folder, key file `vault/vault.key` next to the data, SSH keys unencrypted under
  `<data>/quiver-tools/ssh/keys/`.
- Old names are migrated on start, never deleted: `tresor/tresor.json` →
  `vault/vault.json`, `tresor.schluessel` → `vault.key`, `tresor.sperre` →
  `vault.lock`, `schluessel/` → `keys/`, `routine-gesperrt.json` →
  `routine-locked.json`, `letzte-seite.txt` → `last-page.txt`. If both names exist,
  the new one wins and the old one is kept as `<name>.old-<UTC>`
  (`vault.json.old-20260131T120000Z`). A vault from the old location is decrypted at
  the old place, encrypted at the new one, read back and compared — and only then
  removed at the old place.
- If a vault file does not match the client key, it is renamed to
  `vault.json.unlesbar-<UTC time>`, a warning is logged and the tool continues with
  an empty vault (sign in again). It is never deleted.
- The tool vaults (`m365-anmeldung`, `zep`) never create a new key when the vault
  data is there but the key is missing: the call fails, both files stay untouched,
  and the message says to restore the key or sign in again in the quiver window.
- Files and folders of vaults and SSH keys are `0600`/`0700` on Unix; on Windows
  they get a DACL that names only the current user and switches inheritance off
  (`windows-sys`, `SetNamedSecurityInfoW`).

## Blender: no sign-in, therefore loopback only

`quiver-blender` talks to an add-on **inside Blender**, and that add-on has no
authentication: whoever reaches its TCP port runs arbitrary Python in Blender.
The program therefore connects to the configured `mcp_host` and to nothing else —
no list, no discovery, no redirect. `blender_status` warns as soon as that host
is not this machine (`localhost`, `127.0.0.0/8`, `::1`, `*.localhost`).

`BLENDER_EXECUTE_CODE` (`execute_code`, **on** by default) removes
`execute_blender_code` and `execute_blender_code_for_cli` from the tool list and
answers a call on them with a hint — without sending a request. Because the
original has no `write` switch, the four `jump_*` tools and
`render_thumbnail_to_path` are **not** behind one either; they carry
`destructiveHint` exactly as the original does. That deviation from the write
switch of this repository is recorded in [ADR 0015](adr/0015-blender.md).
Limits: 64 MiB per answer, 300 s to the add-on (2 s for `blender_status`),
120 s for `blender --background`.

The add-on is not ours and not distributed here; the user installs the official
extension from Blender Lab.

## Tests

- A fuzz test (fixed seed, 20 000 generated inputs) feeds every reader: draw.io
  XML, compressed pages, styles, colours, Excalidraw JSON. No input may panic.
- A contract test over all programs checks that every tool is either annotated
  read-only or belongs to a program with a write switch (default off).
- The Azure DevOps and ABAP mocks answer in the *service shape*: REST 7.1 envelopes
  (`count`, `value`, `url`, `_links`, `rev`) and real ADT XML with **relative** URIs
  and version links. A tool that expects absolute URLs fails there.
- No test touches a real service, the real `~/.ssh` or a real vault; the
  environment is set as pairs in memory. See [development](development.md).
