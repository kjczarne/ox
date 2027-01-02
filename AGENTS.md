# Working on Ox

Ox is a keyboard-first editor for a folder of Markdown and HTML notes. It opens an Obsidian vault in place and is built to replace Obsidian for one user's daily work. This file is for anyone working on the code, people and coding agents alike: where things are, how a feature goes from idea to release, and what "done" means here.

## Where things are

| Path | What it is |
| --- | --- |
| `memory/DESIGN_DOC.md` | What Ox is and does: requirements (`OX-1` … `OX-251`), architecture, milestones, open decisions |
| `memory/proposals/P<n>-<name>.md`, `memory/PROPOSALS.md` | Proposals: features being planned or built, one note each, numbered P1, P2…; `PROPOSALS.md` lists them (see below) |
| `docs/src/` | The user guide (mdBook); `SUMMARY.md` lists its pages |
| `docs/src/platforms.md` | The feature parity table: what works in the app window or browser, the desktop app and Android |
| `README.md` | A short overview: features (a line per area, with its guide page), quick start, architecture, test counts. The details belong in the guide |
| `crates/ox-core/` | The core: vault and save path, parsers, index, tasks, queries, search, export, MCP, and `rpc.rs`, the one method table every client uses |
| `crates/ox-cli/` | The `ox` binary and `ox serve` (WebSocket JSON-RPC plus the UI) |
| `crates/ox-logbook/` | The Logbook's rules (P15): record format, strict YAML, canonical writer, kinds, the gate. Depends on nothing else in Ox. Its `README.md` lists the invariants no change may break; `docs/` has the format spec and the architecture |
| `ui/` | SolidJS + CodeMirror 6 + Vim. Commands in `src/actions.ts`, default hotkeys in `src/keymap.ts`, help texts in `src/help.ts`, the plugin API in `src/plugins.ts`, built-in plugins in `src/plugins/`, each with a `plugin.json` (name, settings, what it needs). `plugins.mjs` chooses the plugins a build holds (P23) |
| `ui/test/unit/`, `ui/test/e2e.mjs` | UI unit tests (node, no DOM) and end-to-end tests (headless Chrome against a throwaway vault) |
| `desktop/` | The Tauri 2 shell: the same UI, with the core in-process. The desktop app (WebKitGTK on Linux), and the Android app: its project is `desktop/gen/android`, built with `make android`, with the core's `desktop` feature off |
| `standard/plugin/`, `skills/ox-plugin/`, `examples/plugins/` | The plugin standard (P22), under MIT: the manifest's schema, the API's types, the skill for agents, two examples. Its page is `docs/src/plugin-standard.md`; `crates/ox-core/src/extensions.rs` and `ui/src/extapi.ts` implement it. After a change to it, run `make skill`. Within version 1, only add |
| `skills/ox-flashcards/` | The skill for agents that write flashcards (P24). The MCP tool `flashcards_guide` serves its text, so change it there; its format is `standard/flashcards/` |
| `AGENTS.local.md` | Notes about the user's own machine: where the vault is, the system, the build tools. Git ignores it, so only that machine has it |
| `.github/dependabot.yml` | Dependabot: a pull request for each package manager (Cargo twice, npm, Gradle) when a dependency has a known vulnerability; routine version bumps are off. There is no CI, so check such a pull request with the suites below before merging it |

## How a feature goes from idea to release

1. **Proposal.** A feature larger than a fix starts as a proposal: a note of its own in `memory/proposals/`, whatever its size, numbered with the next free number and named `P<n>-<name>.md` (such as `memory/proposals/P20-task-dependencies.md`), with a row in the list in `memory/PROPOSALS.md`. Elsewhere it is called by its number, P20. A proposal is an Obsidian-style note:
   - **Frontmatter:** `aliases`, `tags`, `created`, `updated`, and `status`. The status is one of `proposed`, `agreed`, `in progress`, `implemented` or `shelved` (not to be built until the user says otherwise).
   - **Today:** what exists in Ox, and how Obsidian vaults do it now. A read-only look at the user's vault can show what matters, but what it finds is written in general terms (see *Nothing from the vault* below).
   - **Proposal (or Design):** what to build.
   - **Steps:** the order to build it in, with effort.
   - **Decisions:** the open questions, each with a recommendation.
   - **Risks.**

   Add the feature to the parity table in `docs/src/platforms.md` in the same piece of work: a row (or more) marked *Proposed* for each platform it should reach, and *No*, with the reason, where it cannot run.
2. **Agreement.** Put the recommendation and the open questions to the user. Record their answers in a Decisions table and set `status: agreed`, and mark the feature's parity rows *Planned* (or *No* where the answers leave a platform out). Nothing is built before the user says to start.
3. **Building.** Work through the proposal's steps on a feature branch. While it is under way, keep the proposal current: set `status: in progress`, and note anything that turned out differently from the plan.
4. **Into the design doc.** When a proposal is implemented, append it to `memory/DESIGN_DOC.md`:
   - add rows to the right requirements table (or a new section), with the next free `OX-` IDs and a priority;
   - say in Milestones which IDs the work covers;
   - settle any Open decisions it answers;
   - bump `updated:`.

   Update its rows in the parity table (`docs/src/platforms.md`): *Yes* where it now works, with the reason on any *No*.

   Then set the proposal's `status: implemented` and name the IDs. The design doc describes what Ox is; proposals describe what it might become.
5. **Small changes**, such as bug fixes and UI tweaks the user asks for directly, skip the proposal and go straight to code, tests and docs.

## Done means

- **Tests for the change.**
  - Core logic gets unit tests in its module.
  - Pure UI logic lives in DOM-free modules (`chords.ts`, `editor/checklist.ts`, `plugins/*/model.ts`) with tests in `ui/test/unit/`.
  - Anything a user would see gets a check in `ui/test/e2e.mjs`.
- **Every suite passes.**

  ```sh
  cargo test
  cargo clippy --all-targets -- -D warnings
  cargo fmt --check
  cd ui && npx tsc --noEmit && npm test
  cd ui && npm run build && cargo build && npm run e2e   # run e2e twice; flaky checks get fixed, not retried
  make docs
  make check-builds   # after a change to a plugin, a plugin.json, or the core's features
  ```

- **Documentation for the change.**
  - The guide in `docs/src/`, with new pages added to `SUMMARY.md`.
  - The parity table in `docs/src/platforms.md`, for any feature that works differently, or not at all, on some platform.
  - Help text in `ui/src/help.ts` for every new command; a unit test fails without it.
  - The command list in `docs/src/commands.md`.
  - The README: its feature table, when a feature adds an area or changes one's summary, and the test counts under Development. Keep it short: details go in the guide.
- **An honest report.** Say what passed, with counts, what failed and with what output, and what you could not check.

## Principles so far

- **Markdown first, and a superset of it.**
  - Obsidian's formats are read and written: Tasks and Dataview task fields, Kanban boards, Bases, daily notes, templates, hotkeys and the vimrc.
  - Ox adds syntax that Obsidian does not show, such as Pandoc's and Quarto's (fenced divs, attributes, cross-references, shortcodes). A vault opened in Obsidian keeps its files, but not every feature: full compatibility with Obsidian is not a goal.
  - What Markdown cannot hold is a file of its own, embedded: HTML, notebooks, bases.
  - Where a convention exists (Obsidian's link syntax, Pandoc's and Quarto's syntax, Jupyter's file layout), follow it rather than inventing one.
- **Touch only what changed.** An edit rewrites only the lines or keys it changes. Real files must round-trip byte for byte, and tests check this on copies of real bases, boards and frontmatter.
- **No silent overwrites.** Saves carry the hash of the version they were based on, so a file changed on disk is never overwritten silently.
- **Keyboard first.**
  - Every action is a command with an ID, a palette entry and help text, and may have a default hotkey.
  - Wherever a click opens a note, middle-click (and Ctrl+click) opens it in a new tab.
- **Outside plugins run only when allowed.** They have full access, so none runs until the user allows it on the device, and never after a change. Nothing but the button in Settings may allow one.
- **Untrusted content is sandboxed.** HTML, query views and code outputs render in frames without same-origin access, so they cannot reach the vault or the API token.
- **Any plugin can be left out of a build** (`make desktop WITHOUT=…`). A plugin never imports another's `index`, and Ox imports none: use `pluginApi(id)` and handle its absence. A library or a core feature only one plugin needs is named in its `plugin.json`.
- **Built-in plugins use the public plugin API** (`registerRenderer`, `registerDivRenderer`, `registerShortcode`, `registerCommand`, `registerView`, `registerPanel`, `registerFileView`, `registerEditorExtension`, `registerCompletionSource`, `registerLinkHandler`, `registerUrlHandler`, `registerStatusItem`, settings). Outside plugins get the smaller, versioned API of the plugin standard.

## The user's vault and machine

What is particular to the user's own machine (where the vault is, the system, where the build tools are) is in `AGENTS.local.md`, beside this file. Git ignores it, so it exists only on that machine: read it when it is there.

- **The live vault** is in daily use.
  - Only read it: `grep`, `find`, and reading `.obsidian/*.json`.
  - Test on copies in a scratch directory.
  - `ox index` and `ox search` write `.ox/index.sqlite`, so they are not read-only. Ask before running anything that writes there.
- **Nothing from the vault goes into the repository.** The vault is private; this repository is not the place for any of its structure. Proposals, docs, tests, comments and commit messages describe what vaults commonly hold, with invented examples, and never name the live vault's folders, notes, templates or tags, give its counts, list its plugins or settings, or quote its contents.
- **Nothing about the user's machine goes into the repository either:** the vault's location, the system, where tools are installed. Notes about them go in `AGENTS.local.md`.
- **The phone.** Check phone changes at phone size in headless Chrome (the e2e tests do) and on the Android emulator (`make android ANDROID_TARGET=x86_64 ANDROID_PROFILE=--debug`; `docs/src/android.md`).
- **WebKitGTK is not Chrome.** The desktop app on Linux runs on WebKitGTK, which behaves differently: Shift+Tab, for example, arrives with `key: "Unidentified"`.
  - Check desktop behaviour in WebKitGTK as well as headless Chrome.
  - An off-screen `Gtk.OffscreenWindow` loading `ox serve` (Python's `gi` with WebKit2 4.1), with synthesised Gdk key events, works without a display.
- **Android release builds** are signed with the key `make android-key` made. Never replace it, or updates will not install over the app.

## Git

- Work on a feature branch.
- Commit only when the user asks, fast-forward `main` only when asked, and push only when asked.
- A commit message is a summary line, then a short list of what changed and why.

## Pitfalls

- **Ports.** The e2e tests pick ports 7790–7889. A scratch `ox serve` uses another port, such as 7950.
- **Killing processes.** Use a PID. `pgrep -f` and `pkill -f` patterns can match your own shell.
- **Deleting files.** Never `rm` with a path built from shell variables.
- **The e2e vault is shared.** Checks run in order against one vault, so a check sees every earlier check's edits.
  - Use fixtures that no earlier check changes.
  - Don't rely on which tab is active after a tab closes: closing a tab shows its right-hand neighbour.
- **Waiting in e2e.** Wait for a condition (`waitFor`), not a fixed time. When two settings saves both rewrite `.ox/config.toml`, wait for the first to land before making the second.
