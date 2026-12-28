# Links, embeds and renames

## Links

Ox understands the links Obsidian writes:

| Link | Goes to |
| --- | --- |
| `[[Alpha]]` | The note named Alpha, wherever it is |
| `[[Projects/Alpha]]` | A note by path, when names are ambiguous |
| `[[Alpha#Plans]]` | A heading in Alpha |
| `[[Alpha#^block-1]]` | A block marked `^block-1` |
| `[[Alpha\|the plan]]` | Alpha, shown as "the plan" |
| `[text](Projects/Alpha.md)` | A Markdown link, relative to the note |
| `[[report.html]]` | An HTML note |
| `[[analysis.ipynb]]` | A [notebook](notebooks.md) (`[[analysis]]` also finds it when there is no `analysis.md`) |
| `[[survey]]` | `survey.3dmd`, a [depth-tagged note](depth.md), when there is no `survey.md` |
| `[[talk.qmd]]` | A [Quarto document](quarto.md) (`[[talk]]` also finds it when there is no `talk.md`) |

In live preview, click a link to follow it, middle-click or Ctrl+click to open it in a new tab, and Alt+click to open it in a split. In source mode, and on the line you are editing, where a link shows its source, middle-click or Ctrl+click opens it in a new tab and Ctrl+Alt+click in a split. In the editor, Alt+Enter or `gf` follows the link under the cursor, and `gF` opens it in a new tab (`editor:follow-link-tab`; `editor:follow-link-split`, Ctrl+Alt+Enter, for a split).

Right-click a link to open it, open it in a new tab or a split, or copy it. A web link's menu opens it or copies its address. Where text is selected under the mouse, the usual menu shows instead, to copy or cut it. On a Kanban board, right-clicking a card shows the card's own menu.

`nav:back` and `nav:forward` (Ctrl+Alt+← and →) move through the tab's history.

A link to a note that does not exist is shown differently; following it creates the note, in the folder of the note you came from.

### Links by ID

A note can carry an ID in its frontmatter, as a Zettelkasten note or a logbook's record does. Name the key in the [configuration](config.md#links), and `[[ID]]` goes to the note with that ID wherever it is, before any note of that name:

```toml
[links]
id_key = "id"
```

```markdown
---
id: SMP-01JD7
title: Sample B7
---
```

With that set:

- **The switcher** (Ctrl+O) finds the note by its ID as well as by its name, aliases and title.
- **`[[` completion** writes `[[SMP-01JD7|Sample B7]]`, so the link reads well and keeps working whatever the note is called later.
- **Live preview** shows a link by ID by its own text, or, without one, by the note's title (or name); the ID shows on hover.
- **A rename or move never rewrites a link by ID.**

In a vault with a [logbook](logbook.md), `id` is the ID key without being named, unless `id_key` names another, so a link to a record by its ID works from any note. A record's title, there and in the switcher, is its `label`.

### Links in the frontmatter

As in Obsidian, a wikilink in a frontmatter value is a link: `up: "[[Projects]]"`, or a list of them. It counts for backlinks, the graph and unresolved links, and a rename rewrites it. Write it in quotes, as YAML needs.

A frontmatter key can also hold IDs without brackets (`derived_from: [SMP-01JD6]`). List such keys in the configuration, and each value that is a note's ID is a link to that note:

```toml
[links]
id_key = "id"
property_keys = ["derived_from", "subjects"]
```

In a vault with a logbook, the keys by which records refer to each other (`subjects`, `derived_from`, `produces`, `produced_by`, `supersedes`, `protocol`) are such keys as well, beside those listed.

A link in the frontmatter has its key as its type. The backlinks panel groups links by type, and the local graph can be limited to some types; see [Backlinks, graph and tags](connections.md).

### Links out of the vault

A link to a web page (`[text](https://…)`, or an address written out) opens in your browser, and so does one in an HTML note or a query view. A `mailto:` link opens your mail app, and a `zotero://` link opens the item in Zotero. Ox stays as it was.

| | Opens in |
| --- | --- |
| App window, browser | A new browser tab (the browser may ask before it opens Zotero or the mail app) |
| Desktop app | Your default browser, mail app or Zotero |
| Android | The phone's browser or mail app; a `zotero://` link does nothing without an app for it. Links inside HTML notes and query views do not open yet |

Other kinds of link, `file:` among them, are not opened from a note, so clicking one cannot start a program.

## Embeds

| Embed | Shows |
| --- | --- |
| `![[Alpha]]` | The whole note |
| `![[Alpha#Plans]]` | One section |
| `![[Alpha#^block-1]]` | One block |
| `![[diagram.png]]`, `![[diagram.png\|300]]` | An image, optionally at a width |
| `![[report.html]]` | An HTML note, in a sandboxed frame |
| `{{< include _intro.qmd >}}` | A file, by its path relative to the note (Quarto's [include](quarto.md#shortcodes)) |

Embedded notes can embed others, up to three levels deep.

A sound (`![[word.mp3]]`; also `.ogg`, `.opus`, `.wav`, `.m4a`, `.flac`) shows a player.

An embedded image opens in a tab of its own with a middle-click or Ctrl+click, or in a split with Alt+click. Right-click it for the rest: open it in a new tab or a split, open it with the default app for its type (on the desktop), reveal it in the file tree, or copy its path. An image in its own tab is fitted to the tab, shows its size above it, with *Open with default app* (`file:open-external`), and has the same menu. To put a new image into a note, paste it; see [Pasting images](editing.md#pasting-images).

## Renaming and moving

Rename a note with `file:rename` (F2) or `r` in the file tree; move it with `file:move`, `m` in the file tree, or by dragging it onto a folder. Ox rewrites every wikilink and Markdown link to it across the vault, so each still points where it did, keeping any heading, block or alias part. A bare `[[talk]]` that found `talk.qmd`, `talk.html` or a notebook stays bare. Quarto's `{{< include … >}}` paths are rewritten too. A note that changes on disk during the rename is left alone and reported. In the rename box only the name is selected, without its extension (other than `.md`), so typing a new name keeps it.

Renaming a folder moves everything in it and updates links the same way.

### Sealed notes

Some notes are sealed: a logbook's sealed entries, for instance, which keep what was recorded as it was. A sealed note opens read-only, with a line at the top saying why, and Ox refuses any save that would change it, whichever way it comes: the editor, a database cell, an agent or the command line. Some notes also have locked frontmatter keys: those lines are shaded and cannot be edited.

Because a rename rewrites links, Ox refuses one that would change a link in a sealed note, and leaves everything as it was:

- **Renaming** a note that a sealed note links to by name is refused. The notice offers to add the new name to the note's `aliases` instead: the switcher and `[[` completion then find the note by that name too, and new links can read `[[Old name|New name]]`.
- **Moving** a note to another folder goes ahead, since a link by name still finds it. The rare move that would make such a link find another note of the same name is refused, and the notice names that note.
- **Moving to the trash** is refused while a sealed note links to the note, by name or by ID, since the link would point at nothing. Move it to another folder instead.
- **Links by ID** never change, so they never stand in the way of a rename or a move.

A folder is renamed or trashed only if every note in it could be.

## The file tree

Open the file tree with Ctrl+Shift+E (`filetree:focus`). With it focused:

| Keys | Does |
| --- | --- |
| `j` / `k` | Move down / up |
| `h` / `l` | Collapse / expand |
| Enter or `o` | Open |
| `s` / `t` | Open in a split / in a new tab |
| `n` / `N` | New note / new folder |
| `r` / `m` / `d` | Rename / move / move to trash |
| `y` | Copy the path |
| `/` | Filter |
| Esc | Back to the editor |

`file:reveal` shows the active note in the tree. On the desktop, a file's right-click menu also has *Open with default app*, for images, PDFs and other files Ox does not edit.
