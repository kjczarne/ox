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

In live preview, click a link to follow it, middle-click or Ctrl+click to open it in a new tab, and Alt+click to open it in a split. In source mode, Ctrl+click follows a link and middle-click opens it in a new tab. In the editor, Alt+Enter or `gf` follows the link under the cursor (`editor:follow-link-tab` and `editor:follow-link-split` for a new tab or split). `nav:back` and `nav:forward` (Ctrl+Alt+← and →) move through the tab's history.

A link to a note that does not exist is shown differently; following it creates the note, in the folder of the note you came from.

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

An embedded image opens in a tab of its own with a middle-click or Ctrl+click, or in a split with Alt+click. Right-click it for the rest: open it in a new tab or a split, open it with the default app for its type (on the desktop), reveal it in the file tree, or copy its path. An image in its own tab is fitted to the tab, shows its size above it, with *Open with default app* (`file:open-external`), and has the same menu. To put a new image into a note, paste it; see [Pasting images](editing.md#pasting-images).

## Renaming and moving

Rename a note with `file:rename` (F2) or `r` in the file tree; move it with `file:move`, `m` in the file tree, or by dragging it onto a folder. Ox rewrites every wikilink and Markdown link to it across the vault, so each still points where it did, keeping any heading, block or alias part. A bare `[[talk]]` that found `talk.qmd`, `talk.html` or a notebook stays bare. Quarto's `{{< include … >}}` paths are rewritten too. A note that changes on disk during the rename is left alone and reported. In the rename box only the name is selected, without its extension (other than `.md`), so typing a new name keeps it.

Renaming a folder moves everything in it and updates links the same way.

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
