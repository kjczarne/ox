# Claude Code and MCP

Ox has an [MCP](https://modelcontextprotocol.io/) server, so Claude Code (or any MCP client) can work with your notes and with what you have open in Ox: "summarise the note I'm in", "add these tasks to today's daily note", "which of my projects have no owner?".

The same tools also power the [agent chat](agent-chat.md): Ox's own agent, on a local model in Ollama, and the harnesses the chat starts (Hermes, Claude Code, OpenCode), which get Ox's MCP server added to their tools for each conversation, with nothing to register.

## Setting it up

Register Ox with Claude Code once per vault, either from Settings → Agents → **Add**, or from a terminal:

```sh
ox mcp install --vault ~/notes
```

This runs `claude mcp add`. By default it uses Claude Code's `local` scope, which applies when Claude Code runs in the vault folder, as it does in Ox's [terminal](terminal.md). Other choices:

```sh
ox mcp install --scope user      # for Claude Code started anywhere
ox mcp install --dry-run         # print the command instead of running it
ox mcp install --name notes      # call the server something other than "ox"
```

Then start Claude Code in the vault, for example with `terminal:claude` in Ox, and ask `/mcp` to check that `ox` is connected.

## What Claude Code can do

| Tool | Does |
| --- | --- |
| `search` | Full-text search, with the [search filters](search.md) |
| `read_note` | Reads a note (or a range of lines), with its hash; `depth` reads a note with [depth tags](depth.md) at that level of detail |
| `list_notes` | Lists notes, by folder, tag or a fuzzy name |
| `outline` | A note's headings, with the [metadata](sections.md) of sections that have some |
| `backlinks` | Notes linking to a note, and optionally unlinked mentions |
| `query` | Runs a [query](queries.md) |
| `query_tasks` | Runs a [Tasks query](tasks.md#the-tasks-block), with Ox's statements for assignees, estimates and fields; GitHub's items with a `source` statement ([Team planning](team.md#assignees-and-estimates)) |
| `calendar` | The [calendar](calendar.md) for a range of days: events (those of subscribed calendars too), and tasks planned or due, each with its note and line. Read-only |
| `task_graph` | Which tasks wait for which: for one task (a `path:line` as `query_tasks` lists it), what it waits for and what waits for it, levels deep; otherwise every task a Tasks query finds that waits or is waited for, with the critical path and problems such as IDs no task has, and loops ([Dependencies](tasks.md#dependencies)). Read-only |
| `team_load` | Each person's planned hours against their capacity, week by week; with a person, their open tasks in the order the forecast works them, each with its forecast finish and whether it is at risk ([Team planning](team.md)). Read-only |
| `find_reference` | Searches the [reference library](citations.md) by author, title, year or key |
| `get_reference` | One reference by key: its details, formatted reference, abstract and literature note |
| `get_active_note` | The note you were last in, with your unsaved edits, the cursor line and the other open notes |
| `get_selection` | The text you have selected there |
| `open_note` | Opens a note in Ox for you, beside the note you were in |
| `flashcards_guide` | How [flashcards](flashcards.md) are written in Ox, and the decks you have, for an agent to read before it makes any |
| `write_note` | Creates a note, replaces one, or appends to one |
| `list_templates` | Your note [templates](daily.md#templates), each with its engine (plain or Jinja) |
| `new_note_from_template` | Makes a note from one of them, as Ox does when you pick one; a template's questions come back first (see below) |
| `capture` | Puts something into your inbox, a note of its own for you to sort out in your next [review](inbox.md), with the agent as its source |
| `comments` | A note's or notebook's comment threads: each one's label, the words it is on, its remarks and their authors |
| `add_comment` | Comments on a passage it quotes, under the agent's name, without changing the note's words; on code, the comment is kept beside it ([Comments](comments.md#notebooks-and-code)) |
| `reply_comment` | Replies in a thread |
| `resolve_comment` | Resolves a thread, only if you let agents (`agents_resolve` in `[plugins.comments]`) |
| `validate` | [Problems](schemas.md#problems) in a note or the vault |
| `send_to` | Runs a program on a note with the options in its frontmatter ([Sending a note to a program](send-to.md)); a command line new to this device is put to you in Ox first |

Notes can be named by path (`Projects/Alpha.md`) or as a wikilink names them (`Alpha`).

`write_note` is careful with your notes:

- **create** (the default) refuses to replace a note that exists;
- **overwrite** needs the hash `read_note` returned, and refuses if the note changed since, for example because you are editing it;
- **append** adds to the end.

It writes only `.md` and `.html` notes, never inside hidden folders such as `.ox` or `.obsidian`, and reports any problems the new note has. A note Claude writes appears in Ox at once; if you have it open with unsaved edits, the change is merged with yours (see [Changes from outside Ox](external-edits.md)).

`new_note_from_template` fills a template as Ox does: the date, the title (the file name, unless the agent gives `title`), and a Jinja template's lookups into the vault. A template that asks questions (a prompt, a choice from a list, the clipboard) makes nothing the first time; the agent gets the questions, each with its key, its default and its options, and calls again with `answers`, or with `defaults: true` to take the default of each one it leaves out. Like `write_note`'s create, it never replaces a note that exists. Logbook entries are made with `logbook_draft_entry` instead.

Ox records each note an agent writes, under the name the agent gives itself (`claude-code` for Claude Code). The Git plugin's next commit of the note names the agent in a `Co-authored-by:` line, and `agents:changes` lists them until then; see [Who wrote what](authorship.md#agents).

## Logbooks

In a vault with a [logbook](cli.md#logbooks), while the Logbook plugin is on, Claude Code has five tools more:

| Tool | Does |
| --- | --- |
| `logbook_describe` | The logbook's kinds in prose: what each entity and entry is, its roles, measures and relations |
| `logbook_log` | An entity's log, by its ID: the entries about it and what came from it, newest first |
| `logbook_matrix` | Entities by measures, as CSV: each cell the latest value from a sealed entry |
| `logbook_draft_entry` | Drafts an entry of a kind about the entities it names, with its results; it reports the entry's problems |
| `logbook_seal_entry` | Seals a draft entry, which never changes after; refused while the entry has errors |

An agent records as itself, for you. Its entries say so in their frontmatter:

```yaml
recorded_by:
  type: agent
  agent: claude-code
  model: claude-opus-5-5
  on_behalf_of: Ana Tester
```

`agent` is the name the agent gives itself, `model` the model it says it runs (`unknown` when it says none), and `on_behalf_of` you, as the logbook names you (the Logbook plugin's `user` on this device, else your name in Git). An agent cannot record in your name. A record that `write_note` creates in a logbook, or whose `recorded_by` it changes, must name the agent itself (`type: agent`, `agent: claude-code`); and the way `ox logbook` reaches a running Ox answers an agent's questions but takes none of its writes. Seal an agent's entry yourself when you have checked it, or ask the agent to once you agree.

## How it works

Claude Code starts `ox mcp`, which looks for an Ox that has the vault open. If one is running, `ox mcp` passes every request to it, so Claude sees your open editor and writes through the same code that saves your edits. If none is running, `ox mcp` answers from the files directly; the tools that need the editor (`get_active_note`, `get_selection`, `open_note`) then say that Ox is not open.

A running Ox serves MCP on `127.0.0.1`, on a random port, with a random token. It publishes both in a file only you can read, in `$XDG_RUNTIME_DIR/ox/` (never inside your vault), and removes the file when it closes. Requests from web pages are refused.

`ox mcp status` shows whether an Ox is running for a vault, and whether Claude Code is installed.

To use another MCP client, configure it to run `ox mcp --vault /path/to/vault` (the desktop app also accepts `ox-desktop mcp --vault …`).
