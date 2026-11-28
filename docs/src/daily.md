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

The Calendar panel (below the file tree, by default) shows a month. Days that have a daily note show dots, more of them for longer notes (one per 250 words, up to five); today is in the accent colour, and the day of the note you have open is highlighted. ‹ and › change the month, **Today** comes back to this one, and the column on the left gives ISO week numbers.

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
| `{{cursor}}` | Where the cursor goes afterwards |

In a daily note, `{{date}}` is the note's day, not today, so creating next week's note gives next week's date. When Ox makes a note from a template by itself (a new daily note), a prompt takes its suggested answer, the cursor marker is dropped and the selection and clipboard are empty. Other placeholders, including Templater's `<% … %>`, are left as they are.

```toml
[templates]
folder = "Templates"
date_format = "YYYY-MM-DD"
time_format = "HH:mm"
```
