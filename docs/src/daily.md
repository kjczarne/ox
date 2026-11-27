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

## Templates

Templates are notes in your templates folder (from Obsidian's Templates settings, or `[templates] folder`) and in `.ox/templates/`. `template:insert` picks one and inserts it at the cursor.

Placeholders:

| Placeholder | Becomes |
| --- | --- |
| `{{title}}` | The note's name |
| `{{date}}` | The date, in the templates date format (`YYYY-MM-DD` unless set) |
| `{{time}}` | The time, in the templates time format (`HH:mm` unless set) |
| `{{date:dddd, MMMM Do}}` | The date in another format (Moment.js tokens) |
| `{{date+1d}}`, `{{date-2w:YYYY-MM-DD}}` | A date before or after: `d` days, `w` weeks, `m` months, `y` years |

In a daily note, `{{date}}` is the note's day, not today, so creating next week's note gives next week's date. Other placeholders, including Templater's `<% … %>`, are left as they are.

```toml
[templates]
folder = "Templates"
date_format = "YYYY-MM-DD"
time_format = "HH:mm"
```
