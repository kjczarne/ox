# Search and replace

Ctrl+Shift+F (`search:open`) opens search in the left sidebar, with the selected text if there is any. Results update as you type and show the matching lines; click a line to open the note there, or middle-click (or Ctrl+click) it for a new tab.

Words match anywhere in a word (`ggle` finds "toggle"), and all words must appear. Ranking comes from the full-text index in `.ox/index.sqlite`, which Ox keeps up to date as notes change.

| Query | Finds notes |
| --- | --- |
| `budget review` | Containing both words |
| `"budget review"` | Containing the phrase |
| `budget -draft` | Containing "budget" but not "draft" |
| `tag:#todo` | Tagged `#todo` or a tag under it (`#todo/later`) |
| `path:Projects` | Under a folder (or with the text in their path) |
| `file:alpha` | Whose file name contains "alpha" |
| `kind:html` | Of a kind: `markdown` (all Markdown notes, `.qmd` included), `qmd` (Quarto documents only), `html`, `notebook` |
| `status=active` | Whose frontmatter or `key:: value` field `status` is `active` |

Filters combine with words: `tag:#project kind:html budget`.

HTML notes are searched by their text, without tags, scripts or styles. [Notebooks](notebooks.md) are searched by their cells and the text of their outputs; a hit in an output is marked **output**, and `search-outputs: false` in a notebook's frontmatter leaves its outputs out.

## Replace

Click **Replace** in the search pane to replace text in every note the search found:

1. Enter what to find and what to put instead. Tick **Regex** for a regular expression (with `$1` for groups) and **Match case** to match case.
2. **Preview** counts the replacements in each note.
3. **Replace all** asks for confirmation, then writes the notes.

Notes you have open reload with the change, or merge it with your unsaved edits (see [Changes from outside Ox](external-edits.md)).

## From the command line

`ox search QUERY -v VAULT` runs the same search and prints the matches; `ox find QUERY` searches names like the quick switcher. See [Command line](cli.md).
