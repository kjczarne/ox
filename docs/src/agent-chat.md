# Agent chat

The **Agent** panel in the right sidebar is a chat with an AI agent that works on your notes. The agent can be one of two kinds:

- **Ox's own agent**, on a model on your own computer, served by [Ollama](https://ollama.com). Your notes stay with you.
- **A harness** you already use, such as [Hermes](https://hermes-agent.nousresearch.com), [Claude Code](https://claude.com/claude-code) or [OpenCode](https://opencode.ai). It runs with its own tools, models and sign-in. Ox starts it and talks to it over the [Agent Client Protocol](https://agentclientprotocol.com) (ACP), so its answers, thinking and tool calls appear in the panel instead of a terminal.

Every agent gets the same tools that Claude Code gets through [MCP](mcp.md): search, reading notes and their outlines, backlinks, tasks and queries, the note and selection you have open, and, when you allow it, writing notes. A [notes-only conversation](#notes-only-conversations) gets only the notes you choose instead, and a harness in one runs in a sandbox that hides the vault.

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

**What a harness can do.** It runs in the vault's folder with its own tools: it may read files, run commands and search the web, as it would in a terminal. To keep the rest of the vault from it, give it a [notes-only conversation](#notes-only-conversations). Ox adds its MCP server (`ox mcp`) to the harness's tools, so the harness can search and read notes the way Ox does. When a harness asks to do something, Ox shows the request, and the harness waits for your answer (see below).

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

## Notes-only conversations

A conversation can see only the notes you give it, instead of the whole vault. Use one for a question about a note or two that should not hand the rest of your private notes to an outside agent.

- **Start one.** `agent:new-on-note` starts a conversation on the note you have open. `agent:new-on-notes` opens a picker with the open note already chosen. Type to find another note and press Enter to add it (Enter on a chosen note takes it off). Then press Enter on the first row, **Start with these N notes**. With more than one agent on this computer, Ox then asks which. To make **New** start one too, set **New conversations see** to *Only the notes you choose* in the plugin's options. It then starts with the open note.
- **The notes** show as chips below the box:
  - Click a chip to open its note (middle-click or Ctrl+click opens it in a new tab).
  - Its **×** takes the note off the conversation, and **+** adds one. `agent:add-note` adds the open note, and `agent:remove-note` takes one off.
  - The top of the panel says *only 2 notes*, and so does the history.
- **The open note** goes with your question only when it is one of the conversation's notes. When it is not, the foot says *Gamma is not in this conversation* and offers **Add it**.

What the agent gets:

- **The notes' text**, with your first question. After that, a note goes along again only when you add it or when it has changed since the agent saw it. The agent is also told when you take a note off. A harness gets up to 100,000 characters of each note. Ox's own agent gets the first 8,000, because its context window is small, and reads the rest with `read_note`.
- **Ox's tools, on those notes alone:**
  - reading them, their outlines and comments, searching them and checking them;
  - opening one for you;
  - when you allow it, changing them or creating a new note, which then joins the conversation.

  The tools that read across the vault are not offered: backlinks, queries, tasks, the team's load, templates, the reference library, the inbox and Send to. A note that is not in the conversation is answered as if it were not there, so the agent cannot tell whether such a note exists.
- **Not** the vault's name, nor the names of your other open notes.

### A harness in a sandbox

A harness (Claude Code, OpenCode…) has tools of its own, and they can read any file you can. In a notes-only conversation, Ox therefore runs it differently:

- **In a folder of its own**, outside the vault: `~/.local/state/ox/agents/<conversation>/` (under `$XDG_STATE_HOME` when that is set). The folder is kept so the conversation can go on after a restart, and it is deleted with the conversation. What the harness keeps elsewhere about the conversation is its own and stays: Claude Code, for one, keeps a record of it in `~/.claude/projects/`, under the folder's name.
- **In a [bubblewrap](https://github.com/containers/bubblewrap) sandbox.** Inside it, each of these folders is empty and read-only:
  - the vault, by the path Ox opened and by its real path;
  - Ox's runtime folder, which holds its MCP token;
  - Ox's settings folder (`~/.config/ox`);
  - Claude Code's records of its earlier sessions in the vault (`~/.claude/projects/…`);
  - any folders you list in `hide` (see below).

  `/tmp` and your session's runtime folder (`$XDG_RUNTIME_DIR`, such as `/run/user/1000`) are replaced by empty folders of the sandbox's own, which the harness can write to. So the sockets of your session are out of its reach: the D-Bus (and through it systemd, which could start a program outside the sandbox), the ssh-agent and the keyring, a terminal multiplexer's server. A harness cannot use your ssh-agent there, for one.

  The harness cannot see Ox's own process either. Everything else is as it was, since the harness needs it: its sign-in, its settings, its caches and the network.
- **With an `ox mcp` that knows neither the vault's path nor Ox's token.** It has a token of the conversation's own, which reaches that conversation's notes alone and changes each time Ox starts.
- **With Ox's file access (ACP) in its own folder only.**

The notes are not files in the harness's folder, so it reads and changes them with Ox's tools (`read_note`, `write_note`). Whether it asks before a change is up to its mode, as for its other tools.

One sandboxed process per harness serves all its notes-only conversations. Conversations on the whole vault keep the harness's usual process.

**What it needs.** A notes-only conversation with a harness needs the sandbox: Linux, with bubblewrap installed (`sudo dnf install bubblewrap`, `sudo apt install bubblewrap`) and user namespaces allowed. Where there is no sandbox (macOS, Windows, or bubblewrap missing or blocked), Ox refuses to start one and says why. When Ox asks which agent, such a harness says why below its name, and so does Settings → Agents. Ox's own agent needs no sandbox, because Ox runs its tools itself. Its notes-only conversations work everywhere, Android included.

**Hermes is refused too.** `hermes acp` hands the conversation to the Hermes gateway, a program running outside the sandbox, which runs Hermes's tools and can reach the whole vault. A sandbox around `hermes acp` would keep nothing from it. Claude Code runs its tools itself, inside the sandbox.

**What the sandbox does not stop.** It hides folders, not every way to your notes. These stay open:

- a server outside the sandbox that does what the harness asks over the network, this computer's included: the sandbox keeps the network, so a harness could hand its work to such a server running as you (as Hermes's gateway does). A harness does not do this by itself, but text in a note you give it could ask it to;
- a copy of the vault in another folder: a backup, an export folder, the trash;
- a Git remote the harness could clone with your credentials;
- a sync service's local API;
- what the harness keeps of its own: its memory, skills and the records of earlier sessions, which may hold what it read in a conversation on the whole vault. Claude Code's records of sessions in the vault are hidden, as above.

List such folders in this computer's settings, `~/.config/ox/device.toml`, and the sandbox hides them too:

```toml
[plugins.agent]
hide = ["~/Backups/notes", "~/Exports"]
```

The list belongs to the computer. In `.ox/config.toml` it is ignored, so a synced vault cannot shorten it.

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
| New conversations see | the whole vault | What **New** starts: a conversation on the whole vault, or a [notes-only](#notes-only-conversations) one on the open note |
| Agent | `ollama` | Who the first conversation is with, and who comes first when Ox asks: `ollama`, `hermes`, `claude-code`, `opencode`, or one of your own |
| Ollama address | `http://localhost:11434` | |
| Model | your first model | Ox's own agent's model |
| Let the agent change notes | on | Ox's own agent; each change is asked for |
| Send the open note's text | on | In a conversation on the whole vault; a notes-only one always gets its notes' text |
| Context window | 16,384 tokens | How much text the model can take in at once (Ollama's `num_ctx`). Larger fits longer notes but needs more memory; 0 uses the model's default. |
| Give up after | 300 s | How long Ox waits for a word from Ollama before giving up on an answer |

They are under `[plugins.agent]` in `.ox/config.toml`. A harness's last model is kept as `models.<agent>` there too. See the [configuration reference](config.md#plugins).

## In the panel, or in a terminal?

Claude Code and Hermes also run in a [terminal](terminal.md) tab, with all their own commands and keys. The panel gives them a quieter view beside your notes: the open note goes with each question, changes show as diffs to allow or refuse, the notes they change are recorded as theirs, and conversations are kept with the vault. Ox's own agent needs nothing but Ollama and keeps everything on your computer.
