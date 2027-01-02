<img src="assets/logo/ox-mark.svg" alt="The Ox logo: an aurochs head" width="96">

# Ox

A keyboard-first editor for a folder of Markdown and HTML notes, built to replace Obsidian for daily work, and to keep strict, auditable records in chosen folders (logbooks). It opens an existing Obsidian vault in place, without migrating anything, on the desktop (a Tauri app, or a Chromium app window) and on Android.

- **The user guide** is in [docs/src](docs/src/SUMMARY.md). `make docs` builds it into `target/docs/`; `make docs-serve` serves it with live reload. Start with [Install and run](docs/src/install.md) and [Open your vault](docs/src/vault.md).
- **What runs where** (app window, desktop app, Android): [docs/src/platforms.md](docs/src/platforms.md).
- **The design**: requirements `OX-1` to `OX-197`, the architecture and the milestones, in [memory/DESIGN_DOC.md](memory/DESIGN_DOC.md). Proposals for what comes next are in [memory/proposals/](memory/proposals/), one note each, listed in [memory/PROPOSALS.md](memory/PROPOSALS.md).
- **Working on the code**: [AGENTS.md](AGENTS.md), for people and coding agents alike.

## Features

Version 1.18.0 covers milestones M1 to M4 of the design doc (editor and navigation, rendering, daily work, schemas and agents), and the proposals built since.

| Area | In short | Guide |
| --- | --- | --- |
| Editing | CodeMirror 6 with full Vim mode and your vimrc, live preview, source and reading views, folding, link completion, pasted images | [Editing and Vim](docs/src/editing.md), [Views and HTML](docs/src/views.md) |
| Links | Wikilinks and Markdown links, embeds, renames and moves that rewrite links across the vault | [Links](docs/src/links.md) |
| HTML | HTML blocks and `.html` notes in sandboxed frames, mounted near the viewport; scripts only after opt-in | [Views and HTML](docs/src/views.md) |
| Tables | Wide tables that scroll, cells edited in place and lined up as Obsidian writes them, a table in a tab of its own | [Tables](docs/src/tables.md) |
| Panes and navigation | Splits, tabs, pinned panes, zoom, workspaces, quick switcher, command palette, outline, panels in tabs | [Navigation](docs/src/navigation.md), [Panes](docs/src/panes.md) |
| Search and connections | Full-text search with filters, search and replace, backlinks, a local graph, the tag tree | [Search](docs/src/search.md), [Connections](docs/src/connections.md) |
| Daily notes and templates | Daily notes, a calendar, templates with Obsidian's placeholders or Jinja, made by agents too | [Daily notes and templates](docs/src/daily.md) |
| Tasks and queries | The Tasks plugin's formats and query language, tasks that wait for others (with help writing them, and moves that push the waiting ones along), a Dataview-like `query` block with sandboxed HTML views | [Tasks](docs/src/tasks.md), [Queries](docs/src/queries.md) |
| Calendar | Tasks and events by the hour, day, week or month, moved and resized by dragging or by keys; repeating meetings, with their notes in the daily note; calendars from Outlook and Google beside them, read-only; `.ics` files | [Calendar](docs/src/calendar.md) |
| Deadlines and reminders | A deadline timeline and dependency graph with the critical path; reminders on tasks, at a time or counted from the due date, with notifications | [Timeline](docs/src/timeline.md), [Reminders](docs/src/reminders.md) |
| Flashcards | Cards written in notes, reviewed with spaced repetition (FSRS), offline on the phone too | [Flashcards](docs/src/flashcards.md) |
| Capture and review | An inbox from anywhere (Alt+C, the CLI, Android's Share menu, agents), and a weekly review | [Capture and review](docs/src/inbox.md) |
| Kanban and Bases | Obsidian Kanban boards and Obsidian Bases, read and written unchanged | [Kanban](docs/src/kanban.md), [Databases](docs/src/database.md) |
| Team and GitHub | Assignees, estimates and people's hours; a Team tab with each person's load, a forecast and triage; GitHub Projects and issue searches as tasks, edited both ways, with a board and notes tied to items | [Team planning](docs/src/team.md), [GitHub Projects](docs/src/github.md) |
| Notebooks and Quarto | Jupyter notebooks as notes, run in your kernels, with ipywidgets; Markdown notes and `.qmd` files that run; Quarto's syntax in every note | [Notebooks](docs/src/notebooks.md), [Quarto](docs/src/quarto.md) |
| Comments | Comments as footnotes, in notes, HTML and notebooks, and beside code in a cell's metadata; a Comments panel; agents comment too | [Comments](docs/src/comments.md) |
| Writing tools | 3DMD depth tags, citations from Zotero or a `.bib` file, banners | [Depth](docs/src/depth.md), [Citations](docs/src/citations.md), [Banners](docs/src/banners.md) |
| Export, Send to, Lint | Export to Markdown, HTML or PDF; Pandoc, Quarto or any program you allow, with options in the frontmatter; a Markdown linter's problems marked on the note | [Export](docs/src/export.md), [Send to](docs/src/send-to.md), [Lint](docs/src/lint.md) |
| Tags and schemas | A tag registry, frontmatter schemas with inline checks and completion, metadata on sections | [Tags](docs/src/tags.md), [Schemas](docs/src/schemas.md) |
| Logbooks | Strict records of entities and sealed entries, a Git gate, trusted timestamps, signed commits, plate import | [Logbooks](docs/src/logbook.md) |
| Agents | An MCP server for Claude Code, an Agent panel for local models in Ollama and for harnesses over ACP (Claude Code, Hermes, OpenCode), notes-only conversations that see only the notes you choose (a harness in a sandbox that hides the vault), a terminal | [MCP](docs/src/mcp.md), [Agent chat](docs/src/agent-chat.md), [Terminal](docs/src/terminal.md) |
| Sync and authorship | Syncthing and Git plugins (several repositories, a Git panel), set up from the app's welcome screen, which can clone over SSH, `ox gitignore` for each machine's own files, who wrote each line, agents named in commits | [Syncthing](docs/src/syncthing.md), [Git](docs/src/git.md), [Who wrote what](docs/src/authorship.md) |
| Keys and settings | A command with an ID and help for every action, Obsidian's hotkeys imported, `.ox/keymap.toml`, a Settings dialog, plugins on and off, and plugins of your own by an open standard, with a skill for agents | [Commands](docs/src/commands.md), [Hotkeys and vimrc](docs/src/keys.md), [Settings](docs/src/settings.md), [Plugins of your own](docs/src/plugins.md) |
| Android | The same app on a phone, one pane with drawers; no terminal, kernels or PDF export there | [Ox on Android](docs/src/android.md) |

**Not yet:** a problems pane in the sidebar (OX-35; a palette list exists). Deferred: team tasks from GitHub Projects (P14) and the Logbook's people and signatures (its phase C).

**Measured** on a real vault of several thousand notes (release build, headless Chrome without a GPU): cold index 30 ms (target under 5 s); first full-text index 0.2 s, later starts 4 ms; quick switcher 2 to 6 ms (target under 50 ms); search about 10 ms. A note with 50 large HTML blocks over 1,500 lines scrolls at 60 fps, and typing in it takes 9 ms per keystroke at the median, under 13 ms at worst (target under 16 ms); not yet measured in WebKitGTK.

## Quick start

Requirements: Rust 1.95 or newer (1.97 for the desktop and Android apps), Node 22.12 or newer, and Chrome or Chromium.

```sh
make                         # builds ui/ and a release `ox` with the UI embedded
target/release/ox ~/notes    # opens the vault in an app window
make desktop                 # the desktop app (needs the WebKitGTK -devel packages);
                             # WITHOUT="github team" leaves plugins out
make android                 # the Android app (needs the SDK, NDK and a JDK 21)
```

Ox reads the Obsidian settings it understands and never writes to `.obsidian/`; its own files live in `.ox/`. Details: [Install and run](docs/src/install.md), [Open your vault](docs/src/vault.md), [Files Ox uses](docs/src/files.md), [Command line](docs/src/cli.md).

## Architecture

```text
crates/ox-core      the core: vault and save path, parsers, index, tasks, queries, search, templates,
                    notebooks and kernels, comments, export, the MCP server, the Agent panel's
                    conversations, and rpc.rs, the one method table every client uses
crates/ox-cli       the `ox` binary: CLI commands and `ox serve` (WebSocket JSON-RPC and the UI)
crates/ox-logbook   the Logbook's rules, depending on nothing else in Ox (see its README)
ui/                 SolidJS, CodeMirror 6 and Vim: the editor, panes, renderers and built-in plugins
desktop/            the Tauri 2 shell: the same UI with the core in-process; the desktop app,
                    and the Android app (desktop/gen/android)
```

The editor, the CLI and the MCP server share one save path and one index. Saves carry the hash of the version they were based on, so a file changed on disk is never silently overwritten. `ox serve` listens on 127.0.0.1 only and needs a random token; HTML, query views and code outputs render in sandboxed frames that cannot reach the vault or the token.

## Development

```sh
make test              # everything below
cargo test             # 653 tests: the core (531, and 3 run by hand: a real kernel, a corpus of
                       # real notes, timings at scale), the Logbook's rules (104), ox-gate (4),
                       # and Hydrox's acceptance list through `ox` (14)
cd ui && npm test      # 260 UI unit tests, in node without a DOM
cd ui && npm run e2e   # 248 end-to-end checks in headless Chrome against a throwaway vault
                       # (needs `cargo build` and `npm run build`)
make docs              # the user guide, with mdBook (installed into .tools/ on first use)
```

For UI work with hot reload, run `cargo run -- serve VAULT --port 7700 --token dev` and `npm run dev` in `ui/`, then open http://localhost:5173/#token=dev. What "done" means, and the checks to run before a change is finished, are in [AGENTS.md](AGENTS.md).

## Licence

AGPL-3.0-or-later. See [LICENSE](LICENSE).
