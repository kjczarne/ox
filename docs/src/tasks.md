# Tasks

A task is any list item with a checkbox, including inside callouts:

```markdown
- [ ] Book movers #todo/later  [due:: 2026-12-01]  [priority:: high]
- [x] Pay rent  [due:: 2026-11-01]  [completion:: 2026-11-01]
1. [/] Draft the aims page  📅 2026-11-30 ⏫
```

Ox reads task fields in both formats the Obsidian Tasks plugin writes:

| Field | Dataview format | Emoji format |
| --- | --- | --- |
| Due | `[due:: 2026-12-01]` | `📅 2026-12-01` |
| Scheduled | `[scheduled:: …]` | `⏳ …` |
| Start | `[start:: …]` | `🛫 …` |
| Created | `[created:: …]` | `➕ …` |
| Done | `[completion:: …]` | `✅ …` |
| Cancelled | `[cancelled:: …]` | `❌ …` |
| Priority | `[priority:: high]` | `🔺` `⏫` `🔼` `🔽` `⏬` |
| Recurrence | `[repeat:: every week]` | `🔁 every week` |
| ID, depends on | `[id:: a1]`, `[dependsOn:: a1]` | `🆔 a1`, `⛔ a1` |
| Reminder (Ox's own) | `[remind:: 2026-12-10 09:00]` | the same |
| Assignees (Ox's own) | `[assignee:: Jane Doe, Sam]` | the same |
| Estimate (Ox's own) | `[estimate:: 4h]` | the same |

The reminder, assignees and estimate are Ox's: see [Reminders](reminders.md) and [Team planning](team.md). Other apps keep them as text. Any other `[key:: value]` on a task line is kept as a field, shown as a chip in task lists.

On [Kanban boards](kanban.md), a card's date written the Kanban plugin's way, `@{2026-12-01}`, counts as its due date when it has none of the above, and changing the due date changes it where it is.

When Ox changes a task, it keeps the format the line already uses. New fields use the format set in the Tasks plugin (or `[tasks] format`).

Statuses beyond `[ ]` and `[x]` (such as `[/]` in progress or `[-]` cancelled) come from the Tasks plugin's settings, including what each one becomes when clicked; you can also set them in the [configuration](config.md#tasks).

## Completing, rescheduling and editing

In live preview and in any task list:

- **Click the checkbox** to complete a task. Ox adds the done date, and a recurring task gets its next occurrence on a new line above it (below, with `recurrence_on_next_line`).
- **Ctrl+L** (`editor:toggle-checkbox`, as in Obsidian) does the same in the editor, for the line the cursor is on or every line of the selection. On a line that is not a task yet it adds a checkbox: `Buy milk` becomes `- [ ] Buy milk`, and the list item `- bread` becomes `- [ ] bread`.
- **⏩** moves the due (or scheduled) date: type `tomorrow`, `+3d`, `-1d`, `2w`, `fri` or a date.
- **✎** opens the task editor.

The **task editor** has fields for the description, status, priority, recurrence, the start, scheduled and due dates, a reminder, an estimate and the assignees (with everyone in [People](team.md#people) to pick from), and shows the exact line it will write. A task from [GitHub](github.md) is edited the same way, and its changes are pushed. Dates accept `2026-12-01`, `today`, `tomorrow`, `+3d`, `-1d`, `2w` and weekday names. The reminder takes a time as well: `tomorrow 9am`, `2h`, `2026-12-10 09:00` ([Reminders](reminders.md#setting-a-reminder)). Enter saves; Esc cancels.

Changes from a task list are written to the task's own note, and every task list updates. If the line changed since the list was drawn, Ox tells you instead of overwriting it.

## The tasks block

A `tasks` code block lists tasks from the whole vault, using the Tasks plugin's query language, one statement per line:

````markdown
```tasks
not done
due on or before in 2 weeks
path does not include Archive
sort by due
group by filename
```
````

| Kind | Statements |
| --- | --- |
| Status | `done`, `not done`, `status.type is …`, `is recurring`, `is blocked`, `is blocking`, `exclude sub-items` |
| Dates | `due`, `scheduled`, `starts`, `done`, `created`, `cancelled`, `happens` with `on`, `before`, `after`, `on or before`, `on or after`, `in`; `has … date`, `no … date`; `has reminder`, `no reminder` (Ox's own) |
| Date values | `2026-11-27`, a range of two dates, `today`, `tomorrow`, `in 2 weeks`, `3 days ago`, `next week`, `this month`, `next monday`, and `this.date`, the date of the note the block is in |
| Text | `path`, `filename`, `folder`, `root`, `description`, `heading`, `status.name`, `recurrence` with `includes`, `does not include`, `regex matches`; `tags include …` (a parent tag includes its children); `priority is above medium` |
| People and fields (Ox's own) | `assignee is …` (or `is me`), `assignee in team …`, `has assignee`, `no assignee`; `estimate above 4h`, `has estimate`, `no estimate`; `field project is …`, `has field project`; see [Team planning](team.md#assignees-and-estimates) |
| Sources (Ox's own) | `source is github:an-org/5`, `source includes github`, `source is any`; without one, only notes' tasks; see [GitHub Projects](github.md#in-queries) |
| Logic | `(a) AND (b)`, `OR`, `XOR`, `NOT`, nested |
| Output | `sort by …` and `group by …` (with `reverse`; also by `assignee`, `estimate`, `source` and `field <key>`), `limit`, `limit groups`, `show tree`, `hide …` and `show …` (also `hide reminder`), `short mode`, `explain`, `preset name`, `{{query.file.path}}` and the other placeholders |

Results sort like the Tasks plugin, by its urgency score, unless you sort them. A statement Ox does not understand shows an error in place of the list. `filter by function` supports only `task.status.symbol === 'x'` and `task.file.folder === query.file.folder`.

Presets come from the Tasks plugin's settings; the built-in ones (`this_file`, `this_folder`, `hide_date_fields` and others) are always there.
