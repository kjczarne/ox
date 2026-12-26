# Views and HTML

## Live preview, source and reading

Markdown notes open in **live preview**: formatting, links, tags, callouts, math, Mermaid diagrams, tables, images, embeds and checkboxes render in place. The lines your cursor or selection touches show their Markdown, so you always edit the source where you are. Rendered blocks (diagrams, task lists, queries, tables, HTML, embeds) show a `</>` button on hover that puts the cursor in their source. A table's cells can also be edited where they are, and a wide table scrolls sideways: see [Tables](tables.md).

In live preview:

- clicking a link follows it, and middle-click or Ctrl+click opens it in a new tab,
- clicking a tag searches for it,
- clicking a checkbox completes the task.

`view:toggle-source` (Ctrl+E) switches to plain Markdown and back. `view:toggle-reading` switches to **reading view**, where everything renders and the note cannot be edited. If you had Obsidian hotkeys for "Toggle source mode" and "Toggle reading view", they do the same here.

## Code blocks

A fenced code block shows the result instead of code when Ox knows its language:

| Language | Shows |
| --- | --- |
| `tasks` | A task list from a [Tasks query](tasks.md#the-tasks-block) |
| `query` | A table, list or task list from a [query](queries.md) |
| `timeline` | A [deadline timeline](timeline.md) |
| `mermaid` | A [diagram](#mermaid-diagrams) |
| `math`, `latex` | Display math |

Other languages are highlighted as code. Plugins can add languages; see [Settings and plugins](settings.md).

### Mermaid diagrams

The Mermaid plugin draws `mermaid` blocks. Settings → **Mermaid diagrams** chooses the theme (Ox's light or dark one unless set), the look (classic or hand-drawn) and what lays the boxes out (Dagre, or ELK for large flowcharts). Exports to HTML and PDF use the same settings, but never the dark theme. With the plugin off, the blocks show as code.

## HTML

HTML is a first-class note format. Two forms render:

- **`.html` notes** open rendered, with a button to edit the source (`view:toggle-source`). Their frontmatter goes in a YAML block inside the file, so it stays valid HTML:

  ```html
  <script type="application/yaml" id="frontmatter">
  tags: [report]
  date: 2026-11-27
  </script>
  ```

- **HTML blocks** inside Markdown notes, and `![[report.html]]` embeds.

Each renders in its own sandboxed frame, so its styles and scripts cannot affect Ox or each other. Frames load only when they scroll near the screen and are put away when you scroll on, and an unchanged block is never redrawn while you type elsewhere; a note with dozens of large HTML blocks stays fast.

**Scripts** in HTML do not run unless the HTML contains `<!-- ox:scripts -->` or the note's frontmatter has `scripts: true`. Even then they run sandboxed, in a frame that cannot reach your vault, the app or its session. Links in rendered HTML open in a new window.
