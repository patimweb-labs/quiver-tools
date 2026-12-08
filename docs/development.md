# Development

## The command before every commit

```bash
cargo fmt --all --check && cargo clippy --all-targets -- -D warnings && cargo test --workspace
```

`cargo test` **with** `--workspace`: without it, Cargo only tests the root
package. The Rust version is fixed in `rust-toolchain.toml` (1.100.0) — fmt and
clippy change their verdict with the version, so bump it there and fix both in the
same commit.

CI runs the same three checks, but the tests through `cargo nextest` (the same
1811 tests, in parallel, a report per test) and the doctests separately with
`cargo test --doc --workspace`, because nextest does not know doctests. Locally
either is fine. Why the runs are cut up the way they are — a job that decides
whether code changed at all, cancelling superseded pull-request runs, caching
only on `main`, reusing built archives across runs — is measured and written
down in [ci-zeiten.md](ci-zeiten.md).

`CARGO_TARGET_DIR` is honoured (some tasks build into another folder); `dist/` is
in `.gitignore`.

## The one program that is not Rust

`quiver-rea` is [rea](https://github.com/morluto/rea) (npm `rea-agents`, MIT),
built with Bun into a single program (`rea/`, [ADR 0016](adr/0016-rea.md)). It is
not part of the cargo workspace, so `cargo test` says nothing about it — its
test is a smoke test that starts the built program:

```bash
BUN="npx --yes bun@$(cat rea/bun-version)" verteilung/rea-bauen.sh dist/quiver-rea
verteilung/rea-rauchtest.sh dist/quiver-rea
```

The version of rea lives in `rea/package.json` alone; raising it is
`rea/anheben.sh <version>` (lockfile and licence list follow). Bun is never
installed globally — `npx` fetches exactly the version from `rea/bun-version`.
How it is shipped: [tools/rea.md](tools/rea.md), [release.md](release.md).

## The demo tool

`crates/kern/examples/demo.rs` is the smallest complete tool: four fields, one
read-only MCP tool, no real service. Use it when working on the core.

```bash
# library entry of the demo tool
cargo run -p quiver-tools-kern --example demo -- eintrag

# check the access – the fields come as environment, exactly as quiver sets them
DEMO_URL=https://example.test DEMO_API_KEY=geheim \
  cargo run -p quiver-tools-kern --example demo -- testen

# MCP over stdio, the way quiver starts a tool
cargo run -p quiver-tools-kern --example demo
```

The demo reads `DEMO_URL`, `DEMO_API_KEY`, `DEMO_UMGEBUNG` and `DEMO_STRENG`.

## Tests never touch the real world

Tests run only against stand-ins and set the environment as pairs in memory; no
test talks to a real service, needs a vault file or reads the real `~/.ssh`
(`HOME` and `QUIVER_SSH_DATA` point at temp folders).

| Program | Stand-in |
| --- | --- |
| `outline` | an axum server on `127.0.0.1` |
| `email` | the traits `Postfach`/`Versand`, plus `lettre`'s stub transport for SMTP (headers, threading, recipients) |
| `zep` | an axum mock with metadata, DCR, login and consent page, token endpoint and a mini MCP server behind Bearer |
| `abap` | an ADT mock with CSRF, cookies, locks (only the session that locked may write), source `PUT`, activation and creation |
| `devops` | an organisation mock with Basic auth, two organisations, `401` and `203` with a login page, `429` only for reading calls |
| `jira`, `confluence`, `zephyr` | mocks in the shape of the official OpenAPI files |
| `ssh` | a real `russh` server inside the test process |
| `drawio`, `excalidraw` | temporary working folders |
| `skills` | a temporary home directory passed to the server; the real `~/.claude` and `~/.pi` are never touched |
| `blender` | a TCP mock of the add-on inside the test process (JSON with a null byte), plus a shell script as `BLENDER_PATH` |

The end-to-end tests start `quiver-outline`, `quiver-email`, `quiver-zep` and
`quiver-ssh` as a child process — once with environment, once without, so the hint
path is covered too. `quiver-zep` runs with `ZEP_VAULT=memory`, so no test ever
comes near a real vault; the lock state goes to a temp folder via `ZEP_STATE`.

Two kinds of test keep the contracts honest:

- **Fuzz tests** (fixed seed, 20 000 generated inputs) feed every reader: draw.io
  XML, compressed pages, styles, colours, Excalidraw JSON. No input may panic.
- **A port contract** (`crates/blender/tests/vertrag.rs`) compares the Blender tools
  name by name, description by description and parameter by parameter with the
  snapshot `crates/blender/tests/original_werkzeuge.json`, taken from
  `EXPECTED_TOOLS` of the reference implementation. `crates/blender/tests/lizenz.rs`
  keeps the one GPL crate honest: no MIT crate of this repository may depend on
  it.
- **A contract test** over all programs (`crates/kern/tests/alle_programme.rs`)
  checks that every tool is either annotated read-only or belongs to a program with
  a write switch, that the tools known to be read-only stay read-only, and that
  without a switch every writing tool really is blocked. A second contract test
  (`crates/kern/tests/eintrag_namen.rs`) pins the field names of every library
  entry, because quiver stores the user's values and secrets under exactly those
  names — and checks that every entry carries the workspace version.
- **The release file** (`verteilung/eintraege.sh`) turns the built programs into
  `ENTRIES.json`: `quiver-<tool> eintrag` for every program, validated and sorted
  by `id`. The same call runs in `pruefen.yml` (Linux) against freshly built
  binaries, so a program that loses `eintrag` fails the pull request, not the
  release. Locally:

  ```bash
  cargo build --workspace --bins
  verteilung/eintraege.sh "${CARGO_TARGET_DIR:-target}/debug" "$(verteilung/version.sh)"
  ```

The mocks answer in the *service shape* of the real API, not in a shape that suits
the tool: REST 7.1 envelopes (`count`, `value`, `url`, `_links`, `rev`), real ADT
XML with relative URIs, the OpenAPI response of Jira, Confluence and Zephyr.

## A real IMAP server, on request

`crates/email/tests/imap_echt.rs` is `#[ignore]` and speaks to a real IMAP server.
It is driven by the environment; the variables keep their German field names, like
the entry does:

```bash
docker run --rm -d --name greenmail \
  -e GREENMAIL_OPTS="-Dgreenmail.setup.test.all -Dgreenmail.hostname=0.0.0.0" \
  -p 3025:3025 -p 3143:3143 -p 3465:3465 -p 3993:3993 greenmail/standalone:latest

EMAIL_TEST_IMAP_HOST=127.0.0.1 \
EMAIL_TEST_IMAP_PORT=3143 \
EMAIL_TEST_IMAP_SICHERHEIT=keine \
EMAIL_TEST_BENUTZER=test@example.test \
EMAIL_TEST_PASSWORT=geheim \
  cargo test -p quiver-email --test imap_echt -- --ignored
```

Optional: `EMAIL_TEST_ZERTIFIKAT_PRUEFEN=an|aus` (off only for a local bridge).
The test reads only; it changes nothing in the mailbox. The header of the file
lists every variable.

## Working with one program

```bash
cargo test -p quiver-drawio                 # one crate
cargo test -p quiver-abap --test werkzeuge  # one test file
cargo run -p quiver-outline -- testen       # check an access by hand
cargo run -p quiver-ssh -- eintrag          # print the library entry
```

Every program offers `--version`, `--help`, `eintrag`, `testen` and, without
arguments, MCP over stdio. A few add their own subcommands:
`quiver-zep anmelden|status|abmelden|routine-pruefen`,
`quiver-m365 anmelden|status|abmelden|freigeben`.

Building blocks and data flow: [architecture](architektur.md). Decisions:
[ADR](adr/).
