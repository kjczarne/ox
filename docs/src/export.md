# Exporting notes

`export:note` exports the open note (or [notebook](notebooks.md#exporting-with-outputs)) in one of four formats, to your Downloads folder (on Android, the phone's Download folder) unless you choose another:

| Format | For | What you get |
| --- | --- | --- |
| GitHub-Flavored Markdown | GitHub, GitLab, and most Markdown tools | `Note.md` with tables, task lists, strikethrough, GitHub alerts and `$…$` maths |
| CommonMark | Tools that follow the strict standard | `Note.md` in plain, portable Markdown |
| HTML | Reading in a browser, sending by email, publishing | `Note.html`, one self-contained file with images, typeset maths, diagrams and drawn task, query and timeline blocks in it |
| PDF | Printing and sharing | `Note.pdf`, the HTML page printed |

The dialog shows where the file will go and warns when it would replace one. `export:gfm`, `export:commonmark`, `export:html` and `export:pdf` export straight away with the plugin's options.

## What changes on the way out

Your note stays as it is; the exported file is plain Markdown or HTML that other tools understand:

| In the note | In the export |
| --- | --- |
| `[[Note]]`, `[[Note#Heading\|text]]` | A relative link, `[Note](Note.md)` or `[text](Folder/Note.md#heading)`. In HTML and PDF, which hold only this note, the text without a link. A link to a note that does not exist becomes its text. |
| `![[Note]]` on a line of its own | The embedded note's text (or the section, for `![[Note#Heading]]`), copied in, three levels deep at most |
| `![[photo.png\|300]]` | An image link (with its width); in HTML and PDF the image itself, inside the file |
| `> [!warning] Title` callouts | GitHub alerts (`> [!WARNING]`) where GitHub has one (note, tip, important, warning, caution, and the callout types like them), else a quote with the title in bold; in HTML, a coloured box |
| `==highlight==` | `<mark>highlight</mark>` |
| `%%comments%%` and block IDs (` ^abc123`) | Removed |
| [Comments](comments.md) (`==words==[^c1]` and their footnotes) | Left out, with the highlights they added, unless **Keep comments** is on: then footnotes with who wrote them |
| Task statuses such as `[/]` or `[-]` | `[ ]` or `[x]`, by the status's type |
| `tasks`, `query` and `timeline` blocks | Their results as of the export (a calendar in Markdown is a list of its days). In HTML and PDF they are drawn as they look in the note: the deadline timeline as its chart, tasks with their dates and links, query tables, and what a query's `VIEW` script draws. In Markdown they become task lists, tables and lists of deadlines. |
| Maths | Left as `$…$` in Markdown; typeset in HTML and PDF |
| Mermaid diagrams | Left as code in Markdown (GitHub draws them); drawn in HTML and PDF, while the Mermaid plugin is on |
| [Quarto's syntax](quarto.md#quartos-syntax-in-every-note): fenced divs, attributes, cross-references, shortcodes | Kept as written in Markdown, except that GitHub-flavoured exports make callout divs GitHub alerts. In HTML and PDF: divs and callouts as boxes, headings with their ids, numbered figure and table captions and equations, `@fig-growth` as a linked "Figure 1", and shortcodes drawn (`meta`, `kbd`, `video`, `pagebreak`, and those a plugin draws). `{{< include >}}` copies the file in, and `{{< embed >}}` a cell's outputs, in every format. |
| Code cells of a [notebook or a note that runs](notebooks.md#exporting-with-outputs), and `![[Analysis.ipynb#^label]]` | The cell's saved outputs after its code, `#\| echo`, `output` and `include` applied. HTML and PDF show them as Ox does (Plotly charts as pictures); Markdown has text in code blocks and images in a folder beside the export (`Note_files/`). |
| Frontmatter | Left out, unless **Keep the frontmatter** is on (Markdown formats) |
| A section's [metadata](sections.md) (a `meta` block under its heading) | Left out |
| [Depth tags](depth.md) (`{d2}`, `{sd3}`…`{e}`) | The note at the tab's depth (or the dialog's **Depth**, or `--depth`), tags removed; without a depth, all of it, tags removed |
| [Citations](citations.md): `[@key]`, and `[[@key]]` links to a reference in the library | In HTML and PDF, formatted in the citation style, with the references at the end (or at a `[bibliography]` line). In Markdown, Pandoc citations (`[@key]`), with the references as CSL JSON beside the export (`Note.json`) and named in the frontmatter if it is kept. |

Code blocks and inline code are never changed, except code blocks a plugin draws, which HTML and PDF show drawn.

Drawn blocks are pictures of the block at the moment of export: nothing in them can be clicked, ticked or dragged, and they do not update. They use the light theme's colours, whatever theme Ox is in.

## Options

| Option | Default |
| --- | --- |
| Copy embedded notes in | On |
| Query results instead of queries | On |
| Keep the frontmatter (Markdown) | Off |
| Note name as the title (HTML and PDF) | On |
| Format citations | On |
| Keep comments | Off |
| Export folder | Your Downloads folder; on Android, the phone's Download folder |

Set the defaults in Settings → Plugin options → Export, or under `[plugins.export]` in `.ox/config.toml`; the dialog can change them for one export.

## PDF

PDF export prints the HTML page with Chrome, Chromium, Edge or Brave, run in the background; set `OX_CHROME` to the browser's path if Ox does not find it. Without one, Ox opens the system's print dialog instead: choose **Save as PDF** there.

The page uses your text and code fonts and heading sizes from [Appearance](settings.md#appearance), and the light theme's accent colour.

## Other programs

To run Pandoc or another program on a note, with options kept in the note's frontmatter, see [Sending a note to a program](send-to.md).

## From the command line

`ox export` does the same without the app; see [Command line](cli.md#exporting). Without the app to draw them, its HTML and PDF show query blocks as lists and tables, as the Markdown formats do.
