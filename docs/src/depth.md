# Depth (3DMD)

[3DMarkdown](https://github.com/kjczarne/3dmd) (3DMD) gives a note a depth axis. You write at full detail and tag what belongs to deeper levels; Ox then shows the note at any level of detail, and exports it or lets agents read it at that level. One note can be the one-line summary, the update for a meeting and the full methods at once.

The tags are plain text, so the note stays ordinary Markdown. Ox follows the spec (version 1.0): `.md` and `.3dmd` files work the same, and a `.3dmd` file is a note like any other.

## Tags

| Tag | Gives depth N to |
| --- | --- |
| `{d2}` or `{depth=2}` on a line of its own | The block after it (a paragraph, list, table or code block) |
| `{sd2}` … `{e}` (or `{start depth=2}` … `{end}`) on lines of their own | Every block between them. A `{d3}` before one of them gives that block depth 3 instead. |
| Text`{d3}` | The text before the tag, back to the previous tag or the start of its paragraph, list item, heading or table row. A paragraph's earlier lines are included; the items before it in a list are not |
| `{sd3}`text`{e}` within text | The text between them; it may run on across paragraphs, and spans nest |

Untagged content always shows. Inline tags and spans work inside a tagged block or span as well: that text shows only when both depths allow it. Code (fenced blocks and `inline code`) and maths (`$…$` and `$$…$$`) are never read for tags, so `$\mathrm{e}^x$` stays as it is.

Tagging one item of a list, one row of a table or the text under a heading hides only that:

```markdown
- LST-07: period 3.4 d
- LST-11: period 1.9 d{d2}
- LST-19: period 5.7 d
```

At depth 1 this shows the first and last items.

```markdown
## Results

LST-07, LST-11 and LST-14 were selected for follow-up.{d1} Two were close calls.{d3}

{d2}
Key metrics are below. LST-07 is flagged for its period near the 1-day alias.

{sd4}
Raw notes from the night.

More raw notes.
{e}
```

At depth 1 this reads "LST-07, LST-11 and LST-14 were selected for follow-up."; at depth 2 the key metrics join it; at depth 4, everything.

## Showing a note at a depth

When a note has depth tags, the status bar shows its depth: **Depth: all**, or **Depth: 2 of 4** (the note's deepest level is 4). Click it, or press Alt+D (`depth:set`), to pick a depth: depth 1 and the levels the note's tags use. Untagged text shows at every depth, so depth 1 is always there, even in a note tagged only `{d2}` and `{d3}`; there it shows the untagged text alone. The export dialog offers the same depths.

At a depth, in live preview and reading view:

- Blocks tagged deeper are hidden, with a thin **⋯ N lines deeper** marker in their place; click it to show those lines.
- Text tagged deeper is hidden within its line, and the tags themselves are hidden.
- A rendered [table](tables.md) shows only the rows the depth shows, and its cells leave out the text tagged deeper. Its tags are never drawn in it, at **all** either. A table with tags in it is not edited cell by cell in place: click it to edit its text, where the tags are, or open it in [a tab of its own](tables.md#a-table-in-a-tab-of-its-own) (the **▦** button, or `table:tab`), which shows every row with its tags and edits them cell by cell. A tag after a row stays after it when the table is lined up.
- The lines your cursor is on show their source, with what would be hidden dimmed, so you never edit hidden text without seeing it.

At **all**, and in source view, everything shows, with the tags dimmed.

| Command | Does |
| --- | --- |
| `depth:set` (Alt+D) | Pick a depth |
| `depth:deeper`, `depth:shallower` | One level more or less detail |
| `depth:all` | All of the note |
| `depth:repair` | Render at this depth into a new note, and smooth it with the agent (below) |

The depth belongs to the tab: two tabs can show the same note at different depths, and the workspace remembers each. A tab that moves on to another note shows all of it.

## Exporting, agents and search

- **Export** follows the tab: exporting a note shown at depth 2 exports depth 2. The export dialog has a **Depth** choice for notes with tags. Without a depth, a note with tags is exported whole, with its tags removed. `ox export Note --depth 2` does the same from the command line.
- **Agents** read at a depth: `read_note` (over MCP, and in the agent chat) takes `depth`, so an agent can read the summary first and go deeper where it needs to.
- **Search** finds text at every depth; the lines it shows leave the tags out.

## Smoothing a note at a depth

Dropping detail can leave abrupt transitions, as the spec notes. `depth:repair` renders the note at the tab's depth into a new note beside it (`Report (depth 2).md`), opens it beside the note, and puts a request in the [agent chat](agent-chat.md) to smooth the transitions without adding information. You send it, and the agent asks before it rewrites the new note. The original note is never changed.

## How Ox reads the tags

Ox renders depth as the reference implementation, `threedmd` 1.0, does: its tests compare Ox's output with the reference's on the spec's examples and the reference's own test cases. The depth view in the editor follows the same rules, a line at a time.
