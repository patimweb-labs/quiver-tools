# Offene Punkte

- [ ] Outline: `insecureTls` der Vorlage (selbstsignierte Zertifikate) fehlt – für selbst gehostete Instanzen ggf. als Schalter-Feld nachrüsten. (Der bisherige Leseversuch auf `zertifikat_pruefen` war toter Code – das Feld gibt es im Eintrag nicht – und ist entfernt; `outline_profile` meldet darum `verifyCertificate: true`.)
- [ ] Testlücke Zertifikat (ADR 0018): ein Rundlauf gegen ein selbstsigniertes Zertifikat auf einem **Nicht-Loopback-Namen** fehlt. Die Attrappen der Crates antworten auf `http`, und ein Zertifikat lässt sich im Test nicht ohne zusätzliche Abhängigkeit (Zertifikatserzeuger, z. B. `rcgen`, plus TLS-Server) herstellen. Bis dahin prüft `kern::net` die Regel und den gebauten Client (er spricht den echten Hostnamen an und beginnt TLS).
- [ ] Parameternamen gemischt (deutsch/englisch, z. B. `collection_id`, `max_zeichen`); einheitlich festlegen.
- [ ] Kein `tracing-subscriber` im Kern – `tracing`-Ereignisse sind stumm.
- [ ] Mehrere Zugänge je Tool: heute genau ein Zugang `standard`. Ein zweites Wiki oder Postfach braucht einen zweiten Bibliothekseintrag.
- [ ] „Testen“-Knopf in quiver: `Werkzeug::testen` und `quiver-<tool> testen` sind da, quiver ruft sie noch nicht auf.
- [ ] `README.de.md` fehlt.
- [ ] Deutsche Tool-Namen (Phase 2): `m365` (`mails_suchen`, `mail_lesen`, `mail_senden`, `termine`,
  `termin_anlegen`, `dateien_suchen`, `termin_loeschen`, `mail_loeschen`) und daraus abgeleitete
  Namen (`teams_*`, `planner_*`, `todo_*`, `kontakte_*`, `personen_*`, `onenote_*`, `dateien_*`,
  `ordner_*`, `sharepoint_*`). Die Umbenennung braucht eine Migration der Freigaben und Allowlists
  im Client.
- [ ] Zwei Feldnamen bleiben deutsch, weil eine Umbenennung das gespeicherte Passwort im Client
  verlöre: `anmelde_passwort` und `sudo_passwort` (SSH, in `QUIVER_ACCESS`). Phase 2 braucht eine
  Migration auf der Client-Seite.
- [ ] Ergebnisfelder von `zep` sind die des offiziellen ZEP-MCP und bleiben, wie ZEP sie liefert.
- [ ] E-Mail: PDF-Text aus Anhängen (Vorlage `pdf-reader.ts`) fehlt vorerst; `email_read` nennt Anhänge nur.
- [ ] E-Mail: `email_send` kennt weder HTML-Rumpf (`html`) noch lokale Anhänge (`attachmentPaths`) der Vorlage.
- [ ] E-Mail: `email_read` lädt keine Anhänge herunter (`downloadDir` der Vorlage fehlt).
- [ ] E-Mail: IMAP prüft gegen `webpki-roots`, nicht gegen den System-Speicher. Für Server mit Firmen-CA `rustls-native-certs` nachziehen (ADR 0003).
- [ ] E-Mail: Gmail wird über die Domain (`gmail.com`, `googlemail.com`) erkannt, damit keine zweite Kopie in „Gesendet“ landet. Andere Anbieter, die selbst ablegen, bekommen die Kopie doppelt.
- [ ] E-Mail: STARTTLS (IMAP) ist eigener Code und nur über den ignorierten `imap_echt`-Test gegen einen echten Server geprüft.
- [ ] E-Mail: mehrere Nachrichten je Aufruf (UID-Bereiche, Massen-Flaggen) gibt es nicht; die Vorlage auch nicht.
- [ ] ZEP: Den Aufbau der echten ZEP-Anmeldeseiten kennen wir nicht. Der HTML-Formularleser ist gegen die eigene Attrappe getestet; der begleitete erste Test ist `quiver-zep routine-pruefen`. MFA/Einmalcode/Captcha enden mit einer Meldung – dann bleibt `anmelden --browser`.
- [ ] ZEP: `ZEP_VAULT=memory` (statt Tresor-Datei) ist ein Cheat für die Kindprozess-Tests und für Läufe ohne Tresor-Datei. Ticket: entweder einen Test-Tresor nur hinter `#[cfg(test)]` oder den Schalter dokumentiert lassen.
- [ ] ZEP: Sperrzustand liegt je Zustandsordner (`ZEP_STATE`, sonst `$XDG_STATE_HOME/quiver-zep`). Zwei quiver-Profile auf einem Gerät teilen ihn – gewollt (ein Konto), aber nicht geprüft.
- [ ] ZEP: Die Rückleitung wird als `http://127.0.0.1` registriert (Port egal, RFC 8252 §7.3). Akzeptiert ein Server das nicht, braucht der Notfall eine Registrierung je Port (ADR 0004).
- [ ] ZEP: `tracing`-Ereignisse des Werkzeugs sind stumm, weil der Kern keinen Subscriber setzt – die Meldungen von `anmelden`/`routine-pruefen` gehen stattdessen auf stdout.
- [ ] Mehrere Zugänge je Tool: Outline, E-Mail und ABAP haben weiterhin genau einen Zugang `standard`. Nur SSH nutzt `mehrfach` (`QUIVER_ACCESS`). Ein zweites Wiki braucht einen zweiten Bibliothekseintrag.
- [ ] „Testen“-Knopf in quiver: `Werkzeug::testen` und `quiver-<tool> testen` sind da, quiver ruft sie noch nicht auf.
- [ ] `README.de.md` fehlt.
- [ ] Deutsche Tool-Namen (Phase 2): `m365` (`mails_suchen`, `mail_lesen`, `mail_senden`, `termine`,
  `termin_anlegen`, `dateien_suchen`, `termin_loeschen`, `mail_loeschen`) und daraus abgeleitete
  Namen (`teams_*`, `planner_*`, `todo_*`, `kontakte_*`, `personen_*`, `onenote_*`, `dateien_*`,
  `ordner_*`, `sharepoint_*`). Die Umbenennung braucht eine Migration der Freigaben und Allowlists
  im Client.
- [ ] Zwei Feldnamen bleiben deutsch, weil eine Umbenennung das gespeicherte Passwort im Client
  verlöre: `anmelde_passwort` und `sudo_passwort` (SSH, in `QUIVER_ACCESS`). Phase 2 braucht eine
  Migration auf der Client-Seite.
- [ ] Ergebnisfelder von `zep` sind die des offiziellen ZEP-MCP und bleiben, wie ZEP sie liefert.
- [ ] SSH: Tunnel (`ssh_tunnel`) fehlen – die Vorlage `pi-ssh` hat lokale und entfernte Portweiterleitungen, Aufgabe 05 nicht.
- [ ] SSH: `ssh_doctor` (Diagnose: Host erreichbar, Schlüssel akzeptiert, SFTP verfügbar) fehlt.
- [ ] SSH: Wird ein Schlüssel ersetzt, bleibt der alte Eintrag in der entfernten `authorized_keys` stehen; ein Aufräumschritt (Kommentar `quiver-ssh <name>` entfernen) fehlt.
- [ ] SSH: Der Schlüssel hat keine eigene Passphrase. Mit dem Vertrag „Schlüssel vom Client“ liegt er verschlüsselt (`*.enc`) und wird nur im Speicher entschlüsselt; ohne Vertrag liegt er mit 0600 im Datenordner. Eine Passphrase bräuchte eine Abfrage beim Start.
- [ ] SSH: Nur ed25519 – kein RSA, keine Zertifikate, kein Agent, keine Sprung-Hosts (`ProxyJump`).
- [ ] SSH: `ssh_list` zeigt keine Änderungszeiten (die SFTP-Attrappe und das Format lassen sie aus); die Vorlage zeigt das Datum.
- [ ] ABAP: Teil 2 ist da (`abap_lock`/`abap_unlock`/`abap_write`/`abap_activate`/`abap_create_object`/`abap_set_text_elements`) und mit Paket A2 auch `abap_classrun` und `abap_delete`, aber nicht alles: **Transporte anlegen** und freigeben fehlen (der Auftrag wird nur als `corrNr` mitgegeben), ebenso die **Inaktiv-Liste** (`/sap/bc/adt/activation/inactiveobjects`), Umbenennen, Refactoring, Nachrichtenklassen und DDIC-Schreiben (XML).
- [ ] ABAP: Der SIGTERM-Wächter (`cfg(unix)`) ist nicht getestet – ein Signal lässt sich im Kindprozess-Test nicht portabel senden. Geprüft ist das normale Ende über stdin; ein `SIGKILL` lässt eine Sperre stehen (löschen im SAP über SM12).
- [ ] ABAP/Windows: **kein Gegenstück zu SIGTERM.** Ein hart beendeter Prozess (`TerminateProcess`, Task-Manager, Absturz) gibt keine SAP-Sperre frei; sie bleibt bis zum Timeout im System. Die Locks gehen nur beim normalen Ende über stdin frei. Wer das schließen will, braucht `SetConsoleCtrlHandler` (eigene Abhängigkeit) – bewusst nicht drin, in `docs/architektur.md` (Plattformen) und an `beobachte_ende` dokumentiert.
- [ ] Windows: **Dateirechte nur für Tresor und Schlüssel.** `kern::rechte` setzt für Ablage und Schlüssel eine DACL ohne Vererbung (nur der aktuelle Benutzer); der Test dafür läuft nur unter `cfg(windows)`, also in der CI, nicht lokal. Zustandsordner und Protokolle anderer Tools ziehen weiterhin nur die geerbte ACL des Benutzerprofils nach.
- [ ] Windows: **Tests laufen lokal nicht.** Geprüft wird auf einem Mac (nativ) und für Windows nur `cargo clippy --workspace --all-targets --target x86_64-pc-windows-gnu` mit `mingw-w64`. Ob die Tests auf Windows grün sind, zeigt allein die CI – inklusive der Fälle, die hier nur gelesen wurden (Sperrdateien, Umbenennen, Zeilenenden).
- [ ] Windows: **Junctions sind kein Symlink im Sinne von `is_symlink()`.** `kern::Ablage`/`diagramm::Ablage` fangen sie über den Vergleich mit dem aufgelösten Pfad; ein eigener Test dafür fehlt, weil `mklink /J` auf dem Prüf-Mac nicht existiert.
- [ ] ABAP: Klassen-Includes (Paket A1) sind nur gegen die Attrappe geprüft. Am echten System offen: ob ein `PUT` auf `<klasse>/includes/<art>/source/main` für `definitions`, `implementations` und `macros` überall angenommen wird (die Vorgabe nennt nur `testclasses` erprobt), ob `POST <klasse>/includes` in jedem Release den Rumpf mit `adtcore:name="dummy"` schluckt, und ob die `E070-STRKORR`-Abfrage über die Datenvorschau auf einem Produktivsystem erlaubt ist. Schlägt die Abfrage fehl, geht die übergebene Nummer unverändert als `corrNr` hinaus (der Fehler steht dann im Log, nicht in der Antwort).
- [ ] ABAP: `abap_classrun` und `abap_delete` (Paket A2) sind nur gegen die Attrappe geprüft. Am echten System offen: ob `POST /sap/bc/adt/oo/classrun/<KLASSE>` ohne Rumpf und mit `Accept: text/plain` in jedem Release die Ausgabe als Klartext liefert (die Vorgabe hat es produktiv genutzt), ob `DELETE <objektUrl>?lockHandle=…` mit `200` antwortet oder mit `204`, und ob die `TADIR`-Abfrage über die Datenvorschau (`WHERE OBJ_NAME = …`, Spalte `DELFLAG`) auf einem Produktivsystem erlaubt ist. Schlägt die Abfrage fehl, meldet das Werkzeug einen Fehler, obwohl das Objekt gelöscht ist – die Antwort nennt dann `abap_table` auf `TADIR` als Weg. Die Abfrage filtert nur nach `OBJ_NAME`; ein zweites Objekt gleichen Namens (anderer Typ) ohne `DELFLAG` lässt ein gelungenes Löschen als unbewiesen erscheinen.
- [ ] ABAP: Das Backup von `abap_delete` ist bei einer Klasse nur der Hauptquelltext (der `sourceUri` der Klasse). `definitions`, `implementations` und `testclasses` werden **nicht** mitgesichert; wer sie behalten will, liest sie vorher mit `abap_read` und `include`.
- [ ] ABAP: Ob ein `DELETE` auf eine Nachrichtenklasse (`MSAG/N`) oder ein Paket mit Inhalt am echten System wie erwartet antwortet, ist nicht geprüft; geprüft sind Klasse und Programm.
- [ ] ABAP: `abap_ddic_get`/`abap_ddic_put` (Paket A3, Punkt 6) sind nur gegen die Attrappe geprüft. **Tabellentypen (`TTYP/DA`) fehlen bewusst**: ihren Medientyp konnte die Vorgabe nicht sicher bestimmen. Offen ist damit (a) der Medientyp für `/sap/bc/adt/ddic/tabletypes/<n>` und (b) ob `PUT` auf die Objekt-URL einer Domäne oder eines Datenelements in jedem Release mit `200` antwortet. Weiter am echten System zu prüfen: ob die Grenzen (Festwert 10, Bezeichner 10/20/40/55) auch für Domänen mit `valueInformation/@initialValue` gelten und ob SAP ein XML mit unbekannten Elementen beim `PUT` ablehnt oder still verwirft. Die Prüfung im Werkzeug liest `low`/`high` und die Bezeichner sowohl als Attribut als auch als Kindelement; ein Release, das beides anders nennt, rutscht durch die Prüfung durch.
- [ ] ABAP: Der Kürzungsschutz liest die gespeicherte Quelle vor jedem `abap_write` (ein zusätzlicher `GET`). Bei einem Include, das es noch nicht gibt, entfällt er – richtig, aber auf einem echten System ist der Fall „Include existiert, GET liefert 200 mit leerem Text“ nicht geprüft.
- [ ] ABAP: Die Auftragssuche (`E070-STRKORR`) steigt höchstens drei Stufen hoch und fällt bei einem Lesefehler still auf die übergebene Nummer zurück. Eine Aufgabe, die keine Spalte `STRKORR` liefert (anderes Release), wird dadurch nicht hochgezogen.
- [ ] ABAP: Zwei parallele schreibende Aufrufe teilen sich die Sitzung eines Systems; ein zweites `abap_lock` auf dasselbe Objekt endet mit einem SAP-Fehler statt mit einer Warteschlange.
- [ ] ABAP: `abap_create_object` kennt nur die neun Objektarten der Aufgabe (keine Funktionsbausteine `FUGR/FF`, Includes `FUGR/I`, Service-Bindings, Pakete `DEVC/K`).
- [ ] ABAP: Textelemente werden ohne `@DDICReference` geschrieben (die Aufgabe nennt nur `id`, `text`, `maxLength`); die Vorlage kann es.
- [ ] ABAP: Tabellenwerte kommen als Text, nicht typisiert (`C`/`N`/`D`/`P` wie in der Vorlage). Für Anzeige reicht das; ein Agent, der rechnen will, muss selbst wandeln.
- [ ] ABAP: `abap_atc` liest die Prüfliste ohne `timestamp`/`usedObjectSet` aus dem Lauf-Ergebnis; neuere Systeme verlangen beides. Bei Bedarf nachziehen (Vorlage: `atcWorklists(run.id, timestamp, usedObjectSet)`).
- [ ] ABAP: Klassenkomponenten (`objectstructure`, `classComponents`) werden nicht angezeigt; `abap_object_structure` nennt nur die Includes.
- [ ] ABAP: `abap_dumps`, `abap_transports` und `abap_where_used` geben nur Text. MCP-`structuredContent` gibt es im Kern nicht (`kern::mcp::antwort` baut genau einen Textblock); strukturierte Felder brauchen erst einen Kern-Helfer und je Werkzeug einen Vertrag mit Test. Bewusst **nicht** gebaut, bis der Kern es kann.
- [ ] ABAP: Was der Dump-Filter `objectName` in `$query` erwartet, ist offen – bei einem Test am echten System traf er nichts (weder Programm- noch Klassenname, auch nicht in der `===CP`-Form). Das Feld ist dokumentiert und wird durchgereicht; bis zur Klärung ist die Suche über `user`/`runtimeError` der Weg.
- [ ] ABAP: Die Kurztexte aus `/repository/nodestructure` sind auf echten Systemen manchmal veraltet (Beschreibung eines anderen Objekts). Das ist eine Datenschwäche des Servers, kein Parserfehler: die Zuordnung läuft jetzt über den Schlüssel (`OBJECT_TYPE`) statt über die Position, ein falscher Text aus der ADT-Antwort bleibt aber falsch.
- [ ] ABAP: `abap_dump` liest die drei Ansichten, die SAP je Dump anbietet (`header`, `summary`, `formatted`). Ob ältere Releases die Unterressourcen unter anderen Namen führen, ist nicht geprüft.
- [ ] ABAP: kein Debugger, kein Refactoring, kein abapGit, kein RAP-Generator – bewusst (ADR 0005).
- [ ] ABAP: CSRF-Token und Cookies leben nur im Prozess; jeder Start meldet sich neu an. Ein Token-Cache über Prozesse wäre eine Datei mit Geheimnis – nicht gewollt. Die Lock-Tabelle einer Sitzung geht mit dem Prozess verloren (siehe ADR 0006).

- [ ] Tresor-Datei (ADR mcp-quiver 0001): optional Hauptpasswort (Argon2) beim Start.
- [ ] DevOps: Testpläne (Pläne, Suiten, Punkte, Läufe, Ergebnisse), Kapazität, Board-Spalten, Branch-Policies (`policy-evaluations`), Auto-complete, Läufe **abbrechen** und **wiederholen**, Artefakte eines Laufs – die Vorlage `pi-azure-devops` hat sie, Aufgabe 09 nennt 26 Werkzeuge.
- [ ] DevOps: `devops_pull_request_abstimmen` holt die Benutzer-ID mit einer zusätzlichen Anfrage (`_apis/connectionData`); mit einem Cache je Organisation wäre es eine Anfrage weniger.
- [ ] DevOps: `ersteller` bei `devops_pull_requests` filtert lokal nach Anzeigename (Teiltreffer); DevOps selbst kennt nur `searchCriteria.creatorId` (GUID).
- [ ] DevOps: Kommentar-Endpunkte laufen mit `api-version=7.1-preview.4`, `_apis/connectionData` mit `7.1-preview.1` (DevOps führt sie noch als Vorschau, `7.1` gäbe HTTP 400); alle anderen mit `7.1`. Bei einer stabilen Fassung umstellen.
- [ ] DevOps: `devops_workitem_anlegen` schreibt `System.Description` unverändert – der Agent muss HTML oder Text liefern; eine Umschreibung von Markdown nach HTML gibt es nicht.
- [ ] DevOps: Arbeitsitem-Felder sind Text (auch Zahlen und Daten); ein Agent, der rechnen will, muss selbst wandeln.
- [ ] DevOps: `devops_pull_request` zeigt höchstens 20 Commits (Aufgabe) und lädt keine Dateiänderungen (`iterations`/`changes`).
- [ ] DevOps: nur Git-Repos – TFVC (`_apis/tfvc`) fehlt.
- [ ] DevOps: `devops_lauf_log` liest das ganze Log und schneidet das Ende ab; ein `Range`-Kopf (DevOps kann Zeilenbereiche liefern) wäre bei großen Logs sparsamer.
- [ ] DevOps: `tracing`-Ereignisse des Werkzeugs sind stumm, weil der Kern keinen Subscriber setzt.
- [ ] Release: **Der Release-PR läuft nicht von selbst.** `release-please` legt seinen PR mit `GITHUB_TOKEN` an; die Läufe dazu entstehen zwar (`pruefen.yml` und `release.yml` greifen), GitHub hält sie aber als `action_required` zurück, bis jemand sie freigibt — in den Protokollen der letzten Läufe nachweisbar (`jobs: []`). Ein `push` auf den Release-Zweig hilft nicht (von `GITHUB_TOKEN` ausgelöste Ereignisse starten keine Workflows), ein `repository_dispatch` würde bei jedem Push auf `main` einen vollen Fünf-Plattform-Bau starten. Seit dem Einmal-Bauen gilt: gibt jemand den Lauf am Release-PR frei, baut er die Archive, und der Release-Lauf übernimmt sie. Ohne Freigabe baut `main` nach dem Merge selbst — `main` war vor dem Release-PR grün.
- [ ] Release: **`quiver-rea` wird je Lauf zweimal gebaut** (`cargo build --release --workspace` ohne Nutzlast, danach `verteilung/rea-bauen.sh` mit). Das Packen und xz-Komprimieren der 300-MB-Nutzlast in `crates/rea/build.rs` ist auf `macos-x86_64` fast die Hälfte der Bauzeit. Abstellen heißt: Nutzlast nach Inhalt zwischenspeichern (Hash der Nutzlast als Stempel statt `date`) oder `verteilung/paket.sh` erst alles andere bauen lassen — eine eigene Änderung am Bau, nicht an der CI (docs/ci-zeiten.md).
- [ ] Release: **der erste `release-please`-Lauf ist noch nicht durch.** Geprüft sind die Ereignisregeln lokal: `verteilung/release-ziel.sh` mit einer `gh`-Attrappe für Push nach `main` mit und ohne Release, Tag, Pull Request und „Run workflow“; dass `release-please` Version, `Cargo.lock` und `CHANGELOG.md` richtig schreibt, zeigt erst der erste Release-PR.
- [ ] Release: **`bootstrap-sha` in `release-please-config.json`** zeigt auf den Stand von `v0.1.0`. Er wirkt nur beim ersten Lauf (danach zählt der letzte Release-PR); die dauerhafte Zusage, dass `0.1.0` nie neu aufgesetzt wird, gibt `.release-please-manifest.json` (`0.1.0`) zusammen mit der Prüfung in `verteilung/release-ziel.sh`.
- [ ] Release: `bump-minor-pre-major` gilt bis 1.0 — ein `feat` hebt dort die zweite Stelle. Ab 1.0 verschiebt sich das ohne weitere Änderung; wer den Sprung früher will, setzt die Version von Hand über einen Commit mit `Release-As: 1.0.0`.
- [ ] Release/Windows: **`+crt-static` ist lokal nicht geprüft.** Gebaut wird nativ erst in der CI; ob `aws-lc-sys` mit statischer C-Runtime (MSVC) durchläuft, zeigt der erste Lauf. Bricht es, bleibt der Rückweg: Flag in `verteilung/paket.sh` entfernen, dann braucht Windows das VC++-Redistributable.
- [ ] Release/Windows: **keine Signatur.** SmartScreen fragt beim ersten Start nach; ein Zertifikat ist nicht vorhanden.
- [ ] Release: `LISTE.json` wird in `verteilung/paket.sh` von Hand geschrieben (kein JSON-Werkzeug auf allen Läufern). Ein Tippfehler fällt erst beim Lesen auf; `verteilung/pruefen.sh` hält nur Namen und Summen dagegen.
- [ ] Release: **kein Herkunftsnachweis** (`attest-build-provenance`). Geprüft wird über `SHA256SUMS`; wer mehr will, braucht `id-token`/`attestations` im Release-Job.
- [ ] rea: **`frida` ist nicht mitgeliefert** (94 MB, optionale Abhängigkeit). Die Werkzeuge, die es bräuchten (dynamische Instrumentierung von Mobil-Apps), melden es als fehlend. Wer es will, braucht eine zweite Auslieferung oder ein größeres Programm.
- [ ] rea: **`openpgp@6.3.2` steht unter LGPL-3.0+** und steckt im Programm. Vor einer Veröffentlichung rechtlich klären (die Lizenzliste `rea/THIRD_PARTY_LICENSES.md` nennt es; die Quelldatei liegt unverändert im Archiv).
- [ ] rea: **Größen der anderen Ziele sind offen.** Gemessen ist macOS arm64: 48,7 MB Programm (davon 43 MB Archiv), 308 MB entpackt. Linux und Windows entstehen in der CI; ihre Zahlen stehen dann in `PROGRAMME.json`. Über 150 MB je Datei liegt keines der Ziele mehr (das größte war unter Bun Windows mit 158 MB).
- [ ] rea: **ein neues Release entpackt 308 MB neu.** Der alte `runtime`-Ordner fliegt beim nächsten Start raus, aber erst dann — beim Ausrollen bleibt er liegen, bis das Programm einmal läuft.
- [ ] rea: **Hopper im Benutzerordner.** Weil `HOME` des Kindprozesses im Datenordner liegt, findet reas automatische Suche kein Hopper unter `~/Applications` mehr (Systempfade und `/Applications` schon). Ausweg: `HOPPER_LAUNCHER_PATH` setzen. Ob `quiver-rea` den Starter aus dem echten Zuhause durchreichen soll, ist eine eigene Entscheidung.
- [ ] rea: **Ghidra und das JDK sind nur gegen Attrappen getestet.** Ein echter Download ist ein Handgriff (`ghidra_install` mit `confirm: true`); die Summen stammen aus der Lock-Datei, nicht aus dem Test.
- [ ] rea: **kein Test für Windows und Linux lokal.** Der Rauchtest läuft in der CI auf jedem Läufer; geprüft ist er bisher nur auf macOS arm64. Der Windows-Ablauf (`%LOCALAPPDATA%`, `rename` über ein vorhandenes Verzeichnis) ist ungeprüft.
- [ ] Skills: SEP-2640 (`io.modelcontextprotocol/skills`, `skills/list`, `skill://`-Resources) fehlt; der quiver-Client reicht noch keine Resources und Erweiterungen durch (ADR 0017).
- [ ] Skills: `codex` ist kein Installationsziel, weil sein Skill-Ordner nicht geprüft ist. Sobald geprüft, in `Agent` aufnehmen.
