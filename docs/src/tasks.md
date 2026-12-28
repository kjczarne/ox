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
| Scheduled | `[scheduled:: …]`, or from another date: `[scheduled:: due-2d]` | `⏳ …`, `⏳ due-2d` |
| Start | `[start:: …]`, or from another date: `[start:: due-1w]` | `🛫 …`, `🛫 due-1w` |
| Created | `[created:: …]` | `➕ …` |
| Done | `[completion:: …]` | `✅ …` |
| Cancelled | `[cancelled:: …]` | `❌ …` |
| Priority | `[priority:: high]` | `🔺` `⏫` `🔼` `🔽` `⏬` |
| Recurrence | `[repeat:: every week]` | `🔁 every week` |
| ID, depends on | `[id:: a1]`, `[dependsOn:: a1]` | `🆔 a1`, `⛔ a1` |
| Reminder (Ox's own) | `[remind:: 2026-12-10 09:00]`, or from the task's date: `[remind:: due-2d]` | the same |
| Assignees (Ox's own) | `[assignee:: Jane Doe, Sam]` | the same |
| Estimate (Ox's own) | `[estimate:: 4h]` | the same |

The reminder, assignees and estimate are Ox's: see [Reminders](reminders.md) and [Team planning](team.md). Other apps keep them as text. Any other `[key:: value]` on a task line is kept as a field, shown as a chip in task lists.

On [Kanban boards](kanban.md), a card's date written the Kanban plugin's way, `@{2026-12-01}`, counts as its due date when it has none of the above, and changing the due date changes it where it is.

When Ox changes a task, it keeps the format the line already uses. New fields use the format set in the Tasks plugin (or `[tasks] format`).

Statuses beyond `[ ]` and `[x]` (such as `[/]` in progress or `[-]` cancelled) come from the Tasks plugin's settings, including what each one becomes when clicked; you can also set them in the [configuration](config.md#tasks).

### Dates counted from another date

A scheduled or start date can be counted from another of the task's dates, as a [reminder](reminders.md#a-time-from-the-tasks-own-date) can:

```markdown
- [ ] Renew the passport [due:: 2027-03-01] [scheduled:: due-2w] [start:: scheduled-3d]
- [ ] Pay rent 🔁 every month 🛫 due-5d 📅 2027-01-01
```

- **It stands for the day it comes to** everywhere: in queries, on the timeline, on Kanban boards and for reminders. Task lists show that day, with the rule in its tooltip.
- **It follows the date it is counted from.** Move the due date and the others move with it. Moving the whole task, or completing a recurring one, keeps the rule as written.
- **Setting the date itself,** such as dragging the start of its bar on the timeline, puts a fixed date in place of the rule.
- **The forms** are a reminder's, without a time: `due-2d`, `due+1d`, `due-1w`, `start+3d`, `due` alone. After an emoji the offset is needed: `🛫 due+0d`. The task editor also takes `2 days before due`.
- **If the task has no such date,** it has no scheduled or start date either: task lists show the rule crossed out.
- The due date itself is always a fixed date.

This is Ox's own: Obsidian's Tasks plugin does not read such a date.

## Completing, rescheduling and editing

In live preview and in any task list:

- **Click the checkbox** to complete a task. Ox adds the done date, and a recurring task gets its next occurrence on a new line above it (below, with `recurrence_on_next_line`).
- **Ctrl+L** (`editor:toggle-checkbox`, as in Obsidian) does the same in the editor, for the line the cursor is on or every line of the selection. On a line that is not a task yet it adds a checkbox: `Buy milk` becomes `- [ ] Buy milk`, and the list item `- bread` becomes `- [ ] bread`.
- **⏩** moves the due (or scheduled) date: type `tomorrow`, `+3d`, `-1d`, `2w`, `fri` or a date.
- **✎** opens the task editor.

The **task editor** has fields for the description, status, priority, recurrence, the start, scheduled and due dates, a time, a reminder, an estimate and the assignees (with everyone in [People](team.md#people) to pick from), and shows the exact line it will write. A task from [GitHub](github.md) is edited the same way, and its changes are pushed. Dates accept `2026-12-01`, `today`, `tomorrow`, `+3d`, `-1d`, `2w` and weekday names; start and scheduled also take [one counted from another date](#dates-counted-from-another-date), such as `due-2d`. The reminder takes a time as well: `tomorrow 9am`, `2h`, `2026-12-10 09:00` ([Reminders](reminders.md#setting-a-reminder)). The **Time** is when on the scheduled date you plan to do it (`9-10:30`, `14:00`, `9am+1:30`), and puts the task in the hours of the [calendar](calendar.md). Enter saves; Esc cancels.

For a task in a note, the editor also shows what it **waits for** and what it **blocks**, its **ID**, and its graph: see [Dependencies](#dependencies) below.

Changes from a task list are written to the task's own note, and every task list updates. If the line changed since the list was drawn, Ox tells you instead of overwriting it.

## Dependencies

A task can wait for others to finish before it starts. Give the task that must finish first an ID, and name that ID on the task that waits:

```markdown
- [ ] Gather the data 🆔 gather 📅 2027-01-08
- [ ] Order the parts 🆔 parts 📅 2027-01-06
- [ ] Analyse the results ⛔ gather,parts 🆔 analyse 🛫 2027-01-11 📅 2027-01-15
- [ ] Write the report [dependsOn:: analyse] [due:: 2027-01-22]
```

A task can wait for several (separate the IDs with commas), and several tasks can wait for the same one. Each is written the way the [Tasks plugin](https://publish.obsidian.md/tasks/) writes it, so the links work in Obsidian too. A task **waits** while any task it names is still open; `is blocked` finds such tasks, and `is blocking` finds the open tasks that other open tasks wait for.

You seldom need to type the IDs:

- **In the task editor**, *Waits for* and *Blocks* list the linked tasks; **+** adds one (type to find it by its description), and **✕** takes one off. A task picked that has no ID is given one. The ID itself can be changed, and the tasks that name it are changed with it. Before you save, the editor shows every other line the change writes; one Undo takes all of them back.
- **While typing** a task line, `⛔ ` or `[dependsOn:: ` (and a comma after an ID) offers open tasks by their description, and `🆔 ` or `[id:: ` offers a new ID. Picking a task without an ID gives it one: in the editor, if it is in the same note, or in its own note, with Undo.
- **Commands**: *Tasks: make this task wait for another* (`tasks:wait-for`) and *Tasks: make another task wait for this one* (`tasks:block`) link the task at the cursor; *Tasks: show this task's graph* (`tasks:graph`) opens the [Deadlines view](timeline.md#the-graph) around it.
- **Hover** over an ID in `⛔` to see the task that has it; over a task's own `🆔`, the tasks waiting for it.

Ox makes IDs of six letters and digits. When a recurring task with an ID is completed, its next occurrence gets the ID with a number: `report` becomes `report-2`, then `report-3`.

Problems are underlined in the editor and listed under *Problems*: an ID no task has, an ID two tasks share (a task waiting for it waits for both), a task that waits for itself, and loops (A waits for B, which waits for A). The editor and the graph refuse to save a change that would make a loop.

### Moving a task pushes the tasks waiting for it

When a task with tasks waiting for it is moved later (by dragging its bar, by the keys on the [timeline](timeline.md), or in the editor), the tasks waiting for it move too, as *Settings → Tasks → Moving a task later* says:

| Setting | What happens |
| --- | --- |
| Use the slack (the default) | Each waiting task moves only as far as it must to start the day after the tasks it waits for are due. A task with days to spare does not move. |
| Keep the gaps | Every task down the chain moves by as many days as the task moved, keeping the gaps between them. |
| Moves only that task | Nothing else moves; a waiting task that now starts too early is drawn with a red arrow. |

Moving a task earlier never pulls the others along. Hold **Shift** while dragging to move a task alone, whatever the setting. The notice says how many tasks moved, and its Undo puts them all back.

### The task's graph

The task editor's *Graph* shows the task with the tasks it waits for and those waiting for it: one level each way, or as many as *Settings → Tasks → Graph: levels before* and *levels after* say (0 shows every level). Click a task in it to edit that one; **‹** and **›** (or **Alt+←** and **Alt+→**) go back and forward through the tasks edited, and Ox asks before leaving changes not saved. Ctrl+click or the middle button opens the task's note. The section folds, and stays as you left it.

The whole graph is a layout of the [Deadlines view](timeline.md#the-graph).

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
| Status | `done`, `not done`, `status.type is …`, `is recurring`, `is blocked`, `is blocking`, `is critical` (on the [critical path](timeline.md#the-critical-path), Ox's own), `exclude sub-items` |
| Dates | `due`, `scheduled`, `starts`, `done`, `created`, `cancelled`, `happens` with `on`, `before`, `after`, `on or before`, `on or after`, `in`; `has … date`, `no … date`; `has reminder`, `no reminder` (Ox's own) |
| Date values | `2026-11-27`, a range of two dates, `today`, `tomorrow`, `in 2 weeks`, `3 days ago`, `next week`, `this month`, `next monday`, and `this.date`, the date of the note the block is in |
| Text | `path`, `filename`, `folder`, `root`, `description`, `heading`, `status.name`, `recurrence` with `includes`, `does not include`, `regex matches`; `tags include …` (a parent tag includes its children); `priority is above medium` |
| People and fields (Ox's own) | `assignee is …` (or `is me`), `assignee in team …`, `has assignee`, `no assignee`; `estimate above 4h`, `has estimate`, `no estimate`; `field project is …`, `has field project`; see [Team planning](team.md#assignees-and-estimates) |
| Sources (Ox's own) | `source is github:an-org/5`, `source includes github`, `source is any`; without one, only notes' tasks; see [GitHub Projects](github.md#in-queries) |
| Logic | `(a) AND (b)`, `OR`, `XOR`, `NOT`, nested |
| Output | `sort by …` and `group by …` (with `reverse`; also by `assignee`, `estimate`, `source` and `field <key>`), `limit`, `limit groups`, `show tree`, `hide …` and `show …` (also `hide reminder`), `short mode`, `explain`, `preset name`, `{{query.file.path}}` and the other placeholders |

Results sort like the Tasks plugin, by its urgency score, unless you sort them. A statement Ox does not understand shows an error in place of the list. `filter by function` supports only `task.status.symbol === 'x'` and `task.file.folder === query.file.folder`.

Presets come from the Tasks plugin's settings; the built-in ones (`this_file`, `this_folder`, `hide_date_fields` and others) are always there.
