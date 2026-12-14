# Command line

`VAULT` defaults to the current folder everywhere.

## Opening a vault

```text
ox [VAULT]
ox serve [VAULT] [--port 7700] [--open] [--token TOKEN] [--ui-dir DIR]
```

`ox VAULT` serves Ox on 127.0.0.1 and opens it in an app window. `ox serve` only serves it; `--open` opens the window too. The printed address contains the access token; set your own with `--token` or `OX_TOKEN`. `--ui-dir` serves the editor from a folder instead of the built-in copy, for developing Ox itself.

## Notes and the index

```text
ox index [VAULT] [--rebuild] [--json] [--unresolved]
ox search QUERY [-v VAULT] [--limit 20]
ox find QUERY [-v VAULT] [--limit 20]
ox validate [NOTE] [-v VAULT]
ox capture [TEXT…] [-v VAULT] [--file FILE] [--source NAME]
```

- `ox index` indexes the vault and prints counts and timings. `--rebuild` deletes and rebuilds the full-text index (`.ox/index.sqlite`), and with it the tables of any logbooks in the vault; `--unresolved` lists links that point to no file; `--json` prints the statistics as JSON.
- `ox search` searches note text, with the [search filters](search.md).
- `ox find` searches note names, aliases and headings, like the quick switcher.
- `ox validate` prints [problems](schemas.md#problems) as `path:line:column: severity: message`, for one note or every note, and exits with status 1 if there are any.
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

## Setting up a vault

```text
ox init [VAULT] [--force]
```

Writes `.ox/config.toml` with your current settings (taken from Obsidian where it has them) and `.ox/keymap.toml` with your Obsidian hotkeys, so you can edit them. `--force` overwrites existing files.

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
