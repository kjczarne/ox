# Databases

A database shows notes as rows of a table or as cards, with their properties (frontmatter) as columns: all your recipes with cuisine and rating, every order with its target and status. Ox reads and writes the format of Obsidian Bases, so the same `.base` files work in Obsidian and in Ox.

## Opening and making one

- **A `.base` file** opens as its views. With more than one view, tabs at the top switch between them; the tab remembers the one you chose.
- `database:new` makes a `.base` file for the open note's folder, with a table and a cards view of its notes and the properties they use most as columns.
- **Edit** (or Ctrl+E) shows the base's YAML, to change its filters, columns and views; Ctrl+E again shows the views.

In a view:

- **Click a column's name** to sort by it, again to reverse, a third time to stop sorting by it. Shift+click sorts by one more column (a number after the arrow shows which comes first). Every change is saved as the view's `sort` at once, so the base opens the way you left it, in Obsidian too.
- **Group** groups the rows by one of the columns, and the arrow beside it reverses the groups' order; None stops grouping. This is saved as the view's `groupBy`.
- **Freeze** (tables) keeps the columns you tick in view as the table scrolls sideways, such as a note's name in a wide table. Frozen columns come first, in the view's order, with a shadow after the last one. This is saved as the view's `frozenColumns`, a key of Ox's own: Obsidian's Bases cannot freeze columns, and Obsidian leaves the key alone. `database:freeze-columns` opens the menu from the keyboard.
- **Filter** shows the rows with the text anywhere in them. It is not saved: the base's `filters` are, and you change them in its YAML.
- **Click a note's name** (or a card) to open it. Middle-click or Ctrl+click opens it in a new tab, Alt+click in a split.

Where a sort, grouping or frozen column is saved depends on where the view is: in the `.base` file for a file or an embed (`![[Books.base]]`), and in the note, inside its `base` block, for a block.

## Changing values

A property column's cells can be changed in the table, and the change is written to that note's frontmatter. Only that property's lines change; the rest of the note stays as it was.

- **Double-click a cell**, or click the ✎ that shows when you point at it. Enter or clicking elsewhere saves; Esc leaves it as it was. Emptying a cell removes the property from the note.
- **Checkbox** properties show a checkbox: click it.

The kind of field follows the property's type in Obsidian (**Settings → Properties**, stored in `.obsidian/types.json`), or, for a property without one, the values in the column: a number field, a date or date and time picker, or text. For a list (tags, aliases, a list property), type the items separated by commas: `fiction, [[Ann Lee]]`. A link is written as `[[Note]]`.

Columns of `file.` values and formulas are worked out, so they cannot be changed. Cards cannot be edited: switch to a table view.

## Inside a note

A `base` code block is a base written in the note, shown in place. `this` in it is the note:

````markdown
```base
filters:
  and:
    - file.inFolder("Projects")
    - status != "done"
views:
  - type: table
    name: Open projects
    order: [file.name, status, owner, due]
```
````

`![[Recipes.base]]` shows a `.base` file's first view in a note, and `![[Recipes.base#Cards]]` the view named Cards. `database:insert-block` inserts a block for the note's folder.

## The format

A base is YAML with up to four parts:

```yaml
filters:                      # which files: here, Markdown notes in Books
  and:
    - file.inFolder("Books")
    - file.ext == "md"
formulas:                     # computed columns
  age: 2026 - year
properties:                   # names to show for columns
  note.author:
    displayName: Author
views:
  - type: table
    name: Table
    order: [file.name, author, year, formula.age]   # the columns
    sort:
      - property: year
        direction: DESC
    columnSize:
      note.author: 180
  - type: cards
    name: Cards
    order: [file.name, author]
    image: cover                # a property with an image link, path or URL
    groupBy:
      property: author
      direction: ASC
```

| View key | Means |
| --- | --- |
| `type` | `table` or `cards` (other types show as a table) |
| `name` | The view's name, on its tab and after `#` in an embed |
| `filters` | More filters, for this view only (both the base's and the view's apply) |
| `order` | The columns, in order |
| `sort` | `property` and `direction` (`ASC` or `DESC`), one after another |
| `groupBy` | Rows in groups by a property, with a `direction` |
| `groupOrder` | Which groups to show, in this order |
| `limit` | At most this many rows |
| `columnSize` | Column widths in pixels |
| `frozenColumns` | Ox only: the columns that stay in view as the table scrolls sideways, by name as in `order` |
| `image`, `imageAspectRatio`, `imageFit`, `cardSize` | Cards: the cover image property, its shape, `cover` or `contain`, and the card width |

Without `filters`, a base covers every file in the vault, attachments included.

## Filters and formulas

A filter is an expression that is true for the files to show; `and`, `or` and `not` combine lists of them. Formulas use the same expressions. They follow JavaScript:

```text
file.inFolder("Recipes") && Rating >= 4
!domains.isEmpty()
file.hasTag("book") || file.hasLink("Reading list")
file.mtime > now() - "1 week"
price.toFixed(2) + " €"
if(due < today(), "late", "on time")
```

Names:

- **`status`**, `note.status` or `note["Prep-time (min)"]`: a note property. Links in properties (`"[[Ann Lee]]"`) are links, dates (`2026-11-28`) are dates.
- **`file.name`** (with its extension, as in Obsidian: `Pancakes.md`), `file.basename` (`Pancakes`), `file.path`, `file.folder`, `file.ext`, `file.size`, `file.mtime`, `file.ctime`, `file.tags`, `file.links`, `file.embeds`, `file.backlinks`, `file.properties`.
- **`formula.age`**: a formula.
- **`this`**: the base file itself, or the note a base is in or embedded in. `file.folder == this.file.folder` means "next to this base".

Functions:

| On | Functions |
| --- | --- |
| Anything | `if()`, `date()`, `duration()`, `now()`, `today()`, `number()`, `list()`, `link()`, `file()`, `image()`, `max()`, `min()`; `.isEmpty()`, `.isTruthy()`, `.isType()`, `.toString()` |
| Files | `.hasTag()`, `.hasLink()`, `.hasProperty()`, `.inFolder()`, `.asLink()` |
| Text | `.contains()`, `.containsAll()`, `.containsAny()`, `.startsWith()`, `.endsWith()`, `.lower()`, `.title()`, `.trim()`, `.replace()`, `.split()`, `.slice()`, `.repeat()`, `.reverse()`, `.length` |
| Numbers | `.abs()`, `.ceil()`, `.floor()`, `.round(digits)`, `.toFixed(digits)` |
| Dates | `.format("YYYY-MM-DD")`, `.date()`, `.time()`, `.relative()`, `.year`, `.month`, `.day`, `.hour`…; add or subtract durations such as `"1d"`, `"2 weeks"`, `"1M"` |
| Lists | `.contains()`, `.containsAll()`, `.containsAny()`, `.join()`, `.filter(value > 2)`, `.map(value * 2)`, `.reduce(acc + value, 0)`, `.sort()`, `.unique()`, `.flat()`, `.slice()`, `.reverse()`, `.length` |
| Regular expressions | `/^a/i.matches(text)`, and in `.replace()` and `.split()` |

A mistake in a filter or formula is shown above the view, naming the expression. A file whose filter cannot be worked out is left out, and a column whose formula cannot be is left empty.

## Not yet

Obsidian's list, map and Kanban view types, summary rows, and building filters with a form are not in Ox yet: views of those types show as tables, and filters are written as text, in the base's YAML.
