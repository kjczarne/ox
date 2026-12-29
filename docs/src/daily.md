# Daily notes and templates

## Daily notes

`daily:today` opens today's note, creating it from your daily template if it does not exist. `daily:prev` and `daily:next` go to the previous and next daily note that exists, including notes filed in subfolders by date.

Ox takes the folder, the file name format and the template from Obsidian's Daily Notes or Periodic Notes settings. To set them in Ox instead:

```toml
# .ox/config.toml
[daily]
folder = "Daily"
format = "YYYY-MM-DD"            # Moment.js tokens; may contain / for subfolders, e.g. YYYY/MM/YYYY-MM-DD
template = "Templates/Daily.md"
open_on_startup = true           # pin today's note on the left when the vault opens
```

With `open_on_startup`, a new vault opens with today's note pinned on the left. On later days, a pinned daily note moves forward to today when Ox starts.

A daily note's date is the date in its file name. Queries in the note can use it as `this.date`, so a template's queries need no date written into them; see [Queries](queries.md) and [Tasks](tasks.md).

## The calendar

The Calendar panel (below the file tree, by default) shows a month. Days that have a daily note show dots, more of them for longer notes (one per 250 words, up to five); days with [events](calendar.md) have a mark, today is in the accent colour, and the day of the note you have open is highlighted. ‹ and › change the month, **Today** comes back to this one, and the column on the left gives ISO week numbers.

Click a day to open its daily note in the active pane, in the tab you are on, just as following a link would; middle-click or Ctrl+click opens it in a new tab. A day without a note asks first, then creates it from the daily template. If the active pane is a pinned daily note, it moves to that day.

The calendar is a plugin. Its options: the first day of the week, week numbers, whether to ask before creating a note, and the words per dot; see the [configuration reference](config.md#plugins). `calendar:show` shows it.

## Templates

Templates are notes in your templates folder (from Obsidian's Templates settings, or `[templates] folder`) and in `.ox/templates/`. The Templates plugin uses them three ways:

- `template:insert` picks a template and inserts it at the cursor, replacing any selection.
- `template:new-note` picks a template, asks for a name and creates a note from it.
- **Folder templates:** a new note created in Ox in a folder that has a rule starts from that folder's template. Set the rules in the plugin's options, one per line, the most specific folder winning; `/` covers the whole vault:

  ```text
  Projects = Templates/Project Template
  Projects/Grants = Templates/Grant Template
  People = Templates/Person Template
  ```

Daily notes use the daily template, whatever the folder rules say.

Placeholders:

| Placeholder | Becomes |
| --- | --- |
| `{{title}}` | The note's name |
| `{{date}}` | The date, in the templates date format (`YYYY-MM-DD` unless set) |
| `{{time}}` | The time, in the templates time format (`HH:mm` unless set) |
| `{{date:dddd, MMMM Do}}` | The date in another format (Moment.js tokens) |
| `{{date+1d}}`, `{{date-2w:YYYY-MM-DD}}` | A date before or after: `d` days, `w` weeks, `m` months, `y` years |
| `{{yesterday}}`, `{{tomorrow}}` | The day before and after, also with a format: `[[{{yesterday}}]]` links to the previous daily note |
| `{{folder}}`, `{{path}}`, `{{filename}}` | Where the new note is: its folder, its path in the vault, its file name |
| `{{prompt:Who attended?}}` | Asks you when the template is used; `{{prompt:Who attended?\|the team}}` suggests an answer. The same question asked twice is asked once |
| `{{selection}}` | The text that was selected (when inserting) |
| `{{clipboard}}` | The clipboard's text |
| `{{meetings}}`, `{{meetings:3}}` | A heading for each of the day's meetings, of level 2 or the level given |
| `{{worklog}}`, `{{worklog:08:00-18:00}}`, `{{worklog:gaps}}` | The day's events as a list with their times ([below](#a-work-log)) |
| `{{cursor}}` | Where the cursor goes afterwards |

In a daily note, `{{date}}` is the note's day, not today, so creating next week's note gives next week's date. When Ox makes a note from a template by itself (a new daily note), a prompt takes its suggested answer, the cursor marker is dropped and the selection and clipboard are empty. Other placeholders, including Templater's `<% … %>`, are left as they are.

```toml
[templates]
folder = "Templates"
date_format = "YYYY-MM-DD"
time_format = "HH:mm"
```

### The day's meetings

`{{meetings}}` on a line of a daily template becomes a heading for each of the day's meetings, in order of time, ready for your notes:

```markdown
# {{date:dddd, D MMMM}}

{{meetings}}

## Work Log
```

Meetings are the [calendar's events](calendar.md) that have a time, repeating or not. All-day events and tasks do not count, nor do events with `[notes:: false]`. Those of a [subscribed calendar](calendar.md#notes-on-a-subscribed-meeting) count when its switch says so. On a day with none, the line goes. The headings are made once, with the note: for a meeting added later, run `events:add-sections`. A template with logic can lay them out differently with `events()`, below.

### A work log

`{{worklog}}` becomes a plain list of the day's events in the [calendar](calendar.md), in order of time:

```markdown
- 09:00 - 09:15 - Stand-up
- 14:00 - 15:00 - Weekly sync
```

- **The hours:** those of your working day (*Settings → Deadline timeline*, 8:00 to 18:00 at first). `{{worklog:07:00-20:00}}` gives others. An event partly in them is listed, with its own times.
- **Gaps:** `{{worklog:gaps}}` puts a line to fill in, `- ... - ... - ...`, wherever nothing is on between two events. Both together: `{{worklog:07:00-20:00, gaps}}`.
- **Every event with a time is in it,** also those with `[notes:: false]` and all those of your [subscribed calendars](calendar.md#calendars-from-outlook-google-and-elsewhere). All-day events and tasks are not. An event with no end gets the calendar's usual length.
- **It is written once,** when the note is made. Fill it in and change it as you like: the lines are text, and changing them moves nothing in the calendar. On a day with no events, the line goes.

## Templates with logic

A template with `ox-template: jinja` in its frontmatter is rendered with [Jinja](https://jinja.palletsprojects.com/en/stable/templates/) (by [MiniJinja](https://github.com/mitsuhiko/minijinja)). It can test, loop, reuse other templates and look things up in the vault. The key itself is left out of the new note, along with the frontmatter if the key was all it held. Templates without the key work as above, so templates written for other Obsidian plugins (the Citations plugin's `{{authorString}}`, for example) are untouched.

```jinja
---
ox-template: jinja
tags: [daily]
date: {{ date("YYYY-MM-DD") }}
---
# {{ title }}

{% set due = tasks("not done\ndue before tomorrow") %}
{% if due %}
## Due today
{% for t in due %}
- {{ t.link }} {{ t.description }}
{% endfor %}
{% endif %}

## Work Log
{{ cursor() }}
```

To upgrade a template, add the key: the placeholders above keep working inside a Jinja template (`{{date:YYYY}}`, `{{date+1d}}`, `{{prompt:Who?|me}}`, `{{cursor}}` and the rest).

### Syntax

`{{ … }}` prints a value, `{% … %}` is a statement (`if`, `for`, `set`, `include`, `macro`) and `{# … #}` is a comment. A line that holds only a statement leaves no blank line behind, so statements can sit on lines of their own. A statement at the end of a line of text takes that line's newline with it, so give each statement its own line. Text that should keep `{{` or `{%` as it is goes between `{% raw %}` and `{% endraw %}`.

Filters change a value: `{{ title | upper }}`, `{{ note("Alpha").status | default("none") }}`, `{{ files("Literature") | length }}`. Jinja's usual filters and tests are there; see [the template syntax](https://docs.rs/minijinja/latest/minijinja/syntax/index.html). Something missing prints as nothing, so `{{ note("Alpha").owner }}` is empty when Alpha has no owner.

`{% include "Header" %}` puts another template in; `{% import "Macros" as m %}` and `{% from "Macros" import row %}` reuse its macros. A name is looked for in the templates folder (as a path, then as a note name anywhere in the folder) and in `.ox/templates/`, and nowhere else.

### What a template can use

| Name | Gives |
| --- | --- |
| `title`, `path`, `folder`, `filename` | The new note's name, path, folder and file name |
| `date(format, offset)` | The note's date (a daily note's day, otherwise today), in a Moment.js format; `date("dddd")`, `date(offset="+1w")`, `date("YYYY-MM-DD", "-1d")`. Offsets add `d`ays, `w`eeks, `m`onths and `y`ears, and combine: `"+1m-1d"` |
| `time(format, offset)` | The time, in the templates time format unless given one |
| `today`, `now` | Today as `2026-11-28` and now as `2026-11-28T09:30`, whatever the note's date |
| `value \| date(format, offset)` | Formats a date written as text: `{{ t.due \| date("ddd D MMM") }}` |
| `prompt("Question", "default")` | Asks you; the same question asked twice is asked once |
| `choose(["Europe", "Asia"], default, question="Region")` | One of a list, picked in a list like the palette's; the default (else the first) comes first |
| `selection`, `clipboard` | The selected text (when inserting) and the clipboard's text (read only if the template uses it) |
| `cursor()` | Where the cursor goes afterwards |
| `this` | The note the template is for (its `headings`, `text`, `frontmatter`…): the note you are inserting into, or the new note |
| `note("Projects/Alpha")` | Another note, by path or by name as in a link. `.frontmatter`, `.title`, `.headings` (each with `level`, `text` and `line`), `.tags`, `.aliases`, `.text`, `.link`, `.name`, `.path`, `.folder`; any other name is a frontmatter field: `note("Alpha").status`. Printed, a note is a link to it |
| `files(folder="Literature", tag="paper")` | Notes in a folder (and below it) and/or with a tag (or a tag below it), sorted by path |
| `tasks("not done\ndue today")` | The tasks a [Tasks query](tasks.md) finds, as a `tasks` block would show them: `description`, `due`, `scheduled`, `start`, `done`, `priority`, `tags`, `status`, `path`, `line`, `link` (to its note) and `note` |
| `events()`, `events("2027-01-12")`, `events(offset="+1d")` | The [events](calendar.md) of the note's date, or of another: `title`, `start`, `end`, `date`, `end_date`, `all_day`, `notes` (false when it wants none), `tags`, `path`, `line`, `link` and `note`; `location`, and `calendar`, the name of the [calendar elsewhere](calendar.md#calendars-from-outlook-google-and-elsewhere) it is from (those have no `link` or `note`) |
| `meetings(level)` | What `{{meetings}}` gives |
| `worklog("07:00-20:00", gaps=true)` | What `{{worklog}}` gives; both can be left out |
| `query("TABLE status FROM #project")` | The rows of a [query](queries.md): each has `file` (the note), `link`, `path`, the columns by name (`r.status`), `cells` in order, and `task` for a TASK query |

`tasks()` runs as a `tasks` block in the new note would, so `this.date` in its query is a daily note's day. `tasks()` and `query()` read the vault as saved: Ox saves open notes first, unless autosave is off.

A heading for each meeting, with its times under it:

```jinja
{% for e in events() if e.notes and not e.all_day %}
## {{ e.title }}
*{{ e.start }} – {{ e.end }}*

{% endfor %}
```

Two Templater templates written in JavaScript become a few lines each:

```jinja
---
ox-template: jinja
---
{{ choose(["Northern America", "Europe", "Asia"], question="Region") }}
```

```jinja
---
ox-template: jinja
---
{% for h in this.headings %}
{{ "    " * (h.level - 1) }}- [[{{ this.name }}#{{ h.text }}|{{ h.text }}]]
{% endfor %}
```

Ox does not run Templater's `<% … %>` JavaScript, which would mean running code that can reach the whole vault; a Jinja template reaches only the names above.

### Questions and mistakes

Questions come one round at a time: a template asks what it meets, Ox renders it again with your answers, and an answer that leads to another `prompt()` asks that one next. Cancelling a question uses nothing. When Ox makes a note on its own (a new daily note), each question takes its default and the cursor marker goes.

A template is rendered in full before any note is made. A mistake shows a notice naming the template and line (`Templates/Daily.md, line 12: filter uper is unknown`) and makes no note; a daily note whose template has a mistake is not created until the template is fixed. A template that loops over too much is stopped.

An agent such as Claude Code can make a note from a template too, with `new_note_from_template` ([Claude Code and MCP](mcp.md)): it gets the template's questions back first, and answers them, or takes their defaults, on its second call.

To try a template from the command line: `ox rpc template.render '{"template": "Templates/Daily.md", "path": "Daily/2026-11-28.md", "interactive": false}'`.
