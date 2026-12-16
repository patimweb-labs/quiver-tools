# ABAP

`quiver-abap` works with ABAP objects over the SAP ADT REST service. It reads
objects, table contents, syntax messages, unit tests, ATC findings, short dumps
(ST22), traces and transports; it writes source code, activates, creates and
deletes objects, maintains text elements, creates packages and moves objects
between them — but only in the customer namespace and only after the user
allowed writing for that system. `abap_classrun` runs
your own ABAP code and has a switch of its own.

## Access

ABAP has **several** accesses, one per SAP system. The user adds them in the
quiver window under **Tools → ABAP → Systeme**, and quiver passes the whole list
as JSON in `QUIVER_ACCESS` (old name `QUIVER_ZUGAENGE`). The keys of that JSON are
the field names below; the tool reads the English key first (`user`, `client`,
`language`, `password`, `verify_certificate`, `ca_certificate`, `allow_insecure`,
`write`, `execute`, `source_folder`) and falls back to the German one.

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
| `schreiben` | switch, default off | Allows locking, writing, activating, deleting and creating |
| `execute` | switch, default off | Allows `abap_classrun`: runs your own ABAP code with the rights of the user. Independent of `schreiben`; off is the safe answer |
| `source_folder` | folder, optional | Work folder for `sourceFile`: `abap_write` and `abap_syntax_check` read a source file only from inside it. Empty means `sourceFile` is not available — the source goes through `source`. Changed in package C; new field, so no entered value is displaced |

Every tool takes `system`; with exactly one system the name may be left out.
`abap_status` lists the systems without a password, `abap_test_connection` logs on
and reports how many ADT areas the system announces. Both name, per system,
`verifyCertificate: true|false`; with `false` they add a warning line.

A system whose entry cannot be used stays **in the list**: `abap_status` marks it
with the reason and the fix (`Gesperrt: …`, `So beheben: …`) and the answer ends
with `n von m System(en) gesperrt`. The other systems stay usable. Typical case:
an `http://` address whose field “Unverschlüsselt erlauben” is off. The guard
itself is unchanged — no request ever leaves for such a system; the tool answers
with the reason instead.

## Tools

Twenty-seven tools are read-only (`readOnlyHint`), including syntax check, unit tests
and ATC: they compute, they change nothing. `abap_lock` and `abap_unlock` are neither
read-only nor destructive; the other eleven writing tools carry
`destructiveHint`.

| Tool | Kind | What it does | Parameters |
| --- | --- | --- | --- |
| `abap_status` | read | The systems from the quiver window: user@host, client, language, certificate check. No connection, no password | `system` |
| `abap_test_connection` | read | Log on and report the ADT areas; without `system` all systems | `system` |
| `abap_search` | read | Search objects by name pattern; returns name, type, package, description and object URL | `query`, `objectType`, `max`, `system` |
| `abap_object_structure` | read | Type, description, owner, language, includes and the address of the main source | `name`, `type`, `objectUrl`, `system` |
| `abap_read` | read | The source of an object (class, program, function group, interface, table source). The main program of a function group can also be read by its name `SAPL<fg>` (or `/NS/SAPL<fg>`). `include` picks a part of a class: `main`, `testclasses`, `definitions`, `implementations`, `macros`. A class without that include says so. The cut is announced at the **start** of the answer with the full length and line count | `name`, `type`, `objectUrl`, `include` (default `main`), `max_chars` (default 20000), `system` |
| `abap_where_used` | read | Where-used list of an object. The object's own methods, sections and includes are left out (they are not a use); the type of a reference comes from the ADT answer, from the path or from the `#…;type=` marker — never a bare `?` | `name`, `type`, `objectUrl`, `includeSelf` (default false), `system` |
| `abap_object_types` | read | The object types the search can filter on (`CLAS`, `PROG`, `FUGR`, …) | `system` |
| `abap_node_contents` | read | Contents of a package or function group (`$TMP` = local objects). Descriptions are matched by object type, not by position, and empty placeholder nodes are dropped | `parentType`, `parentName`, `system` |
| `abap_table` | read | First rows of a DDIC table or view; `filter` is an SQL condition without WHERE. Output is cut to `max_rows` even when SAP sends one row more | `table`, `filter`, `max_rows` (default 100, max 1000), `system` |
| `abap_query` | read | Free ABAP SQL `SELECT` (free data preview) — the same path the internal TADIR/TDEVC/E070 checks use | `sql`, `max_rows` (default 100, max 1000), `system` |
| `abap_syntax_check` | read | Syntax check of the saved source or of a passed `source`/`sourceFile` — exactly one of the two, nothing is saved | `name`, `type`, `objectUrl`, `source`, `sourceFile`, `system` |
| `abap_unit_test` | read | ABAP Unit run; by default only short, harmless tests | `name`, `type`, `objectUrl`, `dangerous`, `critical`, `medium`, `long`, `system` |
| `abap_atc` | read | ATC run for an object with findings, priority, check and line | `name`, `type`, `objectUrl`, `variant` (default `DEFAULT`), `maxResults`, `system` |
| `abap_dumps` | read | Short dumps (ST22) as header data only: id, date and time (ISO), runtime error, exception, program, user, category and the first 300 characters of the text — never the 750 KB HTML of the feed | `user`, `runtimeError`, `exception`, `package`, `component`, `responsible`, `objectName`, `limit` (default 20, max 100), `from`, `system` |
| `abap_dump` | read | One short dump: `header` (runtime error, exception, program, user, time), `summary` (default, as text) or `formatted` (the full text without its `\|…\|` box) | `id`, `part`, `maxChars` (default 20000), `system` |
| `abap_traces` | read | Performance traces of a user (default: the signed-in user) | `user`, `system` |
| `abap_trace_hitlist` | read | Hot spots and the aggregated statement tree of a trace | `traceId`, `withSystemEvents`, `system` |
| `abap_transports` | read | Transport requests, by target. Requests directly under the target **and** under a `tm:project` level are read | `user` (default: the signed-in user, `*` = all), `status` (`modifiable` default, `released`, `all`), `system` |
| `abap_transport_details` | read | One request with state, owner, tasks and objects | `transportNumber`, `system` |
| `abap_text_elements` | read | Text symbols, selection texts or headings | `category` (`symbols`/`selections`/`headings`), `name`, `type`, `objectUrl`, `system` |
| `abap_ddic_get` | read | A domain (`DOMA/DD`), a data element (`DTEL/DE`) or a table type (`TTYP/DA`) as **XML** — the template for `abap_ddic_put` | `name`, `objectType`, `max_chars` (default 20000), `system` |
| `abap_messageclass_read` | read | A message class (`MSAG/N`) with description, package and messages: number, text, self-explanatory. A class that does not exist says so | `name`, `system` |
| `abap_table_settings` | read | Technical settings of a DDIC table: data class, size category, buffering, storage type (Column Store/Row Store) and logging (on/off). A tool of its own — `abap_ddic_get` is the template for `abap_ddic_put` and its XML has to stay complete. The media type is **not** verified (the tool asks with `*/*`); unknown shapes come back as raw text | `name`, `max_chars` (default 20000), `system` |
| `abap_adt_get` | read | The fallback for everything without a tool of its own: **one GET** on a path below `/sap/bc/adt/`, `query` as query parameters, `accept` (default `*/*`). No scheme, no host, no `..`, no `?`/`#` in `path`; GET only — there is no parameter that turns it into POST/PUT/DELETE, and no free headers. HTML is turned into text, and the cut is announced at the **start**. Use it to find out a media type on the real system (e.g. a table type `TTYP/DA`) | `path`, `query`, `accept` (default `*/*`), `max_chars` (default 20000), `system` |
| `abap_bsp_read` | read | Files of a UI5 app from the ADT file store: without `path` the folder listing, with `path` one file (`webapp/Component.js`). Slashes inside the app name (a namespace `/abc/zapp`) and between app and file become `%2f`; slashes inside `path` stay separators. Unknown listings come back as raw text | `app`, `path`, `max_chars` (default 20000), `system` |
| `abap_enhancement_read` | read | A BAdI implementation (`ENHO/XHB`): BAdI definition, implementation name, implementing class with its address, filter values, active yes/no. **Read only** — ADT cannot change an ENHO object (a POST leaves an empty TADIR entry behind), so there is no writing tool. Unknown answer shapes are passed on as raw XML | `name`, `max_chars` (default 20000), `system` |
| `abap_profile` | read | The systems of the entry, without passwords | – |
| `abap_lock` | write | Lock an object and return the lock handle | `name`, `type`, `objectUrl`, `accessMode` (default `MODIFY`), `system` |
| `abap_unlock` | write | Release a lock again | `lockHandle`, `name`, `type`, `objectUrl`, `system` |
| `abap_write` | write | Save the full source: a class include, a program, a table or structure source, a function group include (`L<fugr>…`, written over the group). Writes only if the new source is not less than half of the stored one — counted in code characters (no whitespace, no comments), and only when the stored source has at least 200 of them; line endings are normalised to exactly one `\r\n`. The source comes from `source` **or** from a file in the work folder (`sourceFile`) — exactly one of the two | `source`, `sourceFile`, `name`, `type`, `objectUrl`, `include` (default `main`), `lockHandle`, `transport`, `allow_shrink` (default false), `system` |
| `abap_activate` | write | Activate an object and show the messages. Activating a function group activates all its inactive parts (includes, function modules, main program) in one go and reports what stays inactive | `name`, `type`, `objectUrl`, `preauditRequested` (default true), `system` |
| `abap_create_object` | write | Create `CLAS/OC`, `INTF/OI`, `PROG/P`, `PROG/I`, `FUGR/F`, `FUGR/FF`, `FUGR/I`, `TABL/DT`, `TABL/DS`, `TTYP/DA`, `DTEL/DE`, `DOMA/DD` or `DDLS/DF` in a package. A function module needs `functionGroup` (the group must exist) and takes its package; an include `L<group>F01` (`FUGR/I`) goes under the group its name gives, `functionGroup` is optional there | `objectType`, `name`, `parentName` (not for `FUGR/FF`), `functionGroup` (required for `FUGR/FF`, optional for `FUGR/I`), `description`, `language` (default `EN`), `transport`, `system` |
| `abap_set_text_elements` | write | Write text elements — **original language only**, ADT cannot write translations | `category`, `elements` (`id`, `text`, `maxLength`), `name`, `type`, `objectUrl`, `lockHandle`, `transport`, `system` |
| `abap_classrun` | write | Runs a class with `IF_OO_ADT_CLASSRUN` and returns what `out->write( )` produced. **The run can change data**; needs the system's own switch “Ausführen erlauben”, not `write` | `name`, `max_chars` (default 20000), `system` |
| `abap_delete` | write | Deletes an object for good: lock, `DELETE`, then TADIR (`DELFLAG = 'X'` or no entry); a package (`DEVC/K`) is checked in TDEVC instead (a local package never has a TADIR entry). The source is saved first and returned as `backup`. Local packages (`$…`, except `$TMP`) can be deleted too; a package with contents is refused by SAP and the message is passed on | `name`, `type`, `objectUrl`, `transport`, `backup` (default true), `system` |
| `abap_ddic_put` | write | Writes the XML of a domain, a data element or a table type, then activates it. Checks the SAP limits **before** the request: fixed values at most 10 characters, field labels 10/20/40/55 | `name`, `objectType`, `xml`, `transport`, `lockHandle`, `system` |
| `abap_messageclass_create` | write | Creates a message class (`MSAG/N`) in a local package (`$…`) or a customer package and returns its address. Runs in its own session, which is ended afterwards (else SAP keeps it “currently editing”) | `name`, `package`, `description`, `language` (default `EN`), `transport`, `system` |
| `abap_change_package` | write | Moves an object into another package with ADT's `changepackage` refactoring (`evaluate` → `preview` → `execute` in one stateful session). TADIR confirms afterwards that `DEVCLASS` is the target package; if that check cannot run, the answer is an error. Verified for `CLAS`, `INTF`, `TABL`, `DOMA`, `DTEL` — **not** for `FUGR`, `SHLP`, maintenance views or `TOBJ` (SE03) | `name`, `type`, `objectUrl`, `newPackage`, `transport`, `system` |
| `abap_package_create` | write | Creates a package (`DEVC/K`) with `POST /sap/bc/adt/packages`. Customer and `$…` packages only; local packages get `LOCAL`, no transport layer and no change recording, transportable ones inherit software component and transport layer from the super package (`TDEVC`) | `name`, `superPackage`, `description`, `packageType` (`development`/`main`), `softwareComponent`, `transportLayer`, `language` (default `EN`), `transport`, `system` |
| `abap_messages_set` | write | Adds or changes messages of a message class. Runs in a **fresh** session (SAP answers “currently editing” otherwise) and ends it afterwards; with a `lockHandle` in the session that holds the lock. A class that does not exist is an error. **No deleting** | `name`, `messages` (`number`, `text`, `selfExplanatory`), `transport`, `lockHandle`, `system` |

## Running a class

`abap_classrun` runs a class that implements `IF_OO_ADT_CLASSRUN`:
`POST /sap/bc/adt/oo/classrun/<CLASS>` (name upper case), no body,
`Accept: text/plain`. The answer body is what `out->write( )` produced and is
returned unchanged, shortened with `max_chars` (default 20000) with the cut
announced at the start.

The run executes with the rights of the signed-in user, so it can change data —
that is the whole point of a helper class, and the reason for the separate
switch:

- **Only with `execute` on** (default off, see *Execute switch*). `write` is not
  enough and does not help.
- **Only classes in the customer namespace** (`Z*`, `Y*`, `/…/`); everything
  else is refused without a request.
- **Availability is checked first**: `/sap/bc/adt/oo/classrun` has to appear in
  `/sap/bc/adt/discovery`. If it does not, the answer says so (a release without
  `IF_OO_ADT_CLASSRUN`, or the service is locked in SICF). A bare `404` in the
  middle of the run is what this check replaces — nothing is executed then.
- **A short dump during the run** arrives as HTTP 500 with the portal's HTML page.
  That page is not passed on; the answer says it was a runtime error and points
  at `abap_dumps` (ST22).

A typical helper class for `$TMP`:

```abap
CLASS ycl_demo_run DEFINITION PUBLIC FINAL CREATE PUBLIC.
  PUBLIC SECTION.
    INTERFACES if_oo_adt_classrun.
ENDCLASS.
CLASS ycl_demo_run IMPLEMENTATION.
  METHOD if_oo_adt_classrun~main.
    out->write( |OK\t{ sy-mandt }\t{ sy-uname }| ).
  ENDMETHOD.
ENDCLASS.
```

## Packages

`abap_package_create` creates a package (`DEVC/K`):
`POST /sap/bc/adt/packages` with
`application/vnd.sap.adt.packages.v2+xml` as `Content-Type` **and** `Accept`.

- **Only customer packages**: every local package (`$…` — `$TMP` is just the
  best-known one, `$TMP_ADT_DEVELOPMENT` or `$TMP_DEMO` behave the same), `Z*`,
  `Y*`, `/ns/…`. `superPackage` has to be a local or a customer package as
  well; a customer package below a SAP package would not be maintainable.
- **A package below a local one is local.** `$…` or a super package of `$…`
  means software component `LOCAL`, no transport layer,
  `recordChanges="false"` and **no `corrNr`** — a local package is not
  transported, so naming a request would be a lie.
- **Transportable packages need `recordChanges="true"`**, otherwise SAP answers
  “Change recording must be activated”.
- **Software component and transport layer** (`softwareComponent`,
  `transportLayer`) are passed in or taken from the super package
  (`TDEVC-DLVUNIT`, `TDEVC-PDEVCLASS`) — read once with
  `SELECT devclass, dlvunit, pdevclass FROM tdevc WHERE devclass = '<p>'` over
  the free data preview. If the super package has neither, the tool refuses and
  names `softwareComponent`; nothing is created then.
- **`packageType`** is `development` (default, objects allowed) or `main`
  (sub-packages only).

## Moving an object to another package

`abap_change_package` uses ADT's `changepackage` refactoring, three `POST` on
`/sap/bc/adt/refactorings` (`Content-Type` and `Accept`: `application/*`) in
**one** stateful session — the draft from one step is the body of the next:

1. `?step=evaluate&rel=…/refactoring/changepackage&uri=<objectUrl>` with a
   `generic:genericRefactoring` body naming the object (uri, type, name) and its
   **old** package (`adtcore:packageName`).
2. SAP's answer is the draft. The tool sets **both** `newPackage` values to the
   target package and the `transport` to the request (`corrNr` as well, if the
   draft carries one). If the answer holds no `newPackage` at all, it stops
   before the next request — a guessed draft would write past the object.
3. `?step=preview` with that draft, then `?step=execute` with the preview's
   answer, exactly as SAP returns it. `rel` goes with **every** step; without it
   SAP answers “Parameter rel could not be found”.
4. **TADIR decides.** Only `DEVCLASS` = the target package counts as moved; a
   `200` alone does not. Anything else is reported as a failure, naming the
   package TADIR still holds. The check is a full `SELECT` including `devclass`
   (`SELECT object, obj_name, delflag, devclass FROM tadir …`) over the free data
   preview; if it cannot run after a 2xx `execute`, the move is **not** reported
   as a success — the answer is an error saying that the target package is not
   proven.

Source and target package both have to be a local package (`$…`) or a
customer package, and an object that already sits in the target is refused
before any request.

The refactoring does **not** work for everything: it is verified for classes
(`CLAS`), interfaces (`INTF`), tables and structures (`TABL`), domains (`DOMA`)
and data elements (`DTEL`). Function groups, search helps (`SHLP`), maintenance
views and object catalogue entries (`TOBJ`) have no such path — there the entry
in the object catalogue (SE03) is the way, and the tool refuses them before any
request.

## Sources from a file

A long source through a tool argument is easy to get wrong: one character too
many and it is a different source. `abap_write` and `abap_syntax_check` therefore
take `sourceFile` **instead of** `source` — exactly one of the two, and the answer
says so when both or neither are passed (before any request).

Read is only from the work folder the user entered for the system
(**Tools → ABAP → Systeme → Arbeitsordner für Quelltextdateien**, field
`source_folder`, kind “folder”, optional):

- **No folder entered** → the tool says so and reads nothing. There is no
  fallback to the current directory or to `$HOME`.
- **Paths stay inside.** `..` and `.` in any segment are refused; a relative path
  starts in the folder, an absolute path is allowed only if it lies inside.
- **Symlinks are resolved** (`canonicalize`) and the resolved file has to lie
  under the resolved folder — a symlink pointing outside leads nowhere, and that
  includes a symlinked folder.
- **At most 2 MB** (the same limit as `source`), **UTF-8 only**; a byte-order mark
  at the start is dropped.
- **Line endings** are normalised to exactly one `\r\n` per line, exactly as with
  `source`, and the protection against a source that is too short
  (`allow_shrink`) applies unchanged — a shortened `abap_read` answer must not
  overwrite code, no matter how it arrived.

The reading happens **before** the first request, so a refused file costs no
connection and leaves no lock behind.

## Function modules

A function module is created with `abap_create_object`, `objectType: "FUGR/FF"`
plus `functionGroup` — that is the one field a function module has and the other
object types do not, so it belongs to the tool that already creates objects
instead of a tool of its own.

1. The **group has to exist**: the tool reads
   `/sap/bc/adt/functions/groups/<fugr>` first. A group that is not there is
   reported as such (`… gibt es in <system> nicht … erst die Gruppe anlegen`)
   and nothing is created.
2. `POST /sap/bc/adt/functions/groups/<fugr>/fmodules?corrNr=<tr>` with
   `adtcore:type="FUGR/FF"` and a `adtcore:containerRef` naming the group
   (`FUGR/F`, `…/functions/groups/<fugr>`). There is **no `packageRef`**: the
   module lives in the package of its group, so `parentName` is optional and
   `language` has no effect (the body carries no language).
3. The source goes in with `abap_write` on
   `/sap/bc/adt/functions/groups/<fugr>/fmodules/<fm>`, then `abap_activate`.

Two things in the function module header are SAP's own and are passed through
unchanged: `CHANGING` has to stand **before** `TABLES`, and `STRUCTURE` is
refused where `LIKE` works. The tools name both rules where the source is written
— in the description of `abap_create_object` and `abap_write` — because a
refused activation with “CHANGING must be before TABLES” is otherwise a puzzle:
the tool does not rewrite the header, it reports SAP's message unchanged.

## Deleting

`abap_delete` deletes an object for good. The order matters:

1. `POST <objectUrl>?_action=LOCK&accessMode=MODIFY` in the stateful session.
2. Read the source once more and keep it as `backup` (default on; `backup: false`
   skips the read). For a class that is the main source — definitions and test
   classes are **not** part of it.
3. `DELETE <objectUrl>?lockHandle=<h>&corrNr=<tr>`. Without `transport` the
   request from the lock (`CORRNR`) is used, and a task number is walked up
   `E070-STRKORR` to its request.
4. Read `TADIR` with a full `SELECT` — the same way `abap_query` goes:
   `SELECT object, obj_name, delflag FROM tadir WHERE pgmid = 'R3TR' AND
   object = '<T>' AND obj_name = '<n>'` over `/sap/bc/adt/datapreview/freestyle`.
   Only `DELFLAG = 'X'` or no entry at all counts as deleted — a `200` alone
   does not. A found entry without `DELFLAG` is reported as a failure, naming
   what TADIR still holds. **If the check itself cannot run** (service gone,
   missing authorisation, release), the delete stays a success with the note
   `Prüfung über TADIR nicht möglich: …`: SAP already answered the `DELETE` with
   2xx, and a success must never come back as an error.
5. The lock is gone with the object (SAP drops it); if the `DELETE` fails, the
   lock the tool took itself is released anyway, like `finally`.

Three things ADT cannot do, so the tool does not pretend to:

- **A class's `testclasses` include** cannot be deleted; write an empty source
  instead (`abap_write` with `include: "testclasses"`).
- **A single T100 message** cannot be deleted through the message class; ADT
  refuses `DELETE …/messages/<nr>` with “invalid lock handle”. That stays in SE91.
- **An ENHO BAdI implementation** cannot be deleted or changed; a POST even
  leaves an empty TADIR entry behind. `abap_delete` refuses ENHO before any
  request — delete it in SE19.

## Class includes

A class has more than one source: the main source plus the includes
`testclasses` (local test classes, `ltc_*`), `definitions` (local types),
`implementations` (local classes) and `macros`. `abap_read` and `abap_write` take
`include`; without it they work on the main source. An include address in
`objectUrl` (`…/includes/testclasses`) is understood as well and is reduced to the
object, so the lock goes to the class and not to the include.

- **Reading** is a `GET` on `<class-url>/includes/<name>` with
  `Accept: text/plain`. With `*/*` ADT answers “Accepted content types:
  text/plain”, and a class without that include used to produce the misleading
  “… does not have any inactive version”. Now the answer says
  `ZCL_DEMO hat kein Include macros` and names the ones that exist.
- **Writing** goes to `<class-url>/includes/<name>` — **without**
  `/source/main`. With the suffix SAP answers `404 No suitable resource found`
  for `testclasses`, `definitions`, `implementations` and `macros`; only the main
  source keeps its address from the object structure. Sanity check from the
  acceptance run: `PUT …/includes/testclasses/source/main` → 404,
  `PUT …/includes/testclasses?lockHandle=…` → 200. The lock is on the **class**
  in both cases.
- **Creating an include** happens only when reading it answers `404` (a class
  that was just created and never activated). The `POST <class-url>/includes`
  with `class:includeType` runs first, then the write. Any other error while
  reading — wrong media type, server error — is no proof of a missing include
  and creates nothing; a second POST on an existing include is refused by SAP
  (“could not be successfully created”).
- **One lock, several includes.** With `lockHandle` from `abap_lock`, main source
  and test classes can be written one after the other under the same lock — the
  session with its cookies and the lock stay open while the agent holds the
  handle, and one `abap_activate` at the end activates the class.
- **`corrNr` is the request, not its task.** A task number makes SAP answer
  “already locked in request”, so the tool walks up `E070-STRKORR` to the request
  and names it in the answer. If no `transport` is passed, the request from the
  lock (`CORRNR`) is used.
- **Deleting is not possible.** ADT refuses `DELETE` on an include; an empty
  `source` empties it instead, and the answer says so.

## Function group includes

An include of a function group (`L<fugr>TOP`, `L<fugr>F01` — the SE54 event
includes, for example) is read like any other include:
`GET /sap/bc/adt/programs/includes/<inc>`. **Writing is different**: that
address answers “syntax cannot be used for an object name”. Lock, unlock and
`PUT` go over the group instead:

```
POST /sap/bc/adt/functions/groups/<fugr>/includes/<inc>?_action=LOCK
PUT  /sap/bc/adt/functions/groups/<fugr>/includes/<inc>/source/main
POST /sap/bc/adt/functions/groups/<fugr>/includes/<inc>?_action=UNLOCK
```

`abap_lock`, `abap_unlock` and `abap_write` therefore redirect on their own;
the agent passes the include as it knows it (`name` or `objectUrl`), and the
answer names the address that was really used. Which group it is comes from the
object structure: an include carries a container (`adtcore:containerRef`), and
for a function group include that is the main program `SAPL<fugr>` — the rest
after `SAPL` is the group; a container that names a group directly (`FUGR/F`) is
used as it is. Only when the object structure names **no** container at all does
the name decide (`L` + group + three characters: `TOP`, `U01`, `F01`, …). An
include that sits in an ordinary program stays an ordinary include, whatever its
name looks like.

The namespace rule follows the group: `LZDEMO_FGF01` is checked as `ZDEMO_FG`.

**Activating a function group activates all its inactive parts in one go.** SAP
lists them under `GET /sap/bc/adt/activation/inactiveobjects` (media type
`application/vnd.sap.adt.inactivectsobjects.v1+xml`) with address, type, name,
parent URI and user. Every part that belongs to the group (its `uri` or
`parentUri` is the group URL) and was changed by this user goes 1:1 into **one**
activation request, together with the group itself; parts of other users are
only named, never activated. Afterwards the list is read again: if anything of
ours stays inactive, the tool answers with an error naming the parts (and SAP's
messages, e.g. a syntax error with line number) instead of claiming success. If
the release does not offer that service (`404`/`406`), the tool falls back to
`DWINACTIV` and `TFDIR` via the free data preview. Activating a single include by
its own name still works and activates just that include.

`SAPL<fg>` (and `/NS/SAPL<fg>`) is resolved directly to the function group; a
search hit whose URI already ends in `/source/main` is cut back to the object
address before it is read as XML (that address only answers `text/plain`).

## Source length and line endings

`abap_read` cuts at `max_chars` (default 20000) — but the hint stands at the
**start** of the answer, with the full length, the line count and how much is
missing. A shortened source is not a source.

`abap_write` therefore reads the stored source first and refuses a new one that
holds less than half of it (whitespace not counted): rebuilding from a truncated
answer would silently lose code. `allow_shrink: true` says the shrink is wanted.
An empty target (a `testclasses` include that does not exist yet) has nothing to
lose and passes.

Line endings are normalised to exactly one `\r\n` per break (`\r\n` → `\n` →
`\r\n`) before every `PUT`; already correct sources stay unchanged, and `\r\n`
never becomes `\r\r\n`.

## Tables as source

`abap_write` writes a DDIC table source like any other source, but the lock sits
on `/sap/bc/adt/ddic/tables/<n>` — not on `/source/main` — and the source goes to
`/sap/bc/adt/ddic/tables/<n>/source/main`; activated is the object URL. Two limits
are SAP's own and are passed through unchanged: a table with data may demand a
conversion (SE14) when activated, which ADT cannot do, and a maintenance view on
the table blocks removing or renaming fields (“VIEW … inconsistent”).

## Structures as source

A structure (`TABL/DS`) is a source object like a table, just with
`define structure` instead of `define table`:

| Step | Address |
| --- | --- |
| create | `POST /sap/bc/adt/ddic/structures` (`blue:blueSource`, `adtcore:type="TABL/DS"`) |
| lock | `POST /sap/bc/adt/ddic/structures/<n>?_action=LOCK` |
| write | `PUT /sap/bc/adt/ddic/structures/<n>/source/main` |
| activate | `abap_activate` on the object address |

`abap_write` reaches the right lock and the right source by itself: it takes
the lock on the **object** address, never on `/source/main` — the same rule as
for a table. The limits are SAP's: a structure with data behind it and a
maintenance view on it behave like they do for a table (SE14, „VIEW …
inconsistent“), and the messages come through unchanged.

A table type (`TTYP/DA`) is created the same way, but SAP ignores its content on
creation (the row type becomes CHAR1). Row type, access type and key are set
afterwards with `abap_ddic_get`/`abap_ddic_put` (see *DDIC as XML*).

## DDIC as XML

A domain, a data element and a table type are not source objects: `abap_write` gets a `404` on
their address. ADT speaks them as **XML**, and that is what
`abap_ddic_get`/`abap_ddic_put` use:

| Kind | Address | Media type (read and write) |
| --- | --- | --- |
| `DOMA/DD` | `/sap/bc/adt/ddic/domains/<n>` | `application/vnd.sap.adt.domains.v2+xml` |
| `DTEL/DE` | `/sap/bc/adt/ddic/dataelements/<n>` | `application/vnd.sap.adt.dataelements.v2+xml` |
| `TTYP/DA` | `/sap/bc/adt/ddic/tabletypes/<n>` | `application/vnd.sap.adt.tabletype.v1+xml` |

The way in is always a real object: `abap_ddic_get` returns its XML, the XML is
changed, `abap_ddic_put` writes it. The order is lock on the **object** URL →
`PUT <url>?lockHandle=…&corrNr=…` with the media type above → unlock (also when
the write fails) → activate with the object URL. The answer holds the activation
messages; the write itself is not undone by them.

Two limits are checked **before** the request, because SAP silently cuts what
does not fit and nobody would see it:

- a fixed value (`low`/`high`) at most **10** characters,
- the field labels **10** (short), **20** (medium), **40** (long) and **55**
  characters (heading).

The media type of table types comes from the discovery document of an S/4HANA 816
(`/sap/bc/adt/discovery`).

## Message classes

`abap_messageclass_read`, `abap_messageclass_create` and `abap_messages_set` work on
`/sap/bc/adt/messageclass/<n>` with
`application/vnd.sap.adt.mc.messageclass+xml`; every message is an element
`<mc:messages mc:msgno="001" mc:msgtext="…" mc:selfexplainatory="true"
mc:documented="false" adtcore:name=""/>` — SAP spells the attribute
`selfexplainatory`, and so does the XML the tool writes.

Two rules come from the order SAP expects:

- **Every creating call opens and closes its own session.** Creating an object, a
  package or a message class sets an *editing lock* in SAP that is bound to the
  **stateful session** it was created in — not to a lock handle. While that session
  is open, every other session gets “User … is currently editing …”; that is what
  broke `abap_messageclass_create` → `abap_messages_set` in the acceptance run.
  `abap_messageclass_create`, `abap_create_object` and `abap_package_create`
  therefore run in a session of their own (with a key of its own next to the write
  session) and **end it on the server** before answering: one request on
  `/sap/bc/adt/compatibility/graph` with `X-sap-adt-sessiontype: stateless` and the
  cookies of that session, which is how `AdtHTTP.dropSession` of the reference
  implementation (`abap-adt-api`) closes a session. `/sap/public/bc/icf/logoff`
  would do the same job but lies outside `/sap/bc/adt/`; for it the address check in
  `adt/client.rs` — the guard that keeps every call on the configured system — would
  have to be loosened, so it is not used. If ending the session fails, the creation
  still counts as done: the reason goes to the log, and the session stays in the
  table so that its locks are released when the process ends.
- **`abap_messages_set` runs in its own session too**, and ends it as well (with a
  `lockHandle` from `abap_lock` it works in the write session instead — that is where
  the lock lives — and leaves the lock in place until `abap_unlock`).
- **`PUT` never deletes.** It changes the messages it is given and adds the missing
  ones; a message left out stays in the system. Deleting a single message
  (`DELETE …/messages/<nr>`) is rejected by ADT (“invalid lock handle”), so the tool
  offers no deleting at all — that is done in SE91, and the answer says so.

Checked before any request: the number is three digits with leading zeros (`1` and
`01` become `001`), and the text has at most **73** characters. Texts are
XML-escaped (`&1` becomes `&amp;1`), otherwise SAP answers “System expected end of
element”.

## Runtime errors and HTML pages

SAP answers a short dump during a call with HTTP 5xx and an HTML page. That page
tells an agent nothing, so it is not passed on: the answer says it was a runtime
error and points at `abap_dumps` (ST22), where the id and the details are.

## Short dumps

`abap_dumps` reads the Atom feed `/sap/bc/adt/runtime/dumps`, not the dumps
themselves: each entry carries the whole dump as escaped HTML (750 KB for 50
dumps), which no agent can use. The tool therefore shows header data only, plus
the first 300 characters of the text with the HTML stripped.

- **Filters** are sent as SAP's own `$query` syntax, built by the tool:
  `and ( equals ( user , DEVELOPER ) , equals ( runtimeError , PERFORM_NOT_FOUND ) )`.
  Fields are `user`, `runtimeError`, `exception`, `package`, `component`,
  `responsible`, `objectName`. A value may contain letters, digits and `_ - / . $ *`;
  anything that would rewrite the query (brackets, commas, quotes, spaces) is
  refused before a request. Values are upper-cased — SAP keys are upper case. A bare value — what the old free `query` parameter sent — makes
  ADT answer “Data is invalid and could not be converted”, so `query` is gone and
  now explains itself instead of silently doing nothing.
- **`limit`** goes out as `$top` (default 20, at most 100; one page of the feed
  holds 50, never more than 100). `$skip` is ignored by SAP, so paging uses
  `from`: the answer names the value (`Weiterblättern: from=…`), and the agent
  passes it as `from`.
- **`abap_dump`** reads one dump by id. `header` is the XML with the header data
  (real systems put it into the attributes of `dump:dump`), `summary` the
  overview as text, `formatted` the full text with the `|…|` box removed; all three
  are cut with `maxChars`.

## Where used

The where-used answer also lists the object's own components (methods, sections,
includes) — it points at them because they belong to the object. Those are no
answer to “who uses this”, so they are left out by default and counted:
`n eigene(r) Bestandteil(e) … ausgelassen – mit include_self: true erscheinen sie.`

Older systems leave the type of a reference empty. Then it is taken from the path
(`/oo/classes/…` → `CLAS/OC`) or from the marker (`#start=1,2;type=CLAS/OC`),
never shown as `?`.

## Transports

The transport tree has several levels: `tm:root` → `tm:workbench` /
`tm:customizing` → `tm:target` → (`tm:project`) → `tm:modifiable` /
`tm:released` → `tm:request` → `tm:task`. Some systems put the requests directly
under the target, others add a `tm:project` level; both are read. `status` picks
the group (`modifiable` by default, `released`, `all`).

If the list is empty although the Transport Organizer shows requests, `abap_table`
or `abap_query` on `E070` (request header) and `E07T` (text) is the way — the
answer says so.

## Package contents

`/repository/nodestructure` answers with three lists: the nodes (`TREE_CONTENT`),
the categories (`CATEGORIES`) and the object types (`OBJECT_TYPES`). The object
types are sorted differently from the nodes, so descriptions are matched **by key**
(`OBJECT_TYPE`), never by position; a node without its own short text gets the
label of its own object type. Empty placeholder nodes (group headers, empty
branches) are dropped. A real system also returns stale descriptions now and then
— that is a server-side data quality issue, not a parsing error.

## Dates

Every date in an answer is ISO (`2026-11-06`, with time `2026-11-06 14:03`).
ADT sends `2026-11-06T14:03:41Z` or `20261106140300`; both are converted.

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
   must be a local package (`$…`) or a customer package as well. Everything
   else is rejected without a request.
3. **`source` up to 2 MB**, otherwise an error without a request.

## Execute switch

**Ausführen erlauben** (`ausfuehren` → `ABAP_EXECUTE`, English `execute`),
**per system**, default off. It does **not** hang on `schreiben`: `abap_classrun`
runs foreign code, and a system where nobody may write source is exactly the
system where that matters. While it is off, `abap_classrun` answers “Ausführen
ist für <system> aus – … ‚Ausführen erlauben‘ einschalten” and **no request goes
to SAP**. `abap_status` and `abap_profile` show both switches per system
(`Schreiben an|aus · Ausführen an|aus`).

## Original language

`abap_create_object` sets `adtcore:language` and `adtcore:masterLanguage` from
`language` (default `EN`); anything that is not a two-letter key is refused
without a request. SAP keeps the old original language when a deleted object is
created again inside the same open request — that is not the tool.

`abap_set_text_elements` writes **only the original language**. ADT cannot write
translations; a translation needs a helper class run (`INSERT TEXTPOOL`) of its
own.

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

Locks live in a **stateful session per system** inside the process
(`X-sap-adt-sessiontype: stateful` plus `SAP_SESSIONID_*`): a lock handle is only
valid in the session that obtained it.

- `abap_write` without `lockHandle` locks, writes and unlocks (always, even when
  the write fails).
- With a `lockHandle` that did not come from this session it answers
  “Lock-Handle unbekannt – erst abap_lock aufrufen” without asking SAP.
- If the session times out, the session and its lock table are dropped and the
  answer says “Sitzung abgelaufen, Locks verloren – erneut abap_lock”. A write is
  **never** retried silently.
- **No session stays open without a reason.** SAP attaches locks without a lock
  handle to the stateful session (`TRDIR` after deleting a function group,
  `E_ABAP_GENPH` after activating), and they only disappear with the session.
  Every modifying tool call therefore runs in the write session and then ends it
  on the server (`X-sap-adt-sessiontype: stateless`), even after an error and
  even when the session was reported as expired — so no locks are left behind for
  SM12. The session stays open only while the agent holds at least one handle
  from `abap_lock`; the last `abap_unlock` ends it. A session that has to be
  discarded as expired is closed first.
- **One modifying call per system at a time.** A mutex per system makes them run
  one after the other instead of sharing the session.
- **“currently editing” / “Editing canceled”.** SAP's message is passed on with a
  hint to SM12. If our own session was the holder, it is ended and the call is
  retried once.
- When the process ends (stdin closed or SIGTERM) all remaining sessions and
  locks are released, at most 5 s; errors only to the log. A hard kill under
  Windows releases nothing — the session ends at SAP's timeout or in SM12.

## Connection test

The library entry carries `connectionTest: ["testen"]`, so quiver shows a
**“Verbindung testen”** button for every access in this program. Every system in the list is logged on for real; the first line names the system with its client, the SAP user and the duration. A rejected password is final and never retried (`401`).

```
$ quiver-abap testen
OK · A4H Mandant 100 · DEVELOPER · 158 ms
```

The first line is the summary the window shows. A failure ends with exit 1 and puts
cause and remedy in the first line on stderr (certificate → the `ca_certificate`
field, `401` → user, password or token, DNS or timeout → address and VPN). No
password, token or header appears in any line. Background:
[connection test](../verbindung.md).

Decision records: [ADR 0005](../adr/0005-adt-client-in-rust.md),
[ADR 0006](../adr/0006-abap-schreiben.md),
[ADR 0019](../adr/0019-abap-ausfuehren-und-loeschen.md).
