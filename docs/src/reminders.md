# Reminders

The Reminders plugin (on by default) reminds you of a task when the time you give it comes. Give the task a `remind` field:

```markdown
- [ ] Pay rent 📅 2026-12-10 [remind:: 2026-12-09 09:00]
- [ ] Call the bank [remind:: 2026-12-11]
```

- **A date and a time** (24-hour) reminds you then. `2026-12-09T09:00` and `2026-12-09 9:00` work too.
- **A date alone** reminds you that day at 09:00 (the *Time for a date alone* option).
- **In a template,** `[remind:: {{date}}]` puts in the day's date, or `[remind:: {{date}} 17:00]` a time as well. A placeholder that was never filled in is text, not a reminder.

### A time from the task's own date

A reminder can also be counted from the task's due, scheduled or start date. It then follows that date when the date moves:

```markdown
- [ ] Renew the passport 📅 2027-03-01 [remind:: due-2d]
- [ ] Pack for the trip ⏳ 2027-02-10 [remind:: scheduled-1d 18:00]
- [ ] Pay rent 🔁 every month 📅 2027-01-01 [remind:: due-3d 09:00]
```

- **`due-2d`** reminds you two days before the due date, at the time for a date alone. `due+1d` is a day after, `due-1w` a week before, and `due` alone is the day itself.
- **A time** goes after it: `due-1d 18:00`.
- **`scheduled`** and **`start`** count from those dates instead.
- **Ox writes it as `due-2d`.** It reads `due - 2 days` and `due-1 week` too, and tidies them to `due-2d` and `due-7d` when it changes the line.
- **A recurring task's next occurrence keeps the same reminder,** so each one is reminded two days before its own due date.
- **If the task has no such date,** there is no reminder. Task lists show the ⏰ crossed out, and the task editor says the date is missing.

Task lists show when the reminder comes, such as ⏰ 2027-02-27, with the rule (`due-2d`) in its tooltip.

The field works in both task formats. Ox takes it out of the task's text in task lists and shows it as ⏰ with its time. Obsidian's Tasks plugin keeps it as part of the description, and Dataview reads it as an inline field, so the vault keeps working there.

## When a reminder comes

A notice comes up in Ox with the task, when it is due and its note, and three buttons:

- **Open** opens the note at the task.
- **Done** completes the task, as clicking its checkbox would. A recurring task gets its next occurrence, and its reminder moves along with the due date, keeping the same distance from it.
- **Snooze** moves the reminder 15 minutes on (the *Snooze for* option) by rewriting the field, so your other devices see the new time too. A reminder counted from the task's date stays counted from it: `due-2d` snoozed to 15:30 the day before the due date becomes `due-1d 15:30`.

The notice stays until you use a button or click it away. The same reminder also comes as a notification from the system:

- **In the desktop app:** from the system, as other apps' notifications do.
- **In a browser:** once you allow it. The browser asks when the first reminder comes, or when you run *Show a test reminder*.

Only open tasks remind you: complete a task anywhere (in Ox, in Obsidian, on the phone) and its reminder is gone. Each reminder comes once on each device.

Reminders come while Ox is open. If Ox was closed when one was due, it comes when Ox next opens, if it was due within the last 7 days (the *Missed reminders* option).

## Events

An [event](calendar.md) takes the same field, and counts from its start in minutes and hours too:

```markdown
- Dentist [date:: 2027-01-12] [startTime:: 14:00] [remind:: start-15m]
- Weekly sync [repeat:: every week on Tuesday] [date:: 2027-01-05] [startTime:: 14:00] [remind:: start-1h]
```

A repeating event reminds you each time. The notice has **Open** and **Snooze**, but no **Done**, as an event has nothing to complete. Snoozing an event is kept on this device and changes nothing in the note.

## Setting a reminder

Type the field, or put the cursor on the task and run `reminders:set` (*Set a reminder on this task*). It asks when, and takes:

| You type | Reminds you |
| --- | --- |
| `10m`, `2h`, `1d`, `1w` | That long from now (`m` is minutes) |
| `14:30`, `9am` | At that time today, or tomorrow once it has passed |
| `tomorrow`, `fri`, `+3d`, `2026-12-10` | That day, at the time for a date alone |
| `tomorrow 9am`, `fri 10:00`, `+3d at 9am`, `2026-12-10 09:00` | That day at that time |
| `due-2d`, `2 days before due`, `scheduled 17:00`, `1w before start at 9am` | That long from the task's date, following it when it moves (written `due-2d`, `scheduled 17:00`, `start-7d 09:00`) |

An empty answer removes the reminder. The change is an edit in the editor, so `u` or Ctrl+Z takes it back. The task editor's **Remind** field takes the same times, and shows when a reminder counted from the task's date will come.

In a `tasks` block, `has reminder` and `no reminder` filter by it, and `hide reminder` leaves the ⏰ out.

## Commands

| ID | Command |
| --- | --- |
| `reminders:list` | Show reminders: every open task with one, soonest first. Enter opens the task's note; Ctrl+Enter opens it in a new tab |
| `reminders:set` | Set a reminder on this task |
| `reminders:open-last` | Open the last reminder's task |
| `reminders:complete-last` | Complete the last reminder's task |
| `reminders:snooze-last` | Snooze the last reminder: asks until when |
| `reminders:test` | Show a test reminder, in Ox and from the system |

The status bar shows ⏰ and the time of the next reminder when it is due within a day; click it for the list.

## Options

Settings → Plugin options → Reminders:

| Option | Default |
| --- | --- |
| Time for a date alone | 09:00 |
| Snooze for | 15m (also `1h`, `1d`, or a time such as `tomorrow 9am`) |
| Missed reminders: show those due within | 7 days (0: only those that come while Ox is open) |
| System notifications | on |

## On Android

Reminders come as notices inside Ox while it is open. Android's webview has no web notifications, so the phone does not show them from the system yet, and nothing reminds you while Ox is closed.
