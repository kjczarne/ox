# Command line

`VAULT` defaults to the current folder everywhere.

## Opening a vault

```text
ox [VAULT] [--no-extensions]
ox serve [VAULT] [--port 7700] [--open] [--token TOKEN] [--ui-dir DIR] [--no-extensions]
```

`ox VAULT` serves Ox on 127.0.0.1 and opens it in an app window. `ox serve` only serves it; `--open` opens the window too. The printed address contains the access token; set your own with `--token` or `OX_TOKEN`. `--ui-dir` serves the editor from a folder instead of the built-in copy, for developing Ox itself. `--no-extensions` starts Ox without the vault's [own plugins](plugins.md).

## Notes and the index

```text
ox index [VAULT] [--rebuild] [--json] [--unresolved]
ox search QUERY [-v VAULT] [--limit 20]
ox find QUERY [-v VAULT] [--limit 20]
ox validate [NOTE] [-v VAULT] [--json] [--range OLD..NEW]
ox capture [TEXT…] [-v VAULT] [--file FILE] [--source NAME]
```

- `ox index` indexes the vault and prints counts and timings. `--rebuild` deletes and rebuilds the full-text index (`.ox/index.sqlite`), and with it the tables of any logbooks in the vault; `--unresolved` lists links that point to no file; `--json` prints the statistics as JSON.
- `ox search` searches note text, with the [search filters](search.md).
- `ox find` searches note names, aliases and headings, like the quick switcher.
- `ox validate` prints [problems](schemas.md#problems) as `path:line:column: severity: message`, for one note or every note, and exits with status 1 if there are any. In a [logbook](#logbooks), a record's problems carry their rule's code (`error LB302: …`), and the logbook's config and kind files are checked too. `--json` prints them as JSON. `--range OLD..NEW` runs the Logbook's gate over the vault's Git commits instead, as a CI job does: each commit against its parents for what changed in sealed entries and frozen identities, then every rule in `NEW`. `--range NEW` checks every commit up to `NEW`.
- `ox capture` puts text (or stdin, when no text is given and stdin is not a terminal) and a picture or other file into the vault's inbox, a note of its own, for the next [review](inbox.md). It writes the files directly, without opening the vault, and prints the new note's path. `--source` is kept as the capture's `source:` (default `cli`).

## Exporting

```text
ox export NOTE [-f gfm|commonmark|html|pdf] [-o FILE] [--depth N] [-v VAULT]
              [--frontmatter] [--no-embeds] [--no-queries] [--no-title] [--no-citations] [--comments]
```

Exports a note (a path or a name, as in a link) the way [Export](export.md) does in the app: GitHub-Flavored Markdown by default, to your Downloads folder unless `-o` names a file; `-o -` prints Markdown or HTML to standard output. From the command line, maths in HTML stays as TeX and `tasks`, `query` and `timeline` blocks are lists and tables (the app typesets and draws them), and PDF needs Chrome or Chromium. A Markdown export that cites references writes them beside it as CSL JSON; `--no-citations` leaves citations as written (see [Citations](citations.md#exporting)). Comments are left out unless `--comments` keeps them (see [Comments](comments.md#exports)).

```sh
ox export "Grant Proposal" -f pdf -o ~/Desktop/grant.pdf -v ~/notes
ox export Daily/2026-11-27 -f commonmark -o - | wc -w
```

## Sending a note to a program

```text
ox send-to PROGRAM NOTE [-v VAULT] [-n|--dry-run] [-- EXTRA…]
```

Runs a program on a note with the options kept under the program's name in the note's frontmatter (see [Sending a note to a program](send-to.md)): in the note's folder, with the options, then `EXTRA`, then the note's file name. Only the programs the Send to plugin allows run (Pandoc unless set otherwise). The command line is printed before it runs; `--dry-run` prints it without running anything. The program prints to the terminal, and `ox` exits with its status.

```sh
ox send-to pandoc "Quarterly review" -v ~/notes
ox send-to pandoc Talks/Talk.md --dry-run
ox send-to pandoc Talk -- --slide-level=3
```

## Plugins

```text
ox plugin new FOLDER
ox plugin check FOLDER [--json]
ox plugin dev FOLDER [--vault VAULT] [--port 7710] [--open]
ox plugin skill FOLDER [--force]
```

For [plugins of your own](plugins.md):

- `ox plugin new` makes a folder with a plugin that works. The folder's name is the plugin's ID.
- `ox plugin check` prints problems as `file:line: message` and exits with status 1 if the plugin cannot run. It does not run the plugin. It checks `main.js` for syntax errors with Node, and says so when Node is not installed.
- `ox plugin dev` serves Ox with the plugin running, and reloads it at each change. Without `--vault`, it uses a scratch vault that is removed at the end.
- `ox plugin skill` writes the skill that teaches coding agents to write plugins, as `FOLDER/ox-plugin/`. It does not write over files that differ unless you add `--force`.

## Logbooks

```text
ox logbook init [FOLDER] [--pack biologics|ml]…
ox logbook list
ox logbook describe [KIND]
ox logbook new KIND [FIELDS] [--produced-by ENTRY] [--from ENTRY]
ox logbook derive PARENT [--relation R] [--kind KIND] [FIELDS] [--produced-by ENTRY]
ox logbook attach ENTRY FILE [--table] [--name NAME]
ox logbook import FILE --kind KIND [--sheet S] [--header N] [--subject COL] [--role R | --role-column COL]
                  [--measure M=COL]… [--column KEY=COL]… [--ignore COL]… [--dry-run] [--skip-errors] [FIELDS]
ox logbook seal ENTRY
ox logbook timestamp [ENTRY…]
ox logbook supersede ENTRY --reason TEXT [FIELDS]
ox logbook log ENTITY [--depth 0|N|all] [--kind KIND]… [--drafts]
ox logbook lineage ENTITY [--depth 0|N|all]
ox logbook matrix [--kind KIND]… [--entry-kind KIND]… [--measure M]… [--tag TAG]
ox logbook fmt [--check]
ox logbook verify
ox logbook lfs
ox logbook hook install [DIR]
ox logbook hook pre-commit | pre-push | pre-receive
```

Every `ox logbook` command also takes `-v VAULT`, `--in FOLDER` (the logbook holding that folder, where the vault has more than one) and `--json`. FIELDS are:

```text
--label TEXT  --date RFC3339  --body MARKDOWN  --user NAME  --set KEY=VALUE…
```

`--set` takes a key of the frontmatter, dotted for one inside another, and a value in YAML: `--set identity.batch=B2`, `--set 'subjects=[{ref: LOT-01JDA9R2K7M4Q8V1T5N3W6X0PC, role: sample}]'`. `--user` names who recorded it; by default it is the Logbook plugin's `user` ([a setting of this device](config.md#plugins)), else your name in Git (`user.name`, through `.mailmap`). Agents record as themselves, for you, through [the Logbook's MCP tools](mcp.md#logbooks).

- `init` makes the vault, or one of its folders, a logbook: `.logbook/config.toml`, the kinds of the starter packs, and a `.gitignore` for the blob store. It also writes `.ox/.gitignore`, unless there is one, with the block [`ox gitignore`](#setting-up-a-vault) keeps, so Git leaves out Ox's index and this machine's other files, as Ox's Git panel does.
- `new` makes a record of a kind (`vhh`, or `vhh@1` for one version), at the path the logbook's config gives, and prints its ID. An entry is made as a draft, dated now unless `--date` says otherwise; `--from` starts it from an entry of the same kind, taking that entry's `params` and `protocol`. An entity whose identity is another's is refused, and the message names the other; so is one whose identity is not what its kind asks for, since it never changes afterwards.
- `derive` makes an entity from another: the parent's identity, with `--set` over it, and `derived_from` with the relation. `--kind` makes another kind, such as a lot of a VHH. `--produced-by` names the draft entry that made it, and adds it to that entry's `produces`.
- `attach` puts a file in the blob store and lists it in a draft entry's `attachments`; with `--table`, it is the entry's result table, a CSV under its kind's row schema.
- `import` makes a draft entry from an instrument's export, a CSV or TSV file or a spreadsheet (XLSX, XLS, ODS), as the [Plate import view](logbook.md#importing-a-plate-export) does: its subjects, its result table, and the file attached. The kind must have a result table (`binding_bli`). The header row is found, and the columns are matched to the subject, the kind's measures and its result table's other columns by their names; `--subject`, `--measure KD='KD (nM)'`, `--column well=Well` and `--ignore` say otherwise, `--role` gives every subject's role and `--role-column` a column of them. `--dry-run` prints each column and what it is taken as, the subjects, and every problem by row and column, makes nothing, and exits with status 1 if a problem would stop the import. Nothing is made while a row has a problem; `--skip-errors` leaves out those rows and imports the rest, and says which rows of the file it left out. FIELDS (`--label`, `--set`, `--date` and the rest) go into the entry as with `new`.
- `seal` seals a draft entry. It is refused while the entry has errors, and a sealed entry never changes again: `supersede` makes a draft that corrects it, with its subjects, results and text to edit, and `--reason` saying why. When the logbook names a timestamp authority, `seal` also asks it for the entry's token, and says when it was timestamped, or why it waits.
- `timestamp` asks the logbook's [timestamp authorities](logbook.md#when-and-by-whom-timestamps-and-signatures) for the tokens of the sealed entries still waiting for one (all of them, or those named), and prints each token's time.
- `log` is an entity's log: the entries about it and about what was made from it, newest first, each with its results, the superseded ones flagged. `--depth` is how many generations of what was made from it count; the logbook's `[log] depth` by default.
- `lineage` lists what an entity was made from and what was made from it, with the links between them.
- `matrix` prints entities by measures as CSV: each cell the latest value from a sealed entry that nothing supersedes.
- `describe` explains the logbook's kinds in prose, for people and agents.
- `fmt` rewrites drafts and entities into canonical form, as Ox writes them; never a sealed entry. `--check` lists what it would rewrite, and exits with status 1 if there is any.
- `verify` checks every rule, and every blob the records name: in the store, hashing to its name, and every result table valid. It checks each timestamp token against its entry, and its signature against the logbook's certificates (with `openssl`). In a Git repository it checks the history too: every commit that touched the logbook, against the rules and for its signature.
- `lfs` keeps the logbook's blob store in its repository through [Git LFS](logbook.md#files-in-git-git-lfs): it writes `.logbook/.gitattributes`, and stops `.logbook/.gitignore` ignoring the store.

`ox logbook` talks to the running Ox for the vault, if there is one, so what it writes goes through the editor's save path and appears at once; otherwise it opens the vault itself. The answers are the same either way. A refused command exits with status 1, and a usage error with status 2.

### `ox-gate`

```text
ox-gate validate [DIR] [--range OLD..NEW] [--json]
ox-gate fmt [--check] [PATH…]
ox-gate verify [DIR] [--json]
ox-gate hook install [DIR]
ox-gate hook pre-commit | pre-push | pre-receive
```

The Logbook's checks alone, in a small program with none of Ox's other parts, for Git hooks and CI. It prints what `ox validate`, `ox logbook fmt` and `ox logbook verify` print (verify, outside a Git repository, says that it checked no history), and exits with status 0 without errors, 1 with errors, and 2 for a usage error. Build it with `cargo build --release -p ox-logbook`, or install it with `cargo install --locked --git https://github.com/kjczarne/ox ox-logbook --bin ox-gate`.

`hook install` puts a `pre-commit` and a `pre-push` hook in the repository (where `core.hooksPath` says, if it is set); a hook already there that is not the gate's is kept, and nothing is written. `hook pre-commit`, `pre-push` and `pre-receive` are what the hooks run, as Git calls them: the gate over what is staged, over the commits a push sends that the remote lacks, and on a server over the commits it receives. `ox logbook hook` is the same, for where `ox` is installed and `ox-gate` is not. See [Sharing a logbook through Git](logbook.md#sharing-a-logbook-through-git).

## Setting up a vault

```text
ox init [VAULT] [--force]
```

Writes `.ox/config.toml` with your current settings (taken from Obsidian where it has them) and `.ox/keymap.toml` with your Obsidian hotkeys, so you can edit them. `--force` overwrites existing files.

```text
ox gitignore [VAULT] [--check]
```

Keeps this machine's own files out of Git: Ox's index, your layout, the Agent panel's conversations and the rest of the [files that are never committed](files.md#in-git). It writes `.ox/.gitignore`, or brings Ox's block in it up to date. The block is the lines between `# >>> ox gitignore` and `# <<< ox gitignore`; lines of your own outside it are kept. Settings meant for every device (`.ox/config.toml`, `keymap.toml`, `vimrc`, `tags.yaml`, `schemas/`, `templates/`, `review.toml`) stay in Git.

Run it once when you put a vault in Git, or join one that is, and again after updating Ox: a new version may add files of its own to the block. It prints what it did: `wrote`, `updated` with the patterns added or removed, or `ok` when the block is up to date.

Ignoring a file does not untrack it. If Git already tracks one of these files, committed before it was ignored, `ox gitignore` lists it, and gives the `git rm --cached` that stops Git tracking it and keeps your copy. Commit that, and other clones lose their own copies when they pull it: Ox makes the index and the layout again, but conversations in `.ox/chats/` and GitHub edits not pushed yet in `.ox/github/` are gone, so have them synced or pushed first.

`--check` changes nothing, and exits with status 1 if the file is missing, its block lacks a pattern or has one Ox no longer uses, or Git tracks one of these files: a check for CI, or for a script that sets up a new clone. A block whose patterns are right but whose comments are older passes.

## Agents

```text
ox mcp [-v VAULT]
ox mcp install [-v VAULT] [--scope local|user|project] [--name ox] [--dry-run]
ox mcp status [-v VAULT]
```

- `ox mcp` is the MCP server on standard input and output; Claude Code runs it. It talks to the running Ox for the vault if there is one.
- `ox mcp install` registers `ox mcp` with Claude Code. `local` (the default) applies when Claude Code runs in the vault folder, `user` everywhere, and `project` writes a `.mcp.json` into the vault.
- `ox mcp status` says whether an Ox is running for the vault and whether Claude Code is installed.

See [Claude Code and MCP](mcp.md).

## Scripting

```text
ox rpc METHOD [JSON] [-v VAULT]
```

Calls one of Ox's internal methods and prints the JSON result, for scripts and debugging. Examples:

```sh
ox rpc tasks.query '{"query": "not done\ndue before tomorrow"}' -v ~/notes
ox rpc note.read '{"path": "Projects/Alpha.md"}'
ox rpc timeline.query '{"source": "not done", "from": "2026-11-01", "to": "2026-12-31"}'
ox rpc template.render '{"template": "Templates/Daily.md", "path": "Daily/2026-11-28.md", "interactive": false}'
```

These methods are not a stable interface; they can change between versions of Ox.
