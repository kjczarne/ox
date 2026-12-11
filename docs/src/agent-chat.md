# Agent chat

The **Agent** panel in the right sidebar is a chat with an AI agent that works on your notes. It runs on a model on your own computer, served by [Ollama](https://ollama.com), so your notes stay with you. It looks things up with the same tools Claude Code gets through [MCP](mcp.md): search, reading notes and their outlines, backlinks, tasks and queries, the note and selection you have open, and, when you allow it, writing notes.

## Setting it up

1. Install Ollama and pull a model that can call tools, for example:

   ```sh
   ollama pull qwen3:8b
   ```

   Models with "tools" among their capabilities on ollama.com work; larger ones follow instructions better.

2. Open the Agent panel (`agent:show`). Ox finds Ollama at `http://localhost:11434` and picks your first model; choose another in the menu at the top of the panel.

For more room, drag the panel's tab onto a pane, or run `panel:move-to-tab` and pick **Agent**: the chat becomes a tab of its own, beside your notes ([Panels in tabs](panes.md#panels-in-tabs)). It does not close there; `panel:move-to-sidebar` puts it back, and turning the plugin off closes it. In a tab it still talks about the note you showed last.

Settings → Agents says whether Ollama answers and which models it has. If Ollama runs on another computer, set its address in the plugin's options (plain `http`, such as `http://studio.local:11434`).

## Asking

Type a question and press Enter (Shift+Enter for a new line). With each question, Ox sends the name of the note you have open and the selected lines, and, unless you untick **note text**, the first 8,000 characters of the note. So "summarise this" or "what does the selected paragraph assume?" work without naming the note.

The answer streams in. Each tool the agent uses shows as a line you can open to see what it got back; a model that thinks before answering shows that too, folded. Links to notes in the answer, like `[[Grant Proposal]]`, open the note (middle-click or Ctrl+click for a new tab).

**Stop** ends an answer early; **New** starts a new conversation. The conversation lasts until you start a new one or reload Ox.

## Changes to notes

With **Let the agent change notes** on (the default), the agent can create notes, add to them or replace their text. Each change opens a window showing the note and the new text; nothing is written unless you choose **Allow**. Turn the option off to make the agent read-only.

## Options

| Option | Default | |
| --- | --- | --- |
| Provider | Ollama | Where the model runs. More providers can be added later. |
| Ollama address | `http://localhost:11434` | |
| Model | your first model | |
| Let the agent change notes | on | Each change is asked for |
| Send the open note's text | on | |
| Context window | 16,384 tokens | How much text the model can take in at once (Ollama's `num_ctx`). Larger fits longer notes but needs more memory; 0 uses the model's default. |

They are under `[plugins.agent]` in `.ox/config.toml`; see the [configuration reference](config.md#plugins).

## Claude Code, or the agent chat?

Both work on the same notes with the same tools. Claude Code, in a [terminal](terminal.md), is the stronger agent for long tasks and can work on files outside the vault; it needs an Anthropic account. The agent chat needs nothing but Ollama, keeps everything on your computer, and lives in the sidebar next to your notes.
