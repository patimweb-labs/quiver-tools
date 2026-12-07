# Skills

`quiver-skills` hands **agent skills** to every agent that uses quiver: small
folders with a `SKILL.md` (frontmatter `name` and `description`, then the
instructions) and optional extra files, in the format of the
[Agent Skills specification](https://agentskills.io/specification).

The skills travel **inside the program** — no sign-in, no network, no sync. An
agent lists them, reads the one that fits and follows it. The program never
executes anything that a skill contains: scripts are shipped as plain text.

Decision and price: [ADR 0017](../adr/0017-skills.md).

## Access

Two fields, no credentials. Entered in the quiver window under **Tools → Skills**.

| Field | Environment | Kind | Meaning |
| --- | --- | --- | --- |
| `install` | `SKILLS_INSTALL` | switch, default **off** | Shows `skill_install` and `skill_uninstall` and allows them |
| `filter` | `SKILLS_FILTER` | text, optional | Categories or names, comma-separated; empty means all |

The switch accepts `true`/`false` (and `an`, `ja`, `1`, `ein`, `on`); only an
explicit `true` counts. While it is off the two writing tools **do not appear**
in `tools/list` at all — an agent cannot call what is not there.

The filter decides what the program offers at all: `skills_list` shows the
filtered catalogue, `skill_read` reads only from it and `skill_install` copies
only from it.

## Tools

| Tool | Kind | What it does | Parameters |
| --- | --- | --- | --- |
| `skills_list` | read | Every skill: name, `description` from the frontmatter, category, source (repository, commit, license, copyright) and its extra files | `query` (filters over name and description) |
| `skill_read` | read | One file of a skill as text, `SKILL.md` by default; `LICENSE` returns the license of the source | `name`, `file` |
| `skill_install` | write (only with `install`) | Copies a skill into the skill folder of an agent; without `confirm: true` it only describes the plan | `name`, `agent`, `confirm` |
| `skill_uninstall` | write (only with `install`) | Removes a skill folder that `quiver-skills` installed; without `confirm: true` it only describes the plan | `name`, `agent`, `confirm` |

`skill_read` allows exactly the files `skills_list` names, plus `LICENSE`. A path
with `..`, a leading `/` or a backslash is refused — the same rule the build
uses, so a broken index cannot escape either.

## Sources

A source is a folder under `crates/skills/quellen/` with a `QUELLE.toml`:

| Source | Upstream | Commit | Date | License |
| --- | --- | --- | --- | --- |
| `mattpocock` | <https://github.com/mattpocock/skills> | `5863806dd4e15c63174bee4e7515a4256792ecfa` | 2026-11-12 | MIT, Copyright (c) 2026 Matt Pocock |

31 skills in the categories `engineering` (20), `misc` (4) and `productivity`
(7). `skills/in-progress/` is **not** included — the author marks those as
unfinished — and neither is `deprecated/`, which holds only a README.

`agents/openai.yaml` and the other extra files are kept as they are. Scripts
(`scripts/*.sh`, `template.sh`) are delivered as text, executable or not is up to
the reader; `quiver-skills` never runs them.

The upstream `LICENSE` is bundled with the program and belongs to every skill:
`skill_read` answers `file: "LICENSE"` with it, and `skill_install` writes it into
the installed folder.

### Embedding and size

`build.rs` reads the sources, checks every frontmatter with the same parser the
program uses, gzips each file into `OUT_DIR` and writes the index that
`src/quelle.rs` includes. At the pinned commit this is 232 KB of text in 88 files (89 with the upstream
`LICENSE`), **107 KB packed**. The release program is 4.9 MB on macOS aarch64 (3.6 MB
stripped), of which the skills are those 107 KB.

Two rules keep the build honest:

- a `SKILL.md` without `name` or `description`, a name that is not a safe folder
  name (`a-z`, `0-9`, `-`), or a file above 4 MB **fails the build**;
- the same skill name from two sources keeps the **first** source (folders
  alphabetically) and prints a `cargo:warning`.

### Raising a source

```bash
crates/skills/anheben.sh mattpocock <commit>
```

The script reads the URL from `QUELLE.toml`, clones and checks out the commit,
replaces `quellen/<source>/skills/` (without `in-progress/`, `deprecated/` and
the per-category READMEs), copies the `LICENSE`, rewrites `commit` and `datum`,
and prints the **diff of the file list**. It commits nothing and never runs
`git add -A`. Then `cargo test -p quiver-skills`.

### Adding a source

1. `mkdir crates/skills/quellen/<name>` and copy the upstream `LICENSE` into it.
2. Write `QUELLE.toml` like `quellen/mattpocock/QUELLE.toml`: `url`, `commit`,
   `datum` (date of the commit, `git show -s --format=%cs`), `lizenz`, `urheber`,
   and `lizenz_datei` if the license file has another name.
3. Put the tree under `quellen/<name>/skills/<category>/<skill>/SKILL.md` —
   every folder with a `SKILL.md` becomes a skill; the category is the folder
   above it.
4. `cargo test -p quiver-skills`. On a name clash the earlier folder wins and the
   build says so.

## Installing into an agent

Only **verified** targets are offered:

| `agent` | Folder | Verified how |
| --- | --- | --- |
| `claude_code` | `~/.claude/skills/<name>/` | Claude Code's documented user skill folder |
| `pi` | `~/.pi/agent/skills/<name>/` | pi's resource loader uses `<agentDir>/skills`, agent dir `~/.pi/agent` |

Every other agent — including `codex` — is **refused**, because its skill folder
has not been checked. An unverified target is not offered.

Rules:

- **Nothing without `confirm: true`.** The first call returns the plan: target,
  files, what is already there.
- **No foreign folder is ever written.** An installation carries the marker
  `.quiver-skills.json` with `werkzeug`, `name`, `quelle`, `commit`,
  `installiert_am`. Only a folder with this marker (and the same name) may be
  replaced or removed. Anything else is refused and stays as it is.
- **Remove only what we installed**, and only with `confirm: true`.
- **Home is the home directory** (`HOME`, or `USERPROFILE` on Windows). Without
  it the tool answers with a hint; it never guesses.

## Server instructions

At `initialize` the program tells the agent that skills exist, that
`skills_list` shows them and that `skill_read` returns one, and it follows the
skill. Names and one-liners are listed as long as they stay under about 2,000
characters; with more skills the text names only the count and points at
`skills_list` (31 skills are already over that line).

## Later: the official skills extension

MCP is standardising skills with SEP-2640 (`io.modelcontextprotocol/skills`,
`skills/list`, `skill://` resources). `quiver-skills` is built so that this is an
**addition, not a rewrite**: `quelle::Skill` and `quelle::Datei` already carry
exactly what `skills/list` and a `skill://<source>/<skill>/<file>` resource need.
What is missing is on the client side — today quiver passes only *tools* of an
entry through to the agents, not resources or extensions. Open point in
[ADR 0017](../adr/0017-skills.md).

## Connection test

The library entry carries **no** `connectionTest`, so quiver shows **no** button
for this program. The skills are embedded in the program; there is no address and no account. `quiver-skills testen` counts them and names the filter – a report, not a connection test.

```
$ quiver-skills testen
OK · 31 Skills · Filter keiner · 0 ms
```

The first line is the summary the window shows. A failure ends with exit 1 and puts
cause and remedy in the first line on stderr (certificate → the `ca_certificate`
field, `401` → user, password or token, DNS or timeout → address and VPN). No
password, token or header appears in any line. Background:
[connection test](../verbindung.md).
