---
aliases:
  - Ox agent harnesses
tags:
  - ox
  - proposals
  - agents
created: 2026-12-15
updated: 2026-12-15
status: implemented
---

# The Agent Panel: No Silent Stalls, Saved Conversations, and Harnesses over ACP

Proposal 18 in [PROPOSALS.md](PROPOSALS.md). Proposed on 2026-12-15, from the user's report on the Agent plugin:

- During some runs the agent stalls: the thinking trace stops partway, with no error message and no sign that the work was interrupted.
- Conversations are not kept; they could be stored in the `.ox` folder.
- The model selector is at the top; it should be a much smaller menu below the question box, to the left of the send button.
- The plugin should stay basic and work well with existing harnesses, such as Hermes and Claude Code, which run in a terminal today; a more native feel would be welcome.

Agreed on 2026-12-15, with every decision in [Decisions](#5-decisions): build all of it in one piece of work.

Implemented on 2026-12-15 as OX-166–172 in [DESIGN_DOC.md](DESIGN_DOC.md); see [As built](#7-as-built).

## 1. Today

### In Ox

- **The Agent chat** (`ui/src/plugins/agent/`, `crates/ox-core/src/agent.rs`) is a panel for a model in Ollama. The core runs the loop: it streams Ollama's answer, runs the note tools the model calls (the MCP server's tools, `mcp::tools()`), and sends what happens to the editor as `agent` events keyed by a run number. The editor keeps the conversation in module state and sends it all with each question.
- **Changes to notes** are asked for through `ui_request("agent.approve")`, which opens a modal in every window and waits up to ten minutes.
- **The model menu** is a `<select>` at the top of the panel, beside **New**.
- **Claude Code** runs in a terminal tab (`terminal:claude`) and reaches the notes through `ox mcp`. Any other harness can be started in a terminal by hand.

### Why turns stall

Six ways a turn ends, or never ends, without saying so, all in the code:

1. **A stream cut short.** If Ollama's stream ends without `done: true` (its runner crashed or ran out of memory, or the connection dropped), the loop reads the end of the stream as the end of the answer. The thinking stops partway, and no error is shown.
2. **The context window.** `done_reason` is ignored, so an answer stopped at the context limit (`"length"`) is cut off silently. A 16,384-token window fills fast: the tools' descriptions, 8,000 characters of the open note, and tool results of up to 12,000 characters each. Ollama also drops the start of a prompt too long for the window, without saying so.
3. **Too many tool calls.** After 12 rounds the turn ends with no answer and no notice.
4. **No timeout, and Stop does nothing.** Only connecting has a timeout. Cancelling is checked between lines of the stream, so while Ollama sends nothing (a model loading, a runner hung) the turn waits for ever and **Stop** has no effect.
5. **Lost events.** A WebSocket that reconnects, or a client too slow for the broadcast channel, loses `agent` events, the closing `done` or `error` among them. The panel then waits for ever, and a resync does not bring the chat back.
6. **Thinking with no answer.** A model that only thinks leaves an empty bubble.

### Harnesses and editors

The **Agent Client Protocol (ACP)** is how editors such as Zed, VS Code (through an extension) and JetBrains talk to coding agents: JSON-RPC over the agent's standard input and output. The editor starts the agent, opens sessions in a folder, sends prompts, and shows what the agent streams back: message and thought chunks, tool calls with their status and diffs, plans, and requests for permission. The editor can hand the agent MCP servers for each session, offer to read and write files for it (so the agent sees the editor's view of a file), and set its model and mode through configuration options.

- **Hermes** has an ACP server built in (`hermes acp`), with its own tools, memory and sessions, and asks the editor before dangerous commands.
- **Claude Code** speaks ACP through an adapter built on the Claude Agent SDK (`@agentclientprotocol/claude-agent-acp`), which uses the user's own `claude` login.
- **OpenCode**, Gemini CLI, Goose and others speak it too.

## 2. Proposal

The panel stays a plain chat. What changes is who keeps the conversation, how a turn ends, where the history goes, and which agents can sit behind the panel.

### 2.1 The core keeps the conversation

- A **conversation** (a session) lives in the core: its agent, title, the items shown in the panel, the messages the model needs to go on, the turn running, any request for permission waiting, and the agent's options (model, mode) and context use.
- **Events** carry the conversation and a sequence number. The core folds each piece of an answer into the conversation as it streams, so the core's copy is always whole.
- **The panel asks for the whole conversation** when it is drawn, after a reconnect or resync, and when it sees a gap in the numbers. A reloaded window picks up an answer still streaming and a request still waiting, as a terminal re-attaches to its shell.
- **Permission requests** from either kind of agent wait in the conversation, shown as one modal: the change (a diff or the text), and the agent's choices (allow once, always allow, don't allow). Enter allows once, Escape refuses. A reload shows it again; Stop refuses it.

### 2.2 Every turn ends with a reason

A turn ends with one of ACP's stop reasons, whichever agent ran it, and the panel says what it means:

| Stop reason | When | Shown |
| --- | --- | --- |
| `end_turn` | The answer is complete | Nothing more |
| `max_tokens` | The context window or token limit was reached | A notice naming the window, and what to do: raise it, or start a new conversation |
| `max_turn_requests` | The agent used its tool calls without answering | A notice |
| `refusal` | The agent refused | A notice |
| `cancelled` | Stop | "Stopped." |

An **error** ends a turn too, and says why: Ollama stopped before finishing (the model may have crashed or run out of memory); nothing came from Ollama for a time (a new setting, five minutes by default, long enough to load a model); a harness exited, with the last lines it wrote to its error output.

While a turn runs, a **status line** says what is happening and for how long: waiting for Ollama (perhaps loading the model), thinking, running a tool, waiting for your approval. **Stop** takes effect at once: the stream is read on a thread of its own, so the turn notices Stop even while Ollama is silent.

**Context use**, when the agent reports it, shows faintly beside the model menu; at 90% a notice says the conversation is near the end of the window.

### 2.3 Conversations are kept in `.ox/chats/`

- **One file per conversation**, `.ox/chats/<date>-<time>-<random>.jsonl`: a header line (the agent, model, title, when it began, and the harness's own session ID), then a line for each finished item, and for Ox's own agent the messages the model needs to go on. Lines are added as items finish, so little is lost if Ox stops; a half-written last line is skipped when the file is read.
- **The title** is the first line of the first question, unless the agent gives one.
- **Synced, never committed.** Syncthing carries the folder to other devices like the rest of the vault. The Git plugin never stages it, and the `.gitignore` lines in the guide leave it out.
- **The history** is a picker (`agent:history`, or the title at the top of the panel): each conversation with its agent, model and date, newest first. Enter opens it; it can be deleted (asked first) or renamed.
- **Going on with an old conversation:** Ox's own agent is sent the stored messages. A harness is asked to resume its session (`session/resume`), or to load it (`session/load`, whose replay Ox skips, having its own copy). One that can do neither shows the old conversation to read, with a button for a new one.
- Only conversations held in the panel are listed, not sessions a harness began elsewhere.

### 2.4 A small model menu below the box

The panel's foot becomes: the note in context (as now), the box, then one row with a small **model** menu, a **mode** menu when the agent has modes, the context use, and **Send** (or **Stop**) on the right. The menu at the top goes; the top keeps the conversation's title, **History** and **New**. With more than one agent available, **New** asks which (`agent:new-with`); `agent:model` picks a model from the keyboard.

### 2.5 Harnesses over ACP

- **Agents:** Ox's own (Ollama, the default), and any ACP agent:
  - **Presets**, offered when their program is found: Hermes (`hermes acp`), Claude Code (`claude-agent-acp`, or the same through `npx`, with the `claude` found), and OpenCode (`opencode acp`).
  - **Others** are added in Settings → Agents, which writes them to `~/.config/ox/device.toml` (`[agents.<id>]`: name, command, arguments, environment). They belong to the computer, never to the vault's settings, so a vault that syncs in cannot make Ox run a program.
- **Starting one:** the agent runs in the vault's folder, one process per agent for all its conversations, started when first used and stopped when the plugin is turned off or the vault closes. Ox gives each session its MCP server (`ox mcp --vault`, the command `ox mcp install` registers), so every harness gets Ox's note tools and is named in `.ox/agents.json` for what it writes through them.
- **What it streams** is drawn as Ox's own agent's is: answer text, thinking, tool calls with their status and any diff, and a plan as a checklist. A harness that asks to sign in gets its message shown, with a button that opens a terminal tab.
- **Models and modes** come from the agent's configuration options, and the last model chosen for each agent is set again in its next session.
- **Files:** Ox offers to read and write files for the agent. A read comes from disk, and Ox remembers what the agent saw. A write inside the vault goes through the same save path as the editor's: it is refused if the file has changed since the agent read it (or exists and was never read), and it is recorded as the agent's change. A write outside the vault is made as the agent would make it.
- **Not offered:** a terminal for the agent (harnesses run their own commands).
- **On Android** no harness runs; Ox's own agent and the history do.

## 3. Steps

| # | Step | Effort |
| --- | --- | --- |
| 1 | This proposal, its line in PROPOSALS.md, the parity rows | 0.25 day |
| 2 | Conversations in the core: sessions, events with sequence numbers, permission requests kept with the conversation, the new methods, the panel re-syncing | 1.5 days |
| 3 | Ox's own agent: the stream on its own thread, the idle limit, stop reasons, cut streams, context use, the status | 0.75 day |
| 4 | The history: the files, kept out of Git, renaming and deleting | 0.75 day |
| 5 | The panel: the foot with its menus, the status line, the history picker, the general approval, the commands | 1.5 days |
| 6 | The ACP client: the process, the handshake, what it streams, permissions, Stop, options, its error output | 2.5 days |
| 7 | Files through the save path; resuming and loading; presets; agents in `device.toml`; Settings → Agents | 1.5 days |
| 8 | A stand-in ACP agent for tests (`ox test-acp`) | 0.5 day |
| 9 | End-to-end checks, WebKitGTK, real harnesses, the guide, the design doc | 1.5 days |

About 10.75 days. Steps 2 to 5 fix the stalls, keep the history and move the menu by themselves, so they come first.

## 4. Platforms

| | App window or browser | Desktop app | Android |
| --- | --- | --- | --- |
| Turns that end with a reason; re-attaching after a reload | Yes | Yes | Yes |
| Conversations kept in `.ox/chats/`, the history | Yes | Yes | Yes |
| Harnesses over ACP | Yes, run on the computer serving Ox | Yes | No: Hermes, Claude Code and the others do not run on the phone |

## 5. Decisions

Taken on 2026-12-15:

| Question | Decision |
| --- | --- |
| How much to build now | All of it, in one piece of work (the user). |
| Where conversations are kept | `.ox/chats/` in the vault: synced, never committed (the user). |
| Ox's own Ollama agent | Kept, as the default and the only agent on Android (the user). |
| How Ox talks to harnesses | ACP over standard input and output, version 1, with Ox's own small JSON-RPC rather than a library. |
| Where other agents' commands are kept | `~/.config/ox/device.toml`, never the vault's settings. |
| Presets | Hermes, Claude Code (through its adapter) and OpenCode, when found. |
| Files for the agent | Offered: reads from disk, writes in the vault through the save path, checked against what the agent read, recorded as its change. |
| A terminal for the agent | Not offered. |
| Sessions begun outside Ox | Not listed. |
| Approvals | One modal for every agent, kept with the conversation in the core. |

## 6. Risks

- **Harnesses change quickly.** The Claude Code adapter has a preview of ACP's next version. Ox keeps to version 1 and to configuration options, ignores updates it does not know, and the guide names the versions checked.
- **Ox's tools twice.** A Claude Code that already has `ox` registered (by `ox mcp install`) may list Ox's tools twice when Ox passes its server as well.
- **The desktop app's PATH** may not be the shell's; programs are also looked for in the usual folders (`~/.local/bin` and the like).
- **Writes behind Ox's back.** A harness that writes with its own tools, not through Ox, changes files directly. Ox reloads them as it does any change from outside (OX-39), but cannot name the agent for them.

## 7. As built

Built on 2026-12-15 on the branch `proposal-18-agent-harnesses`, as OX-166–172 in the design doc. Where it turned out differently from the plan above:

- **This computer's own agents** are `[plugins.agent.agents.<id>]` in `device.toml`, not `[agents.<id>]`. Settings then writes them through the same `config.set` as the other settings that belong to a device. For that, a key inside a device key (`plugins.agent.agents.mine.command`) now counts as the device's too. In `.ox/config.toml` they are ignored, with a warning, like the other device keys.
- **The top of the panel** has the title and **New**, with no separate History button: a click on the title opens the history, and a double-click renames the conversation. Renaming (`agent:rename`) and deleting (`agent:delete`, or Shift+Enter in the history) are commands of their own.
- **A request in the background.** When a conversation that is not on screen asks for permission, a notice says so.
- **Ox's own agent's options** are *Allow once*, *Allow for this conversation* and *Don't allow*, so the window looks the same as a harness's.
- **Settings → Agents** also has **New conversations with**, the `agent` setting as a menu of the agents found.
- **The stand-in agent** is `crates/ox-core/src/testacp.rs`. The core's tests run it from the test binary (as `testkernel.rs` is run), and the end-to-end tests as `ox test-acp`, a hidden command, added as one of this computer's own agents.
- **Finding programs** is `agent::presets::find_program`, which `mcp::find_claude` now uses too.
- **Two harnesses, checked for real.** Hermes and Claude Code (its adapter 0.117.1, through `npx`) were run on a scratch vault through `ox serve`. They answered with Ox's MCP tools, asked through Ox's window before editing, and went on after Ox restarted. Three things came out of it, now fixed:
  - **Replays on resume.** Hermes replays a conversation on `session/resume` as well as on `session/load`, so the old answers were added to the new one. What any reopen replays is now ignored.
  - **Menus after a restart.** A harness's conversation opened after a restart showed no model or mode until the next question. Opening it now starts the harness and reopens the session in the background. Where the harness cannot run (not on this computer, or on Android), the conversation opens read-only.
  - **Edits not recorded.** Both harnesses edit with their own tools once allowed, not through Ox's file access, so their edits were not recorded as theirs. A finished tool call that shows a diff of a note in the vault is now recorded as the agent's change (OX-171).
- **Ox's MCP tools, once.** Claude Code's adapter keys MCP servers by name and puts the client's over the user's own, so an `ox` the user registered is replaced by Ox's rather than listed twice. This was read in the adapter's source; it was not tried with one registered.
- **Names in the record.** A harness's writes through `write_note` are recorded under the name its MCP connection gives (`hermes-agent`), and its own edits under its name in Ox (`Hermes`).
- **WebKitGTK** drew the small menus as native GTK menus, taller than the row, cutting their text off; they are drawn by Ox now. The first conversation could start with Ollama before the list of agents had loaded; it now waits for it.
- **Settings on Android** leave out the harnesses (a `harnesses` feature from the core).
