# Citations

Ox cites references from your Zotero library. Citations show in notes as the citation style writes them, "(Smith & Jones, 2020, p. 3)", with the full reference when you hover. Exports format them with a bibliography, and agents look references up by key rather than inventing them.

## The library

Ox reads the library from one of two places:

- **Zotero's own database.** Ox finds Zotero's data folder as Zotero does (its profile's setting, else `~/Zotero`) and reads `zotero.sqlite` from a copy. It never opens Zotero's own file, so it works whether Zotero is running or not and cannot disturb it. Ox reads it again when Zotero changes it. The copy goes in a temporary folder (`ox-zotero-…` in `/tmp`) that Ox removes as soon as it has read it; a one-shot `ox` command reads the library only when it needs references, such as `ox export` with citations.
- **A file**, when `[citations] library` names one that exists: BibLaTeX or BibTeX (`.bib`), or CSL JSON (`.json`), in the vault or anywhere (`~/…`). Ox reads it again when it changes. A Zotero export kept up to date by Better BibTeX works, as does a file you keep by hand.

If the Citations plugin in Obsidian points to a library export, Ox uses the same path. When that file does not exist, Ox reads Zotero instead. `citations:reload` says where the library comes from and how many references it has.

### Citation keys

Each reference has a key, such as `smith2020` or `abramsonAccurateStructurePrediction2024`. From Zotero, Ox takes:

1. Better BibTeX's key, from its database in Zotero's data folder, even if Better BibTeX is no longer running;
2. else the item's own Citation Key field;
3. else a key made as Better BibTeX makes them by default: the first author's family name, three words of the title, and the year. If that key is taken, a letter follows (`…2024a`). The hover card says "key made by Ox".

A work that is in your own library and in a group library is cited from your own.

## Writing citations

Ox reads two ways of citing.

**Links to literature notes**, `[[@smith2020]]` or `[[@smith2020|GearNet]]`, as the Citations plugin inserts them. When the key is in the library, the link is also a citation. It shows as "(Smith & Jones, 2020)" (an alias comes first: "GearNet (Smith & Jones, 2020)"), and exports format it. It is still a link: it opens the literature note, shows in the note's backlinks, and is updated when the note is renamed. A link whose key is not in the library stays an ordinary link.

**Pandoc citations**, in square brackets:

| Written | Shows as (APA) |
| --- | --- |
| `[@smith2020]` | (Smith & Jones, 2020) |
| `[@smith2020, p. 12]` | (Smith & Jones, 2020, p. 12) |
| `[see @smith2020, chap. 3; also @doe2021]` | (see Smith & Jones, 2020, Chapter 3; also Doe, 2021) |
| `[-@smith2020]` | (2020), for "Smith and Jones (2020) say…" |

A locator after the key is read as Pandoc reads it: `p.`, `pp.`, `chap.`, `sec.`, `fig.`, `vol.`, `para.`, `l.`, and the like, or a bare number for a page. Other text after it is a suffix. Only citations in brackets count: a bare `@smith2020` is left alone, because it is easily an e-mail address or a mention. Citations in code, maths and comments are left alone too.

A Pandoc citation whose key is not in the library is underlined.

A key with one of Quarto's label prefixes, such as `[@fig-growth]` or `[@tbl-totals]`, is a [cross-reference](quarto.md#cross-references) to a figure or table in the note, not a citation.

### In the editor

- **Live preview and reading view** show each citation as the style writes it. The lines you are editing show what you typed.
- **Hover** over a citation to see the formatted reference, its abstract, and buttons to open (or make) its literature note and to show it in Zotero.
- **Click** a citation to open its literature note. Middle-click, or Ctrl+click, opens it in a new tab.
- **Completion:** typing `[@` offers references from the library, matching authors, title, year or key. `[[@` offers them as links to literature notes, including references that have no note yet.
- **Unknown keys** in Pandoc citations are underlined.

| Command | Does |
| --- | --- |
| `citations:insert` | Pick a reference and insert `[@key]`; inside a citation, add it there |
| `citations:open-note` | Open the literature note of the citation at the cursor, or of a reference you pick |
| `citations:open-in-zotero` | Show that reference in Zotero |
| `citations:reload` | Read the library again, and say where it comes from |

## Literature notes

A reference's literature note is `References/@smith2020.md`: the folder and name come from the Citations plugin's settings, or from `[citations] notes_folder` and `note_name`. Following a `[[@key]]` link to a note that does not exist yet, clicking a citation, or `citations:open-note` makes the note from the literature note template.

The template is `[citations] note_template` if you set one, else the Citations plugin's template, else a short one of Ox's. It gets the Citations plugin's variables:

| Variable | Is |
| --- | --- |
| `{{citekey}}` | The key |
| `{{title}}`, `{{titleShort}}` | The work's title, and the part before a colon |
| `{{authorString}}` | "Ann Smith, Bo Jones" |
| `{{year}}` | The year |
| `{{containerTitle}}` | The journal, book or proceedings it appeared in |
| `{{volume}}`, `{{issue}}`, `{{page}}` | Where in it |
| `{{publisher}}`, `{{publisherPlace}}` | Its publisher |
| `{{DOI}}`, `{{URL}}` | Its DOI and web address |
| `{{abstract}}` | The abstract |
| `{{type}}` | The CSL type (`article-journal`, `book`, …) |
| `{{zoteroSelectURI}}` | A link that shows the item in Zotero |

In a literature note template, `{{title}}` is the work's title, not the note's name. Ox's own placeholders (`{{date}}`, …) work as in other templates. A value written between double quotes, such as `title: "{{title}}"`, has its own quotes escaped, so the frontmatter stays valid. A template with [`ox-template: jinja`](daily.md#templates-with-logic) also gets `ref`, the whole reference (`{{ ref.authors }}`, `{{ ref.container }}`).

## Connections

A citation links to its literature note, when there is one:

- the note's **backlinks** list the notes that cite it, with the citation highlighted;
- the **graph** draws the link;
- [queries](queries.md) see it: `LIST FROM [[@smith2020]]` lists the notes citing it, and `file.inlinks` includes them.

## Exporting

**HTML and PDF** exports turn citations into formatted citations and add the references at the end, under "References". To put them somewhere else, write `[bibliography]` on a line of its own there.

**Markdown** exports turn `[[@key]]` links into Pandoc citations, `[@key]`, and write the cited references as CSL JSON beside the export (`Essay.json`). With the frontmatter kept, `bibliography: "Essay.json"` is added to it, so `pandoc Essay.md --citeproc` or Quarto formats them.

The export dialog's **Format citations** option, and `ox export --no-citations`, leave citations as written.

## Agents

Agents, in the [agent chat](agent-chat.md) and through [MCP](mcp.md), have two tools: `find_reference` searches the library, and `get_reference` gives one reference's details, its formatted form, its abstract and its literature note. They are told to cite by key and never to invent a reference.

## Settings

```toml
[citations]
library = ""              # a .bib or CSL JSON file; empty or missing: Zotero
zotero = ""               # Zotero's data folder; empty: find it; "off": never read Zotero
notes_folder = "References"   # where literature notes go
note_name = "@{{citekey}}"
note_template = ""        # empty: the Citations plugin's template
style = "apa"             # a style name, or a .csl file
locale = "en-US"
```

Ox has 80 styles by name, among them `apa`, `ieee`, `nature`, `chicago-author-date`, `harvard-cite-them-right`, `modern-language-association` and `vancouver`. A `.csl` file from the [Zotero Style Repository](https://www.zotero.org/styles) also works, including one in Zotero's `styles` folder. A dependent style uses its parent, if Ox has that parent by name. Numbered styles number citations in the order the note has them.
