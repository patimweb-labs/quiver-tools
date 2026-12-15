# Browser

`quiver-browser` lets an agent drive **your own** Chromium browser — Chrome,
Edge, Brave, Chromium or Vivaldi — visibly: it reads pages, clicks, types and
takes screenshots, but only in the tab group **“quiver”**. While it works, the
page shows a glowing frame, a cursor that glides to its target, the badge
“quiver steuert diesen Tab” and a bar with the current step and **Stopp**.
Every action is recorded in memory and can be turned into a **Playwright** or
**Selenium** test or a parameterised script.

Decision and price: [ADR 0021](../adr/0021-browser-steuerung.md). Work
packages: [Aufgabe 40](../aufgaben/40-browser.md).

```text
Agent ─MCP─▶ quiver-browser ─socket─▶ quiver-browser (native host) ─Native Messaging─▶ extension ─CDP─▶ tab
```

The same program has three roles: the MCP server (how quiver starts it), the
native host (the browser starts it with `chrome-extension://…`) and the
subcommands `einrichten`, `status`, `entfernen` behind the button in the quiver
window.

## Setup (once per browser)

1. quiver window → **Tools → Browser**: leave the browser on “Automatisch” or
   choose one, then press **Anmelden** (the client labels the `anmeldung`
   contract that way; it runs `einrichten`).
2. quiver-browser writes the extension to its own folder, registers the
   native host and opens the browser with two tabs: the extensions page and
   a short guide (`anleitung.html`) that names the folder to load — quiver
   does not show the output of a successful command. Without `DISPLAY` and
   `WAYLAND_DISPLAY` (quiver passes only a whitelist of variables) the
   browser is started through `systemd-run --user` on Linux; if it still
   ends at once, the button reports an error with the address to open.
3. In the browser: switch on **Developer mode**, click **Load unpacked** and
   pick the folder that `einrichten` printed. On macOS the file dialog hides
   `~/Library`: press **⌘ + ⇧ + .** to show hidden folders, or **⌘ + ⇧ + G**
   and paste the path. Guide and output say so on macOS only.
4. `status` (the same button) now says “Verbunden”.

After an update of quiver-tools, quiver-browser refreshes the folder and the
host registration on its next start; in the browser, **Reload** on the
“quiver” extension is enough. The extension has a fixed ID
(`jjcmogaljhnjddncdnkgdmimkejdffeh`, from the `key` in its manifest), so the
registration stays valid.

### Where things go

| | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Extension | `~/.local/share/quiver-browser/erweiterung` | `~/Library/Application Support/quiver-browser/erweiterung` | `%LOCALAPPDATA%\quiver-browser\erweiterung` |
| Host manifest | `~/.config/<browser>/NativeMessagingHosts/quiver_browser.json` | `~/Library/Application Support/<browser>/NativeMessagingHosts/` | file under `%LOCALAPPDATA%\quiver-browser\hosts\<browser>\` plus `HKCU\Software\<vendor>\NativeMessagingHosts\quiver_browser` |
| Meeting point | `$XDG_RUNTIME_DIR/quiver-browser/bruecke.sock` | `~/Library/Caches/quiver-browser/b.sock` | named pipe `quiver-browser-<user>-<pid>` |

Brave and Vivaldi on Windows get their own registry key **and** Chrome's, since
they also read Chrome's. All of this is data (`crates/browser/src/orte.rs`),
tested for all three systems on every machine.

### Flatpak browsers (Linux)

A Flatpak browser may not start programs outside its sandbox. With the switch
**Flatpak-Browser freigeben** on, `einrichten` writes a small start script into
the Flatpak's own config folder (`flatpak-spawn --host …`) and runs
`flatpak override --user --talk-name=org.freedesktop.Flatpak <id>`. Price: the
browser may then start any program on the host, not only quiver.
`entfernen` takes the override back.

## Fields

| Field | Environment | Kind | Meaning |
| --- | --- | --- | --- |
| `browser` | `BROWSER_BROWSER` | choice, default `automatisch` | which browser `einrichten` opens. It always registers quiver in **every** installed Chromium browser it finds (Linux: `PATH` and Flatpak; macOS: `/Applications` and `~/Applications`; Windows: `%ProgramFiles%`, `%ProgramFiles(x86)%`, `%LOCALAPPDATA%`). `automatisch` opens the first one found; a chosen browser that is not installed is reported with the ones that are |
| `write` (entry: `schreiben`) | `BROWSER_WRITE` / `BROWSER_SCHREIBEN` | switch, default off | click, type, forms; without it only read, navigate, screenshot |
| `blocklist` | `BROWSER_BLOCKLIST` | text, set by the admin | domains (and their subdomains) where the tool does nothing |
| `javascript` | `BROWSER_JAVASCRIPT` | switch, default off | allows `browser_js` |
| `record` | `BROWSER_RECORD` | switch, default **on** | keep the steps of a session in memory |
| `script_folder` | `BROWSER_SCRIPT_FOLDER` | folder | where `browser_skript_speichern` writes |
| `flatpak` | `BROWSER_FLATPAK` | switch, default off | set up a Flatpak browser (above) |

There is no secret field and no connection test: there is nothing to log in
to. `status` checks the connection to the extension.

## Tools

| Tool | Kind | What it does |
| --- | --- | --- |
| `browser_status` | read | connected?, extension version, browser, switches |
| `browser_tabs` | read | tabs of the group “quiver” |
| `browser_tab_neu`, `browser_tab_schliessen` | read | open / close a tab in the group |
| `browser_oeffnen` | read | open a URL, or `wohin`: `zurueck`, `vor`, `neu`; waits for the load |
| `browser_lesen` | read | page tree with roles, names and refs (`r7`); `filter=bedienbar`; passwords as `[Wert verborgen]`. Names follow accname: what is `aria-hidden` or `hidden` does not count |
| `browser_text` | read | main text of the page |
| `browser_screenshot` | read | JPEG of the viewport, longest edge ≤ 1568 px; the overlay is hidden for the picture |
| `browser_scrollen`, `browser_warten`, `browser_groesse` | read | scroll, wait for text, window size |
| `browser_pruefen` | read | an expectation; becomes `expect` / `assert` in a test |
| `browser_konsole`, `browser_netzwerk` | read | console messages and requests of the tab |
| `browser_klicken` | write | by ref or by x/y in the last screenshot; hit-tested first |
| `browser_tippen` | write | type into a field (`ersetzen`, `absenden`) |
| `browser_auswaehlen`, `browser_haken`, `browser_taste` | write | select options, (un)check, keys (`Mod+a` = Ctrl/Cmd) |
| `browser_dialog` | write | answer alert/confirm/prompt |
| `browser_js` | write | evaluate JavaScript (also needs `javascript`) |
| `browser_stapel` | write | several browser tools in a row, stops at the first error |
| `browser_abschnitt`, `browser_aufzeichnung`, `browser_als_skript` | read | recording and code |
| `browser_skript_speichern`, `browser_skript_abspielen` | write | write the code to the folder; replay visibly |
| `browser_profile` | read | the access, from the core |

Clicks and keys are **real** input through the Chrome DevTools Protocol
(`chrome.debugger`), not synthetic DOM events. While it is attached, the
browser shows its own bar “quiver is debugging this browser”; pressing
**Cancel** there counts as **Stopp**. Chrome shows that bar every time the
debugger is attached, so the extension attaches **on demand**: it first sends
the command, and only when Chrome answers “not attached” does it attach and
retry. One bar per session, not one per click. Chrome itself cannot hide the
bar — only the browser's own `--silent-debugger-extension-api` could, and that
flag is out of reach when the browser was started by the human.

### Other extensions (password managers)

When another extension loads a `chrome-extension://` frame into the page —
Bitwarden's inline menu on a focused e-mail or password field, for example —
Chrome detaches the debugger and refuses to attach again (“Cannot access a
chrome-extension:// URL of different extension”). Every new attach would show
the bar again. So, while quiver controls a tab (two minutes after its last
command), the content script removes such frames as soon as they are inserted,
also from closed shadow roots (`chrome.dom.openOrClosedShadowRoot`). If the
debugger still cannot attach, click, type, keys and screenshot fall back to
the content script (`captureVisibleTab` for the picture), and the answer says
so (“ohne Debugger ausgeführt”). The fallback is less real than CDP input;
pages that check `isTrusted` may ignore it.

## Stability

Problems come back as text with a fixed code, so the agent can react:

| Code | Meaning |
| --- | --- |
| `ref_veraltet` | the ref no longer exists — read again |
| `domain_gewechselt` | the tab moved to another domain since the last read — read again before acting |
| `ziel_verdeckt` | something lies over the target (dialog, cookie banner) — the text names it |
| `koordinate_ausserhalb` | x/y outside the last screenshot |
| `screenshot_fehlt` | x/y without a screenshot first |
| `dialog_offen` | a JS dialog blocks the page — `browser_dialog` |
| `cdp_zeitueberschreitung` | the browser did not answer within 5 s |
| `seite_gesperrt` | blocklist, or an internal browser page |
| `angehalten` | the human pressed Stopp — stop and ask; the popup of the extension allows again |
| `erweiterung_fehlt` | browser closed or extension not loaded |

Further: the debugger is re-attached when it was dropped; after every action
the tool waits for navigation and for 300 ms without DOM changes (at most
5 s); before a click the target is measured again after the glide; a
background tab is brought to the front if its screenshot hangs; tabs that were
open before the extension get the content scripts injected on demand, and if a
tab still answers “unknown command” the content script is injected again once
before the agent sees an error.

### When the connection drops

- After a drop (extension reloaded, browser restarted) the extension reconnects
  on its own after 0.5 s, then 1, 2, 5 and 10 s. A call that arrives meanwhile
  waits up to 8 s instead of failing.
- `[verbindung]` means the connection broke **during** the call. It is not
  repeated automatically, because the action may already have taken effect;
  read the page first.
- A call waits at most 50 s for the browser – less than the 60 s after which
  quiver cancels it – so a page that hangs gives a clear error and does not
  block the calls after it.
- `[erweiterung_fehlt]` that stays: run **Status** in the quiver window. “Not set
  up” means the browser registration is gone; click **Sign in** again.

## Recording, tests and scripts

Every successful action becomes a step in memory (at most 500 per session,
never in a file). What was typed into a password field is **never** stored:
the step only names an environment variable (`PASSWORT`).

- `browser_abschnitt name=…` marks “from here it counts”.
- `browser_pruefen` adds expectations. Only a **fulfilled** check becomes a
  step; a failed one was a wrong guess and would make the generated code fail.
  For `art=wert` the **observed** value is recorded, so `toHaveValue` in the
  generated test matches: on a `<select>` that is the option's value (`prt`),
  not its label (`Porto`) — the check itself accepts either.
- `browser_als_skript format=playwright|selenium art=test|skript name=…`
  returns the code; `browser_skript_speichern` writes it into the folder.
- `art=test`: Playwright `@playwright/test` (`*.spec.ts`) or Selenium with
  pytest (`test_*.py`), with the expectations as `expect` / `assert`.
- `art=skript`: a standalone Node script (`*.mjs`, `parseArgs`) or a Python
  script (`argparse`); every typed value becomes a parameter with the recorded
  value as default — useful for repeated configuration (e.g. a BTP cockpit
  flow that has no CLI).
- `browser_skript_abspielen` replays the steps visibly and finds each target
  again by its selectors — it shows whether the script will hold. Secret steps
  are skipped with a warning.

Selectors per target, best first: `data-testid` (and `data-test`, `data-qa`,
`data-cy`), role + name, label, placeholder, short text, CSS (`#id` only if the
ID does not look generated, `[name=…]`, then a path). Generated IDs (UI5
`__xmlview3--button12`, Ember `ember123`, React `:r1:`, hashes) are never used.
Playwright prefers role-based locators; Selenium prefers CSS and falls back to
XPath for role and label. A target without a unique selector gets a `TODO` in
the code and a hint in the answer.

Limits: the code is a linear recording (like `playwright codegen`) — no loops
or conditions. For BTP and similar, the official CLI or API is more robust
where it exists.

## Privacy

Nothing leaves the machine through quiver-browser itself: the socket is local
(user-only folder, token in a 0600 file / user-only DACL), the extension talks
only to the native host. Page content goes to the agent that asked for it —
which is the point — so the blocklist is the place for banking and admin
sites.
