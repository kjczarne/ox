# Kanban boards

A Kanban board is a note of lists (To Do, Doing, Done) with cards in them. Ox reads and writes the format of the Obsidian Kanban plugin, so boards made there open as boards in Ox, and the other way round. A note with `kanban-plugin` in its frontmatter opens as a board; Ctrl+E (or **Markdown**) shows its text, and Ctrl+E again the board.

`kanban:new` makes a new board with To Do, In Progress and Done lists.

## Cards

Cards are the list items in the note: a card is a task (`- [ ] …`), with everything a task can have. So a card's due date, priority, tags and fields show on the card:

```markdown
## Doing

- [ ] Write the methods  [due:: 2026-12-05]  [assignee:: Ann] #paper
    - [x] figures
    - [ ] statistics
```

shows a card with its due date (coloured by how soon it is, as on the timeline), Ann's initials in Ann's colour, the tag, and its two sub-items. An `[estimate:: 4h]` shows as ⏱ 4h. The Kanban plugin's own date, `@{2026-12-05}`, also counts as the due date.

A card that waits for an open task ([Dependencies](tasks.md#dependencies)) shows **⛔ waiting**, with what it waits for on hover, and a card other open tasks wait for shows **blocks 2**. The IDs themselves are not shown.

- **Add:** **+ Add a card** at the foot of a list; type and press Enter (Shift+Enter for a new line, Esc to stop).
- **Edit:** double-click a card. Enter saves, Esc leaves it as it was.
- **Tick:** the checkbox completes the card as completing a task does: a done date in your task format, and the next card for a recurring task.
- **Move:** drag a card within a list or to another one. Moving it into a list marked complete ticks it; moving it out unticks it.
- **More:** the ⋯ button (or right-click) on a card: set or clear its due date (`2026-12-01`, `tomorrow`, `fri`, `+3d`), open the note it links to (here, in a new tab or to the right), or make a note from it, move it to another list, archive it, show it in the note's text, or delete it.

Middle-click a card to open the note it links to in a new tab.

**Who it is for.** With the [Team plugin](team.md) on, a card's ⋯ menu has *Assign to…*, and moving a card into a list named `Delegated` (the plugin's *Delegated list*) asks who it is for, then writes `[assignee:: …]` on it.

A [GitHub project](github.md#the-project-board) opens as a board too, with `github:open-board`: its lists are the project's Status options.

Making a note from a card uses the board's settings from the Kanban plugin: the new note's folder and template. The card then links to the note.

## Lists

- **Reorder:** drag a list by its name.
- **⋯ on a list** (or right-click its name): rename it, mark its cards complete, collapse it to a narrow strip, add a card at the top, move it, or delete it. Double-click a name to rename it.
- **+ List** adds a list at the end.

Lists collapsed in Obsidian stay collapsed in Ox, and the other way round.

## On the timeline

Cards with dates are tasks with dates, so they are on the [deadline timeline](timeline.md) with every other task; each card's bar shows its list. **Timeline** on the board (or `kanban:timeline`) opens the Deadlines tab beside the board, showing only this board's open cards, one lane per list. Drag a bar there to change a card's dates, and **Ctrl+click** it to come back to the card on the board, which is highlighted.

The board's filter box shows only the cards with some text; the archive (cards below `***` and `## Archive`) can be shown as a last list in the plugin's options.

## The file

Every change rewrites the note in the Kanban plugin's layout and saves it at once, so the board, the note's text, the task index and the timeline always agree. Opening a board does not change its file. Ox keeps the plugin's settings block at the end of the note (list widths, collapsed lists, metadata keys: properties of a card's linked note shown on the card).
