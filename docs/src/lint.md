# Linting notes

The **Lint** plugin runs a command-line Markdown linter on the open note and marks the problems it finds on the note itself: a heading without a blank line around it, a list marker that changes halfway down, a table row with a cell missing. It can also fix what the linter knows how to fix, and run the linter on a whole folder in a terminal.

Ox does not bring a linter of its own. Install one, and the plugin runs it:

| Linter | Install | Notes |
| --- | --- | --- |
| [markdownlint-cli2](https://github.com/DavidAnson/markdownlint-cli2) (to start with) | `npm install -g markdownlint-cli2` | The command line for markdownlint, whose rules (`MD001`, `MD022`…) VS Code's markdownlint extension and many projects use |
| [rumdl](https://github.com/rvben/rumdl) | `cargo install rumdl`, `pip install rumdl` or `uv tool install rumdl` | One fast program, with markdownlint's rules under the same names |
| Another | | Any program that prints `path:line` with a message for each problem (see [Another linter](#another-linter)) |

Choose it in Settings → Plugin options → Lint. The plugin is on by default; the linter runs only when you ask, or on each save if you turn that on.

## Linting the open note

**Lint the note** (`lint:note`) saves the note and runs the linter on it. Each problem is underlined on its line; hover over it for the message and the rule, such as `MD022/blanks-around-headings`, with **Rule** to open the rule's page. The status bar counts them (click the count to go to the next one), and a notice says how many there are. **Output** shows everything the linter printed.

| Command | Does |
| --- | --- |
| `lint:note` | Lint the note and mark its problems |
| `lint:next`, `lint:previous` | Go to the next or previous problem, and say what it is; after the last, back to the first |
| `lint:fix` | Fix what the linter can, then lint the note again |
| `lint:clear` | Take the marks off the note |
| `lint:terminal` | Lint the note's folder or the whole vault in a terminal |
| `lint:write-config` | Write a starting config, with the rules that clash with notes turned off |

None of them has a default hotkey: give `lint:note` one in `.ox/keymap.toml` (see [Hotkeys and vimrc](keys.md)), or run it from the palette. **Send note to a program…** (`sendto:run`) offers it too, as **Lint the note**, beside the note's other programs (see [Sending a note to a program](send-to.md#choosing-the-program)).

The marks stay with their lines as you edit: a line added above moves them down, and a mark whose text you delete goes with it. The next run replaces them all.

**Lint on save**, in the plugin's options, lints a note again each time it is saved, while it is open, without a notice unless the linter fails. markdownlint-cli2 starts Node for each run, a fraction of a second; rumdl starts at once.

The linter reads the note from disk, so it is saved first. With autosave off, save it yourself before you lint it.

## Fixing

**Lint: fix the note** (`lint:fix`) saves the note and runs the linter with its fix arguments (`--fix`), which change the note's file. The note shows the fixed text at once, and one undo takes all the fixes back. Then the note is linted again, and the notice says what is left: some rules cannot be fixed by a program.

## A starting config

The linters' rules were made for READMEs and documentation, and several fire on ordinary notes:

- `MD018`: a line of tags at the top of a note, `#garden #ideas`, reads as a heading without its space.
- `MD025`: a `title:` in the frontmatter counts as the note's title, so its `# Heading` is a second one.
- `MD013`: lines longer than 80 characters; in most notes a paragraph is one line.
- `MD033`, `MD034`, `MD041`: HTML in the text, bare URLs, a note that does not start with a heading.
- `MD024`: the same heading in different sections, as in a log or a daily note.
- `MD028`: two callouts one after the other, which are two quotes with a blank line between them.
- `MD032`: a list straight after a line of text (`To buy:`), and the replies under a [comment](comments.md), which have no blank line before them.
- `MD055`, `MD056`, `MD060`: in tables, a [depth tag](depth.md) after a row's last pipe, and the alias in a `[[Note|alias]]`, read as one more cell. `MD060`'s fix would move the depth tag into a cell.
- rumdl's `MD057`: a Markdown link to a note by its name alone (`[Alpha](Alpha.md)`), which Obsidian finds in any folder; Ox marks links that lead nowhere itself.
- rumdl's `MD071`: text straight after the frontmatter, as Obsidian and templates write it.

These were found by running markdownlint-cli2 0.24 and rumdl 0.4 on notes written with Obsidian's, Ox's and Quarto's syntax.

**Lint: write a starting config** (`lint:write-config`) writes `.markdownlint.jsonc` at the vault's root with these rules turned off (or, for `MD024` and `MD025`, changed to fit notes), with a comment on each saying why. markdownlint-cli2 and rumdl both read it, for every folder below it. It is never written over: if the vault has a linter config already, Ox says so and leaves it. Until there is one, the notice after a run with problems offers to write it. A config an earlier version of Ox wrote keeps the rules it had: add the ones above by hand, or delete the file and write it again.

Change the file as you like; it is the linter's own config, documented with [markdownlint's rules](https://github.com/DavidAnson/markdownlint#rules--aliases). A `.markdownlint.jsonc` in a folder applies to that folder's notes.

## A folder or the vault in a terminal

**Lint a folder or the vault in a terminal** (`lint:terminal`) asks whether to lint the note's folder or the whole vault, and runs the linter there in a terminal beside the note: a report on many notes, as you would get running the linter yourself. Each `path:line` in the report is a link: click it to open the note at that line (see [Terminal](terminal.md#links-to-notes)). It needs the Terminal plugin.

## Asking first

The linter runs through [Send to](send-to.md), so the same rules hold. The first time this device runs it, Ox shows the command line and the folder it runs in (the vault's), and runs it only when you choose **Run**. Ox asks once for every note, not for each one, and again only when the linter's command or arguments change. Fixing is asked about separately, the first time, since it changes files.

The linter's own config can run code: a `.markdownlint-cli2.cjs` file and custom rules are JavaScript that markdownlint-cli2 runs, and a shared or synced vault brings them with it. Ox's approval covers the command line, not what the linter reads.

## Options

Settings → Plugin options → Lint, or `[plugins.lint]` in `.ox/config.toml` (see [Configuration reference](config.md)):

| Option | Default |
| --- | --- |
| Linter | markdownlint-cli2 (or rumdl, or Other) |
| Command | The linter's name. A full path if the app does not find it: the app may have a different `PATH` from your terminal's |
| Arguments | Before the note's path: none for markdownlint-cli2, `check --color never --flavor quarto` for rumdl (Quarto's flavour, so that a code cell such as ` ```{python} ` is read as one) |
| Fix arguments | `--fix` (rumdl: `check --fix --color never --flavor quarto`) |
| Output format | The linter's own (see below) |
| Time limit | 30 s |
| Lint on save | Off |

The linter runs at the vault's root, with the note's path from there (`Notes/Talk.md`), so it finds the vault's config files. markdownlint-cli2 reads its paths as patterns, so Ox gives a note's path as `:Notes/Talk.md`, which it takes literally, and a folder as `Notes/**/*.md`.

### Another linter

With **Other**, set the command and its arguments; the note's path goes last. Ox reads lines such as `Notes/Talk.md:12:5: [RULE] message` or `Notes/Talk.md:12 message`. For a linter that prints something else, give **Output format**, a regular expression matching one problem's line, with groups named `path`, `line` and `message`, and maybe `column` and `rule`:

```text
^(?<path>[^:]+):(?<line>\d+):(?<column>\d+) (?<rule>\S+) (?<message>.*)$
```

A linter's exit status says how it went: 0 with no problems, 1 with some. Anything else is the linter's own failure, shown with its last line and **Output**.

## Where it works

The desktop app, and Ox in a browser or app window (`ox serve`), where the linter runs on the computer serving Ox. Not on Android, which runs no other programs. See [Where Ox runs](platforms.md).
