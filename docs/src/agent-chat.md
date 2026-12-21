# Agent chat

The **Agent** panel in the right sidebar is a chat with an AI agent that works on your notes. The agent can be one of two kinds:

- **Ox's own agent**, on a model on your own computer, served by [Ollama](https://ollama.com). Your notes stay with you.
- **A harness** you already use, such as [Hermes](https://hermes-agent.nousresearch.com), [Claude Code](https://claude.com/claude-code) or [OpenCode](https://opencode.ai). It runs with its own tools, models and sign-in. Ox starts it and talks to it over the [Agent Client Protocol](https://agentclientprotocol.com) (ACP), so its answers, thinking and tool calls appear in the panel instead of a terminal.

Every agent gets the same tools that Claude Code gets through [MCP](mcp.md): search, reading notes and their outlines, backlinks, tasks and queries, the note and selection you have open, and, when you allow it, writing notes.

## Ox's own agent (Ollama)

1. Install Ollama and pull a model that can call tools, for example:

   ```sh
   ollama pull qwen3:8b
   ```

   Models with "tools" among their capabilities on ollama.com work; larger ones follow instructions better.

2. Open the Agent panel (`agent:show`). Ox finds Ollama at `http://localhost:11434` and picks your first model. Choose another in the small menu below the question box.

Settings → Agents says whether Ollama answers and which models it has. If Ollama runs on another computer, set its address in the plugin's options (plain `http`, such as `http://studio.local:11434`).

## Harnesses: Hermes, Claude Code, OpenCode

Ox offers a harness when it finds it on this computer:

| Harness | What Ox runs | To install |
| --- | --- | --- |
| Hermes | `hermes acp` | Hermes Agent with its ACP extra |
| Claude Code | `claude-agent-acp`, or `npx -y @agentclientprotocol/claude-agent-acp` | Claude Code, and Node.js for `npx` (or `npm install -g @agentclientprotocol/claude-agent-acp`) |
| OpenCode | `opencode acp` | OpenCode |

Ox looks for these programs on your `PATH` and in the usual places installers put them (`~/.local/bin`, `~/.npm-global/bin`, `~/.opencode/bin`, `~/.cargo/bin` and others), so the desktop app finds them even when it does not see your shell's `PATH`.

**Signing in.** A harness uses its own sign-in. If it needs you to sign in first, the chat says so and offers **Open a terminal**: sign in there as the harness's own guide says (for Claude Code, `claude`, then `/login`), then start a new conversation.

**Settings → Agents** lists each harness as *Found* or *Not found* with how to install it. **Check** starts it and shows its name, its version, and whether it can go on with earlier conversations.

**Your own.** Any other program that speaks ACP on its standard input and output can be added under **Add a harness** in Settings → Agents. Give it an ID, a name and the command line. The settings are kept in this computer's own settings file, `~/.config/ox/device.toml`, never in the vault, so a synced vault cannot make another computer run a program:

```toml
[plugins.agent.agents.gemini]
name = "Gemini CLI"
command = "gemini"
args = ["--experimental-acp"]
env = { }        # optional
```

**What a harness can do.** It runs in the vault's folder with its own tools: it may read files, run commands and search the web, as it would in a terminal. Ox adds its MCP server (`ox mcp`) to the harness's tools, so the harness can search and read notes the way Ox does. When a harness asks to do something, Ox shows the request, and the harness waits for your answer (see below).

Harnesses run on the desktop app and with `ox serve`. On Android, the panel offers Ox's own agent only.

## Asking

Press **New** at the top of the panel (or run `agent:new`). With more than one agent on this computer, Ox asks which; the one set as **New conversations with** in Settings → Agents comes first. `agent:new-with` always asks.

Type a question and press Enter (Shift+Enter for a new line). With each question, Ox sends the name of the note you have open and the selected lines, and, unless you untick **note text**, the first 8,000 characters of the note. So "summarise this" or "what does the selected paragraph assume?" work without naming the note.

The answer streams in:

- **Tools.** Each tool the agent uses shows as a line you can open to see what it got back. Changes to files show as diffs.
- **Thinking.** A model that thinks before answering shows that too, folded.
- **Plans.** A harness's plan shows as a checklist that it ticks off as it goes.
- **Links.** Links to notes in the answer, like `[[Grant Proposal]]`, open the note (middle-click or Ctrl+click for a new tab).

While an answer runs, a line above the box says what the agent is doing and for how long, for example *Waiting for Ollama (loading the model?) 12 s*, *Thinking… 34 s* or *Running search…*. **Stop** (or `agent:stop`) ends the answer at once.

For more room, drag the panel's tab onto a pane, or run `panel:move-to-tab` and pick **Agent**. The chat becomes a tab of its own, beside your notes ([Panels in tabs](panes.md#panels-in-tabs)). It does not close there: `panel:move-to-sidebar` puts it back, and turning the plugin off closes it. In a tab it still talks about the note you showed last.

## The menus below the box

Below the question box, to the left of **Send**:

- **Model.** For Ox's own agent, the models Ollama has; for a harness, the models it offers (Claude Code's Sonnet and Opus, say). The choice applies to this conversation and is remembered for the next one with the same agent. `agent:model` picks it from a list.
- **Mode.** Shown only for a harness that has modes, such as *Ask* and *Code*.
- **Context use.** How full the model's context window is, for example *25% of context*.

## Changes to notes

Before an agent changes a note, or a harness runs a command or writes a file, Ox opens a window showing what it wants to do: the change as a diff, or the command. A harness asks as its mode says: Claude Code's *auto* and *acceptEdits* modes, for example, ask less than *default*, and Hermes asks before edits. Enter allows it once; Escape refuses. A harness may offer more choices, such as **Always allow**. Ox's own agent offers **Allow for this conversation**, which stops it asking again for the rest of the conversation.

The request is kept with the conversation. If you reload Ox or open the conversation in another window, the window shows again. If a conversation in the background asks, Ox tells you; open the conversation to answer.

How a harness writes, once you allow it, is up to the harness:

- **With its own tools** (Hermes and Claude Code do this). The file changes on disk, and a note you have open reloads, as for any [change from outside Ox](external-edits.md) (your unsaved edits are merged with it where they can be). The change is listed by `agents:changes` under the harness's name, and the next commit names the harness ([Authorship](authorship.md#agents)).
- **Through Ox** (ACP's file access, which Ox offers every harness). The write goes through Ox's save path, like your own saves: a file that changed since the agent read it, or that it never read, is not overwritten, and the agent is told to read it again. The change is listed in the same way.
- **With Ox's note tools** (`write_note` over MCP). The change is listed under the name the harness gives its MCP connection, such as `hermes-agent`.

For Ox's own agent, turn **Let the agent change notes** off to make it read-only.

## Conversations

Conversations are kept in `.ox/chats/`, one file per conversation, and they survive reloads and restarts.

- **Open an earlier one.** `agent:history` (or click the title at the top of the panel) lists them, newest first, with the agent, the model and the date. Enter opens one; Shift+Enter deletes it, after asking. `agent:delete` deletes the open one.
- **Go on.** Ask in an earlier conversation and it goes on where it stopped. Ox's own agent gets the conversation so far. A harness goes on with its own session, when it can: opening the conversation starts the harness again, so its menus are there before you ask. One that cannot (Settings → Agents → **Check** says) shows the old conversation read-only, with a button to start a new one, and so does a phone, or a computer without that harness.
- **Titles.** A conversation is titled by its first question, or by the title a harness gives it. Double-click the title, or run `agent:rename`, to rename it.
- **Reloads.** Answers run in Ox's core, not in the window. If you reload the window, or the connection drops, in the middle of an answer, the panel picks the answer up where it is, and a request waiting for your answer shows again.
- **Syncing.** `.ox/chats/` is synced with the vault by Syncthing. It is never committed: the Git plugin leaves it out, and so does the `git` program once [`ox gitignore`](cli.md#setting-up-a-vault) has written `.ox/.gitignore`. Conversations may hold text from private notes, so keep that in mind before you share the folder some other way.

## When an answer stops early

An answer always ends with a reason. If it ends before it is complete, the chat says why:

| What the chat says | Why | What to do |
| --- | --- | --- |
| *The answer was cut off: it reached the end of the context window* | The conversation, the note's text and the tool results filled the model's context window | Start a new conversation, untick **note text**, or raise **Context window** (more memory) |
| *This conversation uses N of the M tokens in the model's context window* | Close to full; Ollama drops the start of what no longer fits | As above |
| *Ollama stopped in the middle of the answer* | The model crashed or ran out of memory | See Ollama's log (`journalctl -u ollama`, or `ollama serve`'s output); try a smaller model or context window |
| *No word from Ollama for N seconds* | Ollama hung, or a large model is still loading | Raise **Give up after**, or check Ollama |
| *The agent used 12 rounds of tools without answering* | Too many steps in one turn | Ask it to go on, or narrow the question |
| *The model finished thinking without writing an answer* | It thought but gave no answer | Ask again, or try another model |
| *Stopped.* | You pressed Stop | |
| *[harness] stopped …* with its last lines | The harness's program exited | Read its last lines; check it with **Check** |

## Options

| Option | Default | |
| --- | --- | --- |
| Agent | `ollama` | Who the first conversation is with, and who comes first when Ox asks: `ollama`, `hermes`, `claude-code`, `opencode`, or one of your own |
| Ollama address | `http://localhost:11434` | |
| Model | your first model | Ox's own agent's model |
| Let the agent change notes | on | Ox's own agent; each change is asked for |
| Send the open note's text | on | |
| Context window | 16,384 tokens | How much text the model can take in at once (Ollama's `num_ctx`). Larger fits longer notes but needs more memory; 0 uses the model's default. |
| Give up after | 300 s | How long Ox waits for a word from Ollama before giving up on an answer |

They are under `[plugins.agent]` in `.ox/config.toml`. A harness's last model is kept as `models.<agent>` there too. See the [configuration reference](config.md#plugins).

## In the panel, or in a terminal?

Claude Code and Hermes also run in a [terminal](terminal.md) tab, with all their own commands and keys. The panel gives them a quieter view beside your notes: the open note goes with each question, changes show as diffs to allow or refuse, the notes they change are recorded as theirs, and conversations are kept with the vault. Ox's own agent needs nothing but Ollama and keeps everything on your computer.
