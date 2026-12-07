# SSH / SFTP

`quiver-ssh` runs commands on remote hosts, moves files over SFTP and sets up key
authentication — without a password travelling through a command line, a log or a
tool answer. Every connection gets its own key; the password is only needed for
the first login and for `sudo`.

## Access

SSH has **several** accesses. The user adds them in the quiver window under
**Tools → SSH → Verbindungen**, and quiver passes the whole list as JSON in
`QUIVER_ACCESS` (old name `QUIVER_ZUGAENGE`). The keys of that JSON are the field
names below; the tool reads the English key (`user`, `write`,
`exchange_folder`) first and falls back to the German one.

| Field of one connection | Kind | Meaning |
| --- | --- | --- |
| `benutzer` | text, required | Login name on the remote machine |
| `host` | text, required | Name or IP address of the server |
| `port` | number, default `22` | Only change it when the server uses another port |
| `anmelde_passwort` | password | Used for the **first** login **and** for `sudo`; stays encrypted on this device |
| `schreiben` | switch, default off | Allows commands, key setup and file transfer |
| `austauschordner` | folder | Folder on this machine for upload and download |

`anmelde_passwort` keeps its old name on purpose: quiver only passes fields the
entry still knows, and a new name would lose the stored password. A
`sudo_passwort` from an earlier version is still read and, when set, still wins
for `sudo` — it is no longer a field of the entry.

Files (with `QUIVER_TOOL_DATA` from the client, otherwise under the data folder
of the user; `QUIVER_SSH_DATA`, old `QUIVER_SSH_DATEN`, overrides it for tests):

```
ssh/keys/<name>_ed25519.enc    private key, encrypted with the client key, 0600
ssh/keys/<name>_ed25519.pub    public part, readable
ssh/known_hosts                host keys seen so far, 0600
```

Without the client contract the keys lie unencrypted at
`<data>/quiver-tools/ssh/keys/`.

## Tools

Every tool takes `connection`; with exactly one connection the name may be left
out.

| Tool | Kind | What it does | Parameters |
| --- | --- | --- | --- |
| `ssh_status` | read | The connections: name, user@host:port, key set up (with fingerprint), password for sudo present, host key known | `connection` |
| `ssh_list` | read | A remote directory over SFTP: mode, size, name | `connection`, `path` |
| `ssh_exec` | write | Run a command: stdout, stderr, exit code | `connection`, `command`, `sudo`, `timeout` (default 60 s, max 600), `max_chars` (default 8000 each) |
| `ssh_upload` | write | Copy a file from the exchange folder to the host | `connection`, `local`, `remote` |
| `ssh_download` | write | Copy a remote file into the exchange folder | `connection`, `local`, `remote` |
| `ssh_schluessel_einrichten` | write | Force the key setup again, e.g. after a rebuilt server | `connection` |

`ssh_upload` and `ssh_download` only exist when at least one connection has an
`austauschordner`. Both sides of a transfer are plain relative names inside it,
so neither a local path nor a remote path can leave the exchange area; a download
never overwrites an existing file, an upload does overwrite the remote file.
There is no `ssh_profile` tool: the access is a list, and `ssh_status` shows it.

## Write switch

**Schreiben erlauben** (`schreiben`, per connection, default off) allows
`ssh_exec`, the key setup, upload and download. While it is off, these tools
answer with a hint naming the connection and the field, and **nothing** goes to
the host. `ssh_status` and `ssh_list` never need it.

## The key rule

The password is only used for the **first** login. On that login the tool

1. connects with the password,
2. creates an ed25519 key under `keys/<name>_ed25519` (0600, plus `.pub`),
3. appends the public key to `~/.ssh/authorized_keys` of the remote user
   (700/600, no duplicate, comment `quiver-ssh <name>`),
4. opens a **new connection that only knows the key**, and
5. only then keeps the key. If any step fails, the key files are removed, nothing
   is replaced and the call is aborted with a clear message (for example
   `PubkeyAuthentication no`).

From then on the connection uses the key only. If the server no longer knows it,
the tool says so and points at `ssh_schluessel_einrichten`; it never silently
falls back to the password. The password stays stored while `sudo` needs it.

## Host keys

Host keys are checked against `ssh/known_hosts` and `~/.ssh/known_hosts` (hashed
entries included). The first contact is trusted on first use: the key is recorded
and the answer names its fingerprint. A **changed** host key is a hard error that
names the old and new fingerprints plus the file and line to delete — never an
automatic overwrite.

## sudo

`ssh_exec` with `sudo: true` runs `sudo -S -p '' -- sh -c '<command>'` and writes
the password to stdin. It appears in no command line, no output, no error text and
no log. A wrong password is reported as such (from sudo's own output); a missing
one is a hint to fill it in in the quiver window.

## Connection test

The library entry carries `connectionTest: ["testen"]`, so quiver shows a
**“Verbindung testen”** button for every access in this program. Every connection in the list is really opened and closed again; the first line names the entry and the target.

```
$ quiver-ssh testen
OK · web-01 · anna@web.example.test · 40 ms
```

The first line is the summary the window shows. A failure ends with exit 1 and puts
cause and remedy in the first line on stderr (certificate → the `ca_certificate`
field, `401` → user, password or token, DNS or timeout → address and VPN). No
password, token or header appears in any line. Background:
[connection test](../verbindung.md).
