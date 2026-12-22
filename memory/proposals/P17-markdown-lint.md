---
aliases:
  - A Markdown linter, through Send to
tags:
  - ox
  - proposals
  - lint
created: 2026-12-11
updated: 2026-12-22
status: implemented
---

# P17. A Markdown linter, through Send to

Proposed on 2026-12-11, from the user's request: a Markdown linter to run quickly. Ox can run programs, so a plugin could run an off-the-shelf command-line linter, through the Send to plugin.

**Status: implemented** on 2026-12-11, as OX-134 to OX-138 in the [design doc](../DESIGN_DOC.md); agreed the same day with every recommendation in 17.4. First, also asked for that day, Send to was made to offer every program a note can go to, in a picker (OX-133): the "programs that a plugin adds" of 17.2 are programs for every note (`every_note`), and the linter is one of them. What turned out differently from the plan is in 17.6.

## 17.1 Today

- **In Ox:**
  - **Checks on notes** (`ui/src/editor/notecheck.ts`, OX-32–34): the core checks a note's frontmatter (YAML, dates, tags, its schema), and the editor draws each problem as a CodeMirror diagnostic, underlined, with a count in the status bar. Nothing checks the Markdown itself: heading levels, list markers, blank lines around blocks, a table row with a cell missing.
  - **Send to** (P12, OX-110–114) runs an allowed program on a note, in the note's folder, through the core (`crates/ox-core/src/sendto.rs`), with a time limit, keeping the last 64 KiB of what it prints. Its options come from the note's frontmatter, under the program's name. A command line new to this device is shown before it runs, and approved for that note (`.ox/sendto.json`).
  - **The Quarto plugin** (P13) is the precedent for a plugin built on Send to. While it is on, the core allows `quarto` with no frontmatter key; the plugin runs it, reads its output for the file it wrote, and shows a notice. Its preview runs in a terminal tab instead (`queueLaunch` in the Terminal plugin).
  - **The terminal** (Terminal plugin) shows a program's output as it prints it, but a `file:line` in it is plain text.
  - **Not on Android:** no programs run there (`features().send_to` and `features().terminal` are off).
- **Linters:**
  - **markdownlint-cli2** (Node) is the command line for markdownlint, whose rules (`MD001`, `MD022`…) VS Code's markdownlint extension and many CI setups use. It reads `.markdownlint.jsonc` (or `.yaml`) and `.markdownlint-cli2.jsonc` from the folders above a file, skips YAML frontmatter, fixes what it can with `--fix`, and prints one problem a line: the file, line, column, rule and message. A `.cjs` or `.mjs` config file, and a custom rule, is JavaScript it runs.
  - **rumdl** (Rust) is one fast program with markdownlint's rules under the same IDs: `rumdl check`, with `--fix`.
  - **Vale** checks prose (style guides, word lists) rather than Markdown; it fits the same shape.
  - Neither markdownlint-cli2 nor rumdl has been run on notes for this proposal: what it says about their rules and output is what their documentation says, and step 1 checks it.
- **In Obsidian:** there is no core lint. The community *Linter* plugin formats notes rather than reporting problems: on save or by command, it applies its own rules (YAML keys and timestamps, heading styles, spacing), set in its settings (`.obsidian/plugins/obsidian-linter/data.json`). markdownlint runs outside Obsidian, in another editor or a Git hook.
- **Where off-the-shelf rules clash with notes:** Obsidian's and Ox's syntax is not CommonMark, and several of markdownlint's default rules should fire on ordinary notes:
  - **MD018:** a line of tags at the top, `#garden #ideas`, reads as a heading without its space.
  - **MD025:** a `title:` in the frontmatter counts as the note's title, so its `# Heading` is a second one.
  - **MD013:** lines longer than 80 characters; in most notes a paragraph is one line.
  - **MD033** (HTML in the text), **MD041** (the first line a heading), **MD024** (a heading repeated, as in a log).
  - **MD055, MD056:** a 3DMD depth tag after a row's closing pipe (`| dates | 2 |{d2}`) is read as one more cell, and so is the alias of a `[[Note|alias]]` in a table when its pipe is not escaped.

## 17.2 Proposal

A **Lint** plugin (`lint`), on the plugin API, that runs a command-line linter on notes and shows what it finds: on the note itself, as diagnostics, or in a terminal for a folder or the whole vault. It runs the program through Send to, so Send to's allow-list, time limit and approvals hold.

- **The linter** is set in the plugin's options (`[plugins.lint]` in `.ox/config.toml`):
  - **Preset:** markdownlint-cli2 (to start with), rumdl, or *Other*.
  - **Command** and **arguments,** filled in by the preset and editable. The note's path goes last.
  - **Fix arguments** (`--fix`); the **output format** (markdownlint-cli2's lines, rumdl's, or a pattern with named groups `path`, `line`, `column`, `rule` and `message` for another program); and a **time limit** (30 s).
- **Linting the note** (`lint:note`):
  - It saves the note (when autosave is on), runs the linter on it from the vault's root (so the vault's config files are found), and turns each problem into a diagnostic on its line, drawn as the core's checks are: the message, and the rule (`MD022 blanks-around-headings`) linking to its documentation.
  - The status bar counts them. The diagnostics follow the text as it is edited, and the next run replaces them.
  - A notice says there are no problems, or how many; **Output** shows what the program printed.
  - `lint:next` and `lint:previous` go to the next or previous problem in the note; `lint:clear` takes them away.
  - **Lint on save** (an option, off to start with) runs it again after each save of a Markdown note, one run at a time.
- **Fixing** (`lint:fix`): saves the note and runs the linter's fix arguments on it. The note reloads from disk, as after any change from outside Ox, and one undo takes the fix back. Then it lints again, to show what is left.
- **In a terminal** (`lint:terminal`): runs the linter on the note's folder or the whole vault (Ox asks which) in a terminal tab beside the note, as Quarto's preview does, for a report on many notes. Each `path:line:column` the linter prints there becomes a link that opens the note at that line: a link provider in the Terminal plugin, which helps any program's output.
- **A starting config** (`lint:write-config`): writes `.markdownlint.jsonc` at the vault's root if there is none, with the rules that clash with notes (17.1) turned off and a comment on each saying why. It is never written over. rumdl reads the same file.
- **Running the program:** the core gains programs that a plugin adds, generalizing the Quarto case. While the Lint plugin is on, its command is allowed as `lint`, with its arguments and no frontmatter key. Its approval is kept for the command and its arguments, not for each note: this device asks once, showing the command line, and again only when the command or its arguments change (they live in `.ox/config.toml`, which a synced vault shares). `lint:terminal` asks the same way.
- **Not on Android:** no programs run there, so the commands are not offered.

## 17.3 Steps

1. **Try the linters on notes:** markdownlint-cli2 and rumdl on copies of notes with Obsidian's and Ox's syntax (tags, wikilinks, embeds, callouts, depth tags, fenced divs, tasks, maths). Settle the starting config and the output parsers on what they actually print, and time a run on one note and on a few thousand. 0.25 day.
2. **The core:** programs a plugin adds to Send to, the Lint plugin's among them, approved for the command rather than for each note. Unit tests. 0.5 day.
3. **The plugin:** `lint:note` and its diagnostics, the status count, next and previous, `lint:fix`, lint on save, the starting config. The parsers in a DOM-free `plugins/lint/model.ts`, with unit tests on recorded output. 1 day.
4. **The terminal:** `lint:terminal`, and links from `path:line:column` in the Terminal plugin. 0.5 day.
5. **Checks and documents:** end-to-end checks with a stand-in linter (a script that prints recorded output, as `ox test-kernel` stands in for Jupyter); a check in WebKitGTK; a guide page (`lint.md`), `commands.md`, help texts, the parity table and the README. 0.5 day.

About 2.75 days. Steps 1–3 alone give the quick check on the note, in about 1.75 days.

## 17.4 Decisions

Agreed by the user on 2026-12-11: every recommendation below.

| Question | Decision |
| --- | --- |
| Which linter to start with | markdownlint-cli2: the rules and config files most editors and CI already use, each rule documented. rumdl as a preset, for speed (one program, no Node). |
| Where the problems show | On the note as diagnostics (the quick check), and in a terminal for a folder or the vault, as asked. Not the terminal alone: there, a note's problems are a list to read rather than marks where they are. |
| When it runs | By command (a key bound in `.ox/keymap.toml`), with lint on save as an option, off to start with. |
| Asking first | Once per device for the linter's command and arguments, and again when they change; not for each note. The linter's own config can run code (a `.cjs` config, custom rules), and Ox does not look inside it, as Send to does not look inside a Lua filter. |
| A starting config | Written only on request (`lint:write-config`), never over one that exists. |
| Fixing | In the note's file, after saving it, through the reload Ox does for changes from outside (one undo). |
| Agents | Not now. An MCP tool giving a note's problems could follow, with `send_to`'s approvals. |
| Android | No for now: the phone runs no programs. markdownlint is also a JavaScript library that could run inside Ox on every platform, as you type, with the same config files; that would be a proposal of its own. |

## 17.5 Risks

- **Rules made for READMEs, not notes:** without the starting config, a first run reports many problems that are only Obsidian's syntax. Step 1 settles which rules to turn off, and the notice points to `lint:write-config` when there is no config.
- **The desktop app's `PATH`** may not hold the linter (npm's global folder, `~/.local/bin`): the command takes a full path, and the error says so, as Send to's does.
- **Config that runs code:** a `.markdownlint-cli2.cjs` and custom rules are JavaScript the linter runs, and a shared or synced vault brings them with it. The approval covers the command line only.
- **Line numbers** are the saved file's: problems found while the note is being edited are mapped through the edits made since that save, and a run whose file no longer matches the note (changed elsewhere meanwhile) is dropped.
- **Speed:** markdownlint-cli2 starts Node for each run, a fraction of a second: fine by command, a cost on every save. rumdl starts in milliseconds.

## 17.6 As built

- **Two programs, not one.** The linter is `lint`, and `lint-fix` with its fix arguments, so the fix's command line is shown and approved on its own, the first time, before it changes a file. `lint-fix` is not offered in Send to's list (`hidden`).
- **Table keys any program can use.** Running at the vault's root with the note's vault path (`at_root`), approval once for every note (`ask_once`, for the command and its arguments; a note's own options are still approved for that note) and being run by name only (`hidden`) are keys of `[plugins.sendto.programs.<name>]`, not special cases of the linter. markdownlint-cli2 takes its paths as globs, so its preset gives the note as `:path` and a folder as `folder/**/*.md` (`globs`, set by the preset only).
- **The terminal shares the approval.** `sendto.plan_folder` builds the command line for a folder or the vault, approved with the same key as a note's run; `lint:terminal` asks there when it is new.
- **The starting config is written by the core** (`linter.rs`), as the vault's file API refuses hidden files. Besides the rules 17.1 lists, it turns off MD034 (Obsidian links bare URLs), and changes MD024 to siblings only and MD025 to not count a frontmatter `title`, rather than turning them off.
- **Step 1 waited** until the linters were installed: the parsers were first written from markdownlint-cli2's documentation and formatter source and rumdl's documentation, and the end-to-end checks use a stand-in that prints markdownlint-cli2's lines.
- **Step 1, done on 2026-12-17** with markdownlint-cli2 0.24.2 (markdownlint 0.42.2) and rumdl 0.4.2, on invented notes holding Obsidian's, Ox's and Quarto's syntax (tags, wikilinks and embeds, callouts, tasks in both formats, maths, `%%comments%%`, comments with replies, depth tags in text and after table rows, fenced divs, a Quarto code cell, shortcodes, HTML, bare URLs, a daily note). What they reported, and what was settled:
  - **The rules the starting config turned off are right:** run with no config, each of them fires in both linters, and with the config neither reports them. rumdl reads `.markdownlint.jsonc`, and markdownlint-cli2 skips the rules only rumdl has.
  - **Five more turned off.** `MD028` (two callouts one after the other), `MD032` (a list straight after a line of text, and a comment's replies, which Ox writes with no blank line before them), `MD060` (the depth tag after a table row again; its fix moved the tag into a cell), rumdl's `MD057` (a Markdown link to a note by its name alone, which Obsidian finds in any folder) and rumdl's `MD071` (text straight after the frontmatter; its fix adds a line to nearly every note).
  - **rumdl runs with `--flavor quarto`.** Its standard flavour (and its Obsidian flavour) reports a Quarto code cell, ` ```{python} `, as a block with no language (`MD040`), and its fix makes it ` ```text {python} `, which no longer runs. Quarto's flavour reads the cell and changed nothing else on these notes. Changing the preset's arguments means rumdl is asked about once more.
  - **The parsers read what they print:** markdownlint-cli2 0.24 prints the severity (`error`) before the rule, and rumdl marks a fixable problem `[*]` and a fixed one `[fixed]`, as the parsers already allowed; their real lines are now unit tests.
  - **Through Ox,** with the new starting config written by `linter.write_config`: each linter's run reports only what it should (a heading repeated under one heading; rumdl's `MD059` on a link whose text is "link"), and each one's fix leaves the note byte for byte as it was.
  - **Time:** one note takes 0.2 s with markdownlint-cli2 (mostly Node starting) and 0.01 s with rumdl; 4,000 notes take 2.3 s and 0.08 s (0.12 s with its cache).
  - **A config written before** keeps its old rules, as Ox never writes over one; the guide says to add the new ones by hand or write it again.
- **Agents** can run `lint` through `send_to` by name, under the same approval; there is no tool of its own.
