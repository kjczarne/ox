# Queries

A `query` block runs a Dataview-like query over the vault and shows a table, a list or a task list. It updates as notes change.

````markdown
```query
TABLE status, due, length(file.inlinks) AS "Backlinks"
FROM #project AND "Projects" AND -[[Archive]]
WHERE status != "done" AND due <= this.date + dur(2 weeks)
SORT due ASC
GROUP BY file.folder
LIMIT 20
```
````

## Parts of a query

| Part | Meaning |
| --- | --- |
| `TABLE [WITHOUT ID] a, b AS "Name"` | A table with these columns (and the note, unless `WITHOUT ID`) |
| `LIST [field]` | A list of notes, optionally with a value |
| `TASK` | Tasks, as a task list you can tick |
| `FROM` | `#tag`, `"folder"`, `[[note]]` (notes linking to it), `outgoing([[note]])`, combined with `and`, `or` and `-` (not) |
| `WHERE` | A condition |
| `SORT field [ASC\|DESC]` | Order |
| `GROUP BY field` | Groups with headings |
| `LIMIT n` | At most n results |

**Fields** are frontmatter keys, `key:: value` lines in the note, and `file.*`: `name`, `path`, `folder`, `link`, `mtime`, `day`, `tags`, `aliases`, `outlinks`, `inlinks`, `frontmatter`, `size`. In `TASK` queries, task fields are available too: `text`, `description`, `status`, `completed`, `checked`, `due`, `scheduled`, `start`, `completion`, `priority`, `tags`, `heading`, `line`, `urgency`, and `[key:: value]` fields on the task.

**`this`** is the note the query is in; `this.date` is its daily-note date or its frontmatter `date`.

**Functions:** `date()`, `dur()`, `contains()`, `icontains()`, `startswith()`, `endswith()`, `lower()`, `upper()`, `length()`, `default()`, `choice()`, `regextest()`, `replace()`, `split()`, `join()`, `round()`, `min()`, `max()`, `sum()`, `sort()`, `reverse()`, `dateformat()`, `link()`, `number()`, `string()`, `typeof()`.

Errors show in place of the result.

## Custom views

Add a line `VIEW` after the query and JavaScript after that, to draw the result yourself. The script runs in a sandboxed frame (it cannot reach your vault or Ox) and either returns an element or HTML text, or adds to `ox.root`.

| `ox.` | Is |
| --- | --- |
| `result`, `rows`, `tasks` | The query result, its rows, and the tasks among them (each with `path`, `line`, `description`, `status`, `due`, `scheduled`, `start`, `priority`, `tags` …) |
| `this` | The note the query is in |
| `today` | Today, as `YYYY-MM-DD` |
| `root` | The element to draw into |
| `open(path, line)` | Opens a note |
| `toggle(task)`, `edit(task)` | Completes or edits a task |
| `search(q)` | Opens search |
| `date(x)`, `days(a, b)`, `addDays(d, n)`, `iso(d)` | Date helpers |
| `el(tag, attrs, ...children)`, `css(text)` | DOM helpers |
| `clean(text)` | Task text without fields, links as plain text |

````markdown
```query
TASK WHERE !checked AND due SORT due
VIEW
const ul = ox.el("ul");
for (const t of ox.tasks) {
  ul.append(ox.el("li", { onclick: () => ox.open(t.path, t.line) }, `${ox.clean(t.description)} (${ox.days(ox.today, t.due)} days)`));
}
return ul;
```
````

The [example](examples/deadline-timeline-query.md) draws a full deadline timeline this way. For deadlines, the built-in [deadline timeline](timeline.md) does the same with less.
