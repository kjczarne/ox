# Editing and Vim

Notes are edited in CodeMirror. Vim mode is on if it was on in Obsidian; switch it in Settings → Editor (or `[editor] vim` in the [configuration](config.md)).

Edits save themselves a second after you stop typing (Settings → Editor → Autosave delay; 0 turns it off). `file:save` (Ctrl+S, or `:w`) saves at once. The status bar shows *unsaved*, *saved* or *conflict*.

## Vim

Everything the CodeMirror Vim mode supports works: motions, operators, text objects, registers, marks, macros, visual block mode, `:s`, `/` search. Ox adds:

| Keys | Does |
| --- | --- |
| `gf` | Follow the link under the cursor |
| `gF` | Open the link under the cursor in a new tab (also `Ctrl-w gf`, where Ctrl+W is not a hotkey) |
| `gt` / `gT` | Next / previous tab |
| `za` `zc` `zo` `zM` `zR` | Toggle, close and open the fold; fold all; unfold all |
| `Ctrl-w` then `h` `j` `k` `l` | Focus the pane to the left, below, above, right |
| `Ctrl-w` then `v` / `s` | Split right / down |
| `Ctrl-w` then `q` / `w` / `o` | Close the pane / next pane / close the other panes |
| `:w` `:wa` | Save, save all |
| `:q` `:wq` `:x` | Close the tab (saving first) |
| `:e name` | Open a note by name, creating it if it does not exist; `:e` alone reloads |
| `:sp` `:vs` | Split down / right |
| `:tabnew` `:bn` `:bp` | New tab, next tab, previous tab |
| `:ox command:id` | Run any Ox command |

Your vimrc can map keys to any Ox command; see [Hotkeys and vimrc](keys.md).

## Pasting images

Paste an image (a screenshot, or an image copied from a web page) into a note with Ctrl+V and Ox saves it in the vault and embeds it where the cursor is, as Obsidian does: the file is named `Pasted image 20261203101500.png` (the date and time, with ` 1`, ` 2` on the end if that name is taken), and the note gets `![[Pasted image 20261203101500.png]]`.

An image file copied in a file manager, such as GNOME Files, pastes the same way: Ox saves a copy of it, named as above with the file's own extension (`.jpg`, `.svg`). Copied files that are not images are left out, and a notice names them. A browser hands Ox the copied file itself. The desktop app reads it from the clipboard, as WebKitGTK does not hand a page the files that were copied.

The file goes where Obsidian's *Default location for new attachments* says (`attachmentFolderPath` in `.obsidian/app.json`), or `[files] attachment_folder` in the [configuration](config.md): the vault's root, the note's folder (`./`), a folder inside it (`./assets`), or a folder of its own (`Attachments`).

When what you copied has text as well as a picture of it, as cells copied from a spreadsheet do, the text is pasted and no image is saved.

With Vim on, paste in insert mode: in normal mode Ctrl+V starts a block selection, as in Vim.

## Completion

Typing `[[` offers notes and aliases as you type. After `[[note#` it offers that note's headings, and after `[[note#^` its block IDs. Choosing one inserts the link with the shortest unambiguous name.

Typing `#` and a letter offers tags, registered tags first; in frontmatter, keys and values come from the note's schema. See [Tags](tags.md) and [Frontmatter schemas](schemas.md).

## Folding

Headings and lists fold. Use the arrows in the gutter, `za` and friends in Vim, or `fold:toggle`, `fold:all` and `fold:unfold-all`.

## Extracting a heading

*Extract this heading into a new note* (`editor:extract-heading`) takes the section the cursor is in, subsections included, out of the note and leaves a link to the new note in its place. It asks for the name, with the heading's text filled in; the note goes where new notes go, unless you type a path. The notice has **Undo**.

- **The heading** becomes the new note's first line, as a level 1 heading, and those under it move up as much.
- **Links follow.** A link to the heading, to one below it or to a block in the section, `[[Trip#Packing]]`, points to the new note afterwards, whichever note it is in. Links in the section still lead where they did. Links in a [logbook](cli.md#logbooks) are left alone and reported.
- **Footnotes and comments** the section refers to go with it; a footnote that the rest of the note uses too is copied.
- **[Metadata](sections.md)** in a `meta` block becomes the new note's frontmatter. A section that is an event in a daily note is given its date.

It has no default hotkey; `note-composer:extract-heading` comes along when you import Obsidian's hotkeys.

## Other editing commands

| Command | Does |
| --- | --- |
| `editor:toggle-checkbox` (Ctrl+L) | Makes the line a task (`- [ ] `), or completes or reopens the task; on every selected line |
| `editor:insert-wikilink` | Wraps the selection in `[[ ]]` and opens completion |
| `editor:go-to-line` | Asks for a line number |
| `template:insert` | Inserts a template at the cursor; see [Daily notes and templates](daily.md) |
| `frontmatter:insert-required` | Adds the keys the note's schema requires |
| `timeline:insert-block` | Inserts a deadline timeline block |
