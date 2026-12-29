---
aliases:
  - Ox calendar
  - Events and calendar views
tags:
  - ox
  - proposals
  - plugins
  - calendar
created: 2026-12-27
updated: 2026-12-29
status: implemented
---

# P25. A Full Calendar: Events, Day and Week Views, Dragging

[P25](P25-calendar.md). Proposed on 2026-12-27, from the user's request: events as inline items or whole notes, shown in a calendar; views of a day, three days and five days beside the month; and changing dates by dragging and resizing boxes, as in Outlook. The Deadlines tab's calendar is the starting point. Agreed the same day, with the user's changes to how repeats are written ([Decisions](#5-decisions)).

It comes in two phases. **Phase A** is the calendar itself. **Phase B** shows calendars from elsewhere (Outlook, Google) read-only, and exports events. Phase A is useful without phase B.

Phase A was built on 2026-12-27, on the branch `calendar`, as OX-216 to OX-227 in the [design doc](../DESIGN_DOC.md). Phase B (calendars from elsewhere, 3.10) was built on 2026-12-29, on the branch `calendar-subscriptions`, as OX-238 to OX-243. Section 7 says what turned out differently.

## 1. Today

### In Ox

- **The Deadlines tab has a month calendar** (OX-87, `ui/src/plugins/timeline/calendar.ts`). It shows tasks on the day they are due, scheduled (when they have no due date) or done, with a recurring task's next dates. A click edits a task. Nothing can be dragged, and a month is the only span.
- **The timeline next to it can be dragged** (OX-191): a bar's middle or ends, with a tip, waiting tasks pushed along, Shift to move one task alone, and one Undo. The calendar can use the same calls (`setTaskFields`, `tasks.link`).
- **The Calendar panel** in the sidebar is another plugin, for opening daily notes.
- **There are no events.** Only list items with a checkbox, and items under them, are indexed.
- **Tasks have no time of day.** Due, scheduled and start are dates only. Only a reminder has a time, and it can be counted from another date in days and weeks, not minutes.

### In Obsidian vaults

Two community plugins have set the conventions. Their formats were read from their own documentation and source:

| Plugin | What it reads |
| --- | --- |
| [Full Calendar](https://github.com/obsidian-community/obsidian-full-calendar) | **A note** whose frontmatter has `title`, `date`, `startTime`, `endTime`, `endDate`, `allDay`, and for repeats `type: recurring` with `daysOfWeek`, `startRecur`, `endRecur`, or `type: rrule` with `rrule`, `startDate`, `skipDates`. **A list item** in a daily note, under a chosen heading, with the same names as fields: `- Dentist [startTime:: 14:00]  [endTime:: 15:00]`. Its day is the note's |
| [Day Planner](https://github.com/ivan-lednev/obsidian-day-planner) | **A task** that begins with a time range: `- [ ] 10:00 - 10:30 Call the bank`, in a daily note, or anywhere with a scheduled date (`⏳` or `[scheduled:: …]`) |

The Tasks plugin has no times. A date with a time in it (`[scheduled:: 2027-01-12 14:00]`) is not in its format, so the time needs a place of its own.

### In Org mode

Added on 2026-12-27, at the user's request. Emacs's Org mode keeps tasks and events in text files, as Ox does, and has had an agenda over them for many years. Compared from [its manual](https://orgmode.org/manual/):

| | Org mode | Ox today | This proposal |
| --- | --- | --- | --- |
| An event | A timestamp in an entry: `<2027-01-12 Tue 14:00-15:00>`. An entry can have several | None | A list item or a note (section 2) |
| A date that is not an event | An inactive timestamp, `[2027-01-12 Tue]` | – | Every date without a start time or `allDay` |
| Planned against due | `SCHEDULED` is when you mean to start, `DEADLINE` when it must be finished; an appointment is neither | The same two dates | The same, and events for appointments |
| Views | A list by day, for a day, a week, a month, a year or any number of days; a time grid for today | A month | Hours for a day to a week, a month, and **a list** (3.9) |
| Late work | Listed under today until it is done; deadlines are announced days ahead | On its old day only, in the calendar | **Carried to today** (3.9) |
| Changing a date | By keys, or by typing at a prompt that reads `fri 11am-1:15pm`; several marked entries at once | By typing a date, without a time | Dragging, keys, and **typing** (3.9) |
| Repeats | From the old date (`+1w`), from the day it was done (`.+1w`), or the next one still to come (`++1w`); no way in its timestamps to skip one | The first two (`every week`, `every week when done`) | The same words for events, with days skipped |
| Saved agendas | Commands of your own, joining several lists | Query and `timeline` blocks in notes | **A calendar block** (3.9) |
| Time spent | Clocking in and out, with reports, against an estimate | Estimates only | Not included |
| Other calendars | Exports `.ics`, tasks included | – | Phase B, both ways |

The manual describes no hour columns to drag boxes in. What Org is good at is the opposite end: a plain list that tells you what today holds, what you have let slip and what is coming, worked entirely by keys. That is what 3.9 takes from it.

**Left out on purpose:** dates written as Lisp expressions (`repeat` covers the useful ones), tasks repeating by the hour, and delays that hide a scheduled task for some days (a start date does that).

## 2. The format

Ox reads both plugins' forms, and writes these:

**A task with a time** is Day Planner's form. The time is that of the scheduled date, when the work is planned, not of the due date.

```markdown
- [ ] 09:00 - 10:30 Write the report ⏳ 2027-01-12 📅 2027-01-15
```

**An inline event** is a list item with no checkbox, with Full Calendar's fields. `[date:: …]` is needed only outside a daily note, or for a day other than the note's:

```markdown
- Dentist [date:: 2027-01-12] [startTime:: 14:00] [endTime:: 15:00]
- Trade fair [date:: 2027-02-03] [endDate:: 2027-02-05] [allDay:: true]
```

**An event note** is Full Calendar's, and may hold anything else: an agenda, minutes, tasks.

```markdown
---
title: Project meeting
date: 2027-01-12
startTime: "14:00"
endTime: "15:00"
---
```

**A section of a note** is an event when its `meta` block says so ([P26](P26-section-metadata.md)), with the same keys. The heading is the title, and in a daily note the day is the note's. This is for meeting notes written in the daily note:

````markdown
## Project meeting

```meta
startTime: "14:00"
endTime: "15:00"
```

- Agreed to move the launch
````

**A repeating event** is a list item with `repeat`, in the words the Tasks plugin uses for tasks. `date` is its first day:

```markdown
- Weekly sync [repeat:: every week on Tuesday] [date:: 2027-01-05] [startTime:: 14:00] [endTime:: 15:00]
- Budget review [repeat:: every month on the first Monday] [date:: 2027-01-04] [startTime:: 10:00] [endTime:: 11:00] [skipDates:: 2027-04-05]
```

- It can stand in any note. One note that lists them all, such as "Recurring meetings", works as a note of repeating tasks does. Unlike a task, an event has nothing to complete, so its line stays as it is.
- `skipDates` lists the days left out, and `endRecur` is the last day. Both names are Full Calendar's.
- An event note can have `repeat` too. Full Calendar's `daysOfWeek` is read as well; its `rrule` waits for phase B, and until then such a note shows on its first day, with a warning.

**Notes on a meeting** are a section of that day's daily note with **the same title**. Nothing else is needed, no block and no link:

```markdown
## Weekly sync

- Sam is back on Thursday
```

On a day when "Weekly sync" takes place, the calendar shows it once, marks that it has notes, and opens this section. That holds for any event of the day, repeating or not.

- **Titles match** whatever their case, and by the text shown: links, tags and heading attributes do not matter.
- **Only in that day's daily note.** The same heading elsewhere, or on a day without the meeting, is just a heading.
- **Times in the section's `meta` block** win for that day, as when a meeting ran late.
- **A heading that says more** ("Weekly sync: the budget") can name its meeting with `event: Weekly sync` in the block.
- **Two events with one title on a day** are matched to the sections in order.

The rules:

- **A date alone never makes an event.** An event needs a start time, or `allDay: true` (a section that takes its times from the event it matches needs neither). Many notes have a `date` in their frontmatter, and they must not fill the calendar. Full Calendar has the same rule.
- **A task's leading time counts** only with a scheduled date, or in a daily note under the planner heading (a setting, `Day planner` at first; empty for the whole note). Elsewhere it stays text.
- **No end** means the default length (a setting, 30 minutes). For a task, its `estimate` is used first. The end is written only when the box is resized.
- **A time in a heading's own text** (`## 14:00 Project meeting`) does not make an event: moving the event would change the heading and break links to it. `events:from-heading` (3.3) takes such a time into the block.
- **A section whose `event` names no event of that day** is marked in the editor, unless it has a start time of its own.
- **A time range that ends before it starts** ends the next day.
- **Times are local**, with no time zone, as in both plugins.
- **`title`** may be missing: the note's name is used, without its leading date.
- **Optional keys of Ox's own:** `remind`, as on tasks, and `color`. Other tools leave them alone.

What would work in Obsidian: event notes and tasks with times show in the two plugins. Full Calendar shows inline events only from daily notes and for the note's own day, so an inline event anywhere else shows in Ox alone. So do sections: neither plugin reads them.

## 3. Proposal

### 3.1 Views

The Deadlines tab's **Calendar** layout gets a span: **Day, 3 days, 5 days, Week, Month** (and a list, 3.9). The filter, *Whose*, sources and layers stay as they are, and *Events* becomes a layer. A command, `timeline:calendar`, opens the tab straight in this layout.

- **Day to Week** are columns of hours, with an all-day strip above. The strip holds all-day events, what is due that day, and scheduled tasks with no time.
- **A line** marks the current time. The grid opens scrolled to the start of the working day (settings for its hours).
- **Boxes that overlap** share the column side by side.
- **5 days** is the working week, Monday to Friday. **3 days** starts at the selected day.
- **Month** is today's grid, with events added and a time before each timed item. A day with more than fits says "+3 more", which opens that day.
- The tab keeps its span and date, and the workspace restores them.

### 3.2 Dragging and resizing

A box changes **the date it stands for**:

| Drag | Changes |
| --- | --- |
| A timed box up, down or to another day | Its time, its date, or both |
| The top or bottom edge of a box | Its start or its end |
| A scheduled task from the strip into the hours | Gives it a time |
| A timed box to the strip | Takes its time off; an event becomes all-day |
| A due task to another day | Its due date |
| A due task into the hours | Plans the work: sets the scheduled date and time, and leaves the due date alone |
| The ends of an event over several days | Its first or last day |
| Across empty hours or days | Makes a new item (3.3) |

- **Steps** are 15 minutes (a setting). A tip shows the new time while dragging, Esc drops the drag, and the grid scrolls at its edges.
- **Every drop is written at once, with one Undo,** and only the line or keys concerned change. If the file changed meanwhile, nothing is written and Ox says so.
- **Waiting tasks** (P20) are pushed along as on the timeline; Shift moves the task alone.
- **A date counted from another** (`due-2d`) follows when that date moves, and becomes a fixed one when it is dragged itself.
- **If a new due date is before** the scheduled or start date, the whole task moves by the same number of days.
- **Not draggable:** finished tasks, a recurring task's later dates (↻), sealed notes, and read-only calendars. A GitHub item can change its dates but gets no time, as GitHub has no field for one.
- The timeline plugin's *Drag to reschedule* setting switches it all off.

### 3.3 Making and editing

- **Dragging over empty hours**, or `n`, opens a small box: a title, the times, and what to make:
  - an **event in the daily note** of that day, under the planner heading (made from the daily template if there is none);
  - a **task** in the same place, scheduled then;
  - a **section in the daily note** of that day, ready for notes;
  - a **repeating event**, when a repeat is given, in the note for them (a setting; without one, the box asks);
  - an **event note** in the events folder (a setting, `Events`), from a template if one is set.
- **A click** on an event opens a small editor: title, dates, times, all-day, repeat, reminder. A task opens the task editor, which gets a *Time* field.
- **Ctrl+click** opens the note, and the middle button opens it in a new tab.
- **`events:to-note`** turns an inline event into an event note and leaves a link in its place, for when a meeting needs minutes.
- **Typing `## `** in a daily note offers that day's meetings that have no section yet, so titles need no retyping.
- **`events:from-heading`** makes the section at the cursor an event: it asks when (`14-15`), offers a time it finds in the heading, and writes the block.
- **Take notes** (`events:take-notes`, or `N` on an item in the calendar) goes to the section for that meeting in the day's daily note, and makes it if there is none: a heading with the meeting's title. So a repeating meeting is one line, and each day's notes are in that day's daily note.
- **An event note's name** begins with its date, as Full Calendar's do. Moving the event renames the note if its name begins with the old date, and links to it follow.
- **An inline event or a section in a daily note,** moved to another day, stays where it is and gets a date (`[date:: …]`, or `date` in its block). The notes in a section stay with it.
- **A repeating event's day** is changed as in 3.4.

**The day's meetings in the daily template.** `{{meetings}}` in a template becomes a heading for each of the day's meetings, in order of time:

```markdown
# {{date:dddd, D MMMM}}

{{meetings}}

## Work Log
```

On a Tuesday with two meetings, the new note has `## Weekly sync` and `## Project meeting`, ready for notes and matched by their titles. On a day with none, the line goes.

- **`{{meetings:3}}`** makes them headings of level 3.
- **The day is the note's,** as with `{{date}}`, so next week's note gets next week's meetings.
- **What counts as a meeting:** the day's events with a time, repeating or not. All-day events and tasks do not. An event that needs no notes, such as lunch, opts out with `[notes:: false]`.
- **Templates with logic** get `events()`, beside `tasks()`: each event's `title`, `start`, `end`, `all_day`, `notes`, `tags`, `path`, `line` and `link`. So a template can add the times, leave some out, or put questions under each heading:

  ```jinja
  {% for e in events() if e.notes and not e.all_day %}
  ## {{ e.title }}
  *{{ e.start }} – {{ e.end }}*

  {% endfor %}
  ```

- **Meetings added later:** `events:add-sections` puts a heading in the daily note for each of the day's meetings that has none, after the last meeting's section, else at the end. It also serves a note made by Obsidian, which leaves `{{meetings}}` as it is; the command then puts the headings in its place.
- **A heading with nothing under it** is not yet notes: the calendar marks a meeting as having notes only once something is written. If such a meeting moves to another day, the empty heading stays and matches nothing.

### 3.4 Repeating events

Dragging or editing one asks:

- **Only this one:** if only its times change and the day has a section with notes for it, they go into the section's block. Otherwise the old day goes into `skipDates`, and the new one becomes an event by itself: in the section, if there is one with notes (its block gets the date and times), else as a list item in the new day's daily note.
- **This and later ones:** the line gets an `endRecur`, and a new line under it goes on from there.
- **All of them:** the line itself changes.

**Changing the title** asks the same, and offers *This and later ones* first: the earlier days keep the title their sections have.

Days are worked out by the code that repeating tasks use (`next_date`), always counted from the first day, so that a meeting on the 31st does not slip to the 28th after February. Taking a day out of a `daysOfWeek` note rewrites it with `repeat` and `skipDates`.

The `rrule` crate, which also brings `chrono-tz`, comes only in phase B, as other calendars need it. It goes behind a core feature named in the plugin's `plugin.json`, so that a build without the plugin leaves it out (P23).

Repeating tasks keep the Tasks plugin's `repeat` and work as today.

### 3.5 Keyboard

`h` `j` `k` `l`, `[`, `]`, `t`, `Enter`, `x`, `o`, `c` and `g` mean what they mean now. In the hour views `j` and `k` move by a step of time. New keys:

| Keys | Does |
| --- | --- |
| `1`, `3`, `5`, `w`, `m` | Day, 3 days, 5 days, week, month |
| `n` | A new item at the selected time |
| `N` (on an item) | Take notes on it (3.3) |
| `H` / `L` (on an item) | A day earlier / later |
| `J` / `K` (on an item) | A step later / earlier |
| `<` / `>` (on an item) | A step shorter / longer |

So everything dragging does can be done without the mouse. Each span also has a command.

### 3.6 On the phone

- Day and 3 days are the main views, and a swipe goes to the next days. Month shows dots, with the selected day's items below.
- A finger scrolls. Pressing and holding a box picks it up to drag, and a tapped box shows handles for resizing.
- The app still cannot remind you of an event while it is closed, as with tasks today.

### 3.7 The core

- **`crates/ox-core/src/events.rs`:** reads events from frontmatter, list items and sections (P26's step 1), works out repeats in a range, and makes the edits. `tasks.rs` learns the leading time.
- **The index** keeps events beside tasks. The parser must now also keep list items with event fields that are under no task.
- **RPC:** `calendar.query` (a range and the tab's filter; tasks and events in one answer), `events.create`, `events.update` (several keys or fields in one write, with what Undo needs) and `events.convert`.
- **Filters:** text, `#tag`, and lines about paths, tags and descriptions apply to events too. Lines only tasks can answer (status, priority) leave events alone.
- **Reminders** come for events as well, and can be counted in minutes and hours from the start: `start-15m`.
- **Agents** get an MCP tool that lists a range of days.

### 3.8 The UI

- The geometry (which box goes where, overlaps, what a drag means) is a DOM-free module with unit tests, like `calendar-model.ts`.
- **Ox draws the grid itself.** FullCalendar, the library (MIT), has these views and dragging. But it brings its own look and event model, and Ox would still have to add the keyboard, pushed tasks and the rules in 3.2 around it. The timeline has already shown how to do dragging here.
- The sidebar Calendar panel stays as it is, with a mark on days that have events.

### 3.9 Taken from Org mode

- **Late and coming up, under today.** Today's all-day strip begins with the open tasks that are past their due or scheduled date ("3 late"), and those due soon ("in 2 days"), folded to one line each. *Soon* is the timeline's own setting. Nothing is rewritten: a task stays dated as it was, and is only shown under today. From there it can be dragged to a new day or hour. It is a layer, so it can be switched off.
- **A list,** as a sixth span (`a`): the days one under the other, each with its items in order of time. It suits a phone, a narrow pane and the keyboard, and shows a long title whole.
- **Typing a time.** `r` on an item asks when, with the date forms Ox already reads, and now times and lengths too: `fri 11-13:15`, `tomorrow 9am+1:30`, `+2d`. The result shows while you type. The new-item box and the task editor read the same.
- **A calendar in a note.** A `timeline` block gets `layout calendar` and `span day` (or `3 days`, `week`, `list`…), with the block's filters. In a daily note it shows that note's day, so a daily template can hold the day's plan.
- **Several sittings for one task.** In Org an entry can have several timestamps. Here, an event under a task, with no title of its own, is a sitting of that task and shows its title:

  ```markdown
  - [ ] Write the report 📅 2027-01-15
    - [date:: 2027-01-12] [startTime:: 09:00] [endTime:: 10:30]
    - [date:: 2027-01-13] [startTime:: 14:00] [endTime:: 16:00]
  ```

- **How full a day is.** Each day's heading says how many hours are planned.

**For later, each on its own:**

- **Clocking:** starting and stopping a clock on a task, and comparing the time spent with the plan and the estimate. Worth a proposal of its own, as the Team plugin would use it too.
- **Marking several items** and moving them together, or spreading them over the coming days.
- **A repeat that catches up** (Org's `++`). In Ox, a weekly task finished three weeks late comes back with a date already past. This is about tasks, not the calendar, and small enough to do by itself.

### 3.10 Phase B: calendars from elsewhere

- **Subscriptions:** an ICS address (as Outlook on the web and Google Calendar publish them) shown read-only in a colour of its own, fetched at intervals, kept for offline use, with times converted from their zones.
- **The address is a secret,** as anyone who has it can read the calendar. It is kept on the device, as the GitHub token is, and never in the vault.
- **`events:from-subscription`** makes an event note, or a section in the daily note, from a subscribed meeting, for minutes. A switch for each subscription lets `{{meetings}}` include its meetings, by the copy kept on the device.
- **Full Calendar's `rrule` notes** are read from then on, with the `rrule` crate.
- **Import and export** of `.ics` files.
- **Not included:** changing Outlook's or Google's events from Ox. That needs signing in to each service and is a proposal of its own.

## 4. Steps

The effort is an agent's time, test runs included; a rough guess.

| # | Step | Effort |
| --- | --- | --- |
| 1 | The core: the format read and written, events in the index, times on tasks | 15 minutes |
| 2 | The core: `calendar.query`, creating and changing with Undo, conflicts, sealed notes | 10 minutes |
| 3 | The hour views, the strip, overlaps, month with events, keys | 15 minutes |
| 4 | Dragging, resizing, making and editing, pushed tasks; the finger's version | 20 minutes |
| 5 | Repeating events, and changes to one, later ones or all | 10 minutes |
| 6 | Reminders, the MCP tool, the sidebar's marks | 5 minutes |
| 7 | From Org mode: late and coming up, the list, typed times, the block, sittings, hours planned | 20 minutes |
| 8 | Sections as events, sections matched by title, `events:from-heading` and *Take notes* (after P26's step 1); `{{meetings}}`, `events()` and `events:add-sections` | 25 minutes |
| 9 | Guide, help, parity table, design doc; every suite; WebKitGTK and the emulator | 25 minutes |
| 10 | Phase B: subscriptions, import and export | 25 minutes |

About two hours and 25 minutes for phase A, 35 minutes for P26, and 25 minutes for phase B. The user's reviews are extra. After step 4 the calendar covers everything named in the request; it could be used from there.

## 5. Decisions

Taken by the user on 2026-12-27: the recommendations, except for 7 and 12, which the user changed. Building waits for the user's word.

| # | Question | Decision |
| --- | --- | --- |
| 1 | How are events and times written? | As in section 2: Day Planner's leading time on tasks, Full Calendar's fields and keys on events. It is the hardest part to change later. The alternative is one form everywhere, `- 14:00 - 15:00 Dentist [date:: 2027-01-12]`: shorter, but Full Calendar does not read it |
| 2 | Where does the calendar live? | In the Deadlines tab, as its Calendar layout, with a command that opens it directly. The alternative is a tab of its own, which would need the same filters and sources again |
| 3 | What does a time on a task belong to? | The scheduled date: when you plan to work on it. Dragging a deadline into the hours plans the work and keeps the deadline |
| 4 | What does a new item become at first? | An event in the day's daily note; the box remembers the last choice |
| 5 | An inline event moved off its daily note's day? | It stays and gets a date, so one line changes. Full Calendar moves the line to the other day's note instead, which its users may expect |
| 6 | Is an event note renamed when its date changes? | Yes, if its name begins with the old date. Links are rewritten, so other notes can change too; Undo takes it all back |
| 7 | Can inline events repeat? | **Yes** (the user), with `repeat` as on tasks. The recommendation was event notes only, as in Full Calendar |
| 8 | Does resizing a task change its `estimate`? | No. An estimate is the whole effort, and a box is one sitting |
| 9 | Is phase B wanted, and when? | Yes, after phase A has been in use for a while |
| 10 | Which of Org mode's ideas (3.9) go into phase A? | All six. If fewer: late and coming up, the list and typed times first |
| 11 | Is late work shown under today only, or also moved there? | Only shown. Changing the dates by itself would hide how late something is, and rewrite notes nobody touched |
| 12 | A meeting that repeats, with notes each time? | **One line in a note that lists the repeating meetings, matched to the sections with the same title in the daily notes** (the user). The recommendation was an event note for each meeting, named by each section |
| 13 | The day's meetings as headings in a new daily note? | **Yes, from the template** (the user, 2026-12-27): `{{meetings}}`, and `events()` in templates with logic. Only where the template asks for it |

## 6. Risks

- **Items that become events by surprise.** The rules in section 2 keep dates alone out. Step 1 should count, on a scratch copy of a real vault, what would show, before any view is built.
- **Task lines with a time** keep it in their description, so task lists and queries show it as text there. The time comes first, so the Tasks plugin still finds its fields at the end of the line.
- **A task's own line has one time.** Several sittings go under it as events (3.9), which only Ox reads as part of the task.
- **Times written without quotes** (`startTime: 14:00`) read as text in some YAML versions and as a number in others. Ox must accept both and keep what is there.
- **Clock changes.** Times are local, so a day with 23 or 25 hours is drawn with 24, and an event in the missing hour looks as if it existed.
- **Dragging differs between engines.** WebKitGTK and Android's webview need their own checks, above all for telling a scroll from a drag.
- **Repeats are hard to get right.** Endless rules are only worked out for the range shown, and "this and later ones" makes two lines of one.
- **Headings are made once,** when the note is. A meeting changed or cancelled afterwards leaves its heading behind; Ox removes none by itself.
- **Matching by title is by its words.** A heading spelt differently is not matched, and a title changed by hand in the list loses its earlier sections (nothing in them changes). Offering the titles while typing, and the question when a title is changed in the calendar, are there to prevent both.
- **More in the index:** every list item is now looked at for event fields. The indexing time is to be compared before and after step 1.

## 7. What turned out differently

- **`events.convert` became four calls,** each for one thing: `events.to_note`, `events.take_notes`, `events.add_sections`, and `section.set` for a heading made an event.
- **Sealed notes** can be picked up in the calendar; the change is then refused, with the reason. The calendar does not know which notes are sealed until it writes.
- **Snoozing an event** is kept on the device. Rewriting `start-15m` in a line that repeats would have moved the reminder for every later day.
- **`events:from-heading`** leaves the heading as it is, time included, so that links to it keep working.
- **The scroll at the grid's edges** waits a moment, so that a drag only passing over an edge does not move the hours.
- **An event note made from a line** takes the line's tags as its own; the link left behind has none.
- **The count of what would show** (Risks) was not made: it needs a copy of a real vault, which the work had no access to.

In phase B:

- **Only `RRULE`s are worked out by the `rrule` crate.** The `.ics` format, its zones and its exceptions are read by Ox's own code (`crates/ox-core/src/calendars/`), as Outlook names zones in Windows' way and describes them in the file.
- **An event note made from a meeting is tied to it** by two keys, `icsUid` and `icsDay`. Without them the calendar would show the meeting twice, and the note would stay behind when the meeting moved.
- **A rule is translated only if it can be checked:** the days of the `rrule` and of `repeat` are compared over about nine years. Otherwise the rule stays as it is.
- **The calendars are not in Settings** as a list, but added and changed by commands (`calendars:add`, `calendars:edit`), as GitHub's projects are.
- **A calendar is added on each device,** as its address is not in the vault.
