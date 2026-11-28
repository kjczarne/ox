# Hotkeys and vimrc

Every action in Ox is a command with an ID, such as `daily:today` or `pane:split-right`. The [command list](commands.md) has them all; the palette (Ctrl+P) shows each with its hotkey. Any command can be bound to any key or key sequence, and run from your vimrc.

## Hotkeys

The first time Ox opens a vault, it uses the hotkeys from `.obsidian/hotkeys.json` for commands that have an Ox equivalent (daily note previous and next, pane focus, splits, sidebars, workspaces, folding, toggling views and more), on top of Ox's defaults. To change them, create `.ox/keymap.toml`, by hand, with `config:open-keymap`, or with `keymap:import-obsidian`, which writes your Obsidian hotkeys into it:

```toml
[bindings]
"daily:prev" = ["Ctrl+Alt+S"]
"pane:focus-left" = ["Alt+H"]
"switcher:open" = ["Mod+O", "Mod+K Mod+O"]   # two bindings; the second is a two-chord sequence
"tab:close" = []                             # no hotkey (removes the default)
```

- A chord is modifiers and a key: `Ctrl+Shift+F`, `Alt+Enter`, `Mod+\`, `F2`. `Mod` is Ctrl on Linux and Windows and Cmd on macOS.
- A sequence is chords separated by spaces: `Mod+K Mod+O` means Ctrl+K, then Ctrl+O. The status bar shows the keys of a sequence you have started.
- Once `.ox/keymap.toml` exists, it replaces the Obsidian import; Ox's defaults still apply unless you unbind them.

When two commands claim the same keys, Ox says so on start; `keymap:show-conflicts` lists them. An Obsidian hotkey made on a Mac with both Ctrl and Cmd (Ctrl+Cmd+L) is plain Ctrl+L on Linux and Windows, where Mod is Ctrl; when such a hotkey clashes with one written for this computer (Ctrl+L, toggle checkbox), the one written for this computer wins.

Inside the editor, keys without Ctrl, Alt or Cmd go to the editor (and Vim). In a [terminal](terminal.md), Ctrl+letter goes to the terminal.

## vimrc

Ox reads `.ox/vimrc`, or `.obsidian.vimrc` if there is none (or the file the Obsidian vimrc plugin was set to use).

```vim
" .ox/vimrc
let mapleader = " "
set clipboard=unnamedplus            " yank and put use the system clipboard
nmap j gj
nmap k gk
imap jk <Esc>
exmap today daily:today              " :today runs an Ox command
exmap back obcommand app:go-back     " or an Obsidian command ID that Ox maps
nmap <leader>t :today<CR>
nmap <leader>f :ox switcher:open<CR>
```

Supported: `map`, `nmap`, `imap`, `vmap` and their `noremap` forms, `unmap`, `let mapleader`, `set clipboard=unnamed` or `unnamedplus`, and `exmap NAME COMMAND-ID` (or `exmap NAME obcommand OBSIDIAN-ID`). Without an `exmap`, `:ox command:id` runs any command. Lines Ox does not understand are reported when the vimrc loads.

`config:open-vimrc` opens the vimrc (creating `.ox/vimrc` if needed); saving it applies the change at once.
