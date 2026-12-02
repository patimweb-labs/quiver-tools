# ABAP

`quiver-abap` works with ABAP objects over the SAP ADT REST service. It reads
objects, table contents, syntax messages, unit tests, ATC findings, dumps, traces
and transports; it writes source code, activates, creates objects and maintains
text elements — but only in the customer namespace and only after the user
allowed writing for that system.

## Access

ABAP has **several** accesses, one per SAP system. The user adds them in the
quiver window under **Tools → ABAP → Systeme**, and quiver passes the whole list
as JSON in `QUIVER_ACCESS` (old name `QUIVER_ZUGAENGE`). The keys of that JSON are
the field names below; the tool reads the English key first (`user`, `client`,
`language`, `password`, `verify_certificate`, `ca_certificate`, `allow_insecure`,
`write`) and falls back to the German one.

| Field of one system | Kind | Meaning |
| --- | --- | --- |
| `benutzer` | text, required | SAP user |
| `url` | URL, required | ADT address, e.g. `https://sap-dev.example.test:44300` |
| `mandant` | text, required | Client (mandant) |
| `sprache` | text, default `DE` | Logon language |
| `passwort` | password, required | SAP password; stays encrypted on this device |
| `zertifikat_pruefen` | switch, default on | Check the server certificate. Off applies to **every** host (see below) |
| `ca_zertifikat` | text | PEM file of the company CA |
| `unverschluesselt_erlauben` | switch, default off | Allow plain `http` |
| `schreiben` | switch, default off | Allows locking, writing, activating and creating |

Every tool takes `system`; with exactly one system the name may be left out.
`abap_status` lists the systems without a password, `abap_test_connection` logs on
and reports how many ADT areas the system announces. Both name, per system,
`verifyCertificate: true|false`; with `false` they add a warning line.

## Tools

Twenty tools are read-only (`readOnlyHint`), including syntax check, unit tests and
ATC: they compute, they change nothing. `abap_lock` and `abap_unlock` are neither
read-only nor destructive; the other four writing tools carry
`destructiveHint`.

| Tool | Kind | What it does | Parameters |
| --- | --- | --- | --- |
| `abap_status` | read | The systems from the quiver window: user@host, client, language, certificate check. No connection, no password | `system` |
| `abap_test_connection` | read | Log on and report the ADT areas; without `system` all systems | `system` |
| `abap_search` | read | Search objects by name pattern; returns name, type, package, description and object URL | `query`, `objectType`, `max`, `system` |
| `abap_object_structure` | read | Type, description, owner, language, includes and the address of the main source | `name`, `type`, `objectUrl`, `system` |
| `abap_read` | read | The main source of an object (class, program, function group, interface) | `name`, `type`, `objectUrl`, `max_chars` (default 20000), `system` |
| `abap_where_used` | read | Where-used list of an object | `name`, `type`, `objectUrl`, `system` |
| `abap_object_types` | read | The object types the search can filter on (`CLAS`, `PROG`, `FUGR`, …) | `system` |
| `abap_node_contents` | read | Contents of a package or function group (`$TMP` = local objects) | `parentType`, `parentName`, `system` |
| `abap_table` | read | First rows of a DDIC table or view; `filter` is an SQL condition without WHERE | `table`, `filter`, `max_rows` (default 100, max 1000), `system` |
| `abap_query` | read | Free ABAP SQL `SELECT` (data preview) | `sql`, `max_rows` (default 100, max 1000), `system` |
| `abap_syntax_check` | read | Syntax check of the saved source or of a passed `source` — nothing is saved | `name`, `type`, `objectUrl`, `source`, `system` |
| `abap_unit_test` | read | ABAP Unit run; by default only short, harmless tests | `name`, `type`, `objectUrl`, `dangerous`, `critical`, `medium`, `long`, `system` |
| `abap_atc` | read | ATC run for an object with findings, priority, check and line | `name`, `type`, `objectUrl`, `variant` (default `DEFAULT`), `maxResults`, `system` |
| `abap_dumps` | read | Short dumps, optionally filtered | `query`, `system` |
| `abap_traces` | read | Performance traces of a user (default: the signed-in user) | `user`, `system` |
| `abap_trace_hitlist` | read | Hot spots and the aggregated statement tree of a trace | `traceId`, `withSystemEvents`, `system` |
| `abap_transports` | read | Transport requests of a user, by target | `user`, `system` |
| `abap_transport_details` | read | One request with state, owner, tasks and objects | `transportNumber`, `system` |
| `abap_text_elements` | read | Text symbols, selection texts or headings | `category` (`symbols`/`selections`/`headings`), `name`, `type`, `objectUrl`, `system` |
| `abap_profile` | read | The systems of the entry, without passwords | – |
| `abap_lock` | write | Lock an object and return the lock handle | `name`, `type`, `objectUrl`, `accessMode` (default `MODIFY`), `system` |
| `abap_unlock` | write | Release a lock again | `lockHandle`, `name`, `type`, `objectUrl`, `system` |
| `abap_write` | write | Save the full source | `source`, `name`, `type`, `objectUrl`, `lockHandle`, `transport`, `system` |
| `abap_activate` | write | Activate an object and show the messages | `name`, `type`, `objectUrl`, `preauditRequested` (default true), `system` |
| `abap_create_object` | write | Create `CLAS/OC`, `INTF/OI`, `PROG/P`, `PROG/I`, `FUGR/F`, `TABL/DT`, `DTEL/DE`, `DOMA/DD` or `DDLS/DF` in a package | `objectType`, `name`, `parentName`, `description`, `transport`, `system` |
| `abap_set_text_elements` | write | Write text elements | `category`, `elements` (`id`, `text`, `maxLength`), `name`, `type`, `objectUrl`, `lockHandle`, `transport`, `system` |

## Write switch

**Schreiben erlauben** (`schreiben` → `ABAP_SCHREIBEN`, English `write` →
`ABAP_WRITE`), **per system**, default off. While it is off, every writing tool
answers “Schreiben ist für <system> aus – im quiver-Fenster unter Tools → ABAP →
Systeme → <system> ‚schreiben‘ einschalten.” and **no request goes to SAP**.

Three guards stand in front of every change:

1. **`schreiben` per system, default off** — nothing is written to a production
   system by accident.
2. **Customer namespace only.** Writing, locking and creating only touch objects
   named `Z*`, `Y*` or `/namespace/name`; for `abap_create_object` the package
   must be `$TMP` or a customer package as well. Everything else is rejected
   without a request.
3. **`source` up to 2 MB**, otherwise an error without a request.

## Multiple systems, one list

One list entry per system; the fields belong to the entry, the tool receives the
list. A single profile only exists for tools with one access, so `abap_profile`
prints the whole list without passwords.

## TLS, logon and CSRF

- **Company CAs work out of the box.** The client uses rustls with the roots of
  the system certificate store (`rustls-native-certs`). Leave `Serverzertifikat
  prüfen` on and point `ca_zertifikat` at the PEM file of the customer CA — that
  is the recommended fix for an internal CA.
- **Switching the check off works for every host** (ADR 0018), not only for
  loopback. It is the user's decision, and it has a price: the client accepts any
  certificate, so the connection is **not** protected against eavesdropping —
  passwords and data can be read on the way. For a real host the tool logs one
  warning per process (log and stderr) and `abap_status`, `abap_profile` and
  `abap_test_connection` return it with `verifyCertificate: false`.
- **Logon** is HTTP Basic with `sap-client` (mandant) and `sap-language` as query
  parameters, plus a cookie jar per system (`SAP_SESSIONID_*`).
- **CSRF** as ADT wants it: the first call fetches a token with
  `x-csrf-token: fetch`; a `403` with `x-csrf-token: Required` fetches a new token
  and repeats the call **once**. In a writing session the token is refreshed
  **inside** that session, so the lock stays valid.
- **401 is final.** A rejected password is reported as such and never retried —
  SAP locks users after too many failed logons.
- **ADT exceptions** (`exc:exception`) reach the agent as type plus message, never
  as a bare HTTP code. Passwords and cookies appear in no answer, no error text and
  no log.

## Locks

Locks live in **one stateful session per system** inside the process
(`X-sap-adt-sessiontype: stateful` plus `SAP_SESSIONID_*`): a lock handle is only
valid in the session that obtained it.

- `abap_write` without `lockHandle` locks, writes and unlocks (always, even when
  the write fails).
- With a `lockHandle` that did not come from this session it answers
  “Lock-Handle unbekannt – erst abap_lock aufrufen” without asking SAP.
- If the session times out, the session and its lock table are dropped and the
  answer says “Sitzung abgelaufen, Locks verloren – erneut abap_lock”. A write is
  **never** retried silently.
- When the process ends (stdin closed or SIGTERM) all known locks are released,
  at most 5 s; errors only to the log.

Decision records: [ADR 0005](../adr/0005-adt-client-in-rust.md),
[ADR 0006](../adr/0006-abap-schreiben.md).
