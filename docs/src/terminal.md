# Terminal

The terminal plugin (on by default) opens shells in tabs, running in the vault folder, so you can run Claude Code, Git or anything else next to your notes.

| Command | Does |
| --- | --- |
| `terminal:open` | Opens a terminal, in a split to the right of the current pane |
| `terminal:claude` | Opens a terminal and starts Claude Code in it (the tab is called "Claude Code") |
| `terminal:focus` | Goes to an open terminal, or opens one |
| `terminal:send-context` | Pastes the note you were in, as `@path`, into the last terminal you used, with the selected lines quoted if there is a selection |

`terminal:send-context` pastes without pressing Enter, so you can add your question before sending. Claude Code can also fetch the same things itself through [MCP](mcp.md).

## Keys

In a terminal, Ctrl+letter keys go to the program running there: Ctrl+C, Ctrl+D, Ctrl+R, Ctrl+W and so on work as they do in any terminal, and Ox does not act on them. These still reach Ox:

- F1 (command palette) and Ctrl+, (Settings),
- chords with Alt or Shift, including your pane-focus keys (for example Alt+H and Alt+L) to move to another pane,
- Ctrl+Tab and Ctrl+PageUp/PageDown to switch tabs.

Ctrl+Shift+C copies the terminal's selection, and Ctrl+Shift+V pastes.

## Links to notes

A note's path followed by a line number in what a program prints, such as `Notes/Talk.md:12` or `Notes/Talk.md:12:5` from a linter or a compiler, is a link: click it to open the note at that line, in another pane, so the terminal stays where it is (with Ctrl, in a new tab beside the terminal). Only notes in the vault are links, with paths from the vault's folder, where terminals start. [Linting a folder](lint.md#a-folder-or-the-vault-in-a-terminal) prints its report this way.

## Sessions

A terminal keeps running while you switch to other tabs. Closing its tab ends the shell. If you reload the window, each terminal tab reconnects to its shell and shows the recent output. When the shell exits, press Enter in the tab to start a new one.

## Options

Settings → Plugin options → Terminal:

| Option | Default |
| --- | --- |
| Shell | Your login shell (`$SHELL`) |
| Claude Code command (what `terminal:claude` runs) | `claude` |
| New terminals open | In a split to the right (or below, or in a new tab) |
| Font size | 13 px |
| Scrollback | 5,000 lines |
