# Tables

Ox reads and writes Markdown's pipe tables, as Obsidian does:

```markdown
| Item   | Qty | Note        |
| :----- | --: | ----------- |
| apples |  30 | red \| dark |
| pears  |   2 | ripe        |
```

The second line sets each column's alignment: `:---` left, `:---:` centered, `---:` right, and `---` the default.

## Wide tables

In live preview and reading view a table keeps its columns readable. Each column is as wide as its widest cell, up to a readable width; longer cells wrap. A table wider than the note scrolls sideways (with the scrollbar under it, Shift and the mouse wheel, or a sideways swipe on a touch screen) instead of squeezing its columns. The note around it keeps its width.

## Editing cells in place

In live preview, click a cell to edit it. That cell shows its Markdown (`**bold**`, `[[Note|alias]]`), and the rest of the table stays rendered. What you type goes into the note as you type it. Ox lines the table up again underneath, the way Obsidian's table editor does:

- a pipe at both ends of every row and a space either side of every cell;
- each column as wide as its widest cell, placed by the column's alignment (wide characters such as 日本語 count twice).

Only the lines that change are rewritten. A table nobody edits is left as it was written.

Clicking a link or a tag in a cell follows it, as anywhere in the note. From the keyboard, put the cursor in the table's text and run `table:edit` (**Edit table cells**) to edit the cell the cursor is in.

While a cell is being edited:

| Key | Does |
| --- | --- |
| Tab, Shift+Tab | The next or previous cell; Tab in the last cell adds a row |
| Enter | The cell below; in the last row, adds a row |
| Shift+Enter | A line break in the cell (`<br>`) |
| ↑, ↓ | The cell above or below; out of the table past its first or last row |
| ←, → | At the start or end of the cell's text, the previous or next cell |
| Escape | Back to the note: below the table, or to the cell's text if you came from there (with Vim, in Normal mode) |
| Ctrl+Z | Undo the typing in the cell |

A `|` typed in a cell is written as `\|`, so it stays in its cell. That includes a wikilink's alias: `[[Note\|alias]]`. Undo in the note (`u` with Vim, or Ctrl+Z) takes back the changes to the table.

Right-click a cell (or press and hold it, on a phone) to insert, delete or move rows and columns, set the column's alignment, or edit the table's source.

Reading view, embeds and source view never edit cells in place. In source view the table is plain text, and the commands below still work on it. A table with [depth tags](depth.md) in it (`{d2}` after a row, say) is not edited in place either: it shows its rows at the tab's depth, and a click on it puts the cursor in its text. To edit it cell by cell, open it in a tab of its own (below).

## A table in a tab of its own

The **▦** button at the top right of a rendered table (beside **</>**, *Edit source*; it shows when the pointer is over the table, and always on a touch screen), or `table:tab` with the cursor in the table, opens the table in a tab of its own: **Table · Note** (**Table 2 · Note** when the note has more than one). The *Table tab* plugin, on by default, gives it.

The tab shows the table as written, whatever depth the note is shown at:

- **Every row**, the ones tagged deeper too.
- **Each cell's Markdown tags**, `5{d3}` say, drawn dimmed, where they can be edited.
- **A Depth column**, in a note that uses depth tags, for the tag after a row: `| dates | 2 |{d2}` shows 2 there. Type a number to give the row a depth, or clear it for every depth. The tag is written after the row's closing pipe, where 3DMD reads it.

Click a cell, or press Enter, to edit it. What you type goes into the note as you type it, lined up as in place, and the note's own tabs follow. It is saved as typing in the note is, and Ox never writes over a version changed elsewhere without asking.

| Key | Does |
| --- | --- |
| Arrows, `h` `j` `k` `l` | Move between cells |
| Enter, `i`, `a`, F2 | Edit the cell (`i` with the caret at its start) |
| Tab, Shift+Tab | The next or previous cell; editing, Tab in the last cell adds a row |
| `g`, `G` | The first or last row |
| Shift+↑ ↓, `K` `J` | Move the row up or down. The header row stays at the top |
| Shift+← →, `H` `L` | Move the column, with its alignment, left or right |
| While editing: Enter, Shift+Enter, ↑ ↓ ← →, Escape | As in place; Escape stops editing and stays on the cell |
| Ctrl+Z or `u`; Ctrl+Shift+Z, Ctrl+Y or Ctrl+R | Undo or redo what was done in this tab |
| `m`, the Menu key or right-click | Insert, delete or move rows and columns, and align a column |
| `o` | Open the note at the table, beside the tab (Ctrl+click on the note's name: in a new tab) |

To move a row or a column further, drag it by its handle: the dots to the left of a row, or above a column. A line shows where it will go; Escape, before you let go, leaves it where it was. However far it goes, the move is one change to undo. A click or right-click on a handle (on a phone, a tap, or a finger held on it) opens the menu for that row or column.

The header row has no handle, as it stays the header. The Depth column has none either: it is the tag after each row, not one of the table's columns, so it always comes last.

The buttons above the table add and delete rows and columns, and undo and redo. The table commands below also work in the tab while it is the active one, at its current cell.

Tables in a quote or a list are not opened in a tab: their text is edited in the note.

## Commands

These work on the cell being edited, or on the table the cursor is in when you edit its text:

| Command | Does |
| --- | --- |
| `table:insert` | Inserts an empty table (a header and a row, two columns) and edits its first cell |
| `table:edit` | Edits the cell under the cursor in place (live preview); in a table's tab, its current cell |
| `table:tab` | Opens the table the cursor is in, in a tab of its own (*Table tab* plugin) |
| `table:format` | Lines up the table's text without changing anything else |
| `table:row-above`, `table:row-below`, `table:delete-row` | Rows. The header row stays where it is |
| `table:move-row-up`, `table:move-row-down` | Swap a row with its neighbour |
| `table:column-left`, `table:column-right`, `table:delete-column` | Columns. A table keeps at least one |
| `table:move-column-left`, `table:move-column-right` | Swap a column, with its alignment, with its neighbour |
| `table:align-left`, `table:align-center`, `table:align-right`, `table:align-none` | The column's alignment |

None has a default hotkey. Bind them in `.ox/keymap.toml`, or map them in your vimrc with `exmap` (see [Editing and Vim](editing.md)).

Each command also lines up the table, as editing a cell does.
