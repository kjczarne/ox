# Troubleshooting

**A hotkey does nothing.** Another command may have the same keys: `keymap:show-conflicts` lists clashes. In a browser app window, the browser keeps Ctrl+W, Ctrl+T and Ctrl+N; use `:q`, the palette, or the desktop app. In a terminal tab, Ctrl+letter goes to the terminal; use F1 for the palette or your pane keys to leave it.

**A setting does not take effect.** A notice on start says if `.ox/config.toml`, `.ox/keymap.toml` or the vimrc has a mistake, and where. `config:reload` reloads all three. Settings in `.ox/config.toml` override Obsidian's; remove a key to go back to Obsidian's value.

**Search misses something, or `.ox/index.sqlite` is damaged.** Search falls back to reading the files while the index builds, and Ox rebuilds a damaged index by itself. To rebuild it by hand, close Ox and run `ox index --rebuild VAULT`, or delete `.ox/index.sqlite`.

**"This note changed on disk where you were editing."** Another program changed the same lines you are editing. Click **Compare** to merge; see [Changes from outside Ox](external-edits.md).

**Claude Code does not see Ox.** In Claude Code, `/mcp` lists its MCP servers. If `ox` is missing, register it (`ox mcp install`, or Settings → Agents → Add); with the default local scope, Claude Code must be started in the vault folder, as `terminal:claude` does. If `get_active_note` says Ox has no window open, open the vault in Ox; `ox mcp status --vault VAULT` shows whether Ox is running for it.

**A tag is flagged as undeclared.** Its top-level part is not in `.ox/tags.yaml`. Add it there (with a description), or delete the file to turn tag warnings off. See [Tags and the tag registry](tags.md).

**A note shows schema errors you did not expect.** Hover over the underline: the message says which schema the note is checked against (`kind:` or a rule in `.ox/config.toml`) and what is wrong. `ox validate NOTE` prints the same.

**The terminal shows nothing or the wrong shell.** Set the shell in Settings → Plugin options → Terminal. A terminal starts in the vault folder with your environment; if `claude` is not found there, put its folder on your `PATH` in your shell's startup file, or set the full path as the Claude Code command.

**Alt+← does not go back.** Some desktops and keyboard layouts take Alt+arrows; Ctrl+Alt+arrows, the ‹ › buttons in the tab bar and the mouse's side buttons do the same. Bind other keys to `nav:back` and `nav:forward` in `.ox/keymap.toml` if you like.

**The agent chat says Ollama is not reachable.** Start Ollama (`ollama serve`, or its app) and check the address in Settings → Agents. If it lists no models, pull one: `ollama pull qwen3:8b`. A model that cannot call tools still answers, but without looking at your notes; the panel says so.

**The agent's answers are slow or cut off.** Local models need memory for the context window: lower **Context window** in the agent's options, untick **note text** in the panel, or use a smaller model. A larger window helps when the agent reads long notes.

**PDF export opens a print dialog.** Ox prints PDFs with Chrome, Chromium, Edge or Brave and did not find one. Choose **Save as PDF** in the dialog, install one of them, or set `OX_CHROME` to the browser's path before starting Ox.

**A folder template is not applied.** Folder templates apply to notes created in Ox (new note, following a link to a note that does not exist, the switcher's create), not to files made elsewhere or to daily notes. Check the rule's folder and that the template file exists; a notice says if it does not.

**Something else.** Run Ox from a terminal (`ox serve VAULT`) to see its messages, and the browser's developer tools (Ctrl+Shift+I in the app window) for the editor's.
