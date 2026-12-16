// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Der MCP-Server: 40 Werkzeuge über stdio (Aufgaben 07 und 08, Pakete A1–C).
//!
//! Sechsundzwanzig lesende Werkzeuge (Teil 1, Paket C) und dreizehn schreibende (Teil 2, Pakete A2–B) –
//! dazu aus dem Kern `abap_profile`. Die Systeme kommen aus `QUIVER_ACCESS`
//! (mehrere je Werkzeug). Fehlt die Liste, antwortet jedes Werkzeug mit dem
//! Hinweis auf das quiver-Fenster – **kein** MCP-Fehler. Jedes Werkzeug nimmt
//! `system`; bei genau einem System darf der Name fehlen.
//!
//! Die lesenden Werkzeuge tragen `read_only_hint` und arbeiten zustandslos
//! (auch Syntax-Check, Unit-Tests und ATC – die rechnen nur). Die schreibenden
//! tragen `destructive_hint` (`abap_lock`/`abap_unlock` nur „nicht lesend“) und
//! laufen über **eine** stateful Sitzung je System ([`crate::adt::sitzung`]),
//! weil ein Lock-Handle nur dort gilt.
//!
//! Drei Regeln stehen **vor** jeder Anfrage an SAP
//! ([`crate::schreiben`]): der Schalter `schreiben` je System (Standard aus),
//! der Kundennamensraum (`Z*`, `Y*`, `/…/`) und `source` bis 2 MB. `abap_classrun`
//! hängt am **eigenen** Schalter `execute` (ebenfalls Standard aus): der Lauf
//! führt fremden Code mit den Rechten des Benutzers aus.

use std::any::Any;
use std::collections::BTreeMap;
// Nur der SIGTERM-Wächter (unix) braucht ein Merk-Flag.
#[cfg(unix)]
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use quiver_tools_kern::mcp::profile_tool;
use quiver_tools_kern::{antwort, hinweis_zugang, OhneProfil, Zugang};
use rmcp::handler::server::tool::schema_for_type;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, JsonObject, ListToolsResult,
    PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool, ToolAnnotations,
};
use rmcp::schemars::JsonSchema;
use rmcp::service::RequestContext;
use rmcp::{ErrorData as McpError, RoleServer, ServerHandler};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::Value;

use crate::adt::client::{Anfrage, Client, Methode};
use crate::adt::daten::{self, Objekt};
use crate::adt::sitzung::{Sitzung, Sitzungen};
// Die Frist gilt nur dort, wo der Wächter sie setzt (unix).
#[cfg(unix)]
use crate::adt::sitzung::FREIGABE_FRIST;
use crate::adt::xml::attribut_wert as xml_attribut;
use crate::adt::AdtFehler;
use crate::ddic;
use crate::format;
use crate::fugr;
use crate::meldungen;
use crate::paket;
use crate::quellordner::Quellordner;
use crate::refactoring;
use crate::schreiben::{self, Kategorie};
use crate::systeme::{AuswahlFehler, SammelFehler, Sammlung, System};
use crate::teile;
use crate::werkzeug::{MEHRFACH_EINZAHL, MEHRFACH_TITEL, TITEL};

/// Die Endpunkte, abgelesen bei `abap-adt-api` (`build/api/*.js`).
const SUCHE: &str = "/sap/bc/adt/repository/informationsystem/search";
const VERWENDUNGEN: &str = "/sap/bc/adt/repository/informationsystem/usageReferences";
const OBJEKTARTEN: &str = "/sap/bc/adt/repository/informationsystem/objecttypes";
const KNOTEN: &str = "/sap/bc/adt/repository/nodestructure";
const DATENVORSCHAU_DDIC: &str = "/sap/bc/adt/datapreview/ddic";
const DATENVORSCHAU_SQL: &str = "/sap/bc/adt/datapreview/freestyle";
const SYNTAX: &str = "/sap/bc/adt/checkruns";
const UNIT: &str = "/sap/bc/adt/abapunit/testruns";
const ATC_LAUF: &str = "/sap/bc/adt/atc/runs";
const ATC_LISTE: &str = "/sap/bc/adt/atc/worklists";
const DUMPS: &str = "/sap/bc/adt/runtime/dumps";
/// Ein einzelner Dump; die Kennung steht in `abap_dumps`.
const DUMP: &str = "/sap/bc/adt/runtime/dump";
const TRACES: &str = "/sap/bc/adt/runtime/traces/abaptraces";
const TRANSPORTE: &str = "/sap/bc/adt/cts/transportrequests";
const DISCOVERY: &str = "/sap/bc/adt/core/discovery";
/// Aktivieren (`POST`, `api/activate.js`).
const AKTIVIERUNG: &str = "/sap/bc/adt/activation";
/// Die inaktiven Teile des angemeldeten Benutzers.
const INAKTIVE_OBJEKTE: &str = "/sap/bc/adt/activation/inactiveobjects";
/// Der Medientyp, den SAP für die Inaktiv-Liste nennt.
const INAKTIVE_ANNAHME: &str = "application/vnd.sap.adt.inactivectsobjects.v1+xml";
/// Eigene ABAP-Klasse mit `IF_OO_ADT_CLASSRUN` ausführen (Punkt 1 der Vorgabe).
const KLASSENLAUF: &str = "/sap/bc/adt/oo/classrun";
/// BAdI-Implementierungen (`ENHO/XHB`, Paket C, Punkt 14).
const ERWEITERUNGEN: &str = "/sap/bc/adt/enhancements/enhoxhb";
/// Der Medientyp, den ADT für eine BAdI-Implementierung nennt.
const ERWEITERUNG_MEDIENTYP: &str = "application/vnd.sap.adt.enh.enhoxhb.v4+xml";
/// Die technischen Einstellungen einer Tabelle (Paket C, Punkt 16).
const TABELLENEINSTELLUNGEN: &str = "/sap/bc/adt/ddic/db/settings";
/// Der Pfad, unter dem jeder ADT-Aufruf liegt (Paket C, Punkt 18).
const ADT_PFAD: &str = "/sap/bc/adt/";
/// Das Discovery-Dokument des Systems – es nennt die vorhandenen Dienste.
const ADT_DISCOVERY: &str = "/sap/bc/adt/discovery";

/// So viele Zeichen kommen höchstens aus `abap_read`.
const MAX_ZEICHEN_STANDARD: u32 = 20_000;
/// So viele Zeilen kommen höchstens aus `abap_table`/`abap_query`.
const MAX_ZEILEN_STANDARD: u32 = 100;
/// So viele Dumps listet `abap_dumps` ohne Angabe.
const MAX_DUMPS_STANDARD: u32 = 20;
/// Mehr gibt eine Seite des Dump-Feeds nicht her.
const MAX_DUMPS_OBEN: u32 = 100;
/// Mehr Zeilen gibt es nicht.
const MAX_ZEILEN_OBEN: u32 = 1_000;
/// So viele Treffer holt die Suche beim Auflösen eines Namens.
const AUFLOESEN_TREFFER: u32 = 20;

/// Die Werkzeuge, die in einer stateful Sitzung arbeiten.
///
/// Sie laufen je System nacheinander, und danach wird die Sitzung in SAP
/// beendet ([`AbapServer::aufrufen`]). `abap_classrun` fehlt hier mit Absicht:
/// der Lauf ist zustandslos und darf andere Aufrufe nicht aufhalten.
const IN_SITZUNG: [&str; 12] = [
    "abap_lock",
    "abap_unlock",
    "abap_write",
    "abap_activate",
    "abap_create_object",
    "abap_set_text_elements",
    "abap_ddic_put",
    "abap_messageclass_create",
    "abap_messages_set",
    "abap_package_create",
    "abap_change_package",
    "abap_delete",
];

/// Räumt nach einem verändernden Aufruf auf – auch, wenn er abgebrochen wird.
///
/// Das Tor des Systems geht mit: der nächste Aufruf beginnt erst, wenn die
/// Sitzung beendet ist.
struct Aufraeumer {
    sitzungen: Arc<Sitzungen>,
    system: String,
    tor: Option<tokio::sync::OwnedMutexGuard<()>>,
}

impl Aufraeumer {
    /// Der gewöhnliche Weg: aufräumen und darauf warten.
    async fn fertig(mut self) {
        self.sitzungen.aufraeumen(&self.system).await;
        self.tor = None;
    }
}

impl Drop for Aufraeumer {
    fn drop(&mut self) {
        // Nach `fertig` ist das Tor schon auf; sonst brach der Aufruf ab.
        let Some(tor) = self.tor.take() else { return };
        let Ok(laufzeit) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let sitzungen = self.sitzungen.clone();
        let system = std::mem::take(&mut self.system);
        laufzeit.spawn(async move {
            sitzungen.aufraeumen(&system).await;
            drop(tor);
        });
    }
}

/// Was ein Werkzeug zurückgibt.
type Ergebnis = Result<CallToolResult, McpError>;

/// Der ABAP-Server: die Systeme, die Werkzeugliste und die Schreibsitzungen.
pub struct AbapServer {
    /// Der Zugang des Kerns; bei `mehrfach` ohne Felder, aber mit Titel.
    zugang: Zugang,
    systeme: Result<Sammlung, SammelFehler>,
    /// Je System eine stateful Sitzung, erst beim ersten Schreibaufruf angelegt.
    sitzungen: Arc<Sitzungen>,
    /// Je System ein Tor: verändernde Aufrufe laufen nacheinander.
    tore: Mutex<BTreeMap<String, Arc<tokio::sync::Mutex<()>>>>,
    /// Hängt der SIGTERM-Wächter schon? Nur unix: Windows kennt kein SIGTERM,
    /// dort räumt allein [`Drop`] auf.
    #[cfg(unix)]
    ende_beobachtet: Arc<AtomicBool>,
}

impl AbapServer {
    /// Der Normalfall: alles aus der Umgebung (`QUIVER_ACCESS`).
    pub fn neu(zugang: Zugang) -> Self {
        AbapServer {
            zugang,
            systeme: Sammlung::aus_umgebung(),
            sitzungen: Arc::new(Sitzungen::default()),
            tore: Mutex::default(),
            #[cfg(unix)]
            ende_beobachtet: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Feste Teile (Tests und Sonderfälle), ohne Prozessumgebung.
    pub fn mit(zugang: Zugang, systeme: Result<Sammlung, SammelFehler>) -> Self {
        AbapServer {
            zugang,
            systeme,
            sitzungen: Arc::new(Sitzungen::default()),
            tore: Mutex::default(),
            #[cfg(unix)]
            ende_beobachtet: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Beim Ende des Prozesses alle offenen Sitzungen schließen, höchstens 5 s.
    fn ende_aufraeumen(&self) {
        let sitzungen = self.sitzungen.offene();
        if sitzungen.is_empty() {
            return;
        }
        crate::adt::sitzung::freigeben_mit_frist(sitzungen);
    }

    /// Die Sitzung dieses Systems (wird beim ersten Mal angelegt).
    fn sitzung(&self, system: &System) -> Result<Arc<Sitzung>, McpError> {
        self.sitzungen
            .hole(system)
            .map_err(|fehler| fehler_zu_mcp(system, fehler))?;
        // Nach dem ersten Schreibaufruf auf SIGTERM hören – dann gehen die
        // Locks auch beim Beenden durch ein Signal frei.
        self.beobachte_ende();
        self.sitzungen
            .vorhandene(&system.name)
            .ok_or_else(|| McpError::internal_error("Die Sitzung ließ sich nicht anlegen.", None))
    }

    /// Auf `SIGTERM` achten: Locks freigeben und gehen (höchstens 5 s).
    ///
    /// Nur auf Unix; auf anderen Plattformen bleibt das normale Ende, für das
    /// [`Drop`] aufräumt.
    #[cfg(unix)]
    fn beobachte_ende(&self) {
        if self.ende_beobachtet.swap(true, Ordering::SeqCst) {
            return;
        }
        let sitzungen = self.sitzungen.clone();
        let Ok(laufzeit) = tokio::runtime::Handle::try_current() else {
            return;
        };
        laufzeit.spawn(async move {
            let Ok(mut signal) =
                tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            else {
                return;
            };
            signal.recv().await;
            let offene = sitzungen.offene();
            let _ = tokio::time::timeout(FREIGABE_FRIST, async {
                for sitzung in &offene {
                    sitzung.schliessen().await;
                }
            })
            .await;
            // 128 + SIGTERM, wie eine Shell es erwartet.
            std::process::exit(143);
        });
    }

    /// Auf Windows gibt es kein Gegenstück: SIGTERM ist ein Unix-Signal, und
    /// ein hart beendeter Prozess (`TerminateProcess`) bekommt keine
    /// Gelegenheit zum Aufräumen. Dort gibt allein [`Drop`] die Locks frei,
    /// also nur beim normalen Ende über stdin. Die Folge (eine Sperre bleibt
    /// im SAP stehen und ist mit SM12 zu löschen) steht in `docs/offen.md`.
    #[cfg(not(unix))]
    fn beobachte_ende(&self) {}

    /// Alle Werkzeuge, wie `tools/list` sie meldet.
    pub fn werkzeuge(&self) -> Vec<Tool> {
        let mut alle = self.lesende_werkzeuge();
        alle.extend(self.schreibende_werkzeuge());
        // `abap_profile` kommt aus dem Kern: bei jedem Tool dasselbe lesende
        // Werkzeug.
        alle.push(profile_tool(&self.zugang));
        alle
    }

    /// Die zweiundzwanzig lesenden Werkzeuge (Teil 1, Pakete A1/A3).
    fn lesende_werkzeuge(&self) -> Vec<Tool> {
        vec![
            lesend::<StatusParam>(
                "abap_status",
                "Systems",
                "Lists the SAP systems configured in the quiver window: name, user@host, client, \
                 language and whether the server certificate is verified. A system that cannot be \
                 used (e.g. `http://` without the “Unverschlüsselt erlauben” field) stays in the \
                 list with the reason and the fix; the other systems stay usable. Opens no \
                 connection and shows no password.",
            ),
            lesend::<VerbindungParam>(
                "abap_test_connection",
                "Check connection",
                "Signs in to the SAP system and returns how many ADT areas it reports. Without \
                 `system` it checks every configured system. A rejected password is not retried \
                 (SAP locks the user).",
            ),
            lesend::<SuchParam>(
                "abap_search",
                "Search objects",
                "Searches ABAP objects by name (wildcards such as `ZCL_*` work on most systems). \
                 Returns name, type, package, description and the object URL for abap_read and \
                 abap_object_structure.",
            ),
            lesend::<ObjektParam>(
                "abap_object_structure",
                "Object structure",
                "Shows the characteristics (type, description, owner, language) and the includes of \
                 an object, including the address of the main source. Either `name` (with an \
                 optional `type`) or `objectUrl`.",
            ),
            lesend::<LesenParam>(
                "abap_read",
                "Read source",
                "Reads the source of an object (class, program, function group, interface …) as \
                 plain text. `include` picks a part of a class: `main` (default), `testclasses`, \
                 `definitions`, `implementations` or `macros`; a class without that include says so \
                 instead of failing. Shortened with `max_chars` (default 20000) – the answer says at \
                 its **start** how many characters and lines it had and how much was cut, so a \
                 shortened source is never mistaken for the whole one.",
            ),
            lesend::<ObjektParam>(
                "abap_where_used",
                "Where used",
                "Shows which objects use an object (where-used list). Either `name` or `objectUrl`. \
                 The object's own methods, sections and includes are left out – they are not a use; \
                 `includeSelf: true` shows them. A reference's type comes from ADT, from its path or \
                 from the `#…;type=` marker, never a bare `?`.",
            ),
            lesend::<NurSystemParam>(
                "abap_object_types",
                "Object types",
                "Lists the object types the search can filter by (e.g. CLAS, PROG, FUGR, INTF) – a \
                 hint for `objectType` of abap_search.",
            ),
            lesend::<KnotenParam>(
                "abap_node_contents",
                "Package contents",
                "Shows the contents of a package or a function group. `parentType` is usually \
                 `DEVC/K` (package), `parentName` the package name; `$TMP` holds the local objects. \
                 Each object comes with its own description (matched by object type, not by \
                 position); empty placeholder nodes are dropped.",
            ),
            lesend::<TabellenParam>(
                "abap_table",
                "View table",
                "Shows the first rows of a DDIC table or view. `filter` is an SQL condition without \
                 WHERE, e.g. `CARRID = 'LH'`. The answer holds at most `max_rows` rows, even when \
                 SAP sends one more. At most 1000 rows.",
            ),
            lesend::<AbfrageParam>(
                "abap_query",
                "SQL query",
                "Runs a free ABAP SQL query, e.g. `SELECT carrid, connid FROM sflight`. SELECT only. \
                 At most 1000 rows. Use sparingly on production systems.",
            ),
            lesend::<SyntaxParam>(
                "abap_syntax_check",
                "Syntax check",
                "Checks a source for syntax errors. Without `source`/`sourceFile` the stored \
                 main source is checked; with `source` or `sourceFile` the one passed in – exactly \
                 one of the two, nothing is saved. `sourceFile` is read from the system's work \
                 folder (`source_folder`), like in abap_write.",
            ),
            lesend::<TestParam>(
                "abap_unit_test",
                "Unit tests",
                "Runs the ABAP unit tests of a class or a program. By default only short, harmless \
                 tests run; dangerous, critical and longer tests are switched on one by one.",
            ),
            lesend::<AtcParam>(
                "abap_atc",
                "ATC check",
                "Starts an ATC check (ABAP Test Cockpit) for an object and returns the findings with \
                 priority, check and line. `variant` is the check variant (default `DEFAULT`).",
            ),
            lesend::<DumpParam>(
                "abap_dumps",
                "Short dumps",
                "Lists the short dumps (ST22) of the system as header data only: id, date and time \
                 (ISO), runtime error, exception, program, user, category, plus the first 300 \
                 characters of the dump text. Filter with `user`, `runtime_error`, `exception`, \
                 `package`, `component`, `responsible` or `object_name`; several filters are \
                 combined with AND. The tool builds SAP's `$query` syntax itself. `limit` is 20 by \
                 default, 100 at most. Pass `from` from the paging hint to read the next page.",
            ),
            lesend::<DumpDetailParam>(
                "abap_dump",
                "One short dump",
                "Shows one short dump: `header` (runtime error, exception, program, user, time), \
                 `summary` (default: the header plus the overview as text) or `formatted` (the full \
                 dump text). `id` comes from abap_dumps. Shortened with `max_chars` (default 20000).",
            ),
            lesend::<BenutzerParam>(
                "abap_traces",
                "Traces",
                "Lists the performance traces of a user (default: the signed-in user) with id, \
                 state and runtime.",
            ),
            lesend::<TraceParam>(
                "abap_trace_hitlist",
                "Evaluate trace",
                "Evaluates a trace: hot spots (hit list) and the aggregated call tree of the \
                 statements. `traceId` comes from abap_traces.",
            ),
            lesend::<BenutzerParam>(
                "abap_transports",
                "Transports",
                "Lists transport requests by target and request number: requests directly under the \
                 target and requests under a `tm:project` level. `user` defaults to the signed-in \
                 user, `*` shows all users; `status` picks `modifiable` (default), `released` or \
                 `all`. If the list stays empty although the Transport Organizer shows requests, \
                 abap_table or abap_query on E070/E07T is the way.",
            ),
            lesend::<TransportParam>(
                "abap_transport_details",
                "View transport",
                "Shows a request with state, owner, tasks and the objects it contains. \
                 `transportNumber` comes from abap_transports.",
            ),
            lesend::<TextelementParam>(
                "abap_text_elements",
                "Text elements",
                "Reads the text elements of an object: `symbols` (text symbols), `selections` \
                 (selection texts) or `headings` (headings). Default `symbols`.",
            ),
            lesend::<DdicParam>(
                "abap_ddic_get",
                "Read DDIC XML",
                "Reads a DDIC object as XML: a domain (`DOMA/DD`), a data element (`DTEL/DE`) or \
                 a table type (`TTYP/DA`). This is the template for abap_ddic_put – a domain's fixed values, type and output \
                 length, a data element's type and its four field labels, a table type's \
                 row type, access type and key. Shortened with `max_chars` (default 20000), the cut \
                 announced at the start.",
            ),
            lesend::<MeldungsklasseParam>(
                "abap_messageclass_read",
                "Read message class",
                "Reads a message class (`MSAG/N`) with description, package and its messages: \
                 number, text and whether the message is self-explanatory. A class that does not \
                 exist says so instead of failing.",
            ),
            lesend::<AdtGetParam>(
                "abap_adt_get",
                "Raw ADT GET",
                "The fallback for everything without a tool of its own: one **GET** on a path \
                 below `/sap/bc/adt/`, with `query` as query parameters and `accept` (default \
                 `*/*`). The path has to be a path – no scheme, no host and no `..`; `?` and `#` \
                 belong in `query`/nowhere. **GET only**: there is no parameter that turns this \
                 into POST, PUT or DELETE, and headers are not free either (no cookies, no \
                 tokens). HTML answers are turned into text, and the answer is shortened with \
                 `max_chars` (default 20000) with the cut announced at the **start**, naming the \
                 total length. Use it to find out what a media type really is (e.g. on a table \
                 type `TTYP/DA`): pass the object path and read SAP's `Content-Type`; the tool \
                 still answers with the body.",
            ),
            lesend::<BspParam>(
                "abap_bsp_read",
                "Read UI5/BSP files",
                "Reads the files of a UI5 app from the ADT file store: without `path` the folder \
                 listing of the app, with `path` one file (`webapp/Component.js`). Slashes inside \
                 the app name (a namespace such as `/abc/zapp`) and between app and file become \
                 `%2f`; slashes inside `path` stay separators. **Read only** – ADT offers the file \
                 store for reading. A listing in an unknown shape comes back as raw text \
                 (shortened with `max_chars`, the cut announced at the start).",
            ),
            lesend::<TabelleneinstellungenParam>(
                "abap_table_settings",
                "Table settings",
                "Reads the technical settings of a DDIC table: data class, size category, \
                 buffering, storage type (Column Store/Row Store) and logging. A tool of its own, not a parameter of abap_ddic_get: the settings are \
                 a different endpoint with a different answer, and abap_ddic_get is the template \
                 for abap_ddic_put (its XML must stay complete). The media type is **not** \
                 verified – the tool asks with `*/*`; an unknown answer shape is passed on as raw \
                 text (shortened with `max_chars`, the cut announced at the start) instead of \
                 failing.",
            ),
            lesend::<ErweiterungParam>(
                "abap_enhancement_read",
                "Read BAdI implementation",
                "Reads a BAdI implementation (`ENHO/XHB`): the BAdI definition, the implementation \
                 name, the implementing class with its address, the filter values and whether it \
                 is active. **Read only**: ADT cannot change an ENHO object – a POST on \
                 /sap/bc/adt/enhancements/enhoxhb leaves an empty TADIR entry behind, so there is \
                 no writing tool. If the shape of the answer is unknown, the raw XML follows \
                 (shortened with `max_chars`, the cut announced at the start).",
            ),
        ]
    }

    /// Die dreizehn schreibenden Werkzeuge (Teil 2, Aufgabe 08, Pakete A2–B).
    fn schreibende_werkzeuge(&self) -> Vec<Tool> {
        vec![
            aendernd::<SperrParam>(
                "abap_lock",
                "Lock object",
                "Locks an object for editing and returns the lock handle. The handle is valid only in \
                 this session and has to go to abap_write or be released with abap_unlock. An \
                 include address (`…/includes/testclasses`) locks the class it belongs to; an \
                 include of a function group (`L<fugr>…`) is locked over its group, \
                 `/sap/bc/adt/functions/groups/<fugr>/includes/<inc>` – `/programs/includes` cannot\
                 be written at all. Only objects in the customer namespace (Z*, Y*, /…/); the \
                 `write` switch has to be on for the system.",
            ),
            aendernd::<EntsperrParam>(
                "abap_unlock",
                "Unlock object",
                "Releases a lock again. `lockHandle` comes from abap_lock and has to come from this \
                 session.",
            ),
            schreibend::<SchreibParam>(
                "abap_write",
                "Write source",
                "Writes (saves) the complete source of an object: a class include (`include` = \
                 `main`, `testclasses`, `definitions`, `implementations`, `macros`), a program, a \
                 table source (`TABL/DT`, `/ddic/tables/<n>/source/main`) and a structure source \
                 (`TABL/DS`, `/ddic/structures/<n>/source/main`) and others. \
                 Without `lockHandle` the class or object is locked, \
                 written and unlocked again; with `lockHandle` the lock stays, so several includes \
                 of one class go under one lock and are activated once. Line endings are normalised \
                 to `\\r\\n`. A source shorter than half of the stored one is refused unless \
                 `allow_shrink` is set (a shortened abap_read answer must not overwrite the \
                 code) – counted in code characters without whitespace or comments, and only \
                 when the stored source has at least 200 of them. \
                 An empty source empties an include – ADT cannot delete one. Tables with data may \
                 need a conversion (SE14) when activated, which ADT cannot do, and a maintenance \
                 view on the table blocks removing or renaming fields with „VIEW … inconsistent“; \
                 both messages come through unchanged. A function group include (`L<fugr>…`, e.g. \
                 `LZDEMO_FGF01`) is written over its group, \
                 `/sap/bc/adt/functions/groups/<fugr>/includes/<inc>/source/main`: `/programs/includes` \
                 answers \"syntax cannot be used for an object name\". Reading stays there. \
                 At most 2 MB, customer namespace only, only \
                 with `write` switched on. Activate afterwards with abap_activate. Instead of \
                 `source` a file may be passed with `sourceFile` – exactly one of the two –, read \
                 from the work folder the user configured for the system (`source_folder`): only \
                 files inside it, symlinks out of it are refused, at most 2 MB, UTF-8 only. Line \
                 endings and the `allow_shrink` check behave exactly as with `source`. A function \
                 module (`FUGR/FF`) keeps SAP's own rules in its header: `CHANGING` has to stand \
                 **before** `TABLES`, and `STRUCTURE` is refused where `LIKE` works.",
            ),
            schreibend::<AktivierParam>(
                "abap_activate",
                "Activate object",
                "Activates an object after writing and returns the messages with type, line and text \
                 (at most 50). `preauditRequested` is on by default. Activating a function group \
                 activates all its inactive parts (includes, function modules, main program) in one \
                 go and reports what stays inactive.",
            ),
            schreibend::<AnlegenParam>(
                "abap_create_object",
                "Create object",
                "Creates a new object: CLAS/OC, INTF/OI, PROG/P, PROG/I, FUGR/F, FUGR/FF, \
                 FUGR/I, TABL/DT, TABL/DS, TTYP/DA, DTEL/DE, DOMA/DD or DDLS/DF. The package is a local one (`$…`, \
                 e.g. `$TMP` or a sub-package like `$TMP_DEMO`) or a customer \
                 has to be in the customer namespace. `language` is the original language (default \
                 `EN`) for `adtcore:language` and `adtcore:masterLanguage`. A function module \
                 (`FUGR/FF`) needs `functionGroup`: the group has to exist (checked first), the \
                 module is created under it and takes its package, so `parentName` is optional and \
                 `language` has no effect. Returns the address of the new object; the module's \
                 source goes to `/sap/bc/adt/functions/groups/<fugr>/fmodules/<fm>` with \
                 abap_write. In the module header `CHANGING` has to stand **before** `TABLES`, \
                 and `STRUCTURE` is refused where `LIKE` works – both are SAP's own rules and the \
                 tool passes the source through unchanged, so it names them here rather than \
                 guessing what was meant. A function group include (`FUGR/I`, name \
                 `L<group>F01`) is created under the group its name gives; `functionGroup` and \
                 `parentName` are optional. For a table type (`TTYP/DA`) SAP ignores the content \
                 on creation (row type CHAR1): set row type, access and key afterwards with \
                 abap_ddic_get and abap_ddic_put.",
            ),
            schreibend::<TextelementeSchreibenParam>(
                "abap_set_text_elements",
                "Write text elements",
                "Writes the text elements of an object: `symbols` (three-character keys, optionally \
                 `maxLength`), `selections` or `headings`. Writes **only the original language** of \
                 the object – ADT cannot write translations; they need a helper class run. Without \
                 `lockHandle` the object is locked, written and unlocked.",
            ),
            schreibend::<KlassenlaufParam>(
                "abap_classrun",
                "Run ABAP class",
                "Runs a class that implements `IF_OO_ADT_CLASSRUN` (its `main` method) and returns \
                 what it wrote with `out->write( )` unchanged (shortened with `max_chars`, default \
                 20000). **The run can change data**: the code executes with the rights of the \
                 signed-in user. Therefore only classes in the customer namespace (Z*, Y*, /…/), \
                 and only when the system's own switch \"Ausführen erlauben\" (`execute`) is on – \
                 it does not depend on `write`. The tool first checks `/sap/bc/adt/oo/classrun` in \
                 `/sap/bc/adt/discovery` and says so when the system does not offer it. A short \
                 dump during the run (HTTP 500 with an HTML page) is reported as a runtime error \
                 with a pointer to abap_dumps.",
            ),
            schreibend::<LoeschParam>(
                "abap_delete",
                "Delete object",
                "Deletes an object for good: locks it, sends `DELETE <objectUrl>?lockHandle=…`, \
                 then reads TADIR (for a package `DEVC/K`: TDEVC) and reports success only when \
                 `DELFLAG = 'X'` or the entry is gone. The source is read once more before and \
                 returned as `backup` (`backup: \
                 false` skips that). Only with `write` switched on and only in the customer \
                 namespace (Z*, Y*, /…/) or a local package (`$…`, except `$TMP`). ADT cannot do three things, so the tool does not try: a \
                 class's `testclasses` include (write an empty source instead), a single T100 \
                 message (SE91), and an ENHO BAdI implementation (refused here). Deleting is \
                 final – there is no undo.",
            ),
            schreibend::<DdicPutParam>(
                "abap_ddic_put",
                "Write DDIC XML",
                "Writes a domain (`DOMA/DD`), a data element (`DTEL/DE`) or a table type \
                 (`TTYP/DA`) as XML, then activates it. \
                 Take the XML from abap_ddic_get and change it: SAP silently cuts what does not \
                 fit. The tool therefore checks the limits **before** any request and refuses \
                 instead of writing: a fixed value (`low`/`high`) at most 10 characters, the field \
                 labels 10 (short), 20 (medium), 40 (long) and 55 characters (heading). Without \
                 `lockHandle` the object is locked, written and unlocked again (also when the write \
                 fails); with `lockHandle` the lock stays. Only with `write` switched on and only \
                 in the customer namespace (Z*, Y*, /…/).",
            ),
            schreibend::<MeldungsklasseAnlegenParam>(
                "abap_messageclass_create",
                "Create message class",
                "Creates a message class (`MSAG/N`) in a local package (`$…`, e.g. `$TMP`) or a \
                 customer package and returns its address. The class is created in a session of its \
                 own, which is ended on the server afterwards – otherwise SAP keeps it “currently \
                 editing” for every other session, and abap_messages_set would fail. `language` is \
                 the original language (default `EN`). Only with `write` switched on and only in the \
                 customer namespace (Z*, Y*, /…/). Messages are set afterwards with \
                 abap_messages_set.",
            ),
            schreibend::<MeldungenSetzenParam>(
                "abap_messages_set",
                "Set messages",
                "Adds or changes messages of a message class: `number` (three digits, padded), \
                 `text` (at most 73 characters, XML-escaped), `selfExplanatory`. A class that does \
                 not exist is an error. Without a \
                 `lockHandle` it runs in a **fresh session** and ends it afterwards: SAP \
                 answers “currently editing” while any other session still holds the class, and \
                 a session that is not ended would keep that state. With a `lockHandle` from \
                 abap_lock it works in the session that holds the lock and leaves the lock in \
                 place. **No deleting**: a `PUT` changes and adds, but a message left out stays; \
                 ADT rejects deleting a single message (“invalid lock handle”), so delete in \
                 SE91. Only with `write` switched on and only in the customer namespace.",
            ),
            schreibend::<PaketParam>(
                "abap_package_create",
                "Create package",
                "Creates a package (`DEVC/K`) with `POST /sap/bc/adt/packages` and returns its \
                 address. Only `$…` and customer packages (Z*, Y*, /…/); `superPackage` has to be \
                 a local package (`$…`) or a customer package, and a package under a local one \
                 becomes local too. \
                 A local package gets software component `LOCAL`, no transport layer and no change \
                 recording; a transportable one needs `recordChanges=\"true\"` (otherwise SAP \
                 answers “Change recording must be activated”), and its `softwareComponent` and \
                 `transportLayer` are taken from the super package (`TDEVC-DLVUNIT`, \
                 `TDEVC-PDEVCLASS`) when not passed. `packageType` is `development` (default) or \
                 `main` (sub-packages only). Only with `write` switched on.",
            ),
            schreibend::<PaketwechselParam>(
                "abap_change_package",
                "Move to another package",
                "Moves an object into another package with ADT's `changepackage` refactoring: \
                 `POST /sap/bc/adt/refactorings` with `step=evaluate`, then `preview`, then \
                 `execute`, all in one stateful session. After that, TADIR decides: only \
                 `DEVCLASS` = the target package counts as moved. Works for CLAS, INTF, TABL \
                 (table and structure), DOMA and DTEL; **not** for function groups, search helps, \
                 maintenance views or TOBJ entries — those need the object catalogue (SE03), and \
                 the tool refuses them before any request. Source and target package have to be \
                 a local package (`$…`) or a customer package; `transport` is the request, the \
                 object is moved into it.",
            ),
        ]
    }

    /// Ein Werkzeug aufrufen. Auch der Weg, den die Tests nehmen.
    ///
    /// Hier, an **einer** Stelle, gilt für alle verändernden Werkzeuge: je
    /// System nacheinander, und danach endet die Sitzung in SAP – auch nach
    /// einem Fehler. Sonst sammelt sie Sperren, die kein Handle haben und die
    /// nur noch SM12 löst.
    pub async fn aufrufen(&self, name: &str, argumente: Option<JsonObject>) -> Ergebnis {
        let system = argumente
            .as_ref()
            .and_then(|argumente| argumente.get("system"))
            .and_then(Value::as_str);
        let system = match self.waehlen(system) {
            Ok(system) if IN_SITZUNG.contains(&name) => system.name,
            // Ein falscher Systemname: das Werkzeug selbst sagt, was fehlt.
            _ => return self.verteilen(name, argumente).await,
        };
        let aufraeumer = Aufraeumer {
            tor: Some(self.tor(&system).lock_owned().await),
            sitzungen: self.sitzungen.clone(),
            system,
        };
        let mut ergebnis = self.verteilen(name, argumente.clone()).await;
        // Hält unsere eigene Sitzung das Objekt noch? Dann beenden und den
        // Aufruf **einmal** wiederholen – fremde Sperren bleiben ein Fehler.
        if let Err(fehler) = &ergebnis {
            if wird_bearbeitet(&fehler.message)
                && self.sitzungen.aufraeumen(&aufraeumer.system).await
            {
                ergebnis = self.verteilen(name, argumente).await;
            }
        }
        aufraeumer.fertig().await;
        ergebnis
    }

    /// Das Tor dieses Systems.
    fn tor(&self, system: &str) -> Arc<tokio::sync::Mutex<()>> {
        self.tore
            .lock()
            .unwrap_or_else(|gift| gift.into_inner())
            .entry(system.to_string())
            .or_default()
            .clone()
    }

    /// Den Aufruf an sein Werkzeug geben.
    async fn verteilen(&self, name: &str, argumente: Option<JsonObject>) -> Ergebnis {
        match name {
            "abap_status" => self.status(argumente),
            "abap_test_connection" => self.test_verbindung(argumente).await,
            "abap_search" => self.suche(argumente).await,
            "abap_object_structure" => self.struktur(argumente).await,
            "abap_read" => self.lesen(argumente).await,
            "abap_where_used" => self.verwendungen(argumente).await,
            "abap_object_types" => self.objektarten(argumente).await,
            "abap_node_contents" => self.knoten(argumente).await,
            "abap_table" => self.tabelle(argumente).await,
            "abap_query" => self.sql(argumente).await,
            "abap_syntax_check" => self.syntaxcheck(argumente).await,
            "abap_unit_test" => self.unittests(argumente).await,
            "abap_atc" => self.atc(argumente).await,
            "abap_dumps" => self.dumps(argumente).await,
            "abap_dump" => self.dump(argumente).await,
            "abap_traces" => self.traces(argumente).await,
            "abap_trace_hitlist" => self.trace_auswerten(argumente).await,
            "abap_transports" => self.transporte(argumente).await,
            "abap_transport_details" => self.transportdetails(argumente).await,
            "abap_text_elements" => self.textelemente(argumente).await,
            "abap_lock" => self.sperren(argumente).await,
            "abap_unlock" => self.entsperren(argumente).await,
            "abap_write" => self.schreiben(argumente).await,
            "abap_activate" => self.aktivieren(argumente).await,
            "abap_create_object" => self.anlegen(argumente).await,
            "abap_set_text_elements" => self.textelemente_schreiben(argumente).await,
            "abap_ddic_get" => self.ddic_lesen(argumente).await,
            "abap_ddic_put" => self.ddic_schreiben(argumente).await,
            "abap_messageclass_read" => self.meldungsklasse_lesen(argumente).await,
            "abap_enhancement_read" => self.erweiterung_lesen(argumente).await,
            "abap_table_settings" => self.tabelleneinstellungen_lesen(argumente).await,
            "abap_bsp_read" => self.bsp_lesen(argumente).await,
            "abap_adt_get" => self.adt_holen(argumente).await,
            "abap_messageclass_create" => self.meldungsklasse_anlegen(argumente).await,
            "abap_messages_set" => self.nachrichten_setzen(argumente).await,
            "abap_package_create" => self.paket_anlegen(argumente).await,
            "abap_change_package" => self.paket_wechseln(argumente).await,
            "abap_classrun" => self.klassenlauf(argumente).await,
            "abap_delete" => self.loeschen(argumente).await,
            "abap_profile" => self.profile(argumente),
            sonst => Err(McpError::invalid_params(
                format!("Unbekanntes Werkzeug „{sonst}“."),
                None,
            )),
        }
    }

    /// `abap_profile`: bei einer Systemliste sind „die Angaben“ die Systeme.
    ///
    /// Ein einzelnes `Profil` gibt es nur ohne `mehrfach`; hier antwortet das
    /// Werkzeug darum mit derselben Liste wie `abap_status` – ohne Passwort.
    fn profile(&self, roh: Option<JsonObject>) -> Ergebnis {
        self.status(roh)
    }

    /// Die Liste der Systeme oder ein Fehler ohne ihren Inhalt.
    fn sammlung(&self) -> Result<&Sammlung, McpError> {
        self.systeme.as_ref().map_err(|fehler| {
            McpError::invalid_params(
                format!("{fehler} – bitte im quiver-Fenster unter Tools → {TITEL} prüfen."),
                None,
            )
        })
    }

    /// Die gewünschte Verbindung; fehlt die Liste, kommt der Hinweis.
    fn waehlen(&self, name: Option<&str>) -> Result<System, OhneProfil> {
        let sammlung = self.sammlung().map_err(OhneProfil::Fehler)?;
        if sammlung.ist_leer() {
            return Err(OhneProfil::Hinweis(antwort(hinweis_zugang(TITEL))));
        }
        sammlung
            .waehlen(name)
            .cloned()
            .map_err(|fehler: AuswahlFehler| {
                OhneProfil::Fehler(McpError::invalid_params(fehler.to_string(), None))
            })
    }

    /// Ein Client für dieses System, oder ein MCP-Fehler ohne Geheimnis.
    fn client(system: &System) -> Result<Client, McpError> {
        Client::neu(system).map_err(|fehler| fehler_zu_mcp(system, fehler))
    }

    // ------------------------------------------------------------- lesend

    fn status(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: StatusParam = argumente(roh)?;
        let sammlung = self.sammlung()?;
        if sammlung.ist_leer() {
            return Ok(antwort(hinweis_zugang(TITEL)));
        }
        let gewaehlt: Vec<&System> = match p.system.as_deref() {
            Some(name) => vec![sammlung
                .waehlen(Some(name))
                .map_err(|fehler| McpError::invalid_params(fehler.to_string(), None))?],
            None => sammlung.alle().iter().collect(),
        };
        let kopien: Vec<System> = gewaehlt.into_iter().cloned().collect();
        Ok(antwort(format::status(&kopien)))
    }

    async fn test_verbindung(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: VerbindungParam = argumente(roh)?;
        let sammlung = self.sammlung()?;
        if sammlung.ist_leer() {
            return Ok(antwort(hinweis_zugang(TITEL)));
        }
        // Ohne Namen: alle Systeme prüfen. Mit Namen: genau das eine.
        let systeme: Vec<System> = match p.system.as_deref() {
            Some(name) => vec![sammlung
                .waehlen(Some(name))
                .map_err(|fehler| McpError::invalid_params(fehler.to_string(), None))?
                .clone()],
            None => sammlung.alle().to_vec(),
        };

        let mut zeilen = Vec::new();
        for system in &systeme {
            let client = Self::client(system)?;
            let antwort = client
                .anfrage(&Anfrage::holen(DISCOVERY))
                .await
                .map_err(|fehler| fehler_zu_mcp(system, fehler))?;
            let bereiche = daten::discovery_titel(&antwort.text).unwrap_or_default();
            zeilen.push(format::verbindung(system, &bereiche));
        }
        Ok(antwort(zeilen.join("\n\n")))
    }

    async fn suche(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: SuchParam = argumente(roh)?;
        let system = match self.waehlen(p.system.as_deref()) {
            Ok(system) => system,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let abfrage = pflicht(&p.query, "query")?;
        let max = p.max.unwrap_or(100).clamp(1, 500);

        let client = Self::client(&system)?;
        let mut anfrage = Anfrage::holen(SUCHE)
            .mit_annahme("application/*")
            .mit_abfrage("operation", "quickSearch")
            .mit_abfrage("query", abfrage)
            .mit_abfrage("maxResults", max.to_string());
        if let Some(art) = p.object_type.as_deref().map(str::trim) {
            if !art.is_empty() {
                // SAP nutzt nur den ersten Teil, z. B. `CLAS` statt `CLAS/OC`.
                let art = art.split('/').next().unwrap_or(art);
                anfrage = anfrage.mit_abfrage("objectType", art);
            }
        }

        let xml = client
            .holen(&anfrage)
            .await
            .map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        let treffer = daten::treffer(&xml).map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        Ok(antwort(format::suche(abfrage, &treffer)))
    }

    async fn struktur(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: ObjektParam = argumente(roh)?;
        let system = match self.waehlen(p.system.as_deref()) {
            Ok(system) => system,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let object = self.aufloesen(&system, &p).await?;
        Ok(antwort(format::objektstruktur(&object)))
    }

    async fn lesen(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: LesenParam = argumente(roh)?;
        let system = match self.waehlen(p.system.as_deref()) {
            Ok(system) => system,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let objekt_param = ObjektParam {
            system: p.system.clone(),
            name: p.name.clone(),
            object_url: p.object_url.clone(),
            typ: p.typ.clone(),
        };
        let mut art = teile::Art::aus_text(p.include.as_deref())
            .map_err(|text| McpError::invalid_params(text, None))?;
        // Nennt die Adresse selbst ein Include (`…/includes/testclasses`), gilt
        // das; gelesen wird dann am Objekt, denn das Include antwortet mit
        // Quelltext und nicht mit einer Objektstruktur.
        let mut objekt_param = objekt_param;
        if let Some(url) = objekt_param
            .object_url
            .as_deref()
            .map(str::trim)
            .filter(|url| !url.is_empty())
        {
            let basis = teile::objekt_url(url);
            if basis != url {
                if p.include.is_none() {
                    art = teile::aus_url(url).unwrap_or(art);
                }
                objekt_param.object_url = Some(basis);
            }
        }
        let object = self.aufloesen(&system, &objekt_param).await?;
        if object.typ.starts_with("DEVC") {
            return Ok(antwort(format!(
                "{} ist ein Paket und hat keinen Quelltext – bitte abap_node_contents mit \
                 parentType DEVC/K und parentName {} verwenden.",
                object.name, object.name
            )));
        }
        self.include_pruefen(&object, art)?;

        // Quelltext grundsätzlich als Klartext: mit `*/*` antwortet ADT auf ein
        // Include mit „Accepted content types: text/plain“ (Vorgabe B2).
        let url = art.lese_url(&object.objekt_url, &object.quelltext_url);
        let mut anfrage = Anfrage::holen(&url).mit_annahme("text/plain");
        if art.ist_haupt() {
            anfrage = anfrage.mit_abfrage("version", "active");
        }
        let client = Self::client(&system)?;
        let quelle = match client.anfrage(&anfrage).await {
            Ok(geantwortet) => geantwortet.text,
            // Ein fehlendes Include ist keine Ausnahme, sondern eine Auskunft:
            // „kein Include“ statt „no inactive version“ (Vorgabe B2).
            Err(fehler) if !art.ist_haupt() && fehlt_das_ziel(&fehler) => {
                return Ok(antwort(format::kein_include(&object.name, art.name())))
            }
            Err(fehler) => return Err(fehler_zu_mcp(&system, fehler)),
        };

        let max_zeichen = p.max_zeichen.unwrap_or(MAX_ZEICHEN_STANDARD).max(1) as usize;
        Ok(antwort(format::quelltext_teil(
            &object.name,
            (!art.ist_haupt()).then(|| art.name()),
            &url,
            &quelle,
            max_zeichen,
        )))
    }

    /// Includes gibt es nur bei Klassen – der Name allein reicht dafür nicht.
    fn include_pruefen(&self, objekt: &Objekt, art: teile::Art) -> Result<(), McpError> {
        if art.ist_haupt() || objekt.typ.to_uppercase().starts_with("CLAS") {
            return Ok(());
        }
        Err(McpError::invalid_params(
            format!(
                "{} ist ein {} und hat keine Klassen-Includes – `include` gilt nur für CLAS \
                 ({}). Ohne `include` wird der Hauptquelltext gelesen bzw. geschrieben.",
                objekt.name,
                if objekt.typ.is_empty() {
                    "Objekt"
                } else {
                    objekt.typ.as_str()
                },
                teile::namen()
            ),
            None,
        ))
    }

    async fn verwendungen(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: VerwendungParam = argumente(roh)?;
        let system = match self.waehlen(p.system.as_deref()) {
            Ok(system) => system,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let object = self.aufloesen(&system, &p.objekt_param()).await?;

        let rumpf = "<?xml version=\"1.0\" encoding=\"ASCII\"?>
  <usagereferences:usageReferenceRequest xmlns:usagereferences=\"http://www.sap.com/adt/ris/usageReferences\">
    <usagereferences:affectedObjects/>
  </usagereferences:usageReferenceRequest>";
        let client = Self::client(&system)?;
        let xml = client
            .holen(
                &Anfrage::senden(Methode::Post, VERWENDUNGEN, rumpf)
                    .mit_annahme("application/*")
                    .mit_kopf("Content-Type", "application/*")
                    .mit_abfrage("uri", object.quelltext_url.clone()),
            )
            .await
            .map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        let alle = daten::verwendungen(&xml).map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        // Eigene Methoden, Sections und Includes sind keine Antwort auf „wer
        // verwendet das Objekt“.
        let (verwendungen, eigene): (Vec<_>, Vec<_>) = if p.include_self.unwrap_or(false) {
            (alle.clone(), Vec::new())
        } else {
            alle.into_iter()
                .partition(|verwendung| !daten::ist_eigen(verwendung, &object.objekt_url))
        };
        Ok(antwort(format::verwendungen(&verwendungen, eigene.len())))
    }

    async fn objektarten(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: NurSystemParam = argumente(roh)?;
        let system = match self.waehlen(p.system.as_deref()) {
            Ok(system) => system,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let client = Self::client(&system)?;
        let xml = client
            .holen(
                &Anfrage::holen(OBJEKTARTEN)
                    .mit_annahme("application/*")
                    .mit_abfrage("maxItemCount", "999")
                    .mit_abfrage("name", "*")
                    .mit_abfrage("data", "usedByProvider"),
            )
            .await
            .map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        let arten = daten::objektarten(&xml).map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        Ok(antwort(format::objektarten(&arten)))
    }

    async fn knoten(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: KnotenParam = argumente(roh)?;
        let system = match self.waehlen(p.system.as_deref()) {
            Ok(system) => system,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let parent_art = pflicht(&p.parent_type, "parentType")?;

        let mut anfrage = Anfrage::senden(Methode::Post, KNOTEN, String::new())
            .mit_annahme("application/*")
            .mit_abfrage("parent_type", parent_art)
            .mit_abfrage("withShortDescriptions", "true");
        if let Some(name) = p.parent_name.as_deref().map(str::trim) {
            if !name.is_empty() {
                anfrage = anfrage.mit_abfrage("parent_name", name);
            }
        }

        let client = Self::client(&system)?;
        let xml = client
            .holen(&anfrage)
            .await
            .map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        let knoten = daten::baumknoten(&xml).map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        Ok(antwort(format::baumknoten(&knoten)))
    }

    async fn tabelle(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: TabellenParam = argumente(roh)?;
        let system = match self.waehlen(p.system.as_deref()) {
            Ok(system) => system,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let tabelle = pflicht(&p.table, "table")?.to_uppercase();
        let zeilen = zeilen(&p.max_zeilen);
        let roh_filter = p
            .filter
            .as_deref()
            .map(str::trim)
            .filter(|filter| !filter.is_empty());
        if let Some(filter) = roh_filter {
            // Kein `;`, kein Kommentarzeichen – der Filter steht hinter einem
            // WHERE, das das Werkzeug selbst baut (Härtung Paket 4).
            crate::sql::filter(filter)
                .map_err(|fehler| McpError::invalid_params(fehler.to_string(), None))?;
        }
        let filter = roh_filter
            .map(|filter| format!("WHERE {filter}"))
            .unwrap_or_default();

        let client = Self::client(&system)?;
        let xml = client
            .holen(
                &Anfrage::senden(Methode::Post, DATENVORSCHAU_DDIC, filter)
                    .mit_annahme("application/*")
                    .mit_kopf("Content-Type", "text/plain")
                    .mit_abfrage("rowNumber", zeilen.to_string())
                    .mit_abfrage("ddicEntityName", tabelle),
            )
            .await
            .map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        let mut abfrage = daten::abfrage(&xml).map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        // SAP liefert manchmal eine Zeile mehr, als `rowNumber` verlangt.
        daten::kappen(&mut abfrage, zeilen as usize);
        Ok(antwort(format::abfrage(&abfrage)))
    }

    async fn sql(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: AbfrageParam = argumente(roh)?;
        let system = match self.waehlen(p.system.as_deref()) {
            Ok(system) => system,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let sql = pflicht(&p.sql, "sql")?;
        // Nur ein einzelnes SELECT, ohne Kette, ohne INTO und ohne FOR UPDATE
        // (Härtung Paket 4). Geprüft wird vor jeder Anfrage an das System.
        crate::sql::nur_select(sql)
            .map_err(|fehler| McpError::invalid_params(fehler.to_string(), None))?;
        let zeilen = zeilen(&p.max_zeilen);

        // Derselbe Weg wie alle internen Prüfabfragen (`freie_abfrage`): ein
        // vollständiges SELECT an die freie Datenvorschau.
        let mut abfrage = self
            .freie_abfrage(&system, sql, zeilen)
            .await
            .map_err(|text| McpError::internal_error(text, None))?;
        daten::kappen(&mut abfrage, zeilen as usize);
        Ok(antwort(format::abfrage(&abfrage)))
    }

    async fn syntaxcheck(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: SyntaxParam = argumente(roh)?;
        let system = match self.waehlen(p.system.as_deref()) {
            Ok(system) => system,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        // Ohne `source`/`sourceFile` wird der gespeicherte Quelltext geprüft;
        // beide zusammen sind ein Widerspruch – geprüft **vor** jeder Anfrage.
        let aus_datei = p
            .source_file
            .as_deref()
            .map(str::trim)
            .filter(|pfad| !pfad.is_empty());
        if p.source.is_some() && aus_datei.is_some() {
            return Err(McpError::invalid_params(
                "Bitte genau eins von `source` und `sourceFile` angeben – beide zusammen sind \
                 widersprüchlich."
                    .to_string(),
                None,
            ));
        }
        let inhalt = match (p.source.as_deref(), aus_datei) {
            (Some(quelle), _) => Some(quelle.to_string()),
            (None, Some(datei)) => Some(quelle_aus(&system, None, Some(datei))?),
            (None, None) => None,
        };

        let objekt_param = ObjektParam {
            system: p.system.clone(),
            name: p.name.clone(),
            object_url: p.object_url.clone(),
            typ: p.typ.clone(),
        };
        let object = self.aufloesen(&system, &objekt_param).await?;
        let client = Self::client(&system)?;

        let quelle = match inhalt {
            Some(quelle) => quelle,
            None => client
                .holen(
                    &Anfrage::holen(&object.quelltext_url)
                        .mit_annahme("text/plain")
                        .mit_abfrage("version", "active"),
                )
                .await
                .map_err(|fehler| fehler_zu_mcp(&system, fehler))?,
        };

        let rumpf = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>
  <chkrun:checkObjectList xmlns:chkrun=\"http://www.sap.com/adt/checkrun\" xmlns:adtcore=\"http://www.sap.com/adt/core\">
  <chkrun:checkObject adtcore:uri=\"{quelle_url}\" chkrun:version=\"active\">
    <chkrun:artifacts>
      <chkrun:artifact chkrun:contentType=\"text/plain; charset=utf-8\" chkrun:uri=\"{quelle_url}\">
        <chkrun:content>{inhalt}</chkrun:content>
      </chkrun:artifact>
    </chkrun:artifacts>
  </chkrun:checkObject>
</chkrun:checkObjectList>",
            quelle_url = xml_attribut(&object.quelltext_url),
            inhalt = BASE64.encode(quelle.as_bytes()),
        );

        let xml = client
            .holen(
                &Anfrage::senden(Methode::Post, SYNTAX, rumpf)
                    .mit_annahme("application/*")
                    .mit_kopf("Content-Type", "application/*")
                    .mit_abfrage("reporters", "abapCheckRun"),
            )
            .await
            .map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        let meldungen =
            daten::syntaxmeldungen(&xml).map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        Ok(antwort(format::syntax(&meldungen)))
    }

    async fn unittests(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: TestParam = argumente(roh)?;
        let system = match self.waehlen(p.system.as_deref()) {
            Ok(system) => system,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let objekt_param = ObjektParam {
            system: p.system.clone(),
            name: p.name.clone(),
            object_url: p.object_url.clone(),
            typ: p.typ.clone(),
        };
        let object = self.aufloesen(&system, &objekt_param).await?;

        let ja = |wert: Option<bool>| {
            if wert.unwrap_or(false) {
                "true"
            } else {
                "false"
            }
        };
        let rumpf = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>
  <aunit:runConfiguration xmlns:aunit=\"http://www.sap.com/adt/aunit\">
  <external>
    <coverage active=\"false\"/>
  </external>
  <options>
    <uriType value=\"semantic\"/>
    <testDeterminationStrategy sameProgram=\"true\" assignedTests=\"false\"/>
    <testRiskLevels harmless=\"true\" dangerous=\"{dangerous}\" critical=\"{critical}\"/>
    <testDurations short=\"true\" medium=\"{medium}\" long=\"{long}\"/>
    <withNavigationUri enabled=\"true\"/>
  </options>
  <adtcore:objectSets xmlns:adtcore=\"http://www.sap.com/adt/core\">
    <objectSet kind=\"inclusive\">
      <adtcore:objectReferences>
        <adtcore:objectReference adtcore:uri=\"{uri}\"/>
      </adtcore:objectReferences>
    </objectSet>
  </adtcore:objectSets>
</aunit:runConfiguration>",
            dangerous = ja(p.dangerous),
            critical = ja(p.critical),
            medium = ja(p.medium),
            long = ja(p.long),
            uri = xml_attribut(&object.objekt_url),
        );

        let client = Self::client(&system)?;
        let xml = client
            .holen(
                &Anfrage::senden(Methode::Post, UNIT, rumpf)
                    .mit_annahme("application/*")
                    .mit_kopf("Content-Type", "application/*"),
            )
            .await
            .map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        let klassen = daten::testklassen(&xml).map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        Ok(antwort(format::unit_tests(&klassen)))
    }

    async fn atc(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: AtcParam = argumente(roh)?;
        let system = match self.waehlen(p.system.as_deref()) {
            Ok(system) => system,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let objekt_param = ObjektParam {
            system: p.system.clone(),
            name: p.name.clone(),
            object_url: p.object_url.clone(),
            typ: p.typ.clone(),
        };
        let object = self.aufloesen(&system, &objekt_param).await?;
        let variante = p
            .variant
            .as_deref()
            .map(str::trim)
            .filter(|variante| !variante.is_empty())
            .unwrap_or("DEFAULT");
        let max_befunde = p.max_results.unwrap_or(100).clamp(1, 1_000);

        let rumpf = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<atc:run maximumVerdicts=\"{max_befunde}\" xmlns:atc=\"http://www.sap.com/adt/atc\">
  <objectSets xmlns:adtcore=\"http://www.sap.com/adt/core\">
    <objectSet kind=\"inclusive\">
      <adtcore:objectReferences>
        <adtcore:objectReference adtcore:uri=\"{uri}\"/>
      </adtcore:objectReferences>
    </objectSet>
  </objectSets>
</atc:run>",
            uri = xml_attribut(&object.objekt_url),
        );

        let client = Self::client(&system)?;
        let xml = client
            .holen(
                &Anfrage::senden(Methode::Post, ATC_LAUF, rumpf)
                    .mit_annahme("application/xml")
                    .mit_kopf("Content-Type", "application/xml")
                    .mit_abfrage("worklistId", variante),
            )
            .await
            .map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        let lauf = daten::atc_lauf(&xml).map_err(|fehler| fehler_zu_mcp(&system, fehler))?;

        let liste = client
            .holen(
                &Anfrage::holen(format!("{ATC_LISTE}/{lauf}"))
                    .mit_annahme("application/atc.worklist.v1+xml")
                    .mit_abfrage("includeExemptedFindings", "false"),
            )
            .await
            .map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        let befunde =
            daten::atc_befunde(&liste).map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        Ok(antwort(format::atc(&befunde)))
    }

    /// `abap_dumps`: nur Kopfdaten, der Filter wird selbst zu SAP-Syntax.
    async fn dumps(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: DumpParam = argumente(roh)?;
        let system = match self.waehlen(p.system.as_deref()) {
            Ok(system) => system,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        // Der alte freie Filter ist weg: `$query` erwartet SAP-Syntax, ein
        // Programmname ergab dort „Data is invalid“. Statt ihn stillschweigend
        // zu ignorieren, sagt das Werkzeug, was jetzt gilt.
        if let Some(alt) = p.query.as_deref().map(str::trim).filter(|q| !q.is_empty()) {
            return Err(McpError::invalid_params(
                format!(
                    "`query` gibt es nicht mehr: der Dump-Feed erwartet in `$query` SAP-Syntax \
                      (`and ( equals ( user , NAME ) )`), ein freier Text wie „{alt}“ ergab dort \
                      „Data is invalid“. Bitte die Felder `user`, `runtime_error`, `exception`, \
                      `package`, `component`, `responsible` oder `object_name` verwenden."
                ),
                None,
            ));
        }

        let grenze = p
            .limit
            .unwrap_or(MAX_DUMPS_STANDARD)
            .clamp(1, MAX_DUMPS_OBEN);
        let filter = p.filter()?;
        let abfrage =
            daten::dump_query(&filter).map_err(|fehler| McpError::invalid_params(fehler, None))?;

        let mut anfrage = Anfrage::holen(DUMPS)
            .mit_annahme("application/atom+xml;type=feed")
            .mit_abfrage("$top", grenze.to_string());
        if !abfrage.is_empty() {
            anfrage = anfrage.mit_abfrage("$query", abfrage);
        }
        if let Some(from) = p
            .from
            .as_deref()
            .map(str::trim)
            .filter(|from| !from.is_empty())
        {
            if !from.chars().all(|zeichen| zeichen.is_ascii_digit()) {
                return Err(McpError::invalid_params(
                    "`from` ist ein Zeitstempel aus der Antwort (nur Ziffern, z. B. \
                     `20261106000000`)."
                        .to_string(),
                    None,
                ));
            }
            anfrage = anfrage.mit_abfrage("from", from);
        }

        let client = Self::client(&system)?;
        let xml = client
            .holen(&anfrage)
            .await
            .map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        let mut seite = daten::dumps(&xml).map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        // `$top` gilt, auch wenn ein System mehr liefert.
        seite.dumps.truncate(grenze as usize);
        Ok(antwort(format::dumps(&seite)))
    }

    /// `abap_dump`: ein Dump, `header`/`summary`/`formatted`.
    async fn dump(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: DumpDetailParam = argumente(roh)?;
        let system = match self.waehlen(p.system.as_deref()) {
            Ok(system) => system,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let id = daten::dump_id_pruefen(
            p.id.as_deref()
                .map(str::trim)
                .filter(|id| !id.is_empty())
                .ok_or_else(|| {
                    McpError::invalid_params(
                        "`id` fehlt – die Kennung steht in abap_dumps.".to_string(),
                        None,
                    )
                })?,
        )
        .map_err(|fehler| McpError::invalid_params(fehler, None))?;
        let teil = p
            .part
            .as_deref()
            .map(str::trim)
            .filter(|teil| !teil.is_empty())
            .unwrap_or("summary")
            .to_lowercase();
        let basis = format!("{DUMP}/{id}");
        let pfad = match teil.as_str() {
            "header" => basis.clone(),
            "summary" | "uebersicht" | "übersicht" => format!("{basis}/summary"),
            "formatted" | "text" => format!("{basis}/formatted"),
            sonst => {
                return Err(McpError::invalid_params(
                    format!(
                        "`part` kennt nur `header`, `summary` und `formatted` – „{sonst}“ nicht."
                    ),
                    None,
                ))
            }
        };

        let client = Self::client(&system)?;
        // Für den Kopfteil lehnt ADT `text/plain` ab, alles andere nimmt es.
        let inhalt = client
            .holen(&Anfrage::holen(&pfad).mit_annahme("*/*"))
            .await
            .map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        let max_zeichen = p.max_zeichen.unwrap_or(MAX_ZEICHEN_STANDARD).max(1) as usize;

        if teil == "header" {
            let kopf =
                daten::dump_kopf(&inhalt, &id).map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
            return Ok(antwort(format::dump_kopf(&kopf)));
        }
        // Die Zusammenfassung ist HTML, der Volltext ist Text mit einem Rahmen
        // aus `|` (so liefern es echte Systeme).
        let text = if teil == "formatted" {
            format::ohne_rahmen(&inhalt)
        } else {
            crate::adt::html::text(&inhalt)
        };
        Ok(antwort(format::dump_teil(&id, &teil, &text, max_zeichen)))
    }

    async fn traces(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: BenutzerParam = argumente(roh)?;
        let system = match self.waehlen(p.system.as_deref()) {
            Ok(system) => system,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let benutzer = benutzer(&p.user, &system);

        let client = Self::client(&system)?;
        let xml = client
            .holen(&Anfrage::holen(TRACES).mit_abfrage("user", benutzer))
            .await
            .map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        let aufzeichnungen =
            daten::aufzeichnungen(&xml).map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        Ok(antwort(format::aufzeichnungen(&aufzeichnungen)))
    }

    async fn trace_auswerten(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: TraceParam = argumente(roh)?;
        let system = match self.waehlen(p.system.as_deref()) {
            Ok(system) => system,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let kennung = pflicht(&p.trace_id, "traceId")?;
        let pfad = if kennung.starts_with(TRACES) {
            kennung.to_string()
        } else {
            format!("{TRACES}/{kennung}")
        };
        let systemereignisse = if p.with_system_events.unwrap_or(false) {
            "true"
        } else {
            "false"
        };

        let client = Self::client(&system)?;
        let hitlist = client
            .holen(
                &Anfrage::holen(format!("{pfad}/hitlist"))
                    .mit_abfrage("withSystemEvents", systemereignisse),
            )
            .await
            .map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        let aussagen = client
            .holen(
                &Anfrage::holen(format!("{pfad}/statements"))
                    .mit_annahme(
                        "application/vnd.sap.adt.runtime.traces.abaptraces.aggcalltree+xml, \
                         application/xml",
                    )
                    .mit_abfrage("withSystemEvents", systemereignisse),
            )
            .await
            .map_err(|fehler| fehler_zu_mcp(&system, fehler))?;

        let hotspots =
            daten::hotspots(&hitlist).map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        let aussagen =
            daten::aussagen(&aussagen).map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        Ok(antwort(format::trace_auswertung(&hotspots, &aussagen)))
    }

    async fn transporte(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: TransportListeParam = argumente(roh)?;
        let system = match self.waehlen(p.system.as_deref()) {
            Ok(system) => system,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let benutzer = benutzer(&p.user, &system);
        let status = p
            .status
            .as_deref()
            .map(str::trim)
            .filter(|status| !status.is_empty())
            .unwrap_or("modifiable")
            .to_lowercase();
        if !matches!(
            status.as_str(),
            "modifiable" | "released" | "all" | "alle" | "freigegeben"
        ) {
            return Err(McpError::invalid_params(
                format!(
                    "`status` kennt nur `modifiable` (Standard), `released` und `all` – \
                     „{status}“ nicht."
                ),
                None,
            ));
        }

        let client = Self::client(&system)?;
        let xml = client
            .holen(
                &Anfrage::holen(TRANSPORTE)
                    .mit_abfrage("user", benutzer)
                    .mit_abfrage("targets", "true"),
            )
            .await
            .map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        let alle = daten::transporte(&xml).map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        let gefiltert = daten::transporte_nach_status(alle, &status);
        Ok(antwort(format::transporte(&gefiltert)))
    }

    async fn transportdetails(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: TransportParam = argumente(roh)?;
        let system = match self.waehlen(p.system.as_deref()) {
            Ok(system) => system,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let nummer = pflicht(&p.transport_number, "transportNumber")?.to_uppercase();

        let client = Self::client(&system)?;
        let xml = client
            .holen(
                &Anfrage::holen(format!("{TRANSPORTE}/{nummer}"))
                    .mit_annahme("application/vnd.sap.adt.transportorganizer.v1+xml"),
            )
            .await
            .map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        let detail =
            daten::transportdetails(&xml).map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        Ok(antwort(format::transportdetails(&detail)))
    }

    async fn textelemente(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: TextelementParam = argumente(roh)?;
        let system = match self.waehlen(p.system.as_deref()) {
            Ok(system) => system,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let objekt_param = ObjektParam {
            system: p.system.clone(),
            name: p.name.clone(),
            object_url: p.object_url.clone(),
            typ: p.typ.clone(),
        };
        let object = self.aufloesen(&system, &objekt_param).await?;
        let kategorie = p
            .category
            .as_deref()
            .map(str::trim)
            .filter(|kategorie| !kategorie.is_empty())
            .unwrap_or("symbols")
            .to_lowercase();
        if !matches!(kategorie.as_str(), "symbols" | "selections" | "headings") {
            return Err(McpError::invalid_params(
                format!(
                    "`category` muss symbols, selections oder headings sein, nicht „{kategorie}“."
                ),
                None,
            ));
        }

        let url = daten::textelemente_url(&object.typ, &object.name);
        let client = Self::client(&system)?;
        let abruf = client
            .anfrage(
                &Anfrage::holen(format!("{url}/source/{kategorie}")).mit_annahme(format!(
                    "application/vnd.sap.adt.textelements.{kategorie}.v1"
                )),
            )
            .await;
        // Ein Objekt ohne Textelemente antwortet mit 404 – das ist kein Fehler.
        let inhalt = match abruf {
            Ok(ergebnis) => ergebnis.text,
            Err(AdtFehler::Http { status: 404, .. }) => String::new(),
            Err(fehler) => return Err(fehler_zu_mcp(&system, fehler)),
        };
        let elemente = daten::textelemente(&inhalt);
        Ok(antwort(format::textelemente(
            &elemente,
            &kategorie,
            &object.name,
        )))
    }

    // ------------------------------------------------------------ schreibend

    /// `abap_lock`: sperren und den Handle in dieser Sitzung merken.
    async fn sperren(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: SperrParam = argumente(roh)?;
        let system = match self.schreiben_erlaubt(p.system.as_deref()) {
            Ok(system) => system,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let objekt_param = p.objekt_param();
        self.namensraum_pruefen(&objekt_param)?;
        let modus = p
            .access_mode
            .as_deref()
            .map(str::trim)
            .filter(|modus| !modus.is_empty())
            .unwrap_or("MODIFY")
            .to_uppercase();

        let objekt = self.aufloesen_zum_schreiben(&system, &objekt_param).await?;
        let sitzung = self.sitzung(&system)?;
        // Ein Include einer Funktionsgruppe wird über seine Gruppe gesperrt
        // (Vorgabe 4): über `/programs/includes` antwortet ADT „syntax cannot
        // be used for an object name“.
        let adresse = sperr_adresse(&objekt);
        let sperre = sitzung
            .sperren(&adresse, &modus)
            .await
            .map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        sitzung.merken_mit_auftrag(&adresse, &objekt.name, &sperre.handle, &sperre.auftrag);
        sitzung.dem_agenten_ueberlassen(&adresse);
        Ok(antwort(format::sperre(&objekt.name, &adresse, &sperre)))
    }

    /// `abap_unlock`: eine Sperre dieser Sitzung freigeben.
    async fn entsperren(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: EntsperrParam = argumente(roh)?;
        let system = match self.schreiben_erlaubt(p.system.as_deref()) {
            Ok(system) => system,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let objekt_param = p.objekt_param();
        self.namensraum_pruefen(&objekt_param)?;
        let handle = pflicht(&p.lock_handle, "lockHandle")?.to_string();

        // Erst prüfen, ob der Handle aus dieser Sitzung stammt – ohne Anfrage.
        let sitzung = self.sitzung(&system)?;
        if !self.ist_bekannter_handle(&sitzung, &p.name, &p.object_url, &handle) {
            return Err(unbekannter_handle());
        }
        let objekt = self.aufloesen_zum_schreiben(&system, &objekt_param).await?;
        let adresse = sperr_adresse(&objekt);
        sitzung
            .entsperren(&adresse, &handle)
            .await
            .map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        Ok(antwort(format::entsperrt(&objekt.name, &adresse)))
    }

    /// `abap_write`: Quelltext speichern, Sperre wie `finally` behandeln.
    ///
    /// Mit `include` geht der Quelltext in ein Klassen-Include; die Sperre
    /// liegt auf der **Klasse**, damit mehrere Includes unter **einer** Sperre
    /// geschrieben werden können (Vorgabe 2, 3, B5). Ohne eigene Sperre wird
    /// gesperrt und wieder entsperrt – auch wenn das Schreiben scheitert.
    async fn schreiben(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: SchreibParam = argumente(roh)?;
        let system = match self.schreiben_erlaubt(p.system.as_deref()) {
            Ok(system) => system,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        // `include` steht im Parameter; nennt die Adresse selbst ein Include
        // (`…/includes/testclasses`), gilt das – sonst schriebe ein Agent, der
        // die Adresse aus abap_object_structure kopiert, in die Hauptquelle.
        let mut art = teile::Art::aus_text(p.include.as_deref())
            .map_err(|text| McpError::invalid_params(text, None))?;
        let include_genannt = p
            .include
            .as_deref()
            .map(str::trim)
            .is_some_and(|wert| !wert.is_empty());
        if !include_genannt {
            if let Some(aus_url) = p.object_url.as_deref().and_then(teile::aus_url) {
                art = aus_url;
            }
        }

        let objekt_param = p.objekt_param();
        self.namensraum_pruefen(&objekt_param)?;
        // Der Quelltext kommt aus `source` **oder** aus einer Datei im
        // Arbeitsordner (`sourceFile`) – genau eins von beiden.
        let quelle = quelle_aus(&system, p.source.as_deref(), p.source_file.as_deref())?;
        if quelle.len() > schreiben::MAX_QUELLE {
            return Err(McpError::invalid_params(
                format!(
                    "Die Quelle ist zu groß ({} Bytes); höchstens {} Bytes (2 MB) gehen in einem \
                     Aufruf.",
                    quelle.len(),
                    schreiben::MAX_QUELLE
                ),
                None,
            ));
        }

        let sitzung = self.sitzung(&system)?;
        let uebergeben = uebergebener_handle(p.lock_handle.as_deref());
        if let Some(handle) = &uebergeben {
            if !self.ist_bekannter_handle(
                &sitzung,
                &objekt_param.name,
                &objekt_param.object_url,
                handle,
            ) {
                return Err(unbekannter_handle());
            }
        }

        let objekt = self.aufloesen_zum_schreiben(&system, &objekt_param).await?;
        self.include_pruefen(&objekt, art)?;

        // Kein stiller Datenverlust (Vorgabe B3): eine gekürzte Quelle aus
        // abap_read ist kürzer als die gespeicherte. Gelesen wird ohne Sitzung,
        // damit ein Lesefehler keinen Schreibvorgang in der Sitzung stört – und
        // über die **Leseadresse** des Includes, die auch bei einer
        // Funktionsgruppe `/programs/includes` bleibt (Vorgabe 4).
        let leseadresse = art.lese_url(&objekt.objekt_url, &objekt.quelltext_url);
        if !p.allow_shrink.unwrap_or(false) {
            if let Some(gespeichert) = self.gespeicherte_quelle(&system, &leseadresse).await {
                if teile::zu_kurz(&quelle, &gespeichert) {
                    return Err(McpError::invalid_params(
                        format!(
                            "Die neue Quelle ist deutlich kürzer als die gespeicherte ({} statt \
                             {} Code-Zeichen ohne Leerraum und Kommentare) – wer eine gekürzte \
                             Antwort zurückschreibt, verliert Code. Bitte die vollständige Quelle \
                             schreiben oder `allow_shrink: true` setzen, wenn die Kürzung gewollt \
                             ist.",
                            teile::code_zeichen(&quelle),
                            teile::code_zeichen(&gespeichert)
                        ),
                        None,
                    ));
                }
            }
        }

        let sperrung = self
            .handle_besorgen(&sitzung, &system, &objekt, uebergeben)
            .await?;
        let ziel = schreibziel(&objekt, art);
        let ergebnis = self
            .teil_schreiben(
                &sitzung,
                &system,
                &Teil {
                    objekt: &objekt,
                    art,
                    ziel: &ziel,
                    quelle: &quelle,
                },
                p.transport.as_deref(),
                &sperrung,
            )
            .await;
        // Wie `finally` in der Vorlage: auch nach einem gescheiterten Schreiben
        // wird die selbst geholte Sperre freigegeben.
        let freigegeben = if sperrung.selbst_gesperrt {
            self.freigeben(&sitzung, &objekt, &sperrung.handle).await
        } else {
            false
        };
        let geschrieben = ergebnis?;
        Ok(antwort(format::geschrieben_teil(&format::Geschrieben {
            name: &objekt.name,
            include: (!art.ist_haupt()).then(|| art.name()),
            funktionsgruppe: fugr::fund(&objekt).map(|fund| fund.gruppe),
            zeichen: teile::zeilenenden(&quelle).chars().count(),
            freigegeben,
            angelegt: geschrieben.angelegt,
            // Ein leerer Quelltext heißt bei einem Include „bleibt leer stehen“.
            leer: !art.ist_haupt() && quelle.trim().is_empty(),
            auftrag: geschrieben.auftrag.as_deref(),
        })))
    }

    /// `abap_delete`: ein Objekt endgültig löschen (Punkt 12 der Vorgabe).
    ///
    /// Sperren → `DELETE <objekt-url>?lockHandle=…&corrNr=…` → in TADIR
    /// nachsehen (`DELFLAG = 'X'` oder kein Eintrag). Erst diese Prüfung macht
    /// aus einem `200` ein belegtes Löschen. Vorher wird der Quelltext gelesen
    /// und mitgegeben (`backup`, Standard an): gelöscht ist gelöscht.
    async fn loeschen(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: LoeschParam = argumente(roh)?;
        let system = match self.schreiben_erlaubt(p.system.as_deref()) {
            Ok(system) => system,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let mut objekt_param = p.objekt_param();
        // Ein lokales Paket (`$…`) lässt sich anlegen, also auch löschen. Nur
        // hier: sonst ist `$…` nie ein Objektname.
        let lokales_paket = lokales_paket(&objekt_param)?;
        match &lokales_paket {
            // Die Adresse steht fest, die Suche braucht es dafür nicht.
            Some(paket) => objekt_param.object_url = Some(paket_url(paket)),
            None => self.namensraum_pruefen(&objekt_param)?,
        }
        // Eine BAdI-Implementierung kann ADT nicht löschen; ein Anlegeversuch
        // hinterlässt sogar einen leeren TADIR-Eintrag. Darum gar nicht erst.
        if ist_enho(&objekt_param) {
            return Err(enho_nicht_loeschbar());
        }

        let objekt = match &lokales_paket {
            Some(paket) => {
                let objekt = self.aufloesen(&system, &objekt_param).await?;
                // SAP muss genau dieses Paket melden, nichts anderes.
                if !objekt.typ.to_ascii_uppercase().starts_with("DEVC")
                    || !objekt.name.eq_ignore_ascii_case(paket)
                {
                    return Err(McpError::invalid_params(
                        format!(
                            "Unter „{paket}“ meldet SAP „{}“ ({}) statt dieses Pakets. Es wurde \
                             nichts gelöscht.",
                            objekt.name, objekt.typ
                        ),
                        None,
                    ));
                }
                objekt
            }
            None => self.aufloesen_zum_schreiben(&system, &objekt_param).await?,
        };
        if ist_enho_url(&objekt.typ, &objekt.objekt_url) {
            return Err(enho_nicht_loeschbar());
        }

        // Vor dem Löschen sichern – sonst ist der Quelltext weg.
        let backup = p.backup.unwrap_or(true);
        let quelle = if backup && lokales_paket.is_none() {
            self.gespeicherte_quelle(&system, &objekt.quelltext_url)
                .await
        } else {
            None
        };

        let sitzung = self.sitzung(&system)?;
        let sperrung = self
            .handle_besorgen(&sitzung, &system, &objekt, None)
            .await?;
        let auftrag = self
            .auftrag(&system, p.transport.as_deref(), sperrung.auftrag.as_deref())
            .await;
        let anfrage = mit_transport(
            Anfrage::ohne_inhalt(Methode::Delete, objekt.objekt_url.clone())
                .mit_abfrage("lockHandle", sperrung.handle.clone()),
            auftrag.as_deref(),
        );
        if let Err(fehler) = sitzung.anfrage(&anfrage).await {
            // Wie beim Schreiben: die selbst geholte Sperre geht zurück, auch
            // wenn das Löschen scheitert.
            self.freigeben(&sitzung, &objekt, &sperrung.handle).await;
            return Err(fehler_zu_mcp(&system, fehler));
        }
        // SAP gibt die Sperre mit dem Löschen frei; die Sitzung vergisst sie,
        // damit beim Beenden keine Freigabe für ein gelöschtes Objekt läuft.
        sitzung.vergessen(&objekt.objekt_url);

        // Erst TADIR – bei einem Paket TDEVC – entscheidet, ob das Löschen
        // wirklich passiert ist. Ein lokales Paket hat nie einen TADIR-Eintrag;
        // „kein Eintrag“ wäre dort auch dann wahr, wenn das Löschen scheitert.
        // Kann die Prüfung selbst nicht laufen, bleibt das Löschen ein Erfolg –
        // SAP hat es mit 2xx bestätigt (Abnahme F4): ein Erfolg darf nie als
        // Fehler zurückkommen.
        let ist_paket = objekt.typ.to_ascii_uppercase().starts_with("DEVC");
        let pruefung = if ist_paket {
            match self.tdevc_stand(&system, &objekt.name).await {
                Ok(false) => None,
                Ok(true) => {
                    return Err(McpError::internal_error(
                        format!(
                            "{} hat das Löschen mit HTTP 200 beantwortet, aber TDEVC führt das \
                             Paket „{}“ weiter – es ist also noch da.",
                            system.name, objekt.name
                        ),
                        None,
                    ))
                }
                Err(grund) => Some(grund),
            }
        } else {
            match self.tadir_stand(&system, &objekt).await {
                TadirStand::Weg => None,
                TadirStand::Steht => {
                    return Err(McpError::internal_error(
                        format!(
                            "{} hat das Löschen mit HTTP 200 beantwortet, aber TADIR führt „{}“ \
                             weiter ohne DELFLAG = 'X' – das Objekt ist also noch da. Bitte mit \
                             abap_object_structure und abap_query (`SELECT object, obj_name, \
                             delflag FROM tadir WHERE obj_name = '{}'`) prüfen (Grund oft: falscher \
                             Objekttyp oder ein Test-Include, siehe abap_delete-Beschreibung).",
                            system.name, objekt.name, objekt.name
                        ),
                        None,
                    ))
                }
                TadirStand::Unbekannt(grund) => Some(grund),
            }
        };
        Ok(antwort(format::geloescht(&format::Geloescht {
            name: &objekt.name,
            typ: &objekt.typ,
            url: &objekt.objekt_url,
            auftrag: auftrag.as_deref(),
            quelle: quelle.as_deref(),
            backup,
            pruefung: pruefung.as_deref(),
        })))
    }

    /// Steht das Paket nach dem Löschen noch in TDEVC? (`Ok(false)` = weg.)
    async fn tdevc_stand(&self, system: &System, paket: &str) -> Result<bool, String> {
        if paket.contains('\'') {
            return Err(format!(
                "Der Paketname „{paket}“ enthält ein Hochkomma und lässt sich nicht abfragen."
            ));
        }
        let abfrage = self
            .freie_abfrage(system, &crate::sql::tdevc_abfrage(paket), 1)
            .await?;
        Ok(!abfrage.zeilen.is_empty())
    }

    /// Führt TADIR das Objekt nach dem Löschen noch?
    ///
    /// Gelesen wird ohne Sitzung, damit ein Lesefehler das Löschen nicht
    /// nachträglich stört. Kann die Prüfung selbst nicht laufen, ist das
    /// **kein** Fehler: SAP hat das Löschen schon mit 2xx bestätigt
    /// ([`TadirStand::Unbekannt`], Abnahme F4).
    async fn tadir_stand(&self, system: &System, objekt: &Objekt) -> TadirStand {
        let abfrage = match self.tadir_abfrage(system, &objekt.typ, &objekt.name).await {
            Ok(abfrage) => abfrage,
            Err(grund) => return TadirStand::Unbekannt(grund),
        };
        let Ok(spalte) = abfrage
            .spalten
            .iter()
            .position(|spalte| spalte.eq_ignore_ascii_case("DELFLAG"))
            .ok_or(())
        else {
            // Ohne `DELFLAG`-Spalte bleibt nur: keine Zeile = kein Eintrag.
            return if abfrage.zeilen.is_empty() {
                TadirStand::Weg
            } else {
                TadirStand::Steht
            };
        };
        if abfrage.zeilen.iter().all(|zeile| {
            zeile
                .get(spalte)
                .map(|wert| wert.trim().eq_ignore_ascii_case("X"))
                .unwrap_or(false)
        }) {
            TadirStand::Weg
        } else {
            TadirStand::Steht
        }
    }

    /// Eine Spalte eines TADIR-Eintrags lesen (`Ok(None)` = kein Eintrag).
    ///
    /// `Err` heißt: die Abfrage ließ sich nicht ausführen (Text = Grund). Das
    /// ist etwas anderes als „kein Eintrag“ und darf nach einem bestätigten
    /// Schreibvorgang nicht als Fehler gelten (Abnahme F4).
    async fn tadir_wert(
        &self,
        system: &System,
        objekt: &Objekt,
        spalte: &str,
    ) -> Result<Option<String>, String> {
        let abfrage = self
            .tadir_abfrage(system, &objekt.typ, &objekt.name)
            .await?;
        let stelle = abfrage
            .spalten
            .iter()
            .position(|gefunden| gefunden.eq_ignore_ascii_case(spalte))
            .ok_or_else(|| {
                format!(
                    "TADIR lieferte keine Spalte `{spalte}` – die Datenvorschau gibt auf diesem \
                     System nicht alle Spalten heraus. Bitte mit abap_query ein SELECT auf tadir \
                     schicken."
                )
            })?;
        Ok(abfrage
            .zeilen
            .first()
            .and_then(|zeile| zeile.get(stelle))
            .map(|wert| wert.trim().to_string())
            .filter(|wert| !wert.is_empty()))
    }

    /// TADIR zu einem Objekt lesen – `SELECT … FROM tadir` wie bei `abap_query`.
    ///
    /// Der Weg ist derselbe wie beim freien `abap_query` (vollständiges
    /// `SELECT` über die freie Datenvorschau): die DDIC-Vorschau antwortet auf
    /// ein `WHERE` mit „Invalid query string. Only SELECT statement is
    /// allowed.“, und ein gelungenes Löschen kam dadurch als Fehler zurück
    /// (Abnahme F4).
    async fn tadir_abfrage(
        &self,
        system: &System,
        typ: &str,
        name: &str,
    ) -> Result<daten::Abfrage, String> {
        // Der Name ist im Kundennamensraum geprüft; ein Hochkomma würde die
        // Abfrage umbauen.
        if name.contains('\'') || typ.contains('\'') {
            return Err(format!(
                "Der Objektname „{name}“ enthält ein Hochkomma und lässt sich nicht abfragen."
            ));
        }
        self.freie_abfrage(system, &crate::sql::tadir_abfrage(typ, name), 100)
            .await
    }

    /// Eine Abfrage über die **freie** Datenvorschau – derselbe Weg wie
    /// `abap_query`.
    ///
    /// Alle internen Prüfabfragen (TADIR, TDEVC, E070) gehen hier durch, damit
    /// sie genau die Form haben, die SAP von `abap_query` kennt: ein
    /// vollständiges `SELECT`, geprüft von [`crate::sql::nur_select`]. Gelesen
    /// wird ohne Sitzung.
    async fn freie_abfrage(
        &self,
        system: &System,
        sql: &str,
        zeilen: u32,
    ) -> Result<daten::Abfrage, String> {
        crate::sql::nur_select(sql).map_err(|fehler| fehler.to_string())?;
        let client = Self::client(system).map_err(|fehler| fehler.message)?;
        let xml = client
            .holen(
                &Anfrage::senden(Methode::Post, DATENVORSCHAU_SQL, sql)
                    .mit_annahme("application/*")
                    .mit_kopf("Content-Type", "text/plain")
                    .mit_abfrage("rowNumber", zeilen.to_string()),
            )
            .await
            .map_err(|fehler| fehler_zu_mcp(system, fehler).message.to_string())?;
        daten::abfrage(&xml).map_err(|fehler| fehler_zu_mcp(system, fehler).message.to_string())
    }

    /// `abap_activate`: aktivieren und die Meldungen zeigen.
    async fn aktivieren(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: AktivierParam = argumente(roh)?;
        let system = match self.schreiben_erlaubt(p.system.as_deref()) {
            Ok(system) => system,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let objekt_param = p.objekt_param();
        self.namensraum_pruefen(&objekt_param)?;
        let vorpruefung = p.preaudit_requested.unwrap_or(true);

        let objekt = self.aufloesen_zum_schreiben(&system, &objekt_param).await?;
        let sitzung = self.sitzung(&system)?;
        // Eine Funktionsgruppe wird mit allen inaktiven Teilen in **einem**
        // Aufruf aktiviert: Includes und Funktionsbausteine blieben sonst
        // stillschweigend inaktiv, während die Antwort „ist aktiviert“ meldet.
        if objekt.typ.eq_ignore_ascii_case("FUGR/F") {
            return self
                .gruppe_aktivieren(&system, &sitzung, &objekt, vorpruefung)
                .await;
        }
        // Ein FUGR-Include wird an seiner eigenen Adresse unter der Gruppe
        // aktiviert; über die Gruppe bliebe es inaktiv.
        let rumpf = match fugr::fund(&objekt) {
            Some(fund) => schreiben::aktivierung_rumpf(&fund.sperr_url(), &objekt.name, ""),
            None => schreiben::aktivierung_rumpf(
                &objekt.objekt_url,
                &objekt.name,
                &objekt.quelltext_url,
            ),
        };
        let geantwortet = sitzung
            .anfrage(
                &Anfrage::senden(Methode::Post, AKTIVIERUNG, rumpf)
                    .mit_annahme("application/*")
                    .mit_kopf("Content-Type", "application/xml")
                    .mit_abfrage("method", "activate")
                    .mit_abfrage(
                        "preauditRequested",
                        if vorpruefung { "true" } else { "false" },
                    ),
            )
            .await
            .map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        let ergebnis = daten::aktivierung(&geantwortet.text)
            .map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        Ok(antwort(format::aktivierung(&objekt.name, &ergebnis)))
    }

    /// Eine Funktionsgruppe mit allen inaktiven Teilen aktivieren.
    ///
    /// Bevorzugt über `GET /sap/bc/adt/activation/inactiveobjects`: SAP nennt
    /// jeden inaktiven Teil mit Adresse, Typ und Name; alle Teile, die zur
    /// Gruppe gehören und von diesem Benutzer stammen, gehen 1:1 in **eine**
    /// Massenaktivierung. Danach wird die Liste erneut gelesen: bleibt ein
    /// eigener Teil inaktiv, ist das ein Fehler mit Namen und Art.
    async fn gruppe_aktivieren(
        &self,
        system: &System,
        sitzung: &Sitzung,
        objekt: &Objekt,
        vorpruefung: bool,
    ) -> Ergebnis {
        let gruppen_url = schreiben::gruppe_url(&objekt.name);
        let gehoert = |teil: &daten::InaktivesObjekt| {
            gleiche_adresse(&teil.uri, &gruppen_url)
                || gleiche_adresse(&teil.eltern_uri, &gruppen_url)
        };
        let eigene =
            |teil: &daten::InaktivesObjekt| teil.benutzer.eq_ignore_ascii_case(&system.benutzer);
        let liste = match self.inaktive_liste(sitzung).await {
            Ok(liste) => liste,
            // Kennt das Release den Dienst nicht, entscheidet DWINACTIV.
            Err(AdtFehler::Http { status: 404, .. }) | Err(AdtFehler::Http { status: 406, .. }) => {
                return self
                    .gruppe_aktivieren_ueber_dwinactiv(
                        system,
                        sitzung,
                        objekt,
                        vorpruefung,
                        &gruppen_url,
                    )
                    .await
            }
            Err(fehler) => return Err(fehler_zu_mcp(system, fehler)),
        };
        let eigene_teile: Vec<daten::InaktivesObjekt> = liste
            .iter()
            .filter(|teil| gehoert(teil) && eigene(teil))
            .cloned()
            .collect();
        let fremde_teile: Vec<daten::InaktivesObjekt> = liste
            .iter()
            .filter(|teil| gehoert(teil) && !eigene(teil))
            .cloned()
            .collect();

        let mut verweise: Vec<(String, String, String)> = vec![(
            gruppen_url.clone(),
            "FUGR/F".to_string(),
            objekt.name.clone(),
        )];
        for teil in &eigene_teile {
            if teil.uri.trim().is_empty() {
                continue;
            }
            if verweise
                .iter()
                .any(|(uri, _, _)| uri.eq_ignore_ascii_case(teil.uri.trim()))
            {
                continue;
            }
            verweise.push((
                teil.uri.trim().to_string(),
                teil.typ.clone(),
                teil.name.clone(),
            ));
        }
        let rumpf = schreiben::aktivierung_rumpf_mehrere(
            verweise
                .iter()
                .map(|(uri, typ, name)| (uri.as_str(), typ.as_str(), name.as_str())),
        );
        let ergebnis = self
            .massen_aktivierung(sitzung, system, rumpf, vorpruefung)
            .await?;

        // Erneut lesen: SAP sagt selbst, ob wirklich alles aktiv ist.
        let nachher = self
            .inaktive_liste(sitzung)
            .await
            .map_err(|fehler| fehler_zu_mcp(system, fehler))?;
        let weiter: Vec<daten::InaktivesObjekt> = nachher
            .iter()
            .filter(|teil| gehoert(teil) && eigene(teil))
            .cloned()
            .collect();
        let fremde: Vec<daten::InaktivesObjekt> = nachher
            .iter()
            .filter(|teil| gehoert(teil) && !eigene(teil))
            .cloned()
            .collect();

        let mitaktiviert: Vec<String> = eigene_teile.iter().map(teil_mit_art).collect();
        let weiter_namen: Vec<String> = weiter.iter().map(teil_mit_art).collect();
        let fremde_namen: Vec<String> = if fremde.is_empty() {
            fremde_teile.iter().map(teil_mit_art).collect()
        } else {
            fremde.iter().map(teil_mit_art).collect()
        };
        let text = format::aktivierung_mehrere(
            &objekt.name,
            &ergebnis,
            &mitaktiviert,
            &weiter_namen,
            &fremde_namen,
        );
        if !weiter.is_empty() || !ergebnis.erfolg {
            return Err(McpError::internal_error(
                format!("{}: {text}", system.name),
                None,
            ));
        }
        Ok(antwort(text))
    }

    /// Die Inaktiv-Liste des angemeldeten Benutzers lesen.
    async fn inaktive_liste(
        &self,
        sitzung: &Sitzung,
    ) -> Result<Vec<daten::InaktivesObjekt>, AdtFehler> {
        let geantwortet = sitzung
            .anfrage(&Anfrage::holen(INAKTIVE_OBJEKTE).mit_annahme(INAKTIVE_ANNAHME))
            .await?;
        daten::inaktive_objekte(&geantwortet.text)
    }

    /// Eine Massenaktivierung (`POST /sap/bc/adt/activation`).
    async fn massen_aktivierung(
        &self,
        sitzung: &Sitzung,
        system: &System,
        rumpf: String,
        vorpruefung: bool,
    ) -> Result<daten::Aktivierung, McpError> {
        let geantwortet = sitzung
            .anfrage(
                &Anfrage::senden(Methode::Post, AKTIVIERUNG, rumpf)
                    .mit_annahme("application/*")
                    .mit_kopf("Content-Type", "application/xml")
                    .mit_abfrage("method", "activate")
                    .mit_abfrage(
                        "preauditRequested",
                        if vorpruefung { "true" } else { "false" },
                    ),
            )
            .await
            .map_err(|fehler| fehler_zu_mcp(system, fehler))?;
        daten::aktivierung(&geantwortet.text).map_err(|fehler| fehler_zu_mcp(system, fehler))
    }

    /// Rückfallebene, wenn das Release keine Inaktiv-Liste anbietet:
    /// dieselbe Massenaktivierung, die Teile aber aus `DWINACTIV` und `TFDIR`.
    async fn gruppe_aktivieren_ueber_dwinactiv(
        &self,
        system: &System,
        sitzung: &Sitzung,
        objekt: &Objekt,
        vorpruefung: bool,
        gruppen_url: &str,
    ) -> Ergebnis {
        let eigene_teile = self
            .dwinactiv_teile(system, objekt, gruppen_url)
            .await
            .map_err(|grund| {
                McpError::internal_error(
                    format!(
                        "{}: die Inaktiv-Liste fehlt und DWINACTIV ist nicht lesbar: {grund}",
                        system.name
                    ),
                    None,
                )
            })?;
        let mut verweise: Vec<(String, String, String)> = vec![(
            gruppen_url.to_string(),
            "FUGR/F".to_string(),
            objekt.name.clone(),
        )];
        for teil in &eigene_teile {
            if teil.uri.trim().is_empty()
                || verweise
                    .iter()
                    .any(|(uri, _, _)| uri.eq_ignore_ascii_case(teil.uri.trim()))
            {
                continue;
            }
            verweise.push((
                teil.uri.trim().to_string(),
                teil.typ.clone(),
                teil.name.clone(),
            ));
        }
        let rumpf = schreiben::aktivierung_rumpf_mehrere(
            verweise
                .iter()
                .map(|(uri, typ, name)| (uri.as_str(), typ.as_str(), name.as_str())),
        );
        let ergebnis = self
            .massen_aktivierung(sitzung, system, rumpf, vorpruefung)
            .await?;
        let nachher = self
            .dwinactiv_teile(system, objekt, gruppen_url)
            .await
            .unwrap_or_default();
        let mitaktiviert: Vec<String> = eigene_teile.iter().map(teil_mit_art).collect();
        let weiter: Vec<String> = nachher.iter().map(teil_mit_art).collect();
        let text =
            format::aktivierung_mehrere(&objekt.name, &ergebnis, &mitaktiviert, &weiter, &[]);
        if !nachher.is_empty() || !ergebnis.erfolg {
            return Err(McpError::internal_error(
                format!("{}: {text}", system.name),
                None,
            ));
        }
        Ok(antwort(text))
    }

    /// Die inaktiven Teile einer Funktionsgruppe aus `DWINACTIV` und `TFDIR`.
    async fn dwinactiv_teile(
        &self,
        system: &System,
        objekt: &Objekt,
        gruppen_url: &str,
    ) -> Result<Vec<daten::InaktivesObjekt>, String> {
        let name = objekt.name.trim().to_uppercase();
        let (praefix, basis) = match name.strip_prefix('/') {
            Some(ohne) => match ohne.split_once('/') {
                Some((raum, rest)) => (format!("/{raum}/"), rest.to_string()),
                None => (String::new(), name.clone()),
            },
            None => (String::new(), name.clone()),
        };
        let hauptprogramm = format!("{praefix}SAPL{basis}");
        let include_anfang = format!("{praefix}L{basis}");
        let mut teile: Vec<daten::InaktivesObjekt> = Vec::new();

        let reps_sql = format!(
            "SELECT object, obj_name FROM dwinactiv WHERE object = 'REPS' AND ( obj_name = \
             '{hauptprogramm}' OR obj_name LIKE '{include_anfang}%' )"
        );
        let reps = self.freie_abfrage(system, &reps_sql, 500).await?;
        if let Some(stelle) = spalte(&reps, "OBJ_NAME") {
            for zeile in &reps.zeilen {
                let teile_name = zeile
                    .get(stelle)
                    .map(|wert| wert.trim().to_uppercase())
                    .unwrap_or_default();
                if teile_name.is_empty() || teile_name == hauptprogramm {
                    continue;
                }
                let Some(zusatz) = teile_name.strip_prefix(&include_anfang) else {
                    continue;
                };
                if zusatz.chars().count() != 3 {
                    continue;
                }
                // Die Includes eines Funktionsbausteins (`U01`, `$01`) werden
                // mit dem Baustein aktiv und haben keinen eigenen Eintrag.
                let bytes = zusatz.as_bytes();
                let ist_baustein_include = matches!(bytes.first(), Some(b'U' | b'$'))
                    && bytes[1..].iter().all(u8::is_ascii_digit);
                if ist_baustein_include {
                    continue;
                }
                let url = fugr::Fund {
                    gruppe: name.clone(),
                    include: teile_name.clone(),
                }
                .sperr_url();
                teile.push(daten::InaktivesObjekt {
                    uri: url,
                    typ: "FUGR/I".to_string(),
                    name: teile_name,
                    eltern_uri: gruppen_url.to_string(),
                    benutzer: system.benutzer.clone(),
                    geloescht: false,
                });
            }
        }

        let tfdir_sql = format!("SELECT funcname FROM tfdir WHERE pname = '{hauptprogramm}'");
        let tfdir = self.freie_abfrage(system, &tfdir_sql, 500).await?;
        let funktionsbausteine: Vec<String> = spalte(&tfdir, "FUNCNAME")
            .map(|stelle| {
                tfdir
                    .zeilen
                    .iter()
                    .filter_map(|zeile| zeile.get(stelle))
                    .map(|wert| wert.trim().to_uppercase())
                    .filter(|wert| !wert.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        if !funktionsbausteine.is_empty() {
            let liste: Vec<String> = funktionsbausteine
                .iter()
                .map(|fm| format!("'{fm}'"))
                .collect();
            let func_sql = format!(
                "SELECT object, obj_name FROM dwinactiv WHERE object = 'FUNC' AND obj_name IN (\
                 {})",
                liste.join(", ")
            );
            if let Ok(func) = self.freie_abfrage(system, &func_sql, 500).await {
                if let Some(stelle) = spalte(&func, "OBJ_NAME") {
                    for zeile in &func.zeilen {
                        let fm = zeile
                            .get(stelle)
                            .map(|wert| wert.trim().to_uppercase())
                            .unwrap_or_default();
                        if fm.is_empty() {
                            continue;
                        }
                        let url = format!("{}/fmodules/{}", gruppen_url, schreiben::url_name(&fm));
                        teile.push(daten::InaktivesObjekt {
                            uri: url,
                            typ: "FUGR/FF".to_string(),
                            name: fm,
                            eltern_uri: gruppen_url.to_string(),
                            benutzer: system.benutzer.clone(),
                            geloescht: false,
                        });
                    }
                }
            }
        }
        Ok(teile)
    }

    /// `abap_create_object`: ein neues Objekt im Kundenpaket anlegen.
    ///
    /// Ein Funktionsbaustein (`FUGR/FF`) ist der einzige Fall mit einem
    /// Behälter: er wird unter seiner Funktionsgruppe angelegt, die es dafür
    /// schon geben muss (Vorgabe 5).
    async fn anlegen(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: AnlegenParam = argumente(roh)?;
        let system = match self.schreiben_erlaubt(p.system.as_deref()) {
            Ok(system) => system,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        // `PROG/I` mit dem Namen eines FUGR-Includes (`L<fugr>F01`) entsteht
        // unter der Gruppe, nicht als freies Include.
        let include_gruppe = fugr::gruppe_aus_name(&p.name)
            .filter(|_| !schreiben::im_kundennamensraum(&p.name))
            .filter(|_| {
                ["PROG/I", "FUGR/I"]
                    .iter()
                    .any(|typ| typ.eq_ignore_ascii_case(p.object_type.trim()))
            });
        let gewuenscht = match include_gruppe {
            Some(_) => "FUGR/I",
            None => p.object_type.as_str(),
        };
        let art = schreiben::anlegbar(gewuenscht).ok_or_else(|| {
            McpError::invalid_params(
                format!(
                    "Die Objektart „{}“ legt dieses Werkzeug nicht an; möglich sind: {}.",
                    p.object_type,
                    schreiben::anlegbare_arten()
                ),
                None,
            )
        })?;
        let name = pflicht(&p.name, "name")?;
        let ist_include = art.typ == "FUGR/I";
        if ist_include && include_gruppe.is_none() {
            return Err(McpError::invalid_params(
                format!(
                    "„{name}“ ist kein Name für ein Include einer Funktionsgruppe: erwartet wird \
                     `L<Gruppe>` und ein Zusatz wie `TOP`, `F01`, `O01` oder `I01`, z. B. \
                     `LZDEMO_FGF01`."
                ),
                None,
            ));
        }
        // Bei einem FUGR-Include zählt die Gruppe, nicht das `L` davor.
        let geprueft = include_gruppe.unwrap_or(name);
        if !schreiben::im_kundennamensraum(geprueft) {
            return Err(McpError::invalid_params(format::namensraum(name), None));
        }

        // Ein Funktionsbaustein oder ein FUGR-Include hängt an seiner Gruppe
        // und liegt in deren Paket; alle anderen Arten brauchen ein Paket.
        let funktionsgruppe = if art.braucht_gruppe {
            let uebergeben = p
                .function_group
                .as_deref()
                .map(str::trim)
                .filter(|gruppe| !gruppe.is_empty());
            if let (Some(uebergeben), Some(aus_name)) = (uebergeben, include_gruppe) {
                if !uebergeben.eq_ignore_ascii_case(aus_name) {
                    return Err(McpError::invalid_params(
                        format!(
                            "Das Include „{name}“ gehört dem Namen nach zur Funktionsgruppe \
                             „{aus_name}“, `functionGroup` nennt aber „{uebergeben}“."
                        ),
                        None,
                    ));
                }
            }
            let gruppe = pflicht(
                include_gruppe.or(uebergeben).unwrap_or_default(),
                "functionGroup",
            )?;
            if !schreiben::im_kundennamensraum(gruppe) {
                return Err(McpError::invalid_params(format::namensraum(gruppe), None));
            }
            self.gruppe_pruefen(&system, gruppe).await?;
            Some(gruppe.to_uppercase())
        } else {
            None
        };
        let paket = if art.braucht_gruppe {
            // Nur zur Anzeige: der Baustein nimmt das Paket der Gruppe.
            p.parent_name.as_deref().map(str::trim).unwrap_or_default()
        } else {
            let paket = pflicht(p.parent_name.as_deref().unwrap_or_default(), "parentName")?;
            if !schreiben::paket_erlaubt(paket) {
                return Err(paket_nicht_erlaubt("Paket", paket));
            }
            paket
        };
        let beschreibung = pflicht(&p.description, "description")?;
        let sprache = sprache(p.language.as_deref())?;

        let rumpf = match &funktionsgruppe {
            Some(gruppe) if ist_include => {
                schreiben::fugr_include_rumpf(name, beschreibung, gruppe)
            }
            Some(gruppe) => schreiben::funktionsbaustein_rumpf(name, beschreibung, gruppe),
            None => {
                schreiben::anlege_rumpf(art, name, paket, beschreibung, &sprache, &system.benutzer)
            }
        };
        let anfrage = mit_transport(
            Anfrage::senden(
                Methode::Post,
                schreiben::anlege_pfad(art, funktionsgruppe.as_deref()),
                rumpf,
            )
            .mit_annahme("application/*")
            .mit_kopf("Content-Type", "application/*"),
            p.transport.as_deref(),
        );

        // Eigene Sitzung, die danach beendet wird: das Anlegen setzt in SAP eine
        // Bearbeitungssperre, die an sie gebunden ist – in der Schreibsitzung
        // bliebe sie für jedes andere Werkzeug stehen (Abnahme F3).
        let sitzung = self.eigene_sitzung(&system, "anlegen").await?;
        let geantwortet = sitzung.anfrage(&anfrage).await;
        self.sitzung_beenden(&system, "anlegen", &sitzung).await;
        let geantwortet = geantwortet.map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        let url = geantwortet
            .ort
            .filter(|ort| !ort.trim().is_empty())
            .unwrap_or_else(|| schreiben::neue_objekt_url(art, name, funktionsgruppe.as_deref()));
        match &funktionsgruppe {
            Some(gruppe) if ist_include => {
                Ok(antwort(format::neues_fugr_include(name, gruppe, &url)))
            }
            Some(gruppe) => Ok(antwort(format::neuer_funktionsbaustein(name, gruppe, &url))),
            None => Ok(antwort(format::neues_objekt(art.typ, name, paket, &url))),
        }
    }

    /// Gibt es diese Funktionsgruppe? Ein Baustein lässt sich nur in einer
    /// vorhandenen Gruppe anlegen – ohne diese Prüfung antwortet SAP mit einer
    /// Meldung, die den Grund nicht nennt.
    async fn gruppe_pruefen(&self, system: &System, gruppe: &str) -> Result<(), McpError> {
        let client = Self::client(system)?;
        let url = schreiben::gruppe_url(gruppe);
        match client
            .anfrage(&Anfrage::holen(&url).mit_annahme("application/*"))
            .await
        {
            Ok(_) => Ok(()),
            Err(fehler) if fehlt_das_ziel(&fehler) => Err(McpError::invalid_params(
                format!(
                    "Die Funktionsgruppe „{gruppe}“ gibt es in {} nicht (ADT meldet „nicht \
                     gefunden“). Bausteine und Includes entstehen nur in einer vorhandenen \
                     Gruppe – erst die Gruppe anlegen (`FUGR/F`). Es wurde nichts angelegt.",
                    system.name
                ),
                None,
            )),
            Err(fehler) => Err(fehler_zu_mcp(system, fehler)),
        }
    }

    /// `abap_set_text_elements`: Textelemente schreiben.
    async fn textelemente_schreiben(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: TextelementeSchreibenParam = argumente(roh)?;
        let system = match self.schreiben_erlaubt(p.system.as_deref()) {
            Ok(system) => system,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let objekt_param = p.objekt_param();
        self.namensraum_pruefen(&objekt_param)?;
        let kategorie = Kategorie::aus_text(&p.category).ok_or_else(|| {
            McpError::invalid_params(
                format!(
                    "`category` muss symbols, selections oder headings sein, nicht „{}“.",
                    p.category
                ),
                None,
            )
        })?;
        let elemente: Vec<schreiben::Element> = p
            .elements
            .iter()
            .map(|element| schreiben::Element {
                id: element.id.clone(),
                text: element.text.clone(),
                max_laenge: element.max_length,
            })
            .collect();
        let rumpf = schreiben::textelemente_rumpf(&elemente, kategorie)
            .map_err(|text| McpError::invalid_params(text, None))?;

        let sitzung = self.sitzung(&system)?;
        let uebergeben = uebergebener_handle(p.lock_handle.as_deref());
        if let Some(handle) = &uebergeben {
            if !self.ist_bekannter_handle(&sitzung, &p.name, &p.object_url, handle) {
                return Err(unbekannter_handle());
            }
        }

        let objekt = self.aufloesen_zum_schreiben(&system, &objekt_param).await?;
        let medientyp = kategorie.medientyp();
        let url = format!(
            "{}/source/{}",
            daten::textelemente_url(&objekt.typ, &objekt.name),
            kategorie.name()
        );
        let sperrung = self
            .handle_besorgen(&sitzung, &system, &objekt, uebergeben)
            .await?;
        let anfrage = mit_transport(
            Anfrage::senden(Methode::Put, url, rumpf)
                .mit_annahme(medientyp.clone())
                .mit_kopf("Content-Type", format!("{medientyp}; charset=UTF-8"))
                .mit_abfrage("lockHandle", sperrung.handle.clone()),
            p.transport.as_deref(),
        );
        let ergebnis = sitzung
            .anfrage(&anfrage)
            .await
            .map(|_| ())
            .map_err(|fehler| fehler_zu_mcp(&system, fehler));
        let freigegeben = if sperrung.selbst_gesperrt {
            self.freigeben(&sitzung, &objekt, &sperrung.handle).await
        } else {
            false
        };
        ergebnis?;
        Ok(antwort(format::textelemente_geschrieben(
            &objekt.name,
            kategorie.name(),
            elemente.len(),
            freigegeben,
        )))
    }

    /// `abap_ddic_get`: eine Domäne oder ein Datenelement als XML (Punkt 6).
    ///
    /// Kein Quelltext, sondern das XML des Objekts – es ist die Vorlage für
    /// `abap_ddic_put`. Gelesen wird mit dem Medientyp der Art als `Accept`,
    /// sonst antwortet ADT mit `406`.
    async fn ddic_lesen(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: DdicParam = argumente(roh)?;
        let system = match self.waehlen(p.system.as_deref()) {
            Ok(system) => system,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let name = pflicht(&p.name, "name")?.to_uppercase();
        let art = ddic_art(&p.object_type)?;
        let url = art.url(&name);

        let client = Self::client(&system)?;
        let geantwortet = client
            .anfrage(&Anfrage::holen(&url).mit_annahme(art.medientyp()))
            .await
            .map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        let max = p.max_zeichen.unwrap_or(MAX_ZEICHEN_STANDARD).max(1) as usize;
        Ok(antwort(format::ddic_get(
            &name,
            art.typ(),
            &url,
            &geantwortet.text,
            max,
        )))
    }

    /// `abap_enhancement_read`: eine BAdI-Implementierung lesen (Punkt 14).
    ///
    /// Nur lesen: ADT kann ein `ENHO`-Objekt weder ändern noch anlegen – ein
    /// `POST` auf `/enhancements/enhoxhb` hinterlässt einen leeren
    /// TADIR-Eintrag. Darum gibt es kein schreibendes Gegenstück.
    async fn erweiterung_lesen(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: ErweiterungParam = argumente(roh)?;
        let system = match self.waehlen(p.system.as_deref()) {
            Ok(system) => system,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let name = pflicht(&p.name, "name")?.to_uppercase();
        let url = format!("{ERWEITERUNGEN}/{}", name.to_lowercase());

        let client = Self::client(&system)?;
        let geantwortet = client
            .anfrage(&Anfrage::holen(&url).mit_annahme(ERWEITERUNG_MEDIENTYP))
            .await
            .map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        let daten = daten::erweiterung(&geantwortet.text)
            .map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        let max = p.max_zeichen.unwrap_or(MAX_ZEICHEN_STANDARD).max(1) as usize;
        Ok(antwort(format::erweiterung(
            &name,
            &url,
            &daten,
            &geantwortet.text,
            max,
        )))
    }

    /// `abap_table_settings`: Datenart, Größenkategorie und Pufferung einer
    /// Tabelle (Punkt 16).
    ///
    /// Der Medientyp dieser Antwort ist **nicht** gesichert; das Werkzeug
    /// fragt darum mit `*/*` und gibt eine unbekannte Form roh aus, statt zu
    /// scheitern.
    async fn tabelleneinstellungen_lesen(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: TabelleneinstellungenParam = argumente(roh)?;
        let system = match self.waehlen(p.system.as_deref()) {
            Ok(system) => system,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let tabelle = pflicht(&p.name, "name")?.to_uppercase();
        let url = format!("{TABELLENEINSTELLUNGEN}/{}", tabelle.to_lowercase());

        let client = Self::client(&system)?;
        let geantwortet = client
            .anfrage(&Anfrage::holen(&url).mit_annahme("*/*"))
            .await
            .map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        let daten = daten::tabelleneinstellungen(&geantwortet.text, &tabelle)
            .map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        let max = p.max_zeichen.unwrap_or(MAX_ZEICHEN_STANDARD).max(1) as usize;
        Ok(antwort(format::tabelleneinstellungen(
            &daten,
            &url,
            &geantwortet.text,
            max,
        )))
    }

    /// `abap_bsp_read`: BSP-/UI5-Dateien lesen (Punkt 17).
    ///
    /// Ohne `path` die Ordnerliste der App, mit `path` eine Datei. Nur lesen.
    async fn bsp_lesen(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: BspParam = argumente(roh)?;
        let system = match self.waehlen(p.system.as_deref()) {
            Ok(system) => system,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let app = pflicht(&p.app, "app")?;
        let datei = p
            .path
            .as_deref()
            .map(str::trim)
            .filter(|pfad| !pfad.is_empty());
        let url =
            crate::bsp::adresse(app, datei).map_err(|text| McpError::invalid_params(text, None))?;

        let client = Self::client(&system)?;
        let geantwortet = client
            .anfrage(&Anfrage::holen(&url).mit_annahme("*/*"))
            .await
            .map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        let max = p.max_zeichen.unwrap_or(MAX_ZEICHEN_STANDARD).max(1) as usize;
        let text = match datei {
            Some(pfad) => format::bsp_datei(app, pfad, &url, &geantwortet.text, max),
            None => {
                let eintraege = daten::dateiliste(&geantwortet.text).unwrap_or_default();
                format::bsp_liste(app, &url, &eintraege, &geantwortet.text, max)
            }
        };
        Ok(antwort(text))
    }

    /// `abap_adt_get`: ein allgemeiner lesender ADT-Aufruf (Punkt 18).
    ///
    /// Die Rückfallebene für alles, was kein eigenes Werkzeug hat. **Nur GET** –
    /// es gibt keinen Parameter, der daraus ein POST/PUT/DELETE macht –, und
    /// nur unterhalb von `/sap/bc/adt/`. Die Adressprüfung des Clients bleibt
    /// unangetastet: sie prüft dieselbe Adresse noch einmal.
    async fn adt_holen(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: AdtGetParam = argumente(roh)?;
        let system = match self.waehlen(p.system.as_deref()) {
            Ok(system) => system,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let pfad = adt_pfad(pflicht(&p.path, "path")?)?;
        let mut anfrage = Anfrage::holen(&pfad).mit_annahme(annahme(p.accept.as_deref())?);
        for (name, wert) in &p.query {
            let name = adt_query_teil(name, "query")?;
            let wert = adt_query_teil(wert, "query")?;
            anfrage = anfrage.mit_abfrage(name, wert);
        }

        let client = Self::client(&system)?;
        let geantwortet = client
            .anfrage(&anfrage)
            .await
            .map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        // Eine HTML-Seite sagt einem Agenten nichts; XML und Quelltext bleiben
        // unangetastet, dort ist `<` Struktur und kein Markup.
        let inhalt = if crate::adt::html::ist_html(&geantwortet.text) {
            crate::adt::html::text(&geantwortet.text)
        } else {
            geantwortet.text.clone()
        };
        let max = p.max_zeichen.unwrap_or(MAX_ZEICHEN_STANDARD).max(1) as usize;
        Ok(antwort(format::adt_get(
            &anfrage.pfad,
            &anfrage.abfrage,
            &inhalt,
            max,
        )))
    }

    /// `abap_ddic_put`: Domäne oder Datenelement als XML schreiben (Punkt 6).
    ///
    /// Reihenfolge der Vorgabe: Sperre auf die **Objekt-URL** → `PUT` mit dem
    /// Medientyp der Art und `lockHandle`/`corrNr` → entsperren (auch wenn das
    /// Schreiben scheitert) → aktivieren. Vorher prüft [`ddic::pruefen`] die
    /// Grenzen, die SAP sonst still abschneidet.
    async fn ddic_schreiben(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: DdicPutParam = argumente(roh)?;
        let system = match self.schreiben_erlaubt(p.system.as_deref()) {
            Ok(system) => system,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let name = pflicht(&p.name, "name")?.to_uppercase();
        if !schreiben::im_kundennamensraum(&name) {
            return Err(McpError::invalid_params(format::namensraum(&name), None));
        }
        let art = ddic_art(&p.object_type)?;
        // Vor jeder Anfrage: SAP würde Festwert und Bezeichner still kürzen.
        ddic::pruefen(&p.xml).map_err(|text| McpError::invalid_params(text, None))?;

        let url = art.url(&name);
        let objekt = Objekt {
            name: name.clone(),
            typ: art.typ().to_string(),
            objekt_url: url.clone(),
            ..Objekt::default()
        };

        let sitzung = self.sitzung(&system)?;
        let uebergeben = uebergebener_handle(p.lock_handle.as_deref());
        if let Some(handle) = &uebergeben {
            let (name_opt, url_opt) = (Some(name.clone()), Some(url.clone()));
            if !self.ist_bekannter_handle(&sitzung, &name_opt, &url_opt, handle) {
                return Err(unbekannter_handle());
            }
        }

        let sperrung = self
            .handle_besorgen(&sitzung, &system, &objekt, uebergeben)
            .await?;
        let auftrag = self
            .auftrag(&system, p.transport.as_deref(), sperrung.auftrag.as_deref())
            .await;
        let anfrage = mit_transport(
            Anfrage::senden(Methode::Put, url.clone(), p.xml.clone())
                .mit_annahme(art.medientyp())
                .mit_kopf("Content-Type", art.medientyp())
                .mit_abfrage("lockHandle", sperrung.handle.clone()),
            auftrag.as_deref(),
        );
        let ergebnis = sitzung
            .anfrage(&anfrage)
            .await
            .map(|_| ())
            .map_err(|fehler| fehler_zu_mcp(&system, fehler));
        // Wie `finally`: die selbst geholte Sperre geht zurück, auch wenn das
        // Schreiben scheitert.
        let freigegeben = if sperrung.selbst_gesperrt {
            self.freigeben(&sitzung, &objekt, &sperrung.handle).await
        } else {
            false
        };
        ergebnis?;

        // Erst aktiv wird aus dem XML ein gültiges DDIC-Objekt.
        let rumpf = schreiben::aktivierung_rumpf(&url, &name, "");
        let geantwortet = sitzung
            .anfrage(
                &Anfrage::senden(Methode::Post, AKTIVIERUNG, rumpf)
                    .mit_annahme("application/*")
                    .mit_kopf("Content-Type", "application/xml")
                    .mit_abfrage("method", "activate")
                    .mit_abfrage("preauditRequested", "true"),
            )
            .await;
        let (aktivierung, aktivierungsfehler) = match geantwortet {
            Ok(geantwortet) => (daten::aktivierung(&geantwortet.text).ok(), None),
            // Geschrieben ist geschrieben: der Fehler der Aktivierung steht in
            // der Antwort und macht den Schreibvorgang nicht ungeschehen.
            Err(fehler) => (None, Some(fehler.to_string())),
        };
        Ok(antwort(format::ddic_geschrieben(
            &format::DdicGeschrieben {
                name: &name,
                art: art.typ(),
                url: &url,
                zeichen: p.xml.chars().count(),
                freigegeben,
                auftrag: auftrag.as_deref(),
                aktivierung: aktivierung.as_ref(),
                aktivierungsfehler: aktivierungsfehler.as_deref(),
            },
        )))
    }

    /// `abap_messageclass_read`: eine Nachrichtenklasse mit ihren Nachrichten.
    async fn meldungsklasse_lesen(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: MeldungsklasseParam = argumente(roh)?;
        let system = match self.waehlen(p.system.as_deref()) {
            Ok(system) => system,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let name = pflicht(&p.name, "name")?.to_uppercase();
        let url = meldungen::url(&name);

        let client = Self::client(&system)?;
        let gelesen = client
            .anfrage(&Anfrage::holen(&url).mit_annahme(meldungen::MEDIENTYP))
            .await;
        let inhalt = match gelesen {
            Ok(geantwortet) => geantwortet.text,
            // Eine fehlende Klasse ist eine Auskunft, kein Fehler.
            Err(fehler) if fehlt_das_ziel(&fehler) => {
                return Ok(antwort(format::meldungsklasse_fehlt(&name)))
            }
            Err(fehler) => return Err(fehler_zu_mcp(&system, fehler)),
        };
        let klasse =
            daten::meldungsklasse(&inhalt).map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        Ok(antwort(format::meldungsklasse(&klasse)))
    }

    /// `abap_messageclass_create`: eine Nachrichtenklasse anlegen (Punkt 9).
    async fn meldungsklasse_anlegen(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: MeldungsklasseAnlegenParam = argumente(roh)?;
        let system = match self.schreiben_erlaubt(p.system.as_deref()) {
            Ok(system) => system,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let name = pflicht(&p.name, "name")?.to_uppercase();
        if !schreiben::im_kundennamensraum(&name) {
            return Err(McpError::invalid_params(format::namensraum(&name), None));
        }
        let paket = pflicht(&p.package, "package")?;
        if !schreiben::paket_erlaubt(paket) {
            return Err(paket_nicht_erlaubt("Paket", paket));
        }
        let beschreibung = pflicht(&p.description, "description")?;
        let sprache = sprache(p.language.as_deref())?;

        let rumpf = meldungen::anlege_rumpf(&name, paket, beschreibung, &sprache);
        let anfrage = mit_transport(
            Anfrage::senden(Methode::Post, meldungen::PFAD, rumpf)
                .mit_annahme(meldungen::MEDIENTYP)
                .mit_kopf("Content-Type", meldungen::MEDIENTYP),
            p.transport.as_deref(),
        );

        // Eigene Sitzung: das Anlegen setzt in SAP eine Bearbeitungssperre, die
        // an diese Sitzung gebunden ist. Sie wird darum **beendet**, bevor die
        // Antwort hinausgeht – sonst antwortet SAP einem späteren
        // `abap_messages_set` mit „User … is currently editing …“ (Abnahme F3).
        let sitzung = self.eigene_sitzung(&system, "meldungen").await?;
        let geantwortet = sitzung.anfrage(&anfrage).await;
        self.sitzung_beenden(&system, "meldungen", &sitzung).await;
        let geantwortet = geantwortet.map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        let url = geantwortet
            .ort
            .filter(|ort| !ort.trim().is_empty())
            .unwrap_or_else(|| meldungen::url(&name));
        Ok(antwort(format::meldungsklasse_angelegt(&name, paket, &url)))
    }

    /// `abap_messages_set`: Nachrichten anlegen oder ändern (Punkt 9).
    ///
    /// Reihenfolge der Vorgabe: **neue** stateful Sitzung → XML lesen →
    /// Nachrichten einsetzen → Sperre → `PUT` → entsperren. Ein Löschen gibt es
    /// nicht: `PUT` ergänzt und ändert, was fehlt bleibt stehen.
    async fn nachrichten_setzen(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: MeldungenSetzenParam = argumente(roh)?;
        let system = match self.schreiben_erlaubt(p.system.as_deref()) {
            Ok(system) => system,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let name = pflicht(&p.name, "name")?.to_uppercase();
        if !schreiben::im_kundennamensraum(&name) {
            return Err(McpError::invalid_params(format::namensraum(&name), None));
        }
        if p.messages.is_empty() {
            return Err(McpError::invalid_params(
                "Es wurde keine Nachricht übergeben (`messages` ist leer).".to_string(),
                None,
            ));
        }
        // Vor jeder Anfrage: Nummer dreistellig, Text höchstens 73 Zeichen.
        let mut nachrichten = Vec::with_capacity(p.messages.len());
        for eintrag in &p.messages {
            nachrichten.push(daten::Nachricht {
                nummer: meldungen::nummer(&eintrag.number)
                    .map_err(|text| McpError::invalid_params(text, None))?,
                text: meldungen::text(&eintrag.text)
                    .map_err(|text| McpError::invalid_params(text, None))?,
                selbsterklaerend: eintrag.self_explanatory.unwrap_or(false),
            });
        }

        let url = meldungen::url(&name);
        let objekt = Objekt {
            name: name.clone(),
            typ: "MSAG/N".to_string(),
            objekt_url: url.clone(),
            ..Objekt::default()
        };
        // Mit übergebenem Handle wird in der **Schreibsitzung** gearbeitet, denn
        // dort liegt die Sperre aus `abap_lock`. Ohne Handle in einer frischen
        // Sitzung: in der Sitzung, die die Klasse angelegt hat, antwortet SAP mit
        // „currently editing“.
        let uebergeben = uebergebener_handle(p.lock_handle.as_deref());
        // Ohne Handle arbeitet dieser Aufruf in einer **eigenen** Sitzung, die
        // danach wieder beendet wird (Abnahme F3).
        let eigene = uebergeben.is_none();
        let sitzung = match &uebergeben {
            Some(handle) => {
                let sitzung = self.sitzung(&system)?;
                let (name_opt, url_opt) = (Some(name.clone()), Some(url.clone()));
                if !self.ist_bekannter_handle(&sitzung, &name_opt, &url_opt, handle) {
                    return Err(unbekannter_handle());
                }
                sitzung
            }
            None => self.eigene_sitzung(&system, "meldungen").await?,
        };

        let gelesen = sitzung
            .anfrage(&Anfrage::holen(&url).mit_annahme(meldungen::MEDIENTYP))
            .await;
        // Es wurde nichts geschrieben: das ist ein Fehler, kein Hinweis – sonst
        // hält der Agent die Nachrichten für gesetzt.
        let vorbereitet = match gelesen {
            Ok(geantwortet) => meldungen::setzen(&geantwortet.text, &nachrichten)
                .map_err(|text| McpError::invalid_params(text, None)),
            Err(fehler) if fehlt_das_ziel(&fehler) => Err(McpError::invalid_params(
                format!(
                    "{} Es wurde nichts geschrieben.",
                    format::meldungsklasse_fehlt(&name)
                ),
                None,
            )),
            Err(fehler) => Err(fehler_zu_mcp(&system, fehler)),
        };
        let vorbereitet = match vorbereitet {
            Ok(neu) => self
                .handle_besorgen(&sitzung, &system, &objekt, uebergeben)
                .await
                .map(|sperrung| (neu, sperrung)),
            Err(fehler) => Err(fehler),
        };
        let (neu, sperrung) = match vorbereitet {
            Ok(beides) => beides,
            Err(fehler) => {
                // Auch ein Abbruch beendet die eigene Sitzung.
                if eigene {
                    self.sitzung_beenden(&system, "meldungen", &sitzung).await;
                }
                return Err(fehler);
            }
        };
        let auftrag = self
            .auftrag(&system, p.transport.as_deref(), sperrung.auftrag.as_deref())
            .await;
        let anfrage = mit_transport(
            Anfrage::senden(Methode::Put, url.clone(), neu)
                .mit_annahme(meldungen::MEDIENTYP)
                .mit_kopf("Content-Type", meldungen::MEDIENTYP)
                .mit_abfrage("lockHandle", sperrung.handle.clone()),
            auftrag.as_deref(),
        );
        let ergebnis = sitzung
            .anfrage(&anfrage)
            .await
            .map(|_| ())
            .map_err(|fehler| fehler_zu_mcp(&system, fehler));
        let freigegeben = if sperrung.selbst_gesperrt {
            self.freigeben(&sitzung, &objekt, &sperrung.handle).await
        } else {
            false
        };
        // Ohne übergebenen Handle war das eine **eigene** Sitzung; sie wird
        // beendet wie beim Anlegen (Abnahme F3). Mit `lockHandle` bleibt die
        // Schreibsitzung offen – dort liegen die Locks des Agenten.
        if eigene {
            self.sitzung_beenden(&system, "meldungen", &sitzung).await;
        }
        ergebnis?;
        Ok(antwort(format::meldungen_gesetzt(
            &name,
            &nachrichten,
            freigegeben,
            auftrag.as_deref(),
        )))
    }

    /// `abap_package_create`: ein Paket anlegen (Vorgabe 10).
    ///
    /// Drei Fälle unterscheidet die Vorgabe:
    ///
    /// - **lokal** (`$…`, und alles unter einem lokalen Paket): Komponente
    ///   `LOCAL`, keine Transportschicht, `recordChanges="false"`, kein Auftrag.
    /// - **transportierbar**: `recordChanges="true"` – ohne das antwortet SAP
    ///   „Change recording must be activated“; Komponente und Schicht kommen aus
    ///   dem Oberpaket, wenn sie nicht übergeben werden.
    /// - **Hauptpaket** (`main`): nimmt nur Unterpakete auf; die Aufzeichnung
    ///   steht trotzdem auf `true`, weil es dieselbe Transportregel trifft.
    async fn paket_anlegen(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: PaketParam = argumente(roh)?;
        let system = match self.schreiben_erlaubt(p.system.as_deref()) {
            Ok(system) => system,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let name = pflicht(&p.name, "name")?.to_uppercase();
        if !paket::name_erlaubt(&name) {
            return Err(McpError::invalid_params(
                format!(
                    "Das Paket „{name}“ legt dieses Werkzeug nicht an – erlaubt sind lokale Pakete \
                     ($…) und Kundenpakete (Z*, Y*, /…/)."
                ),
                None,
            ));
        }
        let oberpaket = pflicht(&p.super_package, "superPackage")?.to_uppercase();
        // Ein Hochkomma würde die TDEVC-Abfrage umbauen; in einem Paketnamen hat
        // es ohnehin nichts verloren.
        if oberpaket.contains('\'') {
            return Err(McpError::invalid_params(
                format!("Der Paketname „{oberpaket}“ ist kein gültiger Paketname."),
                None,
            ));
        }
        if !schreiben::paket_erlaubt(&oberpaket) {
            return Err(paket_nicht_erlaubt("Oberpaket", &oberpaket));
        }
        let art = paket::Art::aus_text(p.package_type.as_deref())
            .map_err(|text| McpError::invalid_params(text, None))?;
        let beschreibung = pflicht(&p.description, "description")?;
        let sprache = sprache(p.language.as_deref())?;

        // Ein Paket unter `$…` ist selbst lokal: SAP nimmt dort keinen Transport.
        let lokal = paket::ist_lokal(&name) || paket::ist_lokal(&oberpaket);
        let (komponente, schicht) = if lokal {
            (paket::LOKAL.to_string(), String::new())
        } else {
            let mut komponente = wert_oder_leer(p.software_component.as_deref());
            let mut schicht = wert_oder_leer(p.transport_layer.as_deref());
            if komponente.is_empty() || schicht.is_empty() {
                // Standardwerte des Oberpakets (Vorgabe 10).
                let (aus_tdevc_komponente, aus_tdevc_schicht) =
                    self.tdevc_werte(&system, &oberpaket).await;
                if komponente.is_empty() {
                    komponente = aus_tdevc_komponente;
                }
                if schicht.is_empty() {
                    schicht = aus_tdevc_schicht;
                }
            }
            if komponente.is_empty() {
                return Err(McpError::invalid_params(
                    format!(
                        "Die Softwarekomponente fehlt: `TDEVC` führt für das Oberpaket \
                         „{oberpaket}“ keine `DLVUNIT`. Bitte `softwareComponent` übergeben \
                         (z. B. `HOME`). Es wurde nichts angelegt."
                    ),
                    None,
                ));
            }
            (komponente, schicht)
        };
        // `recordChanges="true"` gilt für jedes transportierbare Paket – ohne
        // das antwortet SAP „Change recording must be activated“ (Vorgabe 10).
        let aufzeichnen = !lokal;

        let rumpf = paket::rumpf(&paket::Angaben {
            name: &name,
            beschreibung,
            oberpaket: &oberpaket,
            art,
            komponente: &komponente,
            schicht: &schicht,
            sprache: &sprache,
            verantwortlich: &system.benutzer,
            aenderungen_aufzeichnen: aufzeichnen,
        });
        let anfrage = Anfrage::senden(Methode::Post, paket::PFAD, rumpf)
            .mit_annahme(paket::MEDIENTYP)
            .mit_kopf("Content-Type", paket::MEDIENTYP);
        // Ein lokales Paket wird nicht transportiert, also gibt es auch keinen
        // Auftrag (`corrNr`).
        let anfrage = if lokal {
            anfrage
        } else {
            mit_transport(anfrage, p.transport.as_deref())
        };

        // Eigene Sitzung wie beim Anlegen von Objekten: sie wird gleich wieder
        // geschlossen, damit keine Bearbeitungssperre an ihr hängen bleibt
        // (Abnahme F3).
        let sitzung = self.eigene_sitzung(&system, "pakete").await?;
        let geantwortet = sitzung.anfrage(&anfrage).await;
        self.sitzung_beenden(&system, "pakete", &sitzung).await;
        let geantwortet = geantwortet.map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        let url = geantwortet
            .ort
            .filter(|ort| !ort.trim().is_empty())
            .unwrap_or_else(|| paket::url(&name));
        Ok(antwort(format::paket_angelegt(&format::PaketAngelegt {
            name: &name,
            oberpaket: &oberpaket,
            art: art.name(),
            komponente: &komponente,
            schicht: &schicht,
            lokal,
            aufzeichnen,
            url: &url,
            // Ein lokales Paket wird nicht transportiert – der Auftrag wäre
            // eine falsche Auskunft.
            auftrag: if lokal { None } else { p.transport.as_deref() },
        })))
    }

    /// `abap_change_package`: ein Objekt in ein anderes Paket verschieben
    /// (Vorgabe 11).
    ///
    /// Drei `POST` auf `/sap/bc/adt/refactorings` in **einer** stateful
    /// Sitzung: `evaluate` → Entwurf umschreiben → `preview` → `execute`.
    /// Danach entscheidet TADIR (`DEVCLASS`), ob das Objekt wirklich umgehängt
    /// ist – ein `200` allein beweist es nicht.
    async fn paket_wechseln(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: PaketwechselParam = argumente(roh)?;
        let system = match self.schreiben_erlaubt(p.system.as_deref()) {
            Ok(system) => system,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        let objekt_param = p.objekt_param();
        self.namensraum_pruefen(&objekt_param)?;
        let neues_paket = pflicht(&p.new_package, "newPackage")?.to_uppercase();
        if !schreiben::paket_erlaubt(&neues_paket) {
            return Err(paket_nicht_erlaubt("Zielpaket", &neues_paket));
        }

        let objekt = self.aufloesen_zum_schreiben(&system, &objekt_param).await?;
        // Nicht jedes Objekt lässt sich per Refactoring verschieben.
        if !refactoring::umhaengbar(&objekt.typ) {
            return Err(McpError::invalid_params(
                refactoring::nicht_umhaengbar(&objekt.typ),
                None,
            ));
        }
        // Das Quellpaket muss ebenfalls im Kundennamensraum liegen.
        if !schreiben::paket_erlaubt(&objekt.paket) {
            return Err(McpError::invalid_params(
                format!(
                    "Das Objekt liegt im Paket „{}“ – das ist kein Kundenpaket. Ein Objekt im \
                     SAP-Standard verschiebt dieses Werkzeug nicht.",
                    objekt.paket
                ),
                None,
            ));
        }
        if objekt.paket.eq_ignore_ascii_case(&neues_paket) {
            return Err(McpError::invalid_params(
                format!("{} liegt schon im Paket {neues_paket}.", objekt.name),
                None,
            ));
        }

        let sitzung = self.sitzung(&system)?;
        let auftrag = p
            .transport
            .as_deref()
            .map(str::trim)
            .filter(|auftrag| !auftrag.is_empty())
            .map(str::to_uppercase);
        // 1. evaluate: SAP baut den Entwurf für das Verschieben.
        let rumpf =
            refactoring::rumpf(&objekt.name, &objekt.typ, &objekt.objekt_url, &objekt.paket);
        let entwurf = sitzung
            .anfrage(&refactoring_anfrage(
                "evaluate",
                Some(&objekt.objekt_url),
                rumpf,
            ))
            .await
            .map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        // 2. Ziel und Auftrag in den Entwurf setzen.
        let umgebaut = refactoring::umhaengen(&entwurf.text, &neues_paket, auftrag.as_deref())
            .map_err(|text| McpError::internal_error(format!("{}: {text}", system.name), None))?;
        // 3. preview mit dem umgebauten Entwurf.
        let vorschau = sitzung
            .anfrage(&refactoring_anfrage("preview", None, umgebaut.xml.clone()))
            .await
            .map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        // 4. execute mit der Antwort der Vorschau – so, wie SAP sie gibt.
        sitzung
            .anfrage(&refactoring_anfrage("execute", None, vorschau.text.clone()))
            .await
            .map_err(|fehler| fehler_zu_mcp(&system, fehler))?;

        // 5. Erst TADIR entscheidet, ob das Objekt wirklich umgehängt ist.
        //    Lässt sich die Prüfung nicht ausführen, ist der Wechsel nicht
        //    belegt – und ein unbelegter Erfolg ist ein Fehler.
        let nachher = match self.tadir_wert(&system, &objekt, "DEVCLASS").await {
            Ok(Some(paket)) if paket.eq_ignore_ascii_case(&neues_paket) => paket,
            Ok(Some(paket)) => {
                return Err(McpError::internal_error(
                    format!(
                        "{} hat den Wechsel mit `execute` beantwortet, aber TADIR führt „{}“ \
                         weiter im Paket {paket} statt in {neues_paket}. Bitte mit abap_query \
                         (`SELECT devclass FROM tadir WHERE obj_name = '{}'`) nachsehen (Grund \
                         oft: das Objekt steckt noch in einem offenen Auftrag).",
                        system.name, objekt.name, objekt.name
                    ),
                    None,
                ))
            }
            Ok(None) => {
                return Err(McpError::internal_error(
                    format!(
                        "Für „{}“ hat TADIR keinen Eintrag geliefert – ob das Objekt im Paket \
                         {neues_paket} liegt, ist damit nicht belegt. Bitte mit abap_query ein \
                         SELECT auf tadir schicken.",
                        objekt.name
                    ),
                    None,
                ))
            }
            Err(grund) => {
                return Err(McpError::internal_error(
                    format!(
                        "{}: die Prüfung über TADIR ist nach dem Wechsel von „{}“ gescheitert: \
                         {grund} – ob das Objekt in {neues_paket} liegt, ist damit nicht belegt.",
                        system.name, objekt.name
                    ),
                    None,
                ))
            }
        };

        Ok(antwort(format::paket_gewechselt(
            &format::PaketGewechselt {
                name: &objekt.name,
                altes_paket: &objekt.paket,
                neues_paket: &nachher,
                url: &objekt.objekt_url,
                auftrag: auftrag.as_deref(),
                pakete: umgebaut.pakete,
                transport_gesetzt: umgebaut.transport_gesetzt,
            },
        )))
    }

    /// Softwarekomponente und Transportschicht des Oberpakets (`TDEVC`).
    ///
    /// Kein Fehler, wenn die Abfrage nicht geht: dann bleibt es leer und der
    /// Agent muss die Werte übergeben. Gelesen wird ohne Sitzung, damit ein
    /// Lesefehler den Anlegevorgang nicht stört.
    async fn tdevc_werte(&self, system: &System, oberpaket: &str) -> (String, String) {
        let Ok(abfrage) = self
            .freie_abfrage(system, &crate::sql::tdevc_abfrage(oberpaket), 1)
            .await
        else {
            tracing::debug!(
                system = %system.name,
                paket = %oberpaket,
                "TDEVC nicht gelesen"
            );
            return (String::new(), String::new());
        };
        paket::werte(&abfrage)
    }

    /// Eine **eigene** Sitzung für einen Vorgang neben der Schreibsitzung.
    ///
    /// Sie liegt unter `<system>#<rolle>` in der Tabelle, und eine frühere
    /// Sitzung unter diesem Schlüssel wird entsorgt (ihre Locks gibt sie frei).
    /// Anlegende Werkzeuge beenden sie danach wieder
    /// ([`AbapServer::sitzung_beenden`]) – siehe [`Sitzung::beenden`].
    async fn eigene_sitzung(&self, system: &System, rolle: &str) -> Result<Arc<Sitzung>, McpError> {
        let schluessel = format!("{}#{rolle}", system.name);
        self.sitzungen
            .frische(&schluessel, system)
            .await
            .map_err(|fehler| fehler_zu_mcp(system, fehler))
    }

    /// Eine eigene Sitzung wieder schließen (Abnahme F3).
    ///
    /// **Serverseitig**, nicht nur die Kekse vergessen: ein Anlegen setzt eine
    /// Bearbeitungssperre, die an die Sitzung gebunden ist, in der angelegt
    /// wurde. Bleibt die Sitzung offen, antwortet SAP jeder anderen Sitzung mit
    /// „User … is currently editing …“ – genau das ist in der Abnahme passiert.
    ///
    /// Ein Fehler beim Beenden ist **kein** Fehler des Werkzeugs: der Vorgang
    /// ist fertig, das Beenden ist Aufräumen. Der Grund geht ins Log, die
    /// Sitzung bleibt in der Tabelle und gibt ihre Locks beim Prozessende frei.
    async fn sitzung_beenden(&self, system: &System, _rolle: &str, sitzung: &Arc<Sitzung>) {
        match sitzung.beenden().await {
            Ok(()) => self.sitzungen.entlassen_sitzung(sitzung),
            Err(fehler) => tracing::warn!(
                system = %system.name,
                "Sitzung nach dem Anlegen nicht beendet: {fehler}"
            ),
        }
    }

    /// `abap_classrun`: eigenen ABAP-Code ausführen (Punkt 1 der Vorgabe).
    ///
    /// Der Lauf hängt am **eigenen** Schalter „Ausführen“ und nicht an
    /// „Schreiben“: der Code läuft mit den Rechten des Benutzers und kann
    /// alles ändern, auch wenn niemand Quelltext schreiben darf. Vor dem Lauf
    /// wird geprüft, ob das System den Dienst überhaupt anbietet.
    async fn klassenlauf(&self, roh: Option<JsonObject>) -> Ergebnis {
        let p: KlassenlaufParam = argumente(roh)?;
        let system = match self.ausfuehren_erlaubt(p.system.as_deref()) {
            Ok(system) => system,
            Err(ohne) => return ohne.in_ergebnis(),
        };
        // Groß geschrieben: ADT nimmt den Namen so, und SAP-Objekte heißen so.
        let name = pflicht(&p.name, "name")?.to_uppercase();
        if !schreiben::im_kundennamensraum(&name) {
            return Err(McpError::invalid_params(format::namensraum(&name), None));
        }

        let client = Self::client(&system)?;
        self.klassenlauf_pruefen(&client, &system).await?;
        let geantwortet = client
            .anfrage(
                // Kein Rumpf: die Klasse steht in der Adresse.
                &Anfrage::ohne_inhalt(Methode::Post, format!("{KLASSENLAUF}/{name}"))
                    .mit_annahme("text/plain"),
            )
            .await
            .map_err(|fehler| fehler_zu_mcp(&system, fehler))?;
        let max_zeichen = p.max_zeichen.unwrap_or(MAX_ZEICHEN_STANDARD).max(1) as usize;
        Ok(antwort(format::klassenlauf(
            &name,
            &geantwortet.text,
            max_zeichen,
        )))
    }

    /// Steht `…/oo/classrun` im Discovery-Dokument dieses Systems?
    ///
    /// Fehlt der Dienst (Release ohne `IF_OO_ADT_CLASSRUN`, oder in der SICF
    /// gesperrt), sagt die Antwort das – statt eines nackten `404` mitten im
    /// Lauf. Gelesen wird das vollständige Discovery-Dokument; antwortet es
    /// nicht, ist die Core-Discovery die Rückfallebene (ältere Releases führen
    /// nur die).
    async fn klassenlauf_pruefen(&self, client: &Client, system: &System) -> Result<(), McpError> {
        let (pfad, xml) = match client.holen(&Anfrage::holen(ADT_DISCOVERY)).await {
            Ok(xml) => (ADT_DISCOVERY, xml),
            Err(fehler) => {
                tracing::debug!(
                    system = %system.name,
                    "Discovery nicht gelesen, Rückfallebene: {fehler}"
                );
                let xml = client
                    .holen(&Anfrage::holen(DISCOVERY))
                    .await
                    .map_err(|zweiter| fehler_zu_mcp(system, zweiter))?;
                (DISCOVERY, xml)
            }
        };
        let vorhanden = daten::discovery_hat(&xml, KLASSENLAUF)
            .map_err(|fehler| fehler_zu_mcp(system, fehler))?;
        if vorhanden {
            return Ok(());
        }
        Err(McpError::internal_error(
            format!(
                "{} bietet `{KLASSENLAUF}` nicht an: der Dienst fehlt im Discovery-Dokument \
                 ({pfad}). Das System kennt `IF_OO_ADT_CLASSRUN` dann nicht, oder der Dienst ist \
                 in der SICF gesperrt – bitte auf dem System prüfen. Es wurde nichts ausgeführt.",
                system.name
            ),
            None,
        ))
    }

    /// Das System – aber nur, wenn der Schalter „Ausführen“ an ist.
    ///
    /// Aus heißt: der Hinweis kommt **ohne** Anfrage an SAP. Der Schalter hängt
    /// ausdrücklich nicht an „Schreiben“.
    fn ausfuehren_erlaubt(&self, name: Option<&str>) -> Result<System, OhneProfil> {
        let system = self.waehlen(name)?;
        if !system.ausfuehren_erlaubt() {
            return Err(OhneProfil::Hinweis(antwort(format::ausfuehren_aus(
                &system.name,
            ))));
        }
        Ok(system)
    }

    /// Das System – aber nur, wenn der Schalter „schreiben“ an ist.
    ///
    /// Ist er aus, kommt der Hinweis **ohne** Anfrage an SAP.
    fn schreiben_erlaubt(&self, name: Option<&str>) -> Result<System, OhneProfil> {
        let system = self.waehlen(name)?;
        if !system.schreiben_erlaubt() {
            return Err(OhneProfil::Hinweis(antwort(format::schreiben_aus(
                &system.name,
            ))));
        }
        Ok(system)
    }

    /// Der Objektname im Kundennamensraum – ohne Anfrage an SAP geprüft.
    ///
    /// **Jede** Angabe muss passen: `name` und der Name aus `objectUrl`. Sonst
    /// ließe sich mit `name: "ZFOO"` plus `objectUrl` auf ein SAP-Objekt die
    /// Regel umgehen (geschrieben wird an die URL).
    fn namensraum_pruefen(&self, p: &ObjektParam) -> Result<(), McpError> {
        let namen = namen_ohne_anfrage(p.name.as_deref(), p.object_url.as_deref());
        if namen.is_empty() {
            return Err(McpError::invalid_params(
                "Bitte `name` oder `objectUrl` angeben.".to_string(),
                None,
            ));
        }
        for name in namen {
            if !schreiben::im_kundennamensraum(&name) {
                return Err(McpError::invalid_params(format::namensraum(&name), None));
            }
        }
        Ok(())
    }

    /// Auflösen für einen Schreibvorgang: nur ein **exakter** Treffer zählt
    /// (kein „erster Treffer“), und der Name, den SAP für das Objekt meldet,
    /// muss ebenfalls im Kundennamensraum liegen.
    async fn aufloesen_zum_schreiben(
        &self,
        system: &System,
        p: &ObjektParam,
    ) -> Result<Objekt, McpError> {
        // Eine Include- oder Quelltext-Adresse gehört zum Objekt: gesperrt und
        // geschrieben wird am Objekt, nicht an seinem Include (Vorgabe 2, 7).
        let mut p = p.clone();
        if let Some(url) = p
            .object_url
            .as_deref()
            .map(str::trim)
            .filter(|u| !u.is_empty())
        {
            p.object_url = Some(teile::objekt_url(url));
        }
        let objekt = self.aufloesen(system, &p).await?;
        let gemeldet = [
            Some(objekt.name.clone()),
            schreiben::name_aus_url(&objekt.objekt_url),
        ];
        for name in gemeldet.into_iter().flatten() {
            if !schreiben::im_kundennamensraum(fugr::namensraum_name(&name)) {
                return Err(McpError::invalid_params(format::namensraum(&name), None));
            }
        }
        if let Some(gesucht) = p.name.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
            if p.object_url
                .as_deref()
                .map(str::trim)
                .unwrap_or("")
                .is_empty()
                && !objekt.name.eq_ignore_ascii_case(gesucht)
            {
                return Err(McpError::invalid_params(
                    format!(
                        "„{gesucht}“ ist nicht eindeutig gefunden (SAP meldet „{}“) – bitte \
                         `objectUrl` angeben.",
                        objekt.name
                    ),
                    None,
                ));
            }
        }
        Ok(objekt)
    }

    /// Der Handle für einen Schreibvorgang: der bereits geprüfte übergebene
    /// oder ein frisch geholter. Dazu der Transportauftrag, den SAP beim
    /// Sperren meldet (`CORRNR`), falls das Objekt schon in einem steckt.
    async fn handle_besorgen(
        &self,
        sitzung: &Sitzung,
        system: &System,
        objekt: &Objekt,
        uebergeben: Option<String>,
    ) -> Result<Sperrung, McpError> {
        let adresse = sperr_adresse(objekt);
        match uebergeben {
            Some(handle) => Ok(Sperrung {
                auftrag: sitzung.auftrag_fuer(&adresse),
                handle,
                selbst_gesperrt: false,
            }),
            None => {
                let sperre = sitzung
                    .sperren(&adresse, "MODIFY")
                    .await
                    .map_err(|fehler| fehler_zu_mcp(system, fehler))?;
                sitzung.merken_mit_auftrag(&adresse, &objekt.name, &sperre.handle, &sperre.auftrag);
                Ok(Sperrung {
                    auftrag: Some(sperre.auftrag.clone())
                        .filter(|auftrag| !auftrag.trim().is_empty()),
                    handle: sperre.handle,
                    selbst_gesperrt: true,
                })
            }
        }
    }

    /// Stammt dieser Handle aus dieser Sitzung? Ohne Anfrage an SAP.
    fn ist_bekannter_handle(
        &self,
        sitzung: &Sitzung,
        name: &Option<String>,
        object_url: &Option<String>,
        handle: &str,
    ) -> bool {
        sitzung
            .handle_fuer(name.as_deref(), object_url.as_deref())
            .as_deref()
            == Some(handle)
    }

    /// Eine selbst geholte Sperre freigeben. Fehler nur ins Log – der
    /// Schreibvorgang ist wichtiger als das Aufräumen.
    async fn freigeben(&self, sitzung: &Sitzung, objekt: &Objekt, handle: &str) -> bool {
        match sitzung.entsperren(&sperr_adresse(objekt), handle).await {
            Ok(()) => true,
            Err(fehler) => {
                tracing::warn!(
                    system = %sitzung.system().name,
                    objekt = %objekt.objekt_url,
                    "Sperre nach dem Schreiben nicht freigegeben: {fehler}"
                );
                false
            }
        }
    }

    /// Liefert ADT für dieses Include ein „gibt es nicht“ (404)?
    ///
    /// Nur dann legt `teil_schreiben` das Include an. Ein anderer Fehler – ein
    /// falscher Medientyp, ein Serverfehler – ist **kein** Beweis für ein
    /// fehlendes Include; ein `POST` darauf würde bei SAP mit „could not be
    /// successfully created“ enden.
    async fn fehlt_das_include(&self, system: &System, url: &str) -> bool {
        let Ok(client) = Self::client(system) else {
            return false;
        };
        match client
            .anfrage(&Anfrage::holen(url).mit_annahme("text/plain"))
            .await
        {
            Ok(_) => false,
            Err(fehler) => {
                let fehlt = fehlt_das_ziel(&fehler);
                if !fehlt {
                    tracing::debug!(
                        system = %system.name,
                        ziel = %url,
                        "Include nicht lesbar: {fehler}"
                    );
                }
                fehlt
            }
        }
    }

    /// Eine gespeicherte Quelle lesen, um sie mit der neuen zu vergleichen.
    ///
    /// Kein Fehler, wenn es sie nicht gibt (ein Include entsteht erst): dann
    /// gibt es auch nichts zu verlieren.
    async fn gespeicherte_quelle(&self, system: &System, url: &str) -> Option<String> {
        let client = Self::client(system).ok()?;
        match client
            .anfrage(&Anfrage::holen(url).mit_annahme("text/plain"))
            .await
        {
            Ok(geantwortet) => Some(geantwortet.text),
            Err(fehler) => {
                tracing::debug!(
                    system = %system.name,
                    ziel = %url,
                    "gespeicherte Quelle nicht gelesen: {fehler}"
                );
                None
            }
        }
    }

    /// Den Quelltext schreiben – Hauptquelle oder Klassen-Include (Vorgabe 2, 3).
    ///
    /// Für `testclasses` wird das Include vorher angelegt, wenn es fehlt; ein
    /// zweiter Anlauf auf ein vorhandenes Include scheitert bei SAP. Der
    /// Transport geht als `corrNr` mit – und zwar der **Auftrag**, nicht die
    /// Aufgabe (Aufgabe → `E070-STRKORR`).
    async fn teil_schreiben(
        &self,
        sitzung: &Sitzung,
        system: &System,
        teil: &Teil<'_>,
        transport: Option<&str>,
        sperrung: &Sperrung,
    ) -> Result<Geschriebenes, McpError> {
        let Teil {
            objekt,
            art,
            ziel,
            quelle,
        } = *teil;
        let auftrag = self
            .auftrag(system, transport, sperrung.auftrag.as_deref())
            .await;
        let mut angelegt = false;

        // Ein Include gibt es erst, wenn es angelegt ist – und zwar jedes, nicht
        // nur `testclasses`. Ein POST auf ein vorhandenes Include lehnt ADT ab
        // („could not be successfully created“), deshalb entscheidet ein `GET`
        // vorher: nur ein **404** führt zum Anlegen (Abnahme F2). Ein anderer
        // Fehler (etwa 406 oder 500) legt nichts an – der `PUT` meldet ihn dann.
        if !art.ist_haupt()
            && self
                .fehlt_das_include(
                    system,
                    &art.lese_url(&objekt.objekt_url, &objekt.quelltext_url),
                )
                .await
        {
            let anfrage = mit_transport(
                Anfrage::senden(
                    Methode::Post,
                    teile::anlege_url(&objekt.objekt_url),
                    teile::anlege_rumpf(art),
                )
                .mit_annahme("application/*")
                .mit_kopf("Content-Type", "application/*")
                .mit_abfrage("lockHandle", sperrung.handle.clone()),
                auftrag.as_deref(),
            );
            sitzung
                .anfrage(&anfrage)
                .await
                .map_err(|fehler| fehler_zu_mcp(system, fehler))?;
            angelegt = true;
        }

        self.put_quelle(
            sitzung,
            system,
            ziel,
            quelle,
            auftrag.as_deref(),
            &sperrung.handle,
        )
        .await?;
        Ok(Geschriebenes { angelegt, auftrag })
    }

    /// `PUT <url>?lockHandle=…&corrNr=…` mit normalisierten Zeilenenden.
    async fn put_quelle(
        &self,
        sitzung: &Sitzung,
        system: &System,
        url: &str,
        quelle: &str,
        auftrag: Option<&str>,
        handle: &str,
    ) -> Result<(), McpError> {
        // XML-Quelltexte (z. B. CDS) gehen als `application/*`, alles andere als
        // Klartext – dieselbe Wahl wie in der Vorlage.
        // Regel 5 der Vorgabe: genau ein `\r\n` je Zeilenende.
        let quelle = teile::zeilenenden(quelle);
        let typ = if quelle.trim_start().starts_with("<?xml") {
            "application/*"
        } else {
            "text/plain; charset=utf-8"
        };
        let anfrage = mit_transport(
            Anfrage::senden(Methode::Put, url, quelle)
                .mit_annahme("text/plain")
                .mit_kopf("Content-Type", typ)
                .mit_abfrage("lockHandle", handle),
            auftrag,
        );
        sitzung
            .anfrage(&anfrage)
            .await
            .map(|_| ())
            .map_err(|fehler| fehler_zu_mcp(system, fehler))
    }

    /// Der Auftrag (nicht die Aufgabe) für `corrNr`.
    ///
    /// Wird eine Aufgabe übergeben („already locked in request“), geht der Weg
    /// über `E070-STRKORR` zum Auftrag hoch. Gibt der Sperrvermerk einen Auftrag
    /// her und wurde keiner übergeben, gilt dieser (Regel 3 der Vorgabe).
    async fn auftrag(
        &self,
        system: &System,
        transport: Option<&str>,
        aus_sperre: Option<&str>,
    ) -> Option<String> {
        let gewaehlt = transport
            .map(str::trim)
            .filter(|wert| !wert.is_empty())
            .or_else(|| aus_sperre.map(str::trim).filter(|wert| !wert.is_empty()))?;
        let mut aktuell = gewaehlt.to_uppercase();
        // Eine Aufgabe zeigt auf ihren Auftrag; mehr als ein Schritt ist
        // unwahrscheinlich, eine Schleife wäre eine Endlosschleife.
        for _ in 0..3 {
            let Some(oben) = self.auftrag_darueber(system, &aktuell).await else {
                break;
            };
            if oben.eq_ignore_ascii_case(&aktuell) {
                break;
            }
            aktuell = oben.to_uppercase();
        }
        Some(aktuell)
    }

    /// Der Auftrag zu einer Aufgabe über `E070-STRKORR`; `None`, wenn die Nummer
    /// schon ein Auftrag ist oder die Tabelle nicht lesbar.
    async fn auftrag_darueber(&self, system: &System, nummer: &str) -> Option<String> {
        if !nummer
            .chars()
            .all(|zeichen| zeichen.is_ascii_alphanumeric())
        {
            return None;
        }
        let abfrage = self
            .freie_abfrage(system, &crate::sql::e070_abfrage(nummer), 1)
            .await
            .ok()?;
        let spalte = abfrage
            .spalten
            .iter()
            .position(|name| name.eq_ignore_ascii_case("STRKORR"))?;
        let oben = abfrage.zeilen.first()?.get(spalte)?.trim().to_string();
        (!oben.is_empty()).then_some(oben)
    }

    // ------------------------------------------------------------- intern

    /// Ein Objekt auflösen: über die Adresse oder über Name und Typ.
    async fn aufloesen(&self, system: &System, p: &ObjektParam) -> Result<Objekt, McpError> {
        let client = Self::client(system)?;

        let objekt_url = match p
            .object_url
            .as_deref()
            .map(str::trim)
            .filter(|url| !url.is_empty())
        {
            Some(url) => url.to_string(),
            None => {
                let name = match p.name.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
                    Some(name) => name,
                    None => {
                        return Err(McpError::invalid_params(
                            "Bitte `name` oder `objectUrl` angeben.".to_string(),
                            None,
                        ))
                    }
                };
                // `SAPL<fg>` und `/NS/SAPL<fg>` sind das Rahmenprogramm einer
                // Funktionsgruppe. Die Suche nennt dafür eine URI, die schon
                // auf `/source/main` endet und mit einem XML-`Accept` mit
                // „not acceptable“ antwortet – direkt zur Gruppe ist stabil.
                if let Some(gruppe) = fugr::sapl_gruppe(name) {
                    return self
                        .objekt_zu_url(system, schreiben::gruppe_url(&gruppe))
                        .await;
                }
                let mut anfrage = Anfrage::holen(SUCHE)
                    .mit_annahme("application/*")
                    .mit_abfrage("operation", "quickSearch")
                    .mit_abfrage("query", name)
                    .mit_abfrage("maxResults", AUFLOESEN_TREFFER.to_string());
                if let Some(art) = p.typ.as_deref().map(str::trim).filter(|a| !a.is_empty()) {
                    let art = art.split('/').next().unwrap_or(art);
                    anfrage = anfrage.mit_abfrage("objectType", art);
                }
                let xml = client
                    .holen(&anfrage)
                    .await
                    .map_err(|fehler| fehler_zu_mcp(system, fehler))?;
                let treffer =
                    daten::treffer(&xml).map_err(|fehler| fehler_zu_mcp(system, fehler))?;
                let gesucht = name.to_lowercase();
                treffer
                    .iter()
                    .find(|treffer| treffer.name.to_lowercase() == gesucht)
                    // Die Schnellsuche nennt das Rahmenprogramm als
                    // `…/<fg>/source/main`; die Objektstruktur liegt am
                    // Gruppenpfad ohne den Quelltext-Zusatz.
                    .map(|treffer| ohne_source_main(&treffer.uri))
                    // Ein frisch angelegtes Include einer Funktionsgruppe kennt
                    // die Suche noch nicht, und mit `type: PROG` findet sie es
                    // nie (SAP führt es als `FUGR/I`). Der Name nennt die Gruppe.
                    .or_else(|| fugr::url_aus_name(name))
                    .or_else(|| {
                        treffer
                            .first()
                            .map(|treffer| ohne_source_main(&treffer.uri))
                    })
                    .filter(|uri| !uri.is_empty())
                    .ok_or_else(|| {
                        McpError::invalid_params(
                            format!("Kein Objekt gefunden, das zu „{name}“ passt."),
                            None,
                        )
                    })?
            }
        };

        self.objekt_zu_url(system, objekt_url).await
    }

    /// Die Objektstruktur an einer bekannten Adresse lesen.
    async fn objekt_zu_url(&self, system: &System, objekt_url: String) -> Result<Objekt, McpError> {
        let client = Self::client(system)?;
        let objekt_url = ohne_source_main(&objekt_url);
        let xml = client
            .holen(&Anfrage::holen(&objekt_url).mit_annahme("application/*"))
            .await
            .map_err(|fehler| fehler_zu_mcp(system, fehler))?;
        daten::objekt(&xml, &objekt_url).map_err(|fehler| fehler_zu_mcp(system, fehler))
    }
}

/// Schneidet ein `/source/main` am Ende einer ADT-Adresse ab.
///
/// Die Schnellsuche liefert das Rahmenprogramm einer Funktionsgruppe so; die
/// Objektstruktur liegt eine Ebene höher, und ein XML-`Accept` auf die
/// Quelltext-Adresse beantwortet SAP mit „The message content is not acceptable“.
fn ohne_source_main(url: &str) -> String {
    let url = url.trim();
    match url.strip_suffix("/source/main") {
        Some(basis) if !basis.is_empty() => basis.to_string(),
        _ => url.to_string(),
    }
}

// ---------------------------------------------------------------- Helfer

/// Die Adresse, unter der ein Objekt gesperrt und entsperrt wird.
///
/// Bei einem Include einer Funktionsgruppe ist das die Includes-Adresse der
/// Gruppe (Vorgabe 4); alles andere wird an seiner eigenen Adresse gesperrt.
fn sperr_adresse(objekt: &Objekt) -> String {
    fugr::fund(objekt)
        .map(|fund| fund.sperr_url())
        .unwrap_or_else(|| objekt.objekt_url.clone())
}

/// Die Adresse, an die der Quelltext geht.
///
/// Nur bei einem FUGR-Include weicht sie ab: dort wird über die Funktionsgruppe
/// geschrieben, gelesen wird weiter über das Programm-Include.
fn schreibziel(objekt: &Objekt, art: teile::Art) -> String {
    match fugr::fund(objekt) {
        Some(fund) if art.ist_haupt() => fund.quell_url(),
        _ => art.schreib_url(&objekt.objekt_url, &objekt.quelltext_url),
    }
}

/// Eine Sperre, mit der in diesem Aufruf geschrieben wird.
struct Sperrung {
    /// Der Handle, den jedes Schreiben in dieser Sitzung mitgeben muss.
    handle: String,
    /// Haben **wir** gesperrt? Dann geben wir auch wieder frei.
    selbst_gesperrt: bool,
    /// Der Auftrag aus der Sperre (`CORRNR`), falls SAP einen gemeldet hat.
    auftrag: Option<String>,
}

/// Wohin ein Quelltext geschrieben wird.
struct Teil<'a> {
    objekt: &'a Objekt,
    art: teile::Art,
    /// Die Adresse, an die der `PUT` geht (bei einem FUGR-Include die der
    /// Funktionsgruppe, sonst das Include bzw. `/source/main` am Objekt).
    ziel: &'a str,
    quelle: &'a str,
}

/// Wie TADIR ein Objekt nach einem bestätigten Schreibvorgang führt.
enum TadirStand {
    /// Gelöscht: `DELFLAG = 'X'` oder gar kein Eintrag mehr.
    Weg,
    /// Der Eintrag steht ohne `DELFLAG` da – das Objekt ist noch da.
    Steht,
    /// Die Prüfung ließ sich nicht ausführen (Text = Grund). Kein Fehler des
    /// Werkzeugs: SAP hat den Vorgang schon mit 2xx bestätigt (Abnahme F4).
    Unbekannt(String),
}

/// Was ein Schreibvorgang zurückmeldet.
struct Geschriebenes {
    /// Das Include wurde in diesem Aufruf angelegt.
    angelegt: bool,
    /// Der Auftrag, der als `corrNr` mitging.
    auftrag: Option<String>,
}

/// Fehlt das Ziel – 404, oder SAPs irreführendes „kein inaktives Objekt“?
///
/// Bei einem Include, das es nicht gibt, antworten echte Systeme nicht immer
/// mit `404`, sondern mit einer Ausnahme über eine fehlende inaktive Version
/// (Vorgabe B2). Beides heißt: das Include ist nicht da.
fn fehlt_das_ziel(fehler: &AdtFehler) -> bool {
    match fehler {
        AdtFehler::Http { status, .. } => *status == 404,
        AdtFehler::Ausnahme { typ, nachricht } => {
            typ.contains("NotFound") || {
                let text = nachricht.to_ascii_lowercase();
                text.contains("inactive version")
                    || text.contains("ccau")
                    || text.contains("not found")
            }
        }
        _ => false,
    }
}

/// Ist die Angabe eine BAdI-Implementierung (`ENHO`)? ADT kann sie nicht
/// löschen – ein Anlegeversuch hinterlässt sogar einen leeren
/// TADIR-Eintrag. Geprüft wird ohne Anfrage: Typ und Adresse.
fn ist_enho(p: &ObjektParam) -> bool {
    let typ = p.typ.as_deref().map(str::trim).unwrap_or_default();
    ist_enho_art(typ)
        || p.object_url.as_deref().is_some_and(enho_pfad)
        || p.name.as_deref().is_some_and(enho_pfad)
}

/// `ENHO` an Typ und Adresse des **gefundenen** Objekts erkennen.
fn ist_enho_url(typ: &str, objekt_url: &str) -> bool {
    ist_enho_art(typ) || enho_pfad(objekt_url)
}

fn ist_enho_art(typ: &str) -> bool {
    typ.trim().to_ascii_uppercase().starts_with("ENHO")
}

/// Zeigt die Adresse (oder der Name) auf eine BAdI-Implementierung?
fn enho_pfad(wert: &str) -> bool {
    wert.to_ascii_lowercase().contains("/enhancements/enhoxhb")
}

/// Die Meldung zu einer BAdI-Implementierung, die nicht gelöscht wird.
fn enho_nicht_loeschbar() -> McpError {
    McpError::invalid_params(
        "Eine BAdI-Implementierung (ENHO) löscht dieses Werkzeug nicht: ADT kann ENHO nicht \
         ändern oder löschen, und ein Anlegeversuch hinterlässt einen leeren TADIR-Eintrag. \
         Bitte in der SE19 löschen."
            .to_string(),
        None,
    )
}

/// Meint die Angabe ein lokales Paket (`$…`)? Dann sein Name, groß.
///
/// Nennen `name` und `objectUrl` Verschiedenes, ist das ein Fehler: gelöscht
/// würde sonst etwas anderes als genannt. Die Standardpakete `$TMP` und
/// `$…` ohne Namen bleiben unantastbar.
fn lokales_paket(p: &ObjektParam) -> Result<Option<String>, McpError> {
    let namen = namen_ohne_anfrage(p.name.as_deref(), p.object_url.as_deref());
    let Some(paket) = namen.iter().find(|name| name.starts_with('$')) else {
        return Ok(None);
    };
    let paket = paket.to_uppercase();
    let ablehnen = |text: String| Err(McpError::invalid_params(text, None));
    if namen.iter().any(|name| !name.eq_ignore_ascii_case(&paket)) {
        return ablehnen(format!(
            "`name` und `objectUrl` nennen verschiedene Objekte ({}). Es wurde nichts gelöscht.",
            namen.join(", ")
        ));
    }
    if let Some(url) = p.object_url.as_deref().map(str::trim) {
        if !url.is_empty() && !url.to_ascii_lowercase().contains("/packages/") {
            return ablehnen(format!(
                "„{paket}“ ist ein Paketname, `objectUrl` zeigt aber auf kein Paket. Es wurde \
                 nichts gelöscht."
            ));
        }
    }
    if let Some(typ) = p.typ.as_deref().map(str::trim) {
        if !typ.is_empty() && !typ.to_ascii_uppercase().starts_with("DEVC") {
            return ablehnen(format!(
                "„{paket}“ ist ein Paketname, `type` nennt aber „{typ}“. Es wurde nichts gelöscht."
            ));
        }
    }
    if paket == "$" || paket == "$TMP" {
        return ablehnen(format!(
            "Das Paket „{paket}“ gehört dem System und wird nicht gelöscht."
        ));
    }
    Ok(Some(paket))
}

/// Die Adresse eines Pakets.
fn paket_url(paket: &str) -> String {
    format!("/sap/bc/adt/packages/{}", schreiben::url_name(paket))
}

/// Ein Schritt des Paketwechsels (`POST /sap/bc/adt/refactorings`).
///
/// `rel` geht mit **jedem** Schritt: ohne sie antwortet SAP auf `preview` mit
/// „Parameter rel could not be found“. `uri` gehört nur zu `evaluate`; die
/// anderen Schritte bekommen den Entwurf von SAP als Rumpf.
fn refactoring_anfrage(step: &str, uri: Option<&str>, rumpf: String) -> Anfrage {
    let mut anfrage = Anfrage::senden(Methode::Post, refactoring::PFAD, rumpf)
        .mit_annahme("application/*")
        .mit_kopf("Content-Type", "application/*")
        .mit_abfrage("step", step)
        .mit_abfrage("rel", refactoring::RELATION);
    if let Some(uri) = uri {
        anfrage = anfrage.mit_abfrage("uri", uri);
    }
    anfrage
}

/// Ein Werkzeug, das nichts ändert (`read_only_hint`, AGENTS.md §8).
fn lesend<P: JsonSchema + Any>(
    name: &'static str,
    titel: &'static str,
    beschreibung: &'static str,
) -> Tool {
    Tool::new(name, beschreibung, schema_for_type::<P>())
        .with_title(titel)
        .with_annotations(ToolAnnotations::from_raw(
            Some(titel.to_string()),
            Some(true),
            Some(false),
            Some(true),
            Some(false),
        ))
}

/// Ein Werkzeug, das nichts liest, aber auch nichts zerstört: Sperren und
/// Freigeben (`read_only_hint` falsch, `destructive_hint` falsch).
fn aendernd<P: JsonSchema + Any>(
    name: &'static str,
    titel: &'static str,
    beschreibung: &'static str,
) -> Tool {
    Tool::new(name, beschreibung, schema_for_type::<P>())
        .with_title(titel)
        .with_annotations(ToolAnnotations::from_raw(
            Some(titel.to_string()),
            Some(false),
            Some(false),
            Some(false),
            Some(false),
        ))
}

/// Ein schreibendes Werkzeug (`destructive_hint`, Aufgabe 08).
fn schreibend<P: JsonSchema + Any>(
    name: &'static str,
    titel: &'static str,
    beschreibung: &'static str,
) -> Tool {
    Tool::new(name, beschreibung, schema_for_type::<P>())
        .with_title(titel)
        .with_annotations(ToolAnnotations::from_raw(
            Some(titel.to_string()),
            Some(false),
            Some(true),
            Some(false),
            Some(false),
        ))
}

/// Der Objektname aus `name` oder `objectUrl` – **ohne** Anfrage an SAP.
///
/// Eine Include-Adresse (`…/includes/testclasses`) wird vorher auf das Objekt
/// zurückgeführt: sonst stünde „testclasses“ als Objektname da und die
/// Namensraum-Regel schlüge zu.
fn namen_ohne_anfrage(name: Option<&str>, object_url: Option<&str>) -> Vec<String> {
    let mut namen = Vec::new();
    if let Some(name) = name.map(str::trim).filter(|name| !name.is_empty()) {
        // Ein Include einer Funktionsgruppe heißt `L<fugr>…`; geprüft wird die
        // Gruppe (Vorgabe 4), sonst fiele jedes FUGR-Include durch.
        namen.push(fugr::namensraum_name(name).to_string());
    }
    if let Some(url) = object_url.map(str::trim).filter(|url| !url.is_empty()) {
        if let Some(name) = schreiben::name_aus_url(&teile::objekt_url(url)) {
            namen.push(fugr::namensraum_name(&name).to_string());
        }
    }
    namen
}

/// Die Originalsprache für ein neues Objekt: zwei Buchstaben, sonst `EN`.
fn sprache(wert: Option<&str>) -> Result<String, McpError> {
    let wert = wert.map(str::trim).unwrap_or_default();
    if wert.is_empty() {
        return Ok("EN".to_string());
    }
    if wert.chars().count() != 2 || !wert.chars().all(|zeichen| zeichen.is_ascii_alphabetic()) {
        return Err(McpError::invalid_params(
            format!(
                "`language` muss ein zweistelliger Schlüssel sein (z. B. DE, EN), nicht „{wert}“."
            ),
            None,
        ));
    }
    Ok(wert.to_uppercase())
}

/// Der Pfad von `abap_adt_get`, geprüft (Punkt 18).
///
/// Erlaubt ist **nur** ein Pfad unterhalb von `/sap/bc/adt/`: kein Schema, kein
/// Host, kein Benutzerteil, kein `..` (auch nicht kodiert), kein Fragment und
/// keine eigene Abfrage. Die Adressprüfung des Clients gilt zusätzlich und
/// bleibt unverändert – hier wird nur vorher gesagt, was gemeint ist.
fn adt_pfad(wert: &str) -> Result<String, McpError> {
    let wert = wert.trim();
    let falsch = |grund: &str| {
        McpError::invalid_params(
            format!(
                "`path` ist keine gültige ADT-Adresse: {grund}. Erlaubt ist ein Pfad unterhalb \
                 von {ADT_PFAD}, z. B. /sap/bc/adt/ddic/tabletypes/zttyp; Abfrageparameter \
                 gehören in `query`."
            ),
            None,
        )
    };
    if wert.chars().any(|zeichen| zeichen.is_control()) {
        return Err(falsch("er enthält ein Steuerzeichen"));
    }
    if wert.contains("://") || wert.starts_with("//") {
        return Err(falsch("Schema und Host sind nicht erlaubt, nur der Pfad"));
    }
    if wert.contains(['?', '#']) {
        return Err(falsch(
            "`?` und `#` sind nicht erlaubt – Parameter in `query`",
        ));
    }
    if wert.contains('@') {
        return Err(falsch("ein Benutzerteil gehört nicht in eine Adresse"));
    }
    let klein = wert.to_ascii_lowercase();
    if klein.contains("%2e") || wert.split('/').any(|teil| teil == "..") {
        return Err(falsch("`..` verlässt den ADT-Bereich"));
    }
    if !wert.starts_with(ADT_PFAD) {
        return Err(falsch(&format!("er beginnt nicht mit {ADT_PFAD}")));
    }
    let rest = &wert[ADT_PFAD.len()..];
    if rest.trim_matches('/').is_empty() {
        return Err(falsch("er nennt keinen Bereich unterhalb der Wurzel"));
    }
    Ok(wert.to_string())
}

/// Der `Accept`-Kopf von `abap_adt_get`: Standard `*/*`, sonst ein Kopf ohne
/// Steuerzeichen.
fn annahme(wert: Option<&str>) -> Result<String, McpError> {
    let wert = wert.map(str::trim).filter(|wert| !wert.is_empty());
    match wert {
        None => Ok("*/*".to_string()),
        Some(wert) => {
            if wert.chars().any(|zeichen| zeichen.is_control()) {
                return Err(McpError::invalid_params(
                    "`accept` enthält ein Steuerzeichen.".to_string(),
                    None,
                ));
            }
            Ok(wert.to_string())
        }
    }
}

/// Ein Name oder Wert eines Abfrageparameters: kein Leerraum am Rand, keine
/// Steuerzeichen, nicht leer.
fn adt_query_teil(wert: &str, feld: &str) -> Result<String, McpError> {
    let wert = wert.trim();
    if wert.is_empty() {
        return Err(McpError::invalid_params(
            format!("`{feld}` enthält einen leeren Namen oder Wert."),
            None,
        ));
    }
    if wert.chars().any(|zeichen| zeichen.is_control()) {
        return Err(McpError::invalid_params(
            format!("`{feld}` enthält ein Steuerzeichen."),
            None,
        ));
    }
    Ok(wert.to_string())
}

/// Die DDIC-Art aus `objectType` – „offen“ und „unbekannt“ klingen verschieden.
fn ddic_art(wert: &str) -> Result<ddic::Art, McpError> {
    ddic::Art::aus_text(wert)
        .ok_or_else(|| McpError::invalid_params(ddic::unbekannte_art(wert), None))
}

/// Die Meldung zu einem Handle, der nicht aus dieser Sitzung stammt.
/// Die Meldung, wenn ein Paket außerhalb des erlaubten Bereichs liegt.
///
/// Erlaubt sind **alle** lokalen Pakete (`$…` – SAP transportiert sie nie) und
/// Kundenpakete (`Z*`, `Y*`, `/…/`). `$TMP` ist nur der bekannteste lokale
/// Fall (Abnahme am echten System, F1).
fn paket_nicht_erlaubt(was: &str, paket: &str) -> McpError {
    McpError::invalid_params(
        format!(
            "Das {was} „{paket}“ ist nicht erlaubt – erlaubt sind lokale Pakete (`$…`, jedes \
             Paket, das mit `$` beginnt, z. B. `$TMP` oder `$TMP_DEMO`) und Kundenpakete \
             (Z*, Y*, /…/)."
        ),
        None,
    )
}

fn unbekannter_handle() -> McpError {
    McpError::invalid_params(
        "Lock-Handle unbekannt – erst abap_lock aufrufen. Ein Handle gilt nur in der Sitzung, \
         die ihn geholt hat."
            .to_string(),
        None,
    )
}

/// Ein Textparameter ohne Leerraum; leer heißt „nicht übergeben“.
fn wert_oder_leer(wert: Option<&str>) -> String {
    wert.map(str::trim).unwrap_or_default().to_string()
}

/// Der übergebene Lock-Handle, falls einer dabei ist.
fn uebergebener_handle(handle: Option<&str>) -> Option<String> {
    handle
        .map(str::trim)
        .filter(|handle| !handle.is_empty())
        .map(str::to_string)
}

/// Einen Transportauftrag als `corrNr` anhängen, falls einer genannt ist.
fn mit_transport(anfrage: Anfrage, transport: Option<&str>) -> Anfrage {
    match transport
        .map(str::trim)
        .filter(|transport| !transport.is_empty())
    {
        Some(transport) => anfrage.mit_abfrage("corrNr", transport),
        None => anfrage,
    }
}

/// Die Argumente eines Aufrufs als typisierte Parameter.
fn argumente<T: DeserializeOwned>(roh: Option<JsonObject>) -> Result<T, McpError> {
    let wert = Value::Object(roh.unwrap_or_default());
    serde_json::from_value(wert).map_err(|fehler| {
        McpError::invalid_params(format!("Die Parameter passen nicht: {fehler}"), None)
    })
}

/// Ein Pflichttext, der nicht nur aus Leerraum besteht.
fn pflicht<'a>(wert: &'a str, name: &str) -> Result<&'a str, McpError> {
    let wert = wert.trim();
    if wert.is_empty() {
        return Err(McpError::invalid_params(
            format!("`{name}` darf nicht leer sein."),
            None,
        ));
    }
    Ok(wert)
}

/// Die Zeilenzahl einer Abfrage: Standard 100, höchstens 1000.
fn zeilen(wert: &Option<u32>) -> u32 {
    wert.unwrap_or(MAX_ZEILEN_STANDARD)
        .clamp(1, MAX_ZEILEN_OBEN)
}

/// Der Benutzer für Traces und Transporte: der genannte, sonst der angemeldete.
fn benutzer(genannt: &Option<String>, system: &System) -> String {
    genannt
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(|name| name.to_uppercase())
        .unwrap_or_else(|| system.benutzer.to_uppercase())
}

/// Der Quelltext aus `source` oder `sourceFile` – genau eins von beiden.
///
/// `sourceFile` liest **nur** aus dem Arbeitsordner des Systems (Feld
/// `source_folder`); ohne eingetragenen Ordner kommt eine Meldung statt einer
/// Datei (Paket C, Punkt B4).
fn quelle_aus(
    system: &System,
    quelle: Option<&str>,
    datei: Option<&str>,
) -> Result<String, McpError> {
    let datei = datei.map(str::trim).filter(|pfad| !pfad.is_empty());
    match (quelle, datei) {
        (Some(_), Some(_)) => Err(McpError::invalid_params(
            "Bitte genau eins von `source` und `sourceFile` angeben – beide zusammen sind \
             widersprüchlich."
                .to_string(),
            None,
        )),
        (None, None) => Err(McpError::invalid_params(
            "Bitte `source` (der Quelltext selbst) oder `sourceFile` (eine Datei im \
             Arbeitsordner) angeben."
                .to_string(),
            None,
        )),
        (Some(quelle), None) => Ok(quelle.to_string()),
        (None, Some(datei)) => quellordner(system)?
            .lesen(datei)
            .map_err(|fehler| McpError::invalid_params(format!("{}: {fehler}", system.name), None)),
    }
}

/// Der Arbeitsordner dieses Systems als [`Quellordner`].
fn quellordner(system: &System) -> Result<Quellordner, McpError> {
    Quellordner::neu(system.quellordner.as_deref())
        .map_err(|fehler| McpError::invalid_params(format!("{}: {fehler}", system.name), None))
}

/// Zwei ADT-Adressen meinen dasselbe Objekt (Groß-/Kleinschreibung und ein
/// `/source/main` am Ende zählen nicht).
fn gleiche_adresse(a: &str, b: &str) -> bool {
    fn norm(wert: &str) -> String {
        let wert = wert.trim();
        let wert = wert.strip_suffix("/source/main").unwrap_or(wert);
        wert.trim_end_matches('/').to_ascii_lowercase()
    }
    !a.trim().is_empty() && norm(a) == norm(b)
}

/// Ein inaktiver Teil für die Antwort: `NAME (TYP)`.
fn teil_mit_art(teil: &daten::InaktivesObjekt) -> String {
    if teil.typ.is_empty() {
        teil.name.clone()
    } else {
        format!("{} ({})", teil.name, teil.typ)
    }
}

/// Die Stelle einer Spalte in einer Abfrage (Groß-/Kleinschreibung egal).
fn spalte(abfrage: &daten::Abfrage, name: &str) -> Option<usize> {
    abfrage
        .spalten
        .iter()
        .position(|gefunden| gefunden.eq_ignore_ascii_case(name))
}

/// Sagt SAP, dass ein anderer (oder eine alte Sitzung) das Objekt bearbeitet?
fn wird_bearbeitet(text: &str) -> bool {
    let text = text.to_lowercase();
    ["currently editing", "editing canceled", "bearbeitet gerade"]
        .iter()
        .any(|muster| text.contains(muster))
}

/// Aus einem ADT-Fehler wird ein MCP-Fehler – mit Systemnamen, nie mit Geheimnis.
fn fehler_zu_mcp(system: &System, fehler: AdtFehler) -> McpError {
    let mut text = format!("{}: {fehler}", system.name);
    if wird_bearbeitet(&text) {
        text.push_str(
            "\nJemand hält das Objekt gesperrt. quiver beendet seine eigene Sitzung nach jedem \
             Aufruf; offen bleibt nur eine Sperre aus abap_lock (mit abap_unlock zurückgeben). \
             Wer sonst sperrt, steht in SM12 – dort lässt sich auch eine verwaiste Sperre löschen.",
        );
    }
    match fehler {
        AdtFehler::Anmeldung { .. }
        | AdtFehler::Csrf { .. }
        | AdtFehler::SitzungAbgelaufen { .. } => McpError::invalid_params(text, None),
        _ => McpError::internal_error(text, None),
    }
}

/// Beim Ende des Prozesses (stdin zu, normales Ende) alle Locks freigeben.
impl Drop for AbapServer {
    fn drop(&mut self) {
        self.ende_aufraeumen();
    }
}

// ------------------------------------------------------------- Parameter

/// Parameter von `abap_status`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct StatusParam {
    /// Nur dieses System zeigen. Ohne Angabe: alle.
    #[serde(default)]
    pub system: Option<String>,
}

/// Parameter von `abap_test_connection`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct VerbindungParam {
    /// Nur dieses System prüfen. Ohne Angabe: alle.
    #[serde(default)]
    pub system: Option<String>,
}

/// Parameter von `abap_search`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct SuchParam {
    /// System; bei genau einem darf der Name fehlen.
    #[serde(default)]
    pub system: Option<String>,
    /// Suchmuster, z. B. `ZCL_*` oder `ZCL_MY_CLASS`.
    pub query: String,
    /// Objektart als Filter; der erste Teil genügt, z. B. `CLAS`, `PROG`, `FUGR`.
    #[serde(default, rename = "objectType")]
    pub object_type: Option<String>,
    /// Wie viele Treffer höchstens zurückkommen. Standard 100.
    #[serde(default)]
    pub max: Option<u32>,
}

/// Parameter der Werkzeuge, die ein Objekt brauchen.
#[derive(Debug, Default, Clone, Deserialize, JsonSchema)]
pub struct ObjektParam {
    /// System; bei genau einem darf der Name fehlen.
    #[serde(default)]
    pub system: Option<String>,
    /// Objektname, z. B. `ZCL_MY_CLASS`.
    #[serde(default)]
    pub name: Option<String>,
    /// Objekt-URL, z. B. `/sap/bc/adt/oo/classes/zcl_my_class`. Geht vor `name`.
    #[serde(default, rename = "objectUrl")]
    pub object_url: Option<String>,
    /// Kind as a hint for the search, e.g. `CLAS/OC`.
    #[serde(rename = "type", alias = "typ", default)]
    pub typ: Option<String>,
}

/// Parameter von `abap_read`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct LesenParam {
    /// System; bei genau einem darf der Name fehlen.
    #[serde(default)]
    pub system: Option<String>,
    /// Objektname, z. B. `ZCL_MY_CLASS`.
    #[serde(default)]
    pub name: Option<String>,
    /// Objekt-URL. Geht vor `name`.
    #[serde(default, rename = "objectUrl")]
    pub object_url: Option<String>,
    /// Kind as a hint for the search, e.g. `CLAS/OC`.
    #[serde(rename = "type", alias = "typ", default)]
    pub typ: Option<String>,
    /// `main` (default), `testclasses`, `definitions`, `implementations` or `macros`.
    #[serde(default)]
    pub include: Option<String>,
    /// Shorten the source after this many characters. Default 20000.
    #[serde(rename = "max_chars", alias = "max_zeichen", default)]
    pub max_zeichen: Option<u32>,
}

/// Parameter von `abap_object_types`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct NurSystemParam {
    /// System; bei genau einem darf der Name fehlen.
    #[serde(default)]
    pub system: Option<String>,
}

/// Parameter von `abap_node_contents`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct KnotenParam {
    /// System; bei genau einem darf der Name fehlen.
    #[serde(default)]
    pub system: Option<String>,
    /// Art des Elternknotens: `DEVC/K` (Paket), `PROG/P`, `FUGR/F`, `PROG/PI`.
    #[serde(rename = "parentType")]
    pub parent_type: String,
    /// Name des Elternknotens, z. B. `Z_MY_PACKAGE` oder `$TMP`.
    #[serde(default, rename = "parentName")]
    pub parent_name: Option<String>,
}

/// Parameter von `abap_table`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct TabellenParam {
    /// System; bei genau einem darf der Name fehlen.
    #[serde(default)]
    pub system: Option<String>,
    /// Tabellen- oder Sichtname, z. B. `SFLIGHT`.
    pub table: String,
    /// At most this many rows. Default 100, at most 1000.
    #[serde(rename = "max_rows", alias = "max_zeilen", default)]
    pub max_zeilen: Option<u32>,
    /// Bedingung ohne WHERE, z. B. `CARRID = 'LH'`.
    #[serde(default)]
    pub filter: Option<String>,
}

/// Parameter von `abap_query`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct AbfrageParam {
    /// System; bei genau einem darf der Name fehlen.
    #[serde(default)]
    pub system: Option<String>,
    /// ABAP-SQL-SELECT, z. B. `SELECT carrid, connid FROM sflight`.
    pub sql: String,
    /// At most this many rows. Default 100, at most 1000.
    #[serde(rename = "max_rows", alias = "max_zeilen", default)]
    pub max_zeilen: Option<u32>,
}

/// Parameter von `abap_syntax_check`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct SyntaxParam {
    /// System; bei genau einem darf der Name fehlen.
    #[serde(default)]
    pub system: Option<String>,
    /// Objektname, z. B. `ZCL_MY_CLASS`.
    #[serde(default)]
    pub name: Option<String>,
    /// Objekt-URL. Geht vor `name`.
    #[serde(default, rename = "objectUrl")]
    pub object_url: Option<String>,
    /// Kind as a hint for the search.
    #[serde(rename = "type", alias = "typ", default)]
    pub typ: Option<String>,
    /// Zu prüfender Quelltext. Ohne Angabe wird der gespeicherte geprüft.
    /// Genau eins von `source` und `sourceFile`.
    #[serde(default)]
    pub source: Option<String>,
    /// Eine Datei im Arbeitsordner statt `source` (höchstens 2 MB, UTF-8).
    /// Genau eins von `source` und `sourceFile`.
    #[serde(default, rename = "sourceFile", alias = "source_file")]
    pub source_file: Option<String>,
}

/// Parameter von `abap_unit_test`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct TestParam {
    /// System; bei genau einem darf der Name fehlen.
    #[serde(default)]
    pub system: Option<String>,
    /// Klassen- oder Programmname.
    #[serde(default)]
    pub name: Option<String>,
    /// Objekt-URL. Geht vor `name`.
    #[serde(default, rename = "objectUrl")]
    pub object_url: Option<String>,
    /// Kind as a hint for the search.
    #[serde(rename = "type", alias = "typ", default)]
    pub typ: Option<String>,
    /// Auch gefährliche Tests. Standard false.
    #[serde(default)]
    pub dangerous: Option<bool>,
    /// Auch kritische Tests. Standard false.
    #[serde(default)]
    pub critical: Option<bool>,
    /// Auch mittellange Tests. Standard false.
    #[serde(default)]
    pub medium: Option<bool>,
    /// Auch lange Tests. Standard false.
    #[serde(default)]
    pub long: Option<bool>,
}

/// Parameter von `abap_atc`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct AtcParam {
    /// System; bei genau einem darf der Name fehlen.
    #[serde(default)]
    pub system: Option<String>,
    /// Objektname.
    #[serde(default)]
    pub name: Option<String>,
    /// Objekt-URL. Geht vor `name`.
    #[serde(default, rename = "objectUrl")]
    pub object_url: Option<String>,
    /// Kind as a hint for the search.
    #[serde(rename = "type", alias = "typ", default)]
    pub typ: Option<String>,
    /// Prüfvariante. Standard `DEFAULT`.
    #[serde(default)]
    pub variant: Option<String>,
    /// Höchstens so viele Befunde. Standard 100.
    #[serde(default, rename = "maxResults")]
    pub max_results: Option<u32>,
}

/// Parameter von `abap_where_used`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct VerwendungParam {
    /// System; bei genau einem darf der Name fehlen.
    #[serde(default)]
    pub system: Option<String>,
    /// Objektname.
    #[serde(default)]
    pub name: Option<String>,
    /// Objekt-URL. Geht vor `name`.
    #[serde(default, rename = "objectUrl")]
    pub object_url: Option<String>,
    /// Art als Hinweis für die Suche.
    #[serde(rename = "type", alias = "typ", default)]
    pub typ: Option<String>,
    /// Auch die eigenen Methoden, Sections und Includes zeigen. Standard false.
    #[serde(default, rename = "includeSelf", alias = "include_self")]
    pub include_self: Option<bool>,
}

impl VerwendungParam {
    fn objekt_param(&self) -> ObjektParam {
        ObjektParam {
            system: self.system.clone(),
            name: self.name.clone(),
            object_url: self.object_url.clone(),
            typ: self.typ.clone(),
        }
    }
}

/// Parameter von `abap_dumps`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct DumpParam {
    /// System; bei genau einem darf der Name fehlen.
    #[serde(default)]
    pub system: Option<String>,
    /// Nur Dumps dieses Benutzers, z. B. `DEVELOPER` (SAP-Syntax: `user`).
    #[serde(default)]
    pub user: Option<String>,
    /// Nur dieser Laufzeitfehler, z. B. `CALL_FUNCTION_CONFLICT_TYPE`.
    #[serde(default, rename = "runtimeError", alias = "runtime_error")]
    pub runtime_error: Option<String>,
    /// Nur diese Ausnahme, z. B. `CX_SY_DYN_CALL_ILLEGAL_TYPE`.
    #[serde(default)]
    pub exception: Option<String>,
    /// Nur dieses Paket.
    #[serde(default)]
    pub package: Option<String>,
    /// Nur diese Komponente.
    #[serde(default)]
    pub component: Option<String>,
    /// Nur dieser Verantwortliche.
    #[serde(default)]
    pub responsible: Option<String>,
    /// Nur Dumps zu diesem Objekt (Programm, Klasse, Funktionsbaustein …).
    #[serde(default, rename = "objectName", alias = "object_name")]
    pub object_name: Option<String>,
    /// Wie viele Dumps höchstens. Standard 20, höchstens 100.
    #[serde(default)]
    pub limit: Option<u32>,
    /// Weiterblättern: der Zeitstempel aus dem Hinweis der letzten Antwort.
    #[serde(default)]
    pub from: Option<String>,
    /// Der frühere freie Filter. Er wird nicht mehr gesendet, sondern erklärt.
    #[serde(default)]
    pub query: Option<String>,
}

impl DumpParam {
    /// Die gesetzten Filter als (SAP-Feld, Wert).
    fn filter(&self) -> Result<Vec<(&'static str, &str)>, McpError> {
        let paare = [
            ("user", self.user.as_deref()),
            ("runtimeError", self.runtime_error.as_deref()),
            ("exception", self.exception.as_deref()),
            ("package", self.package.as_deref()),
            ("component", self.component.as_deref()),
            ("responsible", self.responsible.as_deref()),
            ("objectName", self.object_name.as_deref()),
        ];
        Ok(paare
            .into_iter()
            .filter_map(|(feld, wert)| {
                wert.map(str::trim)
                    .filter(|wert| !wert.is_empty())
                    .map(|wert| (feld, wert))
            })
            .collect())
    }
}

/// Parameter von `abap_dump`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct DumpDetailParam {
    /// System; bei genau einem darf der Name fehlen.
    #[serde(default)]
    pub system: Option<String>,
    /// Kennung aus `abap_dumps`.
    #[serde(default)]
    pub id: Option<String>,
    /// `header` (Kopfdaten), `summary` (Standard) oder `formatted` (Volltext).
    #[serde(default)]
    pub part: Option<String>,
    /// So viele Zeichen höchstens. Standard 20000.
    #[serde(default, rename = "maxChars", alias = "max_chars")]
    pub max_zeichen: Option<u32>,
}

/// Parameter von `abap_transports`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct TransportListeParam {
    /// System; bei genau einem darf der Name fehlen.
    #[serde(default)]
    pub system: Option<String>,
    /// Benutzer; `*` zeigt die Aufträge aller Benutzer. Standard: der angemeldete.
    #[serde(default)]
    pub user: Option<String>,
    /// `modifiable` (Standard), `released` oder `all`.
    #[serde(default)]
    pub status: Option<String>,
}

/// Parameter von `abap_traces` und `abap_transports`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct BenutzerParam {
    /// System; bei genau einem darf der Name fehlen.
    #[serde(default)]
    pub system: Option<String>,
    /// Benutzer. Ohne Angabe: der angemeldete Benutzer.
    #[serde(default)]
    pub user: Option<String>,
}

/// Parameter von `abap_trace_hitlist`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct TraceParam {
    /// System; bei genau einem darf der Name fehlen.
    #[serde(default)]
    pub system: Option<String>,
    /// Kennung aus abap_traces, ganz oder als Kurzform.
    #[serde(rename = "traceId")]
    pub trace_id: String,
    /// Auch Systemereignisse auswerten. Standard false.
    #[serde(default, rename = "withSystemEvents")]
    pub with_system_events: Option<bool>,
}

/// Parameter von `abap_transport_details`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct TransportParam {
    /// System; bei genau einem darf der Name fehlen.
    #[serde(default)]
    pub system: Option<String>,
    /// Auftragsnummer, z. B. `DEVK900123`.
    #[serde(rename = "transportNumber")]
    pub transport_number: String,
}

/// Parameter von `abap_text_elements`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct TextelementParam {
    /// System; bei genau einem darf der Name fehlen.
    #[serde(default)]
    pub system: Option<String>,
    /// Objektname.
    #[serde(default)]
    pub name: Option<String>,
    /// Objekt-URL. Geht vor `name`.
    #[serde(default, rename = "objectUrl")]
    pub object_url: Option<String>,
    /// Kind as a hint for the search.
    #[serde(rename = "type", alias = "typ", default)]
    pub typ: Option<String>,
    /// `symbols`, `selections` oder `headings`. Standard `symbols`.
    #[serde(default)]
    pub category: Option<String>,
}

/// Parameter von `abap_ddic_get`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct DdicParam {
    /// System; bei genau einem darf der Name fehlen.
    #[serde(default)]
    pub system: Option<String>,
    /// Name des DDIC-Objekts, z. B. `ZDEMO_DOM`.
    pub name: String,
    /// Art des Objekts: `DOMA/DD` (Domäne), `DTEL/DE` (Datenelement) oder
    /// `TTYP/DA` (Tabellentyp).
    #[serde(rename = "objectType", alias = "object_type")]
    pub object_type: String,
    /// So viele Zeichen des XML höchstens. Standard 20000.
    #[serde(default, rename = "max_chars", alias = "max_zeichen")]
    pub max_zeichen: Option<u32>,
}

// ------------------------------------------------------- schreibend (Teil 2)

/// Parameter von `abap_lock`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct SperrParam {
    /// System; bei genau einem darf der Name fehlen.
    #[serde(default)]
    pub system: Option<String>,
    /// Objektname, z. B. `ZCL_MY_CLASS`.
    #[serde(default)]
    pub name: Option<String>,
    /// Objekt-URL, z. B. `/sap/bc/adt/oo/classes/zcl_my_class`. Geht vor `name`.
    #[serde(default, rename = "objectUrl")]
    pub object_url: Option<String>,
    /// Art als Hinweis für die Suche, z. B. `CLAS/OC`.
    #[serde(rename = "type", alias = "typ", default)]
    pub typ: Option<String>,
    /// Sperrmodus: `MODIFY` (Standard) oder `EDIT`.
    #[serde(default, rename = "accessMode")]
    pub access_mode: Option<String>,
}

impl SperrParam {
    fn objekt_param(&self) -> ObjektParam {
        ObjektParam {
            system: self.system.clone(),
            name: self.name.clone(),
            object_url: self.object_url.clone(),
            typ: self.typ.clone(),
        }
    }
}

/// Parameter von `abap_unlock`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct EntsperrParam {
    /// System; bei genau einem darf der Name fehlen.
    #[serde(default)]
    pub system: Option<String>,
    /// Objektname.
    #[serde(default)]
    pub name: Option<String>,
    /// Objekt-URL. Geht vor `name`.
    #[serde(default, rename = "objectUrl")]
    pub object_url: Option<String>,
    /// Art als Hinweis für die Suche.
    #[serde(rename = "type", alias = "typ", default)]
    pub typ: Option<String>,
    /// Der Handle aus `abap_lock`.
    #[serde(rename = "lockHandle")]
    pub lock_handle: String,
}

impl EntsperrParam {
    fn objekt_param(&self) -> ObjektParam {
        ObjektParam {
            system: self.system.clone(),
            name: self.name.clone(),
            object_url: self.object_url.clone(),
            typ: self.typ.clone(),
        }
    }
}

/// Parameter von `abap_write`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct SchreibParam {
    /// System; bei genau einem darf der Name fehlen.
    #[serde(default)]
    pub system: Option<String>,
    /// Objektname.
    #[serde(default)]
    pub name: Option<String>,
    /// Objekt-URL. Geht vor `name`.
    #[serde(default, rename = "objectUrl")]
    pub object_url: Option<String>,
    /// Art als Hinweis für die Suche.
    #[serde(rename = "type", alias = "typ", default)]
    pub typ: Option<String>,
    /// Der vollständige neue Quelltext (höchstens 2 MB). Genau eins von
    /// `source` und `sourceFile`.
    #[serde(default)]
    pub source: Option<String>,
    /// Eine Datei im Arbeitsordner statt `source` (höchstens 2 MB, UTF-8).
    /// Genau eins von `source` und `sourceFile`.
    #[serde(default, rename = "sourceFile", alias = "source_file")]
    pub source_file: Option<String>,
    /// Transportauftrag, z. B. `DEVK900123`.
    #[serde(default)]
    pub transport: Option<String>,
    /// Handle aus `abap_lock`. Ohne Angabe wird gesperrt und wieder entsperrt.
    #[serde(default, rename = "lockHandle")]
    pub lock_handle: Option<String>,
    /// `main` (Standard), `testclasses`, `definitions`, `implementations` oder `macros`.
    #[serde(default)]
    pub include: Option<String>,
    /// Auch schreiben, wenn die neue Quelle deutlich kürzer ist als die
    /// gespeicherte (weniger als die Hälfte). Standard `false`.
    #[serde(default, rename = "allow_shrink", alias = "allowShrink")]
    pub allow_shrink: Option<bool>,
}

impl SchreibParam {
    fn objekt_param(&self) -> ObjektParam {
        ObjektParam {
            system: self.system.clone(),
            name: self.name.clone(),
            object_url: self.object_url.clone(),
            typ: self.typ.clone(),
        }
    }
}

/// Parameter von `abap_classrun`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct KlassenlaufParam {
    /// System; bei genau einem darf der Name fehlen.
    #[serde(default)]
    pub system: Option<String>,
    /// Klasse mit `IF_OO_ADT_CLASSRUN`, z. B. `ZCL_DEMO_RUN`.
    pub name: String,
    /// So viele Zeichen der Ausgabe kommen höchstens zurück. Standard 20000.
    #[serde(rename = "max_chars", alias = "max_zeichen", default)]
    pub max_zeichen: Option<u32>,
}

/// Parameter von `abap_delete`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct LoeschParam {
    /// System; bei genau einem darf der Name fehlen.
    #[serde(default)]
    pub system: Option<String>,
    /// Objektname.
    #[serde(default)]
    pub name: Option<String>,
    /// Objekt-URL. Geht vor `name`.
    #[serde(default, rename = "objectUrl")]
    pub object_url: Option<String>,
    /// Art als Hinweis für die Suche.
    #[serde(rename = "type", alias = "typ", default)]
    pub typ: Option<String>,
    /// Transportauftrag; ohne Angabe gilt der Auftrag aus der Sperre.
    #[serde(default)]
    pub transport: Option<String>,
    /// Den Quelltext vor dem Löschen lesen und mitgeben. Standard `true`.
    #[serde(default)]
    pub backup: Option<bool>,
}

impl LoeschParam {
    fn objekt_param(&self) -> ObjektParam {
        ObjektParam {
            system: self.system.clone(),
            name: self.name.clone(),
            object_url: self.object_url.clone(),
            typ: self.typ.clone(),
        }
    }
}

/// Parameter von `abap_activate`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct AktivierParam {
    /// System; bei genau einem darf der Name fehlen.
    #[serde(default)]
    pub system: Option<String>,
    /// Objektname.
    #[serde(default)]
    pub name: Option<String>,
    /// Objekt-URL. Geht vor `name`.
    #[serde(default, rename = "objectUrl")]
    pub object_url: Option<String>,
    /// Art als Hinweis für die Suche.
    #[serde(rename = "type", alias = "typ", default)]
    pub typ: Option<String>,
    /// Vorprüfung anfordern. Standard `true`.
    #[serde(default, rename = "preauditRequested")]
    pub preaudit_requested: Option<bool>,
}

impl AktivierParam {
    fn objekt_param(&self) -> ObjektParam {
        ObjektParam {
            system: self.system.clone(),
            name: self.name.clone(),
            object_url: self.object_url.clone(),
            typ: self.typ.clone(),
        }
    }
}

/// Parameter von `abap_create_object`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct AnlegenParam {
    /// System; bei genau einem darf der Name fehlen.
    #[serde(default)]
    pub system: Option<String>,
    /// Objektart: `CLAS/OC`, `INTF/OI`, `PROG/P`, `PROG/I`, `FUGR/F`, `FUGR/FF`,
    /// `FUGR/I`, `TABL/DT`, `TABL/DS` (Struktur), `TTYP/DA`, `DTEL/DE`,
    /// `DOMA/DD` oder `DDLS/DF`.
    #[serde(rename = "objectType")]
    pub object_type: String,
    /// Name des neuen Objekts, z. B. `ZCL_NEU`.
    pub name: String,
    /// Paket, in das angelegt wird (lokal `$…`, z. B. `$TMP`, sonst Z*, Y*, /…/). Bei
    /// `FUGR/FF` nicht nötig: der Baustein liegt im Paket der Funktionsgruppe.
    #[serde(default, rename = "parentName")]
    pub parent_name: Option<String>,
    /// Funktionsgruppe, in der ein Funktionsbaustein (`FUGR/FF`) oder ein
    /// Include (`FUGR/I`) entsteht. Pflicht bei `FUGR/FF`; bei `FUGR/I`
    /// optional, der Name nennt die Gruppe schon. Die Gruppe muss es geben.
    #[serde(default, rename = "functionGroup")]
    pub function_group: Option<String>,
    /// Beschreibung des Objekts.
    pub description: String,
    /// Originalsprache des Objekts als zweistelliger Schlüssel (`DE`, `EN`).
    /// Standard `EN`; bei `FUGR/FF` ohne Wirkung (der Rumpf trägt keine Sprache).
    #[serde(default)]
    pub language: Option<String>,
    /// Transportauftrag.
    #[serde(default)]
    pub transport: Option<String>,
}

/// Ein Textelement, wie der Agent es übergibt.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
pub struct ElementParam {
    /// Schlüssel, z. B. `001` oder `LISTHEADER`.
    pub id: String,
    /// Der Text.
    pub text: String,
    /// Höchstlänge (nur Textsymbole).
    #[serde(default, rename = "maxLength")]
    pub max_length: Option<u32>,
}

/// Parameter von `abap_set_text_elements`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct TextelementeSchreibenParam {
    /// System; bei genau einem darf der Name fehlen.
    #[serde(default)]
    pub system: Option<String>,
    /// Objektname.
    #[serde(default)]
    pub name: Option<String>,
    /// Objekt-URL. Geht vor `name`.
    #[serde(default, rename = "objectUrl")]
    pub object_url: Option<String>,
    /// Art als Hinweis für die Suche.
    #[serde(rename = "type", alias = "typ", default)]
    pub typ: Option<String>,
    /// `symbols`, `selections` oder `headings`.
    pub category: String,
    /// Die zu schreibenden Elemente.
    pub elements: Vec<ElementParam>,
    /// Transportauftrag.
    #[serde(default)]
    pub transport: Option<String>,
    /// Handle aus `abap_lock`. Ohne Angabe wird gesperrt und wieder entsperrt.
    #[serde(default, rename = "lockHandle")]
    pub lock_handle: Option<String>,
}

impl TextelementeSchreibenParam {
    fn objekt_param(&self) -> ObjektParam {
        ObjektParam {
            system: self.system.clone(),
            name: self.name.clone(),
            object_url: self.object_url.clone(),
            typ: self.typ.clone(),
        }
    }
}

/// Parameter von `abap_enhancement_read`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct ErweiterungParam {
    /// System; bei genau einem darf der Name fehlen.
    #[serde(default)]
    pub system: Option<String>,
    /// Name der BAdI-Implementierung, z. B. `ZDEMO_ENH`.
    pub name: String,
    /// So viele Zeichen des Rohtexts kommen höchstens zurück, wenn die
    /// Antwortform unbekannt ist. Standard 20000.
    #[serde(rename = "max_chars", alias = "max_zeichen", default)]
    pub max_zeichen: Option<u32>,
}

/// Parameter von `abap_table_settings`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct TabelleneinstellungenParam {
    /// System; bei genau einem darf der Name fehlen.
    #[serde(default)]
    pub system: Option<String>,
    /// Name der Tabelle, z. B. `ZTABLE`.
    pub name: String,
    /// So viele Zeichen des Rohtexts kommen höchstens zurück, wenn die
    /// Antwortform unbekannt ist. Standard 20000.
    #[serde(rename = "max_chars", alias = "max_zeichen", default)]
    pub max_zeichen: Option<u32>,
}

/// Parameter von `abap_bsp_read`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct BspParam {
    /// System; bei genau einem darf der Name fehlen.
    #[serde(default)]
    pub system: Option<String>,
    /// Die App im Ablagedienst, z. B. `ZAPP` oder `/abc/zapp`.
    pub app: String,
    /// Eine Datei innerhalb der App, z. B. `webapp/Component.js`. Ohne Angabe
    /// kommt die Ordnerliste der App.
    #[serde(default)]
    pub path: Option<String>,
    /// So viele Zeichen kommen höchstens zurück. Standard 20000.
    #[serde(rename = "max_chars", alias = "max_zeichen", default)]
    pub max_zeichen: Option<u32>,
}

/// Parameter von `abap_adt_get`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct AdtGetParam {
    /// System; bei genau einem darf der Name fehlen.
    #[serde(default)]
    pub system: Option<String>,
    /// Ein Pfad unterhalb von `/sap/bc/adt/`, z. B.
    /// `/sap/bc/adt/ddic/tabletypes/zttyp`. Kein Schema, kein Host, kein `..`.
    pub path: String,
    /// Abfrageparameter; Name und Wert werden kodiert.
    #[serde(default)]
    pub query: BTreeMap<String, String>,
    /// Der `Accept`-Kopf. Standard `*/*`.
    #[serde(default)]
    pub accept: Option<String>,
    /// So viele Zeichen kommen höchstens zurück. Standard 20000.
    #[serde(rename = "max_chars", alias = "max_zeichen", default)]
    pub max_zeichen: Option<u32>,
}

/// Parameter von `abap_ddic_put`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct DdicPutParam {
    /// System; bei genau einem darf der Name fehlen.
    #[serde(default)]
    pub system: Option<String>,
    /// Name des DDIC-Objekts, z. B. `ZDEMO_DOM`.
    pub name: String,
    /// Art des Objekts: `DOMA/DD` (Domäne), `DTEL/DE` (Datenelement) oder
    /// `TTYP/DA` (Tabellentyp).
    #[serde(rename = "objectType", alias = "object_type")]
    pub object_type: String,
    /// Das vollständige XML des Objekts, z. B. aus `abap_ddic_get`.
    pub xml: String,
    /// Transportauftrag; ohne Angabe gilt der Auftrag aus der Sperre.
    #[serde(default)]
    pub transport: Option<String>,
    /// Handle aus `abap_lock`. Ohne Angabe wird gesperrt und wieder entsperrt.
    #[serde(default, rename = "lockHandle")]
    pub lock_handle: Option<String>,
}

/// Parameter von `abap_messageclass_read`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct MeldungsklasseParam {
    /// System; bei genau einem darf der Name fehlen.
    #[serde(default)]
    pub system: Option<String>,
    /// Name der Nachrichtenklasse, z. B. `ZDEMO_MSG`.
    pub name: String,
}

/// Parameter von `abap_messageclass_create`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct MeldungsklasseAnlegenParam {
    /// System; bei genau einem darf der Name fehlen.
    #[serde(default)]
    pub system: Option<String>,
    /// Name der neuen Nachrichtenklasse, z. B. `ZDEMO_MSG`.
    pub name: String,
    /// Paket, in das angelegt wird (lokal `$…`, z. B. `$TMP`, sonst Z*, Y*, /…/).
    #[serde(rename = "package", alias = "parentName")]
    pub package: String,
    /// Beschreibung der Nachrichtenklasse.
    pub description: String,
    /// Originalsprache als zweistelliger Schlüssel (`DE`, `EN`). Standard `EN`.
    #[serde(default)]
    pub language: Option<String>,
    /// Transportauftrag.
    #[serde(default)]
    pub transport: Option<String>,
}

/// Eine Nachricht, wie der Agent sie übergibt.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
pub struct NachrichtParam {
    /// Nummer, dreistellig (`001`) – `1` und `01` werden aufgeführt.
    pub number: String,
    /// Text, höchstens 73 Zeichen.
    pub text: String,
    /// Selbsterklärend (`mc:selfexplainatory`). Standard `false`.
    #[serde(default, rename = "selfExplanatory")]
    pub self_explanatory: Option<bool>,
}

/// Parameter von `abap_messages_set`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct MeldungenSetzenParam {
    /// System; bei genau einem darf der Name fehlen.
    #[serde(default)]
    pub system: Option<String>,
    /// Name der Nachrichtenklasse, z. B. `ZDEMO_MSG`.
    pub name: String,
    /// Die zu setzenden Nachrichten; vorhandene Nummern werden geändert.
    pub messages: Vec<NachrichtParam>,
    /// Transportauftrag; ohne Angabe gilt der Auftrag aus der Sperre.
    #[serde(default)]
    pub transport: Option<String>,
    /// Handle aus `abap_lock`. Ohne Angabe wird gesperrt und wieder entsperrt.
    #[serde(default, rename = "lockHandle")]
    pub lock_handle: Option<String>,
}

/// Parameter von `abap_package_create`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct PaketParam {
    /// System; bei genau einem darf der Name fehlen.
    #[serde(default)]
    pub system: Option<String>,
    /// Name des neuen Pakets, z. B. `ZDEMO` oder `$DEMO`.
    pub name: String,
    /// Paket, in dem das neue liegt, z. B. `$TMP` oder `ZDEMO_OBEN`.
    #[serde(default, rename = "superPackage")]
    pub super_package: String,
    /// Beschreibung des Pakets.
    pub description: String,
    /// `development` (Standard: Objekte erlaubt) oder `main` (nur Unterpakete).
    #[serde(default, rename = "packageType")]
    pub package_type: Option<String>,
    /// Softwarekomponente, z. B. `HOME`. Ohne Angabe aus dem Oberpaket
    /// (`TDEVC-DLVUNIT`); bei lokalen Paketen immer `LOCAL`.
    #[serde(default, rename = "softwareComponent")]
    pub software_component: Option<String>,
    /// Transportschicht, z. B. `ZA4H`. Ohne Angabe aus dem Oberpaket
    /// (`TDEVC-PDEVCLASS`); lokale Pakete haben keine.
    #[serde(default, rename = "transportLayer")]
    pub transport_layer: Option<String>,
    /// Originalsprache als zweistelliger Schlüssel (`DE`, `EN`). Standard `EN`.
    #[serde(default)]
    pub language: Option<String>,
    /// Transportauftrag; bei lokalen Paketen wirkungslos.
    #[serde(default)]
    pub transport: Option<String>,
}

/// Parameter von `abap_change_package`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct PaketwechselParam {
    /// System; bei genau einem darf der Name fehlen.
    #[serde(default)]
    pub system: Option<String>,
    /// Objektname, z. B. `ZCL_DEMO`.
    #[serde(default)]
    pub name: Option<String>,
    /// Objekt-URL. Geht vor `name`.
    #[serde(default, rename = "objectUrl")]
    pub object_url: Option<String>,
    /// Art als Hinweis für die Suche, z. B. `CLAS/OC`.
    #[serde(rename = "type", alias = "typ", default)]
    pub typ: Option<String>,
    /// Zielpaket, z. B. `ZDEMO` oder `$TMP`.
    #[serde(default, rename = "newPackage")]
    pub new_package: String,
    /// Transportauftrag, in den das Objekt wandert.
    #[serde(default)]
    pub transport: Option<String>,
}

impl PaketwechselParam {
    fn objekt_param(&self) -> ObjektParam {
        ObjektParam {
            system: self.system.clone(),
            name: self.name.clone(),
            object_url: self.object_url.clone(),
            typ: self.typ.clone(),
        }
    }
}

// -------------------------------------------------------------- MCP-Anker

impl ServerHandler for AbapServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(quiver_tools_kern::mcp::server_info(&self.zugang))
            .with_instructions(format!(
                "ABAP over SAP ADT: search and read objects, view tables and free SELECTs, check \
                 syntax, run unit tests and ATC, look at short dumps (header data, filters, one \
                 dump in full), traces and transports. Changing: \
                 lock, write source, activate, create and text elements, and DDIC domains and data \
                 elements as XML – but only for objects in \
                 the customer namespace (Z*, Y*, /…/) and only when the `write` switch is on for the \
                 system (default: off). When it is off, the writing tools answer with the note and \
                 send no request to SAP. The user creates the {MEHRFACH_TITEL} ({MEHRFACH_EINZAHL}e) \
                 in the quiver window under Tools → {TITEL}; every tool takes `system`, and with \
                 exactly one system the name may be left out. If the list is missing, the tools say \
                 so as plain text.",
            ))
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, McpError> {
        Ok(ListToolsResult::with_all_items(self.werkzeuge()))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, McpError> {
        self.aufrufen(request.name.as_ref(), request.arguments)
            .await
            .map(CallToolResponse::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use quiver_tools_kern::Zugang;
    use serde_json::json;

    use crate::Abap;

    /// Ein Server ohne Systeme.
    fn ohne_systeme() -> AbapServer {
        AbapServer::mit(
            Zugang::mit_umgebung(&Abap, |_| None),
            Ok(Sammlung::default()),
        )
    }

    fn aufruf(server: &AbapServer, name: &str, argumente: Value) -> Ergebnis {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let objekt = argumente.as_object().cloned().unwrap_or_default();
        runtime.block_on(server.aufrufen(name, Some(objekt)))
    }

    /// Der Text einer Antwort.
    fn text_von(ergebnis: CallToolResult) -> String {
        ergebnis.content[0]
            .as_text()
            .expect("keine Textantwort")
            .text
            .clone()
    }

    fn system() -> System {
        System {
            name: "dev-100".into(),
            benutzer: "DEVELOPER".into(),
            url: "https://sap.example.test:44300".into(),
            mandant: "100".into(),
            sprache: "DE".into(),
            passwort: "geheim-4711".into(),
            zertifikat_pruefen: true,
            zertifikat_warnung: None,
            schreiben: true,
            ausfuehren: true,
            ca_zertifikat: None,
            quellordner: None,
            hindernis: None,
        }
    }

    #[test]
    fn alle_werkzeuge_nehmen_ein_system_und_tragen_den_richtigen_hinweis() {
        let server = ohne_systeme();
        let werkzeuge = server.werkzeuge();
        assert_eq!(werkzeuge.len(), 40, "39 Werkzeuge plus abap_profile");

        let schreibend = [
            "abap_write",
            "abap_activate",
            "abap_create_object",
            "abap_set_text_elements",
            "abap_classrun",
            "abap_delete",
            "abap_ddic_put",
            "abap_messageclass_create",
            "abap_messages_set",
            "abap_package_create",
            "abap_change_package",
        ];
        let aendernd = ["abap_lock", "abap_unlock"];

        for werkzeug in &werkzeuge {
            let hinweise = werkzeug.annotations.as_ref().expect("Hinweise fehlen");
            let name = werkzeug.name.as_ref();
            let destruktiv = schreibend.contains(&name);
            let allein_aendernd = aendernd.contains(&name);
            let lesend = !destruktiv && !allein_aendernd;
            assert_eq!(hinweise.read_only_hint, Some(lesend), "{name}");
            assert_eq!(hinweise.destructive_hint, Some(destruktiv), "{name}");
            // Alle Werkzeuge dieses Tools tragen einen Titel – die 28 eigenen
            // direkt, `abap_profile` aus dem Kern in den Hinweisen.
            if name == "abap_profile" {
                assert!(hinweise.title.is_some(), "{name} hat keinen Titel");
            } else {
                assert!(werkzeug.title.is_some(), "{name} hat keinen Titel");
            }
        }

        // Jedes Werkzeug außer `abap_profile` und `abap_create_object` nimmt
        // `system`; create_object bekommt es auch (nur nicht als Objekt).
        for werkzeug in &werkzeuge {
            let eigenschaften = &werkzeug.input_schema["properties"];
            if werkzeug.name.as_ref() == "abap_profile" {
                continue;
            }
            assert!(
                eigenschaften.get("system").is_some(),
                "{} kennt kein `system`: {eigenschaften:?}",
                werkzeug.name
            );
        }

        // Die Namen stehen in einer festen Reihenfolge: erst lesend, dann
        // schreibend, zuletzt das Profil. Neue lesende Werkzeuge hängen hinten
        // an die lesenden – darum wird ab `abap_lock` gezählt und nicht ab 0.
        let namen: Vec<&str> = werkzeuge.iter().map(|w| w.name.as_ref()).collect();
        let ab_lock = namen
            .iter()
            .position(|name| *name == "abap_lock")
            .expect("abap_lock fehlt");
        // Das letzte lesende Werkzeug – die lesenden stehen davor.
        assert!(namen[..ab_lock].contains(&"abap_messageclass_read"));
        assert!(namen[..ab_lock].contains(&"abap_enhancement_read"));
        let erwartet = [
            "abap_unlock",
            "abap_write",
            "abap_activate",
            "abap_create_object",
            "abap_set_text_elements",
            "abap_classrun",
            "abap_delete",
            "abap_ddic_put",
            "abap_messageclass_create",
            "abap_messages_set",
            "abap_package_create",
            "abap_change_package",
            "abap_profile",
        ];
        assert_eq!(&namen[ab_lock + 1..], &erwartet[..]);
    }

    #[test]
    fn die_parameterbeschreibungen_nennen_alle_objektarten() {
        let server = ohne_systeme();
        let werkzeuge = server.werkzeuge();
        let eigenschaften = |name: &str| {
            werkzeuge
                .iter()
                .find(|werkzeug| werkzeug.name.as_ref() == name)
                .map(|werkzeug| werkzeug.input_schema["properties"].clone())
                .unwrap_or_else(|| panic!("{name} fehlt"))
        };
        let beschreibung = |werkzeug: &str, feld: &str| -> String {
            eigenschaften(werkzeug)[feld]["description"]
                .as_str()
                .unwrap_or_default()
                .to_string()
        };

        // Jede anlegbare Objektart steht auch in der Beschreibung von
        // `objectType` – nicht nur in der Werkzeugbeschreibung.
        let create = beschreibung("abap_create_object", "objectType");
        for art in crate::schreiben::ANLEGBAR {
            assert!(create.contains(art.typ), "{} fehlt in: {create}", art.typ);
        }
        let gruppe = beschreibung("abap_create_object", "functionGroup");
        assert!(gruppe.contains("FUGR/FF"), "{gruppe}");
        assert!(gruppe.contains("FUGR/I"), "{gruppe}");

        // Und der Tabellentyp `TTYP/DA` bei beiden DDIC-Werkzeugen.
        for werkzeug in ["abap_ddic_get", "abap_ddic_put"] {
            let text = beschreibung(werkzeug, "objectType");
            assert!(text.contains("TTYP/DA"), "{werkzeug}: {text}");
            assert!(text.contains("DOMA/DD"), "{werkzeug}: {text}");
            assert!(text.contains("DTEL/DE"), "{werkzeug}: {text}");
        }
    }

    #[test]
    fn das_profil_nennt_bei_einer_liste_die_systeme_ohne_passwort() {
        let server = mit_einem_system();
        let text = text_von(aufruf(&server, "abap_profile", json!({})).unwrap());
        assert!(text.contains("dev-100"), "{text}");
        assert!(text.contains("Schreiben aus"), "{text}");
        assert!(text.contains("Ausführen aus"), "{text}");
        assert!(!text.contains("geheim-4711"), "{text}");

        // Ohne Systeme bleibt es beim Hinweis, kein Fehler.
        let text = text_von(aufruf(&ohne_systeme(), "abap_profile", json!({})).unwrap());
        assert!(text.contains("Zugang fehlt"), "{text}");
    }

    #[test]
    fn ohne_systeme_kommt_der_hinweis_und_kein_fehler() {
        let server = ohne_systeme();
        for (name, argumente) in [
            ("abap_status", json!({})),
            ("abap_test_connection", json!({})),
            ("abap_search", json!({ "query": "Z*" })),
            ("abap_read", json!({ "name": "ZCL_DEMO" })),
            ("abap_table", json!({ "table": "SFLIGHT" })),
            ("abap_lock", json!({ "name": "ZCL_DEMO" })),
            (
                "abap_write",
                json!({ "name": "ZCL_DEMO", "source": "REPORT x." }),
            ),
        ] {
            let ergebnis = aufruf(&server, name, argumente).unwrap();
            let text = ergebnis.content[0].as_text().unwrap().text.clone();
            assert!(text.contains("Zugang fehlt"), "{name}: {text}");
            assert!(text.contains("Tools → ABAP"), "{name}: {text}");
        }
    }

    /// Ein Server mit genau einem System: Parameterprüfungen laufen ohne Netz.
    fn mit_einem_system() -> AbapServer {
        let zugang = quiver_tools_kern::zugaenge::Zugang {
            name: "dev-100".into(),
            werte: [
                ("benutzer", "DEVELOPER"),
                ("url", "https://sap-dev.example.test:44300"),
                ("mandant", "100"),
                ("passwort", "geheim-4711"),
            ]
            .into_iter()
            .map(|(feld, wert)| (feld.to_string(), wert.to_string()))
            .collect(),
        };
        AbapServer::mit(
            Zugang::mit_umgebung(&Abap, |_| None),
            Ok(Sammlung::aus_zugaengen(vec![zugang]).unwrap()),
        )
    }

    #[test]
    fn leere_pflichtparameter_und_unbekannte_werkzeuge_sind_parameterfehler() {
        let server = mit_einem_system();
        let fehler = aufruf(&server, "abap_search", json!({ "query": "  " })).unwrap_err();
        assert!(fehler.message.contains("query"), "{}", fehler.message);

        let fehler = aufruf(&server, "abap_gibtsnicht", json!({})).unwrap_err();
        assert!(
            fehler.message.contains("abap_gibtsnicht"),
            "{}",
            fehler.message
        );

        let fehler = aufruf(&server, "abap_search", json!({ "query": 42 })).unwrap_err();
        assert!(fehler.message.contains("Parameter"), "{}", fehler.message);
    }

    #[test]
    fn status_und_profil_melden_eine_abgeschaltete_zertifikatspruefung() {
        let zugang = |name: &str, extra: &[(&str, &str)]| {
            let mut werte = vec![
                ("benutzer", "DEVELOPER"),
                ("url", "https://sap.example.test:44300"),
                ("mandant", "100"),
                ("passwort", "geheim-4711"),
            ];
            werte.extend_from_slice(extra);
            quiver_tools_kern::zugaenge::Zugang {
                name: name.into(),
                werte: werte
                    .into_iter()
                    .map(|(feld, wert)| (feld.to_string(), wert.to_string()))
                    .collect(),
            }
        };
        let sammlung =
            Sammlung::aus_zugaengen(vec![zugang("ohne", &[("zertifikat_pruefen", "aus")])])
                .unwrap();
        let server = AbapServer::mit(Zugang::mit_umgebung(&Abap, |_| None), Ok(sammlung));

        for werkzeug in ["abap_status", "abap_profile"] {
            let text = text_von(aufruf(&server, werkzeug, json!({})).unwrap());
            assert!(
                text.contains("verifyCertificate: false"),
                "{werkzeug}: {text}"
            );
            assert!(text.contains("Abhören"), "{werkzeug}: {text}");
            assert!(text.contains("CA-Zertifikat"), "{werkzeug}: {text}");
            assert!(!text.contains("geheim-4711"), "{werkzeug}: {text}");
        }

        // Mit eingeschaltetem Schalter bleibt der Hinweis aus.
        let sammlung = Sammlung::aus_zugaengen(vec![zugang("mit", &[])]).unwrap();
        let server = AbapServer::mit(Zugang::mit_umgebung(&Abap, |_| None), Ok(sammlung));
        let text = text_von(aufruf(&server, "abap_status", json!({})).unwrap());
        assert!(text.contains("verifyCertificate: true"), "{text}");
        assert!(!text.contains("Abhören"), "{text}");
    }

    #[test]
    fn mehrere_systeme_verlangen_einen_namen() {
        let sammlung = Sammlung::aus_zugaengen(vec![
            quiver_tools_kern::zugaenge::Zugang {
                name: "dev-100".into(),
                werte: [
                    ("benutzer", "DEVELOPER"),
                    ("url", "https://sap-dev.example.test:44300"),
                    ("mandant", "100"),
                    ("passwort", "geheim-4711"),
                ]
                .into_iter()
                .map(|(feld, wert)| (feld.to_string(), wert.to_string()))
                .collect(),
            },
            quiver_tools_kern::zugaenge::Zugang {
                name: "qas-200".into(),
                werte: [
                    ("benutzer", "DEVELOPER"),
                    ("url", "https://sap-qas.example.test:44300"),
                    ("mandant", "200"),
                    ("passwort", "geheim-4712"),
                ]
                .into_iter()
                .map(|(feld, wert)| (feld.to_string(), wert.to_string()))
                .collect(),
            },
        ])
        .unwrap();
        let server = AbapServer::mit(Zugang::mit_umgebung(&Abap, |_| None), Ok(sammlung));

        let ergebnis = aufruf(&server, "abap_status", json!({})).unwrap();
        let text = ergebnis.content[0].as_text().unwrap().text.clone();
        assert!(text.contains("dev-100"), "{text}");
        assert!(text.contains("qas-200"), "{text}");
        assert!(!text.contains("geheim-4711"), "{text}");

        let fehler = aufruf(&server, "abap_search", json!({ "query": "Z*" })).unwrap_err();
        assert!(
            fehler.message.contains("mehrere Systeme"),
            "{}",
            fehler.message
        );

        let fehler = aufruf(
            &server,
            "abap_search",
            json!({ "query": "Z*", "system": "gibtsnicht" }),
        )
        .unwrap_err();
        assert!(fehler.message.contains("gibtsnicht"), "{}", fehler.message);
    }

    /// Der Pfad von `abap_adt_get`: nur ein Pfad unterhalb von `/sap/bc/adt/`.
    #[test]
    fn der_allgemeine_pfad_bleibt_im_adt_bereich() {
        for gut in [
            "/sap/bc/adt/discovery",
            "/sap/bc/adt/ddic/tabletypes/zttyp",
            "/sap/bc/adt/oo/classes/%2fabc%2fcl_x/source/main",
        ] {
            assert_eq!(adt_pfad(gut).unwrap(), gut);
        }
        for boese in [
            "",
            "   ",
            "/sap/bc/adt",
            "/sap/bc/adt/",
            "/sap/bc/gui/x",
            "sap/bc/adt/x",
            "https://sap.example.test/sap/bc/adt/x",
            "//sap.example.test/sap/bc/adt/x",
            "/sap/bc/adt/../public/ping",
            "/sap/bc/adt/%2E%2E/%2E%2E/x",
            "/sap/bc/adt/.%2e/public/ping",
            "/sap/bc/adt/%2e./public/ping",
            "/sap/bc/adt/x?y=1",
            "/sap/bc/adt/x#start=1",
            "https://x:y@/sap/bc/adt/x",
            "/sap/bc/adt/x
Host: andere",
        ] {
            assert!(adt_pfad(boese).is_err(), "{boese:?}");
        }

        // `accept` ist ohne Angabe `*/*`, sonst der übergebene Kopf.
        assert_eq!(annahme(None).unwrap(), "*/*");
        assert_eq!(annahme(Some("  ")).unwrap(), "*/*");
        assert_eq!(annahme(Some("application/xml")).unwrap(), "application/xml");
        assert!(annahme(Some("text/plain\r\nX: y")).is_err());

        // Ein leerer Abfrageparameter ist ein Fehler, Leerraum am Rand nicht.
        assert_eq!(adt_query_teil(" 10 ", "query").unwrap(), "10");
        assert!(adt_query_teil("  ", "query").is_err());
        assert!(adt_query_teil("a\nb", "query").is_err());
    }

    #[test]
    fn die_helfer_rechnen_richtig() {
        assert_eq!(zeilen(&None), 100);
        assert_eq!(zeilen(&Some(0)), 1);
        assert_eq!(zeilen(&Some(5000)), 1000);
        assert_eq!(benutzer(&None, &system()), "DEVELOPER");
        assert_eq!(benutzer(&Some("  sap*  ".into()), &system()), "SAP*");
        assert_eq!(
            xml_attribut("/a?b=1&c=\"x\"<y>"),
            "/a?b=1&amp;c=&quot;x&quot;&lt;y&gt;"
        );
        let fehler = fehler_zu_mcp(
            &system(),
            AdtFehler::Anmeldung {
                system: "dev-100".into(),
            },
        );
        assert!(fehler.message.contains("dev-100"), "{}", fehler.message);
        assert!(
            !fehler.message.contains("geheim-4711"),
            "{}",
            fehler.message
        );
    }

    #[test]
    fn eine_kaputte_systemliste_ist_ein_parameterfehler() {
        let server = AbapServer::mit(
            Zugang::mit_umgebung(&Abap, |_| None),
            Sammlung::mit_umgebung(|_| Some("[{\"name\":".to_string())),
        );
        let fehler = aufruf(&server, "abap_status", json!({})).unwrap_err();
        assert!(
            fehler.message.contains("QUIVER_ACCESS"),
            "{}",
            fehler.message
        );
    }
}
