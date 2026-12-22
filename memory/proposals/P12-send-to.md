---
aliases:
  - Send a note to a program
tags:
  - ox
  - proposals
  - send-to
created: 2026-12-08
updated: 2026-12-22
status: implemented
---

# P12. Send a note to a program

Proposed on 2026-12-08, from the user's note: "frontmatter can contain structured dictionaries which contain options for specific applications to run via the `ox` CLI adapter. For example something like `ox send-to pandoc` would run Pandoc with all the options specified in the yaml frontmatter under `pandoc:`."

**Status: implemented** on 2026-12-08, and added to [the design document](../DESIGN_DOC.md) as OX-110–114. Agreed the same day (12.4). The guide is `docs/src/send-to.md`.

- **Built:**
  - **The core** (`crates/ox-core/src/sendto.rs`): options to arguments, variables, the plugin's settings and the programs allowed, the note's programs and the keys refused, approvals in `.ox/sendto.json` (a machine file Git never stages), and runs with a time limit that stop the program's whole process group. `sendto.programs` and `sendto.run` in the RPC; `send_to` in MCP, asking the editor through `sendto.approve`; `features().send_to`.
  - **The command line:** `ox send-to PROGRAM NOTE [--dry-run] [-- EXTRA…]`.
  - **The editor:** the Send to plugin (`ui/src/plugins/sendto/`: `sendto:run`, the confirmation in `approve.tsx`, which the bridge also uses for agents, and the notices in `model.ts`, tested in node).
  - **Tests:** 13 in the core (the example above, every kind of value, variables, quoting, which programs may run, the settings page keeping a program's table, plans, listings, approvals, runs through `sh` with output, failure, a time limit and a missing program, the RPC, an agent refused without a window and asked through one); 3 in the editor's unit tests; 3 end-to-end checks (a new line confirmed with Enter and run in the note's folder, an approved one run at once, changed options asked about again and Escape running nothing, a note without options, an agent's line confirmed in the editor through `ox mcp`).
  - **Checked** in WebKitGTK off screen with GDK keys: Enter on the confirmation runs the program; an approved line runs at once; Escape on a changed one runs nothing.
- **Different from the plan, or settled while building:**
  - **`allowed` starts as `"pandoc"`.** The one program registered for you; clear it to allow nothing until you list it.
  - **A program's name** may not hold a folder or start with `-` or `.`, even with *Allow all*: a frontmatter key never names a path to run.
  - **The command line prints what it runs** (`cd FOLDER && …`) before running it, and `--dry-run` prints only that.
  - **Checked with a real Pandoc** on 2026-12-17 (Pandoc 3.7), on a scratch vault through `ox send-to`: the guide's reveal.js example with `-V` options and the `${this.stem}` and `${today}` variables, and a draft with `--citeproc` and a `.bib` file into Word, the citation and the reference list formatted. Until then every run was through `sh` standing in for a program.

```yaml
pandoc:
  to: revealjs
  standalone: true
  V:
    theme: white
    progress: true
  output: "${this.stem}.html"
  css: presentation-theme.css
  template: presentation-template.html
```

## 12.1 Today

- **In Ox:** no program is run with options from a note. `ox export` and the Export plugin write Markdown, HTML and PDF themselves (PDF through headless Chrome). There is no `${…}` syntax, and nothing guards which programs a vault may run: kernels and the terminal are started by the user.
- **In Obsidian:**
  - **Pandoc commands are kept in the note's body,** in a code block to copy into a terminal, and such notes use Pandoc's own syntax (fenced divs, attributes), so Pandoc must read them as written.
  - **Plugins** (Pandoc, Enhancing Export) keep options per format, not per note.
- **On the build machine** Pandoc, Quarto, Marp and Typst were not installed.

## 12.2 Design

**A program's options are a mapping under its name** in the frontmatter. `ox send-to pandoc NOTE` (the command line), `sendto:run` (the app) and `send_to` (agents) run the program in the note's folder with the mapping as its command-line options and the note's file name last, as one would by hand next to the note.

- **Keys** are the program's options: one letter is `-K`, longer `--key`; a key that starts with `-` is used as written. They keep the order they are written in (the core reads the YAML again rather than the index's JSON, whose objects are sorted).
- **Values:** `true` is the option alone; `false` and `null` leave it out; a string or number follows the option as its own argument; a list repeats the option for each item; a mapping repeats it with `key=value` for each entry (`-V theme=white -V progress=true`), `null` giving `key` alone. Deeper nesting is an error. The program's own value may be `true`, `null` or `{}`: no options.
- **Variables** in values: `${this.stem}`, `${this.name}`, `${this.ext}`, `${this.path}`, `${this.folder}`, `${vault}`, `${today}`, and `${this.<key>}` for any plain frontmatter value (`${this.title}`). `$${` is a literal `${`; an unknown variable is an error naming it. A value starting with `~/` starts in the home folder.
- **The output file** is the value of `output` or `o`, from the note's folder: the app offers to open it.

**Which programs may run: the Send to plugin** (`[plugins.sendto]`):

```toml
[plugins.sendto]
allow_all = false        # any program named by a key (with a mapping), when it is on PATH
allowed = "pandoc"       # one per line

[plugins.sendto.programs.quarto]
command = "/opt/quarto/bin/quarto"   # default: the name
args = ["render"]                    # before the options
timeout = 600                        # seconds, in the app and for agents (default 300)
```

A program with a table of its own is allowed too. The core refuses any other program, on the command line, in the app and for agents alike, and refuses everything while the plugin is off.

**Approvals.** A command line built from a note is code the note chooses (Pandoc's `filter` and `lua-filter` run programs), and shared folders bring notes written by others. The app asks before running a command line it has not run before on this device, or one whose options changed: the confirmation shows the whole line and the folder. Approvals are kept in `.ox/sendto.json` (the device's folder where there is one), never committed. The command line needs none: the person typed it.

**Agents** get `send_to {path, program?}`. An approved command line runs; a new or changed one is put to the user in Ox, naming the agent, and refused if no Ox window is open.

**Not on Android:** there are no programs to run (`features().send_to`).

## 12.3 Steps

1. The core: options to arguments, variables, the plugin's settings and the list of programs, approvals, and running with a time limit (`crates/ox-core/src/sendto.rs`). Unit tests. 1 day.
2. `sendto.programs` and `sendto.run` in the RPC; `send_to` in MCP and the editor's confirmation; `ox send-to` with `--dry-run`. 0.5 day.
3. The app's plugin (`ui/src/plugins/sendto/`), its settings and help, unit and end-to-end tests. 0.5 day.
4. Checks with a real Pandoc on a copy of the team's deck and in WebKitGTK; the guide (`docs/src/send-to.md`), the parity table, the README. 0.5 day.

## 12.4 Decisions

Taken on 2026-12-08:

| Question | Answer |
| --- | --- |
| Which programs may run | A plugin of its own, Send to: with *Allow all* off, only the programs listed in its settings (or given a table of their own); with it on, any. |
| What the program reads | The note's file as it is (Pandoc reads its frontmatter and its own syntax). |
| Where | The command line, the app (desktop and browser) and agents (MCP). |
| Asking first | The app asks when a command line is new on this device or its options changed; agents' new lines are asked in Ox. |

## 12.5 Risks

- **Options run code.** Approval covers new and changed options, not a filter file whose contents change later.
- **The desktop app's `PATH`** may not be the shell's (`~/.local/bin`): `command` takes a full path, and the error says so.
- **Output in the vault** shows in the file tree and is synced; `output` can point elsewhere (`~/exports/${this.stem}.html`).
- **Option style:** values follow as separate arguments (`--to revealjs`), which Pandoc, Quarto and Marp accept. A program that needs `--key=value` can take it as a key written in full (`"--key=value": true`).
