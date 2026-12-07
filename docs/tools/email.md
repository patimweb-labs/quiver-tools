# E-mail

`quiver-email` reads, searches, sends, replies to and sorts mail in any IMAP/SMTP
mailbox: Gmail with an app password, a self-hosted server, or a local Proton
Bridge. Microsoft 365 and Exchange Online accounts belong in
[Microsoft 365](m365.md) instead — the two programs never overlap.

## Access

One access, entered in the quiver window under **Tools → E-Mail**. Field names as
`quiver-email eintrag` prints them; the password reaches the tool only as
`EMAIL_PASSWORT`, and it appears in no answer, no log line and no error text.

| Field | Environment today | Kind | Meaning |
| --- | --- | --- | --- |
| `adresse` | `EMAIL_ADRESSE` | text, required | Sender address, e.g. `you@example.test` |
| `name` | `EMAIL_NAME` | text | Display name of the sender |
| `imap_host` | `EMAIL_IMAP_HOST` | text, required | e.g. `imap.example.test`; Proton Bridge: `127.0.0.1` |
| `imap_port` | `EMAIL_IMAP_PORT` | number, default `993` | `143` for STARTTLS, Proton Bridge: `1143` |
| `imap_sicherheit` | `EMAIL_IMAP_SICHERHEIT` | choice, default `tls` | `tls`, `starttls` or `keine` |
| `smtp_host` | `EMAIL_SMTP_HOST` | text, required | e.g. `smtp.example.test` |
| `smtp_port` | `EMAIL_SMTP_PORT` | number, default `587` | `465` for TLS, Proton Bridge: `1025` |
| `smtp_sicherheit` | `EMAIL_SMTP_SICHERHEIT` | choice, default `starttls` | `tls`, `starttls` or `keine` |
| `benutzer` | `EMAIL_BENUTZER` | text | Login name for IMAP and SMTP; defaults to `adresse` |
| `passwort` | `EMAIL_PASSWORT` | password, required | For Gmail an **app password** |
| `zertifikat_pruefen` | `EMAIL_ZERTIFIKAT_PRUEFEN` | switch, default on | Check the server certificate. Off applies to **every** host (see below) |
| `schreiben` | `EMAIL_SCHREIBEN` | switch, default off | Allows sending and everything else that changes the mailbox |

The tool also understands the English names and reads them first
(`EMAIL_ADDRESS`, `EMAIL_USER`, `EMAIL_PASSWORD`, `EMAIL_IMAP_SECURITY`,
`EMAIL_SMTP_SECURITY`, `EMAIL_VERIFY_CERTIFICATE`, `EMAIL_WRITE`). See
[environment](../environment.md).

There is no `ca_zertifikat` field here: a mailbox either checks the certificate or
not. Switching the check off applies to **every** host (ADR 0018), so a mailbox
with an untrusted certificate can still be reached — but the connection is then
**not** protected against eavesdropping. For loopback it is silent; for a real
host the tool logs one warning per process and `email_profile` and
`quiver-email testen` return it with `verifyCertificate: false`.

```bash
quiver-email eintrag   # library entry with these fields
quiver-email testen    # IMAP login + SELECT INBOX, SMTP connect + EHLO + auth
```

`testen` prints “IMAP und SMTP erreichbar, angemeldet als …” and exits 0, or
explains what is missing and exits 1.

## Tools

| Tool | Kind | What it does | Parameters |
| --- | --- | --- | --- |
| `email_list_mailboxes` | read | Folders with their IMAP attributes (`\Sent`, `\Noselect`) | – |
| `email_fetch` | read | Latest messages of a mailbox: UID, sender, subject, date, flags | `mailbox`, `limit`, `unseen` |
| `email_search` | read | Search by sender, subject, body, date range (`YYYY-MM-DD`) or unread | `mailbox`, `from`, `subject`, `body`, `since`, `before`, `unseen`, `limit` |
| `email_read` | read | Headers, attachment list (name, type, size) and text by UID | `uid`, `mailbox`, `max_chars` |
| `email_profile` | read | The access that is set, without the password; `verifyCertificate: true` or `false`, the latter with a warning | – |
| `email_send` | write | Send text with CC/BCC, copy into the Sent folder | `to`, `subject`, `body`, `cc`, `bcc` |
| `email_reply` | write | Reply with `In-Reply-To`/`References` and `Re:`, optional quoting and reply-all | `uid`, `body`, `mailbox`, `quote_original`, `reply_all` |
| `email_forward` | write | Forward with the original headers inline and `Fwd:` | `uid`, `to`, `body`, `cc`, `bcc`, `mailbox` |
| `email_draft_reply` | write | Store a reply draft (`\Draft`, `X-Unsent`) without sending | `uid`, `body`, `mailbox`, `draft_mailbox`, `quote_original`, `reply_all` |
| `email_flag` | write | Set or remove IMAP flags (`Seen`, `Flagged`, `Answered`, …) | `uid`, `mailbox`, `add`, `remove` |
| `email_move` | write | Move a message to another folder | `uid`, `source`, `destination` |
| `email_delete` | write | Delete a message; with UIDPLUS the server removes exactly that one | `uid`, `mailbox` |

Behaviour an agent can rely on:

- `mailbox` defaults to `INBOX`; `limit` defaults to 20 and is capped at 100.
- `email_read` returns text, never HTML: an HTML-only message is converted.
  It truncates after `max_chars` characters (default 6000, `0` means no limit) and
  says how much it left out.
- Attachments are **listed, never downloaded** and never attached: the answer
  names name, type and size. Three parameters exist in the schema as a template
  but are refused with a hint instead of failing silently — `download_dir` on
  `email_read`, `attachment_paths` and `html` on `email_send`, and `html` on
  `email_reply`. Send plain text.
- Threading is real: `email_reply` and `email_draft_reply` set `In-Reply-To` and
  the full `References` chain, and never stack `Re: Re: Re:`.
- After `email_send`, `email_reply` and `email_forward` a copy goes into the
  folder the server marks `\Sent` (RFC 6154). Gmail files sent mail itself, so no
  second copy is created there.
- A failed Sent-folder copy does not turn a successful send into an error; the
  answer says what happened.

## Write switch

**Schreiben erlauben** (`schreiben` → `EMAIL_SCHREIBEN`, English `write` →
`EMAIL_WRITE`) allows the seven writing tools, default off. While it is off they
answer with a hint naming the field and send nothing. Reading never needs the
switch.

## Gmail and Proton Bridge

**Gmail:** IMAP and SMTP need an [app password](https://myaccount.google.com/apppasswords)
(2-step verification must be on) — the account password is rejected. Hosts:
`imap.gmail.com:993` (TLS) and `smtp.gmail.com:587` (STARTTLS).

**Proton Bridge:** the bridge listens locally only. Use host `127.0.0.1`, IMAP
`1143`, SMTP `1025`, and switch `zertifikat_pruefen` off — the bridge presents a
self-signed certificate. Because the host is loopback, the tool stays silent.
The same switch also works for a real host (ADR 0018): it then means “accept any
certificate”, and the answer says so with a warning.

## Connection test

The library entry carries `connectionTest: ["testen"]`, so quiver shows a
**“Verbindung testen”** button for every access in this program. IMAP **and** SMTP are logged on; the first line names both servers and the address. A switched-off certificate check is reported in a line below.

```
$ quiver-email testen
OK · IMAP imap.example.test und SMTP smtp.example.test · name@example.test · 120 ms
```

The first line is the summary the window shows. A failure ends with exit 1 and puts
cause and remedy in the first line on stderr (certificate → the `ca_certificate`
field, `401` → user, password or token, DNS or timeout → address and VPN). No
password, token or header appears in any line. Background:
[connection test](../verbindung.md).
