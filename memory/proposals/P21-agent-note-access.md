---
aliases:
  - Ox agent note access
  - Ox notes-only conversations
tags:
  - ox
  - proposals
  - agents
  - privacy
created: 2026-12-23
updated: 2026-12-23
status: implemented
---

# P21. Notes-Only Conversations: An Agent That Sees Only the Notes You Give It

[P21](P21-agent-note-access.md). Proposed on 2026-12-23, from the user's request: add file access control to the harnesses of [P18](P18-agent-harnesses.md), starting with a conversation that gets one note, or a chosen list of notes added to its context, instead of the whole private vault going to an outside agent.

Agreed on 2026-12-23, with every decision in [Decisions](#5-decisions): the recommendations, all of it built in one piece of work. It was built the same day on the branch `proposal-21-agent-note-access`, and is in the design doc as OX-198 to OX-201. Section 7 says what turned out differently from the plan.

## 1. Today

### In Ox

Every conversation in the Agent panel can reach the whole vault, in four ways:

1. **Ox's note tools.** Ox's own agent calls them in the core, and every harness gets them through `ox mcp --vault <root>`: search, listing notes, reading any note, outlines, backlinks, Dataview-like queries, tasks and the task graph, the team's load, templates, the reference library, the inbox, Send to, and the Logbook's tools.
2. **The harness's own tools.** A harness runs in the vault's folder. Claude Code reads and searches the files in its working folder without asking. A shell command, once allowed, can read anything the user can.
3. **ACP's file access.** Ox reads any file a harness asks for (`fs/read_text_file`), in the vault or out of it.
4. **The context sent with each question:** the open note's name, the selected lines, and the first 8,000 characters of the open note.

There is a fifth way in as well. The running Ox publishes its MCP address and token in `$XDG_RUNTIME_DIR/ox/` for `ox mcp` to find. Any program that reads that file can use every tool on the whole vault.

The only limit today is Ox's own agent's **Let the agent change notes**, which makes it read-only. Nothing limits what an agent can *read*.

### Elsewhere

- AI plugins for Obsidian commonly offer two modes: one that sends the open note or notes picked by hand to the model, and one that searches the whole vault.
- ACP editors (Zed and others) attach files mentioned in a prompt as context. The agent still runs in the project's folder with all of it in reach.
- Claude Code has rules that deny reading paths (`Read(...)` in its settings) and a sandbox (bubblewrap on Linux, Seatbelt on macOS). The sandbox confines the commands it runs, not its own Read and Grep tools. Both are the harness's own settings, which Ox neither sees nor can rely on.

## 2. Proposal

A conversation can be **notes-only**. It sees the notes the user chose and nothing else of the vault. Ox enforces this itself: through which tools it offers, what it sends, what it serves, and, for a harness, a sandbox around the harness's program.

### 2.1 Two kinds of access

- **The vault**, as today.
- **Chosen notes.** A list of notes. The agent gets their text with the question and Ox's tools on those notes alone.

The access is chosen when a conversation begins and does not change afterwards, because a harness for notes-only conversations is started differently (2.5). Notes can be added to the list or taken off it at any time. The access and the list are kept in the conversation's file, in its header (`access`, `notes`) and in `meta` lines when the list changes, so a reopened conversation keeps both.

### 2.2 Starting one

- **`agent:new-on-note`** (*Agent: new conversation on this note*): a notes-only conversation with the active note.
- **`agent:new-on-notes`** (*Agent: new conversation on chosen notes…*): a picker of notes, with the active note already chosen. Enter adds the highlighted note to the list and clears the query. The first row, *Start with these N notes*, starts the conversation. With more than one agent on this computer, Ox then asks which, as `agent:new-with` does.
- **A setting**, *New conversations see* (`access`: `vault` or `notes`), decides what **New** starts. With `notes`, **New** starts with the active note.

### 2.3 In the panel

- **The notes.** Below the box, where the open note's name is shown now, a notes-only conversation shows its notes as small chips: each opens its note on a click and has a × to take it off the list. A **+** chip adds a note through a picker. Commands do the same: `agent:add-note` adds the active note, and `agent:remove-note` picks one to take off.
- **The open note.** It goes with the question only when it is on the list. Otherwise the foot says *Gamma is not in this conversation* and offers to add it.
- **Saying what the agent sees.** A notes-only conversation is marked at the top of the panel and in the history. Its empty view says what the agent gets, for example: *Claude Code sees only the notes below. Their text goes with your question, and it reads and changes them with Ox's tools. It runs in a sandbox that hides the vault.*

### 2.4 What the agent gets

- **The notes' text.** Ox's own agent gets the notes in its system prompt, which is rebuilt for every request, so it always has the current text. A harness gets each note (its vault path and text) with the first question. After that, a note goes along again only when it was added or has changed since it was last sent. Ox keeps the hash of what it sent. Up to 100,000 characters of a note go to a harness, and 8,000 to Ox's own agent (as for the open note today). Past that the note is cut, and the agent is told to read the rest with `read_note`.
- **Ox's tools, on these notes alone:**

  | Tool | In a notes-only conversation |
  | --- | --- |
  | `read_note`, `outline`, `comments`, `validate` | On the listed notes |
  | `list_notes` | Lists the listed notes |
  | `search` | Searches the listed notes only |
  | `get_active_note`, `get_selection` | Only while the active note is listed; the other open notes are not named |
  | `open_note` | The listed notes |
  | `write_note`, `add_comment`, `reply_comment`, `resolve_comment` | The listed notes, asked for as now; new notes too, if Decision 3 allows them |
  | `backlinks`, `query`, `query_tasks`, `task_graph`, `team_load`, `find_reference`, `get_reference`, `list_templates`, `new_note_from_template`, `capture`, `send_to`, the Logbook's tools | Not offered: each reads across the vault or writes outside the list |

- **A note outside the list** is answered as if it did not exist: *`Beta` is not one of the notes in this conversation*. So the answer never tells the agent whether a note of that name exists.
- **What it is told.** The first question opens with a short note to the agent. It works on notes from the user's vault that Ox gave it. The rest of the vault is not available. It reads and changes these notes only with Ox's tools (`read_note`, `write_note` with `base_hash`). Ox's own agent is told the same in its system prompt, without the vault's name.

### 2.5 Harnesses: the vault out of reach

- **A folder of its own.** A notes-only conversation's harness works in a folder outside the vault, `$XDG_STATE_HOME/ox/agents/<conversation>/` (`~/.local/state/ox/agents/…` by default). The folder starts empty and is deleted with the conversation. It stays the same for the life of the conversation, so the harness can resume its session there after a restart. `PWD` is set to it.
- **A sandbox** (Linux, with bubblewrap). The harness's program runs with these replaced by empty, read-only folders:
  - the vault's folder, by the path Ox opened and by its real path;
  - Ox's runtime folder, which holds the MCP token;
  - Ox's settings folder (`~/.config/ox`);
  - any folders listed in this computer's settings, `[plugins.agent] hide = [...]` in `device.toml`, for copies of the vault elsewhere.

  The program also gets a process namespace of its own, so it cannot see the vault through Ox's own process in `/proc`. Everything else stays as it was: its sign-in, its settings and sessions, its caches (npx's included), the network and the rest of the files. Before using bubblewrap, Ox runs it once to check that it works. Some systems turn off the user namespaces it needs.
- **One sandboxed process per harness** serves all its notes-only conversations. Conversations on the whole vault keep their own process, unsandboxed, as today.
- **Ox's MCP server, scoped.** The harness gets `ox mcp` with no vault path, and with the address and a token of the conversation's own in its environment (not on its command line). The running Ox answers that token for the conversation's notes alone, looking the list up at each call, so a note added in the panel can be read at once. A scoped `ox mcp` that cannot reach Ox answers with an error. It never opens the vault itself. The tokens are kept only in memory and change when Ox restarts. Reopening a session hands the harness the new one: `session/resume` and `session/load` take the MCP servers again.
- **ACP's file access.** Ox refuses to read or write a file in the vault. The notes reach the agent through Ox's tools. Files in the agent's own folder are served as before.
- **Without a sandbox** (no bubblewrap, user namespaces turned off, macOS, Windows), see Decision 2.

### 2.6 Ox's own agent

The same scope applies: the filtered tool list, every call checked, and the notes in the system prompt. Ox runs these tools itself, so the limits hold on every platform, Android included, with no sandbox.

### 2.7 Not in this proposal

- **Folders and tags as a scope**, such as everything under `Projects/`. The list could take them later.
- **Copies of the notes in the harness's folder**, kept in step both ways, so that its own Edit tool works on them.
- **The file explorer's menu** (*Ask the agent about this note*). That menu has no plugin API yet.
- **A sandbox for conversations on the whole vault**, such as hiding `~/.ssh` from them.
- **macOS's Seatbelt** (`sandbox-exec`) as a second sandbox.

## 3. Steps

| # | Step | Effort |
| --- | --- | --- |
| 1 | This proposal, its line in PROPOSALS.md, the parity rows | 0.25 day |
| 2 | The scope in the core: the conversation's access and notes, in the file's header and `meta` lines; `agent.new` with them, and `agent.set_notes`; the scoped tool list and checked calls in `mcp.rs`; Ox's own agent on it; the notes' text in the prompt, sent again when changed | 1 day |
| 3 | Scoped MCP for harnesses: tokens of each conversation's own in the HTTP server; `ox mcp` taking its scope from its environment and failing closed; the harness's own folder; ACP's file access refused in the vault | 1 day |
| 4 | The sandbox: bubblewrap's command line, the hidden folders, the process namespace, the check that it works, the second process per harness, refusing (or warning) without it; the stand-in agent learns to list a folder, read a file, show its environment and call the MCP server it was given | 1 day |
| 5 | The panel: the two commands and their picker, the chips, adding and removing, the open note left out, the empty view's words, the marks at the top and in the history, the setting, help texts | 1 day |
| 6 | Unit and end-to-end tests (the stand-in in the sandbox), WebKitGTK, Claude Code and Hermes on a scratch vault, the guide, the commands list, the parity table, the README and the design doc | 1 day |

About 5.25 days. Steps 2 and 5 together give Ox's own agent notes-only conversations on every platform. Steps 3 and 4 add harnesses.

## 4. Platforms

| | App window or browser | Desktop app | Android |
| --- | --- | --- | --- |
| Notes-only conversations with Ox's own agent | Yes | Yes | Yes: Ox enforces the scope itself |
| Notes-only conversations with a harness, in a sandbox | Linux with bubblewrap, on the computer serving Ox | Linux with bubblewrap | No: harnesses do not run on the phone |

## 5. Decisions

Taken on 2026-12-23:

| # | Question | Decision |
| --- | --- | --- |
| 1 | What **New** starts | The vault, as today. Notes-only conversations come from the two commands, and from **New** once the *New conversations see* setting says `notes` (the user). |
| 2 | A notes-only harness where there is no sandbox | Refused: Ox says why and what to install. Ox's own agent needs no sandbox and works everywhere (the user). |
| 3 | What a notes-only agent may write | The listed notes, and new notes it creates, which then join the list; each write asked for, as now (the user). |
| 4 | The tools offered | The table in 2.4: the listed notes' own tools; nothing that reads across the vault or writes outside the list. |
| 5 | How much of a note goes along | Whole notes to a harness, up to 100,000 characters each, sent again only when changed; up to 8,000 to Ox's own agent; the rest through `read_note`. |
| 6 | The open note | Sent only when it is on the list; the foot offers to add it. |
| 7 | What the sandbox hides | The vault (both paths), Ox's runtime and settings folders, and the folders in `hide`; not the network or the rest of the home folder. |
| 8 | Processes | One sandboxed process per harness for all its notes-only conversations, beside the unsandboxed one for conversations on the vault. |
| — | How much to build now | All of it, steps 2 to 6, in one piece of work (the user). |
| 7a | After building: a harness can hand its work to a program of the session outside the sandbox (see [As built](#7-as-built)) | `/tmp` and the session's runtime folder become the sandbox's own, empty and writable, which takes the session's D-Bus, systemd and the ssh-agent out of reach; no network namespace. Hermes stays refused: its users are likely to have Ollama, and so Ox's own agent (the user, 2026-12-23). |

## 6. Risks

- **Harnesses expect files.** A notes-only harness cannot use its own Edit tool on a note, because the note is not in its folder. It has to use `write_note`. Claude Code and Hermes use MCP tools when told to, which the opening note does. This needs checking with both.
- **A sandbox may break a harness.** A harness that sandboxes its own commands (Claude Code's sandbox also uses bubblewrap) runs inside Ox's sandbox, which needs nested user namespaces. These usually work, but this needs checking.
- **Other ways to the vault stay open.** The sandbox hides folders, not every route to the data: a copy elsewhere (a backup, an export folder, the desktop's trash), a Git remote the harness can clone with the user's credentials, or a sync service's local API. The guide says so, and `hide` covers the copies the user knows about.
- **Conversations share a harness.** The one sandboxed process holds every notes-only conversation with that harness, and so their tokens. One conversation could read another's notes only if the harness itself misused a token. The user gave that harness both conversations, so this is accepted, and the guide says so.
- **The conversation's file holds the notes' names and the agent's answers.** It is in `.ox/chats/`, inside the vault, so the sandbox hides it from the harness. It syncs like the rest of the vault.
- **Bubblewrap missing or turned off.** Ox checks bubblewrap by running it once and treats a failure as no sandbox (Decision 2).

## 7. As built

Built on 2026-12-23 on the branch `proposal-21-agent-note-access`, as OX-198–201 in the design doc. Where it turned out differently from the plan above:

- **The sandbox has a `/dev` of its own** (`--dev /dev`, as Flatpak's has). A bind mount gives no device access, so `/dev/null` could not be opened inside, and a harness that sent a child's output there failed: the stand-in could not start `ox mcp`. The end-to-end check found it; the core's test of the sandbox now reads `/dev/null` too.
- **Claude Code's records of the vault are hidden as well**: `~/.claude/projects/<the vault's path, escaped>`, by its given and its real path. Its earlier sessions on the whole vault hold the notes' text. Its record of a notes-only conversation, under the conversation's folder, stays when the conversation is deleted, as the harness's own; the guide says so.
- **A harness's own memory and skills stay visible**, since it needs them. Hermes, for one, loaded a skill that names the vault's path. What a harness remembers from earlier conversations on the whole vault is beyond Ox's reach. The guide lists it with the other limits, and `hide` can take such folders.
- **Hermes is refused** (`AgentCfg::outside`, set for its preset). On a scratch vault, with the sandbox in place around `hermes acp`, Hermes read the note it was not given, with its own `read_file` and with `cat` in its terminal. `hermes acp` is a viewer of the Hermes gateway, which the user runs: the gateway runs the agent, its tools and its MCP servers itself, outside the sandbox (Hermes's `acp_adapter/entry.py`: "MCP discovery and execution belong to the gateway daemon; this process is a viewer"). The sandbox held for the viewer itself: inside it, the vault was an empty folder. This is Decision 2's case, a harness Ox cannot sandbox, so Ox refuses it and says why. It also shows a limit of Decision 7: a harness can hand its work to any program of the user's outside the sandbox through the network or the session's sockets. Inside the sandbox, for one, the session's D-Bus answered, systemd included, so `systemd-run --user` could start a program outside it. The user chose (Decision 7a) to give the sandbox its own `/tmp` and runtime folder, empty and writable: the bus, systemd's socket, the ssh-agent's and a terminal multiplexer's are then out of reach, and `systemd-run --user` is refused inside. The network stays open, and with it a server on this computer that would do a harness's bidding; a network namespace (`pasta`, the internet without the host's loopback) would close that, and is left for later. The conversation's folder, when it is in `/tmp` (as in the tests), is put back.
- **The panel follows the open note in a window without focus.** The panel learnt of a newly opened note only from a focused editor, so in a window without focus (the desktop app behind another window, with a note opened from outside, here through MCP's `open_note`) it went on naming the note open before. An editor now says so when it loads a note and when it goes. WebKitGTK off screen found it; the end-to-end check opens a note through MCP while another page has the focus.
- **The *Add it* button** took the row's faint colour, as if disabled. It has the text's colour now.
- **Settings → Agents** says for each harness found whether notes-only conversations can run here, or why not (the `sandbox` reason of the agent list).
- **The stand-in agent** learnt `context`, `ls`, `cat`, `env`, `fsread`, `tools` and `tool`: the last two start the MCP server it was given, as a harness does, so the end-to-end check goes through the real `ox mcp` inside the sandbox.
- **Claude Code, checked for real** on a scratch vault through `ox serve` (its ACP adapter through `npx`), with a note to give it and one it must not see. Inside Ox's sandbox it started and signed in as usual, and its Bash tool ran. Its Read tool, `ls`, `cat` and `find` found the vault's folder empty, `read_note` on the other note was refused as not in the conversation, and the other note's contents appeared nowhere in the conversation. Told to, it wrote through `write_note`: an append to its note, and a new note, which joined the conversation, both recorded as Claude Code's changes. It did not ask before writing: whether a harness asks is up to its mode and its own settings. So the risk *Harnesses expect files* did not show with it, and neither did *A sandbox may break a harness*.
- **WebKitGTK**, off screen with GDK keys against `ox serve`: `agent:new-on-note` and its agent picker, the chip and the mark at the top, Enter in the box, the row for a note not in the conversation, **Add it** and ×, the notes picker (Enter adds a note, Start comes first) and Escape.
