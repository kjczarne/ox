# Calendar

The calendar shows your tasks and events as a day, 3 days, a working week, a week, a month or a list. You can drag what is in it to another day or hour. It is the *Calendar* layout of the [Deadlines tab](timeline.md#the-deadlines-tab): open it with `timeline:calendar`, or press `c` in that tab. The month in the sidebar is the [Calendar panel](daily.md#the-calendar), which marks the days that have events.

Everything in it is text in your notes, and each change you make there changes that text.

## What it shows

| In a note | In the calendar |
| --- | --- |
| A task with a time and a scheduled date | A box in the hours |
| A task with a scheduled date alone | All day, on that date |
| A task with a due date | All day, on the day it is due |
| An event | A box in the hours, or all day |

### A task with a time

```markdown
- [ ] 09:00 - 10:30 Write the report ⏳ 2027-01-12 📅 2027-01-15
```

The time is when you plan to work on the task, so it goes with the scheduled date, not with the due date. In a daily note, a task under the *Day planner* heading needs no date. The form is the Day Planner plugin's.

### An event in a line

An event is a list item without a checkbox:

```markdown
- Dentist [date:: 2027-01-12] [startTime:: 14:00] [endTime:: 15:00]
- Trade fair [date:: 2027-02-03] [endDate:: 2027-02-05] [allDay:: true]
```

In a daily note the date can be left out. These are the Full Calendar plugin's fields.

An event needs a `startTime`, or `allDay`. A date alone never makes one, so notes that merely have a `date` do not fill the calendar.

### An event as a note

```markdown
---
title: Project meeting
date: 2027-01-12
startTime: "14:00"
endTime: "15:00"
---
```

New ones go in the events folder (*Settings → Deadline timeline*). When an event note is moved to another day and its name begins with the old date, the note is renamed and links to it follow. `events:to-note` makes a note of the event at the cursor and leaves a link in its place.

### An event as a section

A heading in a note is an event when its [metadata](sections.md) gives a time. In a daily note, the day is the note's:

````markdown
## Project meeting

```meta
startTime: "14:00"
endTime: "15:00"
```
````

`events:from-heading` writes that block for the section the cursor is in. It asks when, and offers a time it finds in the heading.

### Times for a longer task

Events under a task, with no title of their own, are times you mean to work on it. They show the task's title:

```markdown
- [ ] Write the report 📅 2027-01-15
  - [date:: 2027-01-12] [startTime:: 09:00] [endTime:: 10:30]
  - [date:: 2027-01-13] [startTime:: 14:00] [endTime:: 16:00]
```

## Meetings that repeat

An event with `repeat` takes place again and again. `date` is its first day:

```markdown
- Weekly sync [repeat:: every week on Tuesday] [date:: 2027-01-05] [startTime:: 14:00] [endTime:: 15:00]
- Budget review [repeat:: every month on the first Monday] [date:: 2027-01-04] [startTime:: 10:00] [skipDates:: 2027-04-05]
```

It can stand in any note. One note that lists them all works well; name it in the settings (*Note for repeating events*) and new ones go there. `skipDates` lists days left out, and `endRecur` is the last day. The rules are those of [repeating tasks](tasks.md). Full Calendar's `daysOfWeek` and `rrule` are read too. When you change the days of such a note, Ox writes it with `repeat` instead. A few `rrule`s say what `repeat` has no words for, such as the fourth Thursday of each November. Those show on the right days, and you can move or drop one day, or change the time of all of them; other changes to their days are made in the note's `rrule`.

When you change one in the calendar, Ox asks which days you mean:

- **Only this one:** the line skips that day, and the changed event goes into that day's daily note.
- **This and later ones:** the line ends the day before, and a new line goes on from there.
- **All of them:** the line itself changes.

## Meeting notes

Notes on a meeting go in that day's daily note, under a heading with **the meeting's title**:

```markdown
## Weekly sync

- Sam is back on Thursday
```

Nothing else is needed. The calendar shows the meeting once, marks that it has notes, and opens them. Case, links and tags make no difference to the match.

- **`N`** on a meeting in the calendar goes to its section, and makes it if there is none. `events:take-notes` does the same for the event at the cursor, or one you pick from the day's.
- **Typing `## `** in a daily note offers the day's meetings that have no section yet.
- **`events:add-sections`** puts in a heading for each of those meetings.
- **`{{meetings}}`** in your daily template does so when the note is made ([Templates](daily.md#the-days-meetings)).
- **`{{worklog}}`** there lists the day's events with their times instead, to fill in as a log of the day ([Templates](daily.md#a-work-log)).
- **A meeting that ran late:** times in the section's metadata win for that day.
- **A heading that says more,** such as "Weekly sync: the budget", names its meeting in its metadata: `event: Weekly sync`.

Lunch needs no notes: `[notes:: false]` keeps an event out of the headings.

## The views

| Key | Shows |
| --- | --- |
| `1` | A day |
| `3` | 3 days, from the selected one |
| `5` | Monday to Friday |
| `w` | A week |
| `m` | A month |
| `a` | A list: each day with its items in order of time |

Each has a command too, such as `timeline:calendar-week`.

- **In the hours,** events and tasks that overlap share the column. A line marks the time now, and the hours outside your working day are shaded.
- **The all-day strip** above them holds all-day events, what is due, and scheduled tasks without a time.
- **Under today,** the strip begins with the tasks that are late and those due soon (*Late and soon* in the toolbar). Their dates stay as they are until you change them.
- **Each day's heading** says how many hours are taken.
- **In a month,** a day with more than fits says "+3 more", which opens that day.

The filter, *Whose* and the layers work as on the timeline. Text, tags and paths filter events too; lines only a task can answer, such as `priority is high`, leave events alone. A recurring task is also on its next dates (↻) with *Recurrences* on, and a finished one on the day it was done (✓) with *Finished* on.

## Changing things with the mouse

| Drag | Changes |
| --- | --- |
| A box | Its time, its day, or both |
| A box's top or bottom edge | When it starts or ends |
| A scheduled task from the strip into the hours | Gives it a time |
| A box into the strip | Takes its time off; an event becomes all-day |
| A due task to another day | Its due date |
| A due task into the hours | Plans it for then; the due date stays |
| An end of an event over several days | Its first or last day |
| Across empty hours or days | Makes something there |

- Times move in steps of 15 minutes (*Calendar step*). **Esc** drops the drag.
- Each change is written at once, with **Undo** in its notice. If the note changed meanwhile, nothing is written and Ox says so.
- Moving a task later moves the tasks waiting for it, as on the [timeline](timeline.md#changing-tasks-on-the-timeline). **Shift** moves it alone.
- **Click** edits, **Ctrl+click** opens the note, and **middle-click** opens it in a new tab.
- Finished tasks and a recurring task's later dates cannot be dragged. A task from GitHub can move to another day but takes no time, as GitHub has no field for one.

## With the keyboard

With the calendar focused, on the days:

| Keys | Does |
| --- | --- |
| Arrows, or `h` `j` `k` `l` | Move the selected day; in the hours, `j` and `k` move the selected time |
| `[` / `]` | Earlier / later days |
| `t` | Today |
| `n` | Make something at the selected time |
| Enter | Go into the day's items |
| `c` / `g` | The timeline / the graph |

On an item:

| Keys | Does |
| --- | --- |
| `j` / `k` | The next / previous item |
| `r` | Type another time |
| `H` / `L` | A day earlier / later |
| `J` / `K` | A step later / earlier |
| `<` / `>` | A step shorter / longer |
| `N` | Its notes |
| Enter, `x`, `o` | Edit it, complete it, open its note |
| Esc | Back to the days |

## Typing a time

`r`, the box for a new item, and `events:from-heading` take a day, a time, or both, and show what they make of it as you type:

| You type | Means |
| --- | --- |
| `11-13:15` | From 11:00 to 13:15 that day |
| `fri 9am` | Friday at 9:00, as long as before |
| `tomorrow 9am+1:30` | An hour and a half from 9:00 tomorrow |
| `+2d` | Two days on, at the same time |
| `all day` | No time |

## Making something

`n`, or a drag over empty hours, asks for a title, a time and what to make. It remembers your last choice.

- **Event:** a line in that day's daily note, under the *Day planner* heading. With *Repeats* filled in, it goes in the note for repeating events.
- **Task:** in the same place, planned for that time.
- **Section:** a heading in that day's daily note, ready for notes.
- **Event note:** a note in the events folder.

A daily note that does not exist yet is made from your daily template.

## In a note

A [timeline block](timeline.md#the-timeline-block) with `layout calendar` draws a calendar in a note, with the block's filters:

````markdown
```timeline
layout calendar
span 3 days
```
````

`span` takes `day`, `3 days`, `5 days`, `week`, `month` or `list`. In a daily note it begins at the note's day, so a daily template can hold the day's plan.

## Reminders

An event takes a `remind` field, as a task does, and it can count from the start: `[remind:: start-15m]`. See [Reminders](reminders.md#events).

## On the phone

- The day and 3 days suit a phone best. Swipe to go to the next or earlier days.
- The month shows dots, with the selected day's items below.
- Hold a box to pick it up and drag it.
- Tap a box to show handles at its ends, for resizing; tap it again to edit it. One that cannot be resized opens at the first tap.

## Calendars from Outlook, Google and elsewhere

A calendar kept elsewhere can show beside your own events, read-only and in a colour of its own. Ox needs its ICS address:

- **Outlook on the web:** *Settings → Calendar → Shared calendars → Publish a calendar*, with all details. Copy the **ICS** link. An organization can switch this off.
- **Google Calendar:** the calendar's *Settings → Integrate calendar → Secret address in iCal format*.
- **Others:** any address beginning with `https://` or `webcal://` that gives an `.ics` file.

Run `calendars:add`, and give a name and the address. Ox fetches the calendar once before it saves, so a wrong address is reported at once.

- **The address is as good as a password:** whoever has it can read the calendar. So Ox keeps it, and its copy of the calendar, on this device only, never in the vault. Add the calendar again on each device.
- **It is fetched every 30 minutes** while Ox is in sight (*Settings → Deadline timeline → Fetch calendars every*), and by `calendars:refresh`. Outlook and Google themselves can take hours to put a change into the address.
- **Offline,** the last copy shows. A ⚠ at the calendar's name means the last try failed; the tip says why.
- **Times** are converted to this device's time zone.
- **Each calendar has a box** in the Deadlines tab's toolbar, to hide it there. In a [timeline block](#in-a-note), `hide calendars` leaves them all out, and `hide calendar Work` one of them.
- **`calendars:edit`** changes a calendar, switches it off, or takes it out.

Nothing in Ox changes such a calendar. Clicking a meeting (or Enter) shows its place and description. Agents connected through [MCP](mcp.md) see the titles and times of these meetings too, and so do exports of a note with a calendar block, unless the block hides them.

### Notes on a subscribed meeting

- **Take notes** (`N`) makes a section in that day's daily note, as for any meeting.
- **Event note** makes a note in the events folder, with the meeting's time and place. The calendar still shows the meeting once, with the note as its notes. If the meeting moves in Outlook or Google, the note goes with it; if it is cancelled, the note stays, as an event of its own. The note's `icsUid` and `icsDay` say which meeting it is for.
- **`events:from-subscription`** does either, for a meeting you pick from the last week to a month ahead.
- **Headings for its meetings:** switch on *Its meetings get headings in daily notes* in the calendar's form, and `{{meetings}}`, `events:add-sections` and the list after `## ` include them. It is off at first, as a work calendar can be full.

## `.ics` files

- **`events:import-ics`** reads a file, such as an invitation, and shows what is in it. Its events become lines in one note, or a note each. Events you have already (the same title, day and time) are left out, and one Undo takes back the rest. An event that repeats in a way `repeat` cannot say becomes a note with an `rrule`.
- **`events:export-ics`** writes the open note's events, or the whole vault's, to a file in the [Export](export.md) folder. Repeating events stay repeating, and days with times of their own are kept. Tasks and subscribed calendars are not in it.

## Not included

Ox does not change events in Outlook or Google, answer invitations, or sign in to either.
