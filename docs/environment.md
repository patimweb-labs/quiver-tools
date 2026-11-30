# Environment variables and data files

Everything a quiver tool reads from its environment or writes into its data
folder is named in English. The German names from 0.4.0 and earlier still work:
the new name wins, the old one is the fallback
(`quiver_tools_kern::umgebung::env_with_legacy`). Files with an old name are
renamed on the next start (`quiver_tools_kern::umzug`).

Two names are part of the contract with the client and are **not** changed:

| Name | Meaning |
| --- | --- |
| `QUIVER_KEY` | `stdin` – the key follows as one line on stdin |
| `QUIVER_TOOL_DATA` | absolute folder for the data of this entry |

## Own variables of the tools

| New (English) | Old (German, still read) |
| --- | --- |
| `QUIVER_ACCESS` | `QUIVER_ZUGAENGE` |
| `QUIVER_SSH_DATA` | `QUIVER_SSH_DATEN` |
| `M365_WRITE` | `M365_SCHREIBEN` |
| `M365_WRITE_MAIL` | `M365_SCHREIBEN_MAIL` |
| `M365_WRITE_CALENDAR` | `M365_SCHREIBEN_KALENDER` |
| `M365_WRITE_FILES` | `M365_SCHREIBEN_DATEIEN` |
| `M365_WRITE_TEAMS` | `M365_SCHREIBEN_TEAMS` |
| `M365_WRITE_PLANNER` | `M365_SCHREIBEN_PLANNER` |
| `M365_WRITE_CONTACTS` | `M365_SCHREIBEN_KONTAKTE` |
| `M365_WRITE_ONENOTE` | `M365_SCHREIBEN_ONENOTE` |
| `M365_VAULT` | `M365_TRESOR` |
| `M365_TIMEZONE` | `M365_ZEITZONE` |
| `ZEP_VAULT` | `ZEP_TRESOR` |
| `ZEP_STATE` | `ZEP_ZUSTAND` |

`M365_VAULT` accepts `memory` (in-memory vault); the old value `speicher` still
works. `ZEP_VAULT` behaves the same way.

Unchanged (already English): `M365_CLIENT_ID`, `M365_TENANT`, `M365_SCOPES`,
`M365_AUTHORITY`, `M365_GRAPH_URL`, `M365_ACCESS_TOKEN`, `M365_BROWSER`,
`RUST_LOG`, `HOME`, `USERPROFILE`, `XDG_STATE_HOME`, `QUIVER_KEY`,
`QUIVER_TOOL_DATA`.

## Fields of an access (`<TOOL>_<FIELD>`)

Every field of a library entry becomes `<TOOL>_<FIELD>` in upper case (for
example `outline` + `url` → `OUTLINE_URL`). The field names are English now, so
their variables are too. The old name is read as a fallback:

| New field | Old field | Example |
| --- | --- | --- |
| `user` | `benutzer` | `ZEP_USER` / `ZEP_BENUTZER` |
| `password` | `passwort` | `ZEP_PASSWORD` / `ZEP_PASSWORT` |
| `client` | `mandant` | `ABAP_CLIENT` / `ABAP_MANDANT` |
| `language` | `sprache` | `ABAP_LANGUAGE` / `ABAP_SPRACHE` |
| `write` | `schreiben` | `OUTLINE_WRITE` / `OUTLINE_SCHREIBEN` |
| `folder` | `ordner` | `DRAWIO_FOLDER` / `DRAWIO_ORDNER` |
| `address` | `adresse` | `EMAIL_ADDRESS` / `EMAIL_ADRESSE` |
| `imap_security` | `imap_sicherheit` | `EMAIL_IMAP_SECURITY` / `EMAIL_IMAP_SICHERHEIT` |
| `smtp_security` | `smtp_sicherheit` | `EMAIL_SMTP_SECURITY` / `EMAIL_SMTP_SICHERHEIT` |
| `verify_certificate` | `zertifikat_pruefen` | `EMAIL_VERIFY_CERTIFICATE` / `EMAIL_ZERTIFIKAT_PRUEFEN` |
| `ca_certificate` | `ca_zertifikat` | `JIRA_CA_CERTIFICATE` / `JIRA_CA_ZERTIFIKAT` |
| `allow_insecure` | `unverschluesselt_erlauben` | `JIRA_ALLOW_INSECURE` / `JIRA_UNVERSCHLUESSELT_ERLAUBEN` |
| `project` | `projekt` | `DEVOPS_PROJECT` / `DEVOPS_PROJEKT` |
| `only` | `nur` | `JIRA_ONLY` / `JIRA_NUR` |
| `base_url` | `basis_url` | `ZEPHYR_BASE_URL` / `ZEPHYR_BASIS_URL` |
| `exchange_folder` | `austauschordner` | (SSH, inside `QUIVER_ACCESS`) |
| `url`, `host`, `port`, `pat`, `token`, `api_key`, `name`, `email` | – | unchanged |

The single source of truth is `quiver_tools_kern::umgebung::ALT_NACH_NEU` and
`FELD_ALT_NACH_NEU`.

## Files in the data folder

`QUIVER_TOOL_DATA` points at one folder per library entry. Everything inside is
English:

| New | Old | Tool |
| --- | --- | --- |
| `vault/vault.json` | `tresor/tresor.json` | m365, zep |
| `vault/vault.key` | `tresor/tresor.schluessel` | m365, zep (only without a client) |
| `vault/vault.lock` | `tresor/tresor.sperre` | m365, zep |
| `keys/<name>_ed25519.enc` | `schluessel/<name>_ed25519.enc` | ssh |
| `known_hosts` | unchanged | ssh |
| `routine-locked.json` | `routine-gesperrt.json` | zep |
| `last-page.txt` | `letzte-seite.txt` | zep |
| `.lock` | `.sperre` | drawio, excalidraw (in the working folder) |

Inside `vault.json` the ciphertext lives under `data` (previously `daten`); both
are read.

The private SSH keys stay encrypted the same way (`*.enc`, XChaCha20-Poly1305
with the client key); the public parts stay `*.pub` and open.

### How the migration works

On every start, before a file is used:

1. The old name is renamed to the new one inside the same folder.
2. If both names exist, the **new** one wins and the old one is kept as
   `<name>.old-<UTC>`, for example `tresor.json.old-20260131T120000Z`.
3. Nothing is deleted. The vault of a pre-0.4.0 installation
   (`quiver-m365/tresor`, `…/quiver-zep/tresor`,
   `…/quiver-tools/ssh/schluessel`) is decrypted at the old place, written and
   encrypted at the new one, read back and compared – and only then removed at
   the old place.

The timestamp is UTC and platform independent (`20260131T120000Z`).

## MCP tool parameters

Parameter names in the JSON schemas are English; the old German names are still
accepted through `#[serde(alias)]`, so prompts and scripts an agent stored keep
working. Result fields in structured answers are English too.

Tool names themselves did **not** change (permissions and allowlists hang on
them).

### Renamed parameters

| Tool | New | Old |
| --- | --- | --- |
| all multi-access tools (abap, confluence, devops, jira, ssh, zephyr) | `connection` | `verbindung` |
| ssh_exec | `command`, `timeout`, `max_chars` | `befehl`, `zeitlimit`, `max_zeichen` |
| ssh_upload, ssh_download | `local`, `remote` | `lokal`, `entfernt` |
| ssh_list | `path` | `pfad` |
| email_read, outline_read, jira_vorgang, … | `max_chars` | `max_zeichen` |
| m365 | `query`, `limit`, `subject`, `to`, `from`, `text`, `id`, `thread`, `location`, `attendees`, `end` | `suche`, `anzahl`, `betreff`, `an`, `von`, `verlauf`, `ort`, `teilnehmer`, `ende` |
| drawio, excalidraw | `file`, `page`, `model`, `xml`, `revision`, `elements`, `output`, `max_edge` | `datei`, `seite`, `modell`, `quelltext`, `stand`, `elemente`, `ausgabe`, `max_kante` |
| devops | `project`, `type`, `assigned_to_me`, `creator`, `run`, `lines`, `fields`, `target` | `projekt`, `typ`, `zugewiesen_an_mich`, `ersteller`, `lauf`, `zeilen`, `felder`, `ziel` |
| jira | `project`, `issue_type`, `query`, `title`, `description`, `transition`, `issue`, `target`, `link_type` | `projekt`, `vorgangstyp`, `suche`, `titel`, `beschreibung`, `uebergang`, `vorgang`, `ziel`, `art` |
| confluence | `space`, `keys`, `limit`, `title`, `parent`, `append`, `as_storage` | `bereich`, `schluessel`, `anzahl`, `titel`, `eltern`, `anhaengen`, `als_storage` |
| zephyr | `key`, `cycle`, `execution`, `kind`, `objective`, `precondition`, `folder` | `schluessel`, `zyklus`, `ausfuehrung`, `art`, `objektiv`, `vorbedingung`, `ordner` |
| abap | `type`, `max_chars`, `max_rows` | `typ`, `max_zeichen`, `max_zeilen` |

The authoritative list is the schema in each `crates/<tool>/src/server.rs`.
