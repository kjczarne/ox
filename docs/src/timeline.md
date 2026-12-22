# Deadline timeline

The deadline timeline plugin (on by default) draws open tasks as bars, from their start or scheduled date to their due date, so you can see what is coming and what is late. It has two forms: a `timeline` block for notes, and the **Deadlines** tab, which can also show the same tasks as a month calendar, or as a graph of what each task waits for.

## The timeline block

````markdown
```timeline
not done
path does not include Archive
window 3 days before, 3 weeks after
```
````

`timeline:insert-block` inserts one at the cursor. In a daily note the block is centred on the note's date, and counts days left from that date; elsewhere it is centred on today.

It lists every open task due by the end of the window, however late, coloured by how soon it is due:

| Colour | Due |
| --- | --- |
| Red, with stripes for each day late | Before today |
| Orange | Today |
| Yellow | Within 3 days |
| Blue | Within a week |
| Grey | Later |

Tasks due after the window appear as chips under it ("Further out"). Cancelled tasks never show.

Apart from the lines below, a timeline block takes the [Tasks query language](tasks.md#the-tasks-block): filters, `sort by`, and `group by`, which becomes lanes.

| Line | Effect |
| --- | --- |
| `window 3 days before, 3 weeks after` | The days around the centre date (`window 10 days after` changes only one side) |
| `bar from earliest` / `start` / `scheduled` | Where bars start (default: the earlier of start and scheduled) |
| `show done` | Finished tasks, with a ✓ on the day they were done and how late or early (without it, a block leaves finished tasks out, even with `done` among its filters) |
| `show scheduled` | Tasks with a scheduled date and no due date, as diamonds |
| `show recurrences` | The next dates of recurring tasks, as dashed circles |
| `hide dependencies` | No arrows between tasks |
| `show critical path` | The [critical path](#the-critical-path), outlined |
| `layout graph` | The tasks it finds as a [graph](#the-graph) of what they wait for, instead of bars |
| `later chips 8` / `hide later` | How many tasks due after the window to list |

## The Deadlines tab

`timeline:open` opens the timeline in a tab of its own, for looking further ahead. Its toolbar:

- **Days, Weeks, Months:** zoom (also `+` and `-`).
- **‹ Today ›:** move through time (also `[`, `]` and `t`).
- **Timeline, Calendar, Graph:** bars over time, [a month calendar](#the-calendar) (also `c`), or [the graph](#the-graph) of what tasks wait for (also `g`).
- **Lanes:** group by tag, note, folder, priority, or board list (a [Kanban board](kanban.md)'s lists; the same as `group by heading`).
- **Lanes by person:** one lane for each assignee (`group by assignee` in a block). With the [Team plugin](team.md#on-the-timeline) on, each lane has a strip of that person's load week by week, and each bar a `◆` at its forecast finish, with a dashed tail when that is after its due date.
- **Whose:** everyone's tasks, mine, a team's, or one person's ([People](team.md#people)).
- **Sources:** with the [GitHub plugin](github.md), a switch for each project and search, to show its items beside your tasks. A project's iterations are bands behind the bars.
- **Finished, Recurrences, Scheduled only, Dependencies, Critical path:** layers to show or hide: finished tasks, the next dates of recurring tasks, tasks with a scheduled date and no due date, the arrows between tasks, and the [critical path](#the-critical-path) (also `p`). Each says how many tasks (or arrows) it has in the dates shown, and is dimmed when it has none, so you can tell an empty layer from one that is off.
- **Filter:** text, a `#tag`, or a Tasks line such as `path includes Projects` (`/` focuses it).

The tab remembers its settings, and the workspace keeps it open across restarts.

## The calendar

**Calendar** (or `c` with the timeline focused) shows the Deadlines tab's tasks as a month, a week to a row:

- An open task is on the day it is due.
- A task with a scheduled date and no due date is on that date, marked ⏳ (with Scheduled only on).
- A finished task is on the day it was done, struck through and marked ✓ (with Finished on).
- A recurring task is also on its next dates, marked ↻ (with Recurrences on).

On each day, what is due comes first, then by priority. Weeks start on the day the [calendar plugin](daily.md#the-calendar) starts them. The filter and the layers apply as on the timeline; lanes and zoom do not.

- **Click** a task to edit it; **Ctrl+click** opens its note at the task, and **middle-click** opens it there in a new tab.

With the calendar focused:

| Keys | Does |
| --- | --- |
| Arrows, or `h` `j` `k` `l` | Move the selected day (into the next or last month at the edges) |
| `[` / `]` | The previous / next month |
| `t` | This month, with today selected |
| Enter | Go into the day's tasks; there `j` / `k` move, Enter edits, `x` completes, `o` opens, Esc goes back to the days |
| `c` | Back to the timeline |

## The graph

**Graph** (or `g`) shows the tasks the filter finds that wait for others or are waited for, each to the right of the tasks it waits for, with an arrow from each task to those waiting for it. Chains are drawn whole: a task outside the filter that a chain passes through is drawn faded. Tasks that are not linked to any other are left out, and counted in the corner. Groups of tasks that are not linked to each other are stacked, the soonest due first. At phone width the graph runs top to bottom.

Each task shows its description, when it is due, its ID and its assignees, with ✓ when finished, ◐ in progress, ⛔ when it waits for an open task and ⚠ for a [problem](tasks.md#dependencies). An arrow is red when the waiting task starts on or before the day the other is due, dashed when the other is finished, and marked in a loop.

- **Click** a task to edit it; **Ctrl+click** opens its note, and **middle-click** opens it in a new tab.
- **Alt+click** a task (or `f`) shows only it and its neighbours, as many levels each way as *Settings → Tasks* says; **Esc** or *Show all* shows every task again.
- **Drag** the background to pan, **Ctrl+wheel** (or two fingers) to zoom.

With the graph focused:

| Keys | Does |
| --- | --- |
| `h` / `l` | Along an arrow: to a task it waits for / a task waiting for it |
| `j` / `k` | Down / up its column |
| Enter | Edit the task |
| `x` | Complete it |
| `a` | Assign it |
| `o` | Open its note |
| `f` | Show it and its neighbours |
| Esc | Every task again |
| `p` | The critical path on or off |
| `+` / `-` / `0` | Zoom in, out, to fit |
| `g` / `c` | The timeline / the calendar |

A timeline block with `layout graph` draws the same graph in a note.

## The critical path

The critical path is the chain of open tasks that decides when the last of them can finish: from the task due last, back through the task it waits for that is due last, and so on. Moving any of them later moves the end. With **Critical path** on (or `p`, or `show critical path` in a block), its bars and arrows are outlined on the timeline and the graph. `is critical` finds its tasks in any [tasks query](tasks.md#the-tasks-block).

## Changing tasks on the timeline

- **Click** a task to edit it; **Ctrl+click** opens its note at the task, and **middle-click** opens it there in a new tab.
- **Drag** a bar's right end to change the due date, its left end to change the start (or scheduled) date, or its middle to move both. Moving a task later moves the tasks waiting for it, as *Settings → Tasks* says ([Moving a task pushes the tasks waiting for it](tasks.md#moving-a-task-pushes-the-tasks-waiting-for-it)); while you drag, the tip says how many will move and their bars are outlined. Hold **Shift** to move the task alone.

With the timeline focused (click it, or Tab to it):

| Keys | Does |
| --- | --- |
| `j` / `k` | Select the next / previous task |
| `h` / `l` | Move the due date a day earlier / later |
| `H` / `L` | Move the start date a day earlier / later |
| Enter or `e` | Edit the task |
| `x` | Complete it (or reopen a finished one) |
| `o` | Open its note at the task |
| `g` / `c` | The graph / the calendar (in the tab) |
| `p` | The critical path on or off (in the tab) |
| Esc | Back to the editor (in a block) |

Every change is written at once and shows a notice with **Undo**. Several changes to one task in a row share one Undo, which goes back to where you started.

## Kanban boards

Cards on [Kanban boards](kanban.md) are tasks, so cards with dates are on the timeline like any task. A card's bar shows the list it is in on its board (To Do, Doing…). A board's **Timeline** button (or `kanban:timeline`) opens the Deadlines tab beside it, showing only that board's open cards, one lane per list; **Ctrl+click** a bar there to go back to the card on the board.

## Dependencies

Tasks with `id` and `dependsOn` fields are linked ([Dependencies](tasks.md#dependencies)): an arrow runs from a task to each task waiting for it, red when the waiting task starts before the other is due. A task waiting for an unfinished task is faded and marked ⛔; hover over it to see what it waits for. A task that waits for several has an arrow from each, and an ID two tasks share links to both.

## Options

Settings → Plugin options → Deadline timeline:

| Option | Default |
| --- | --- |
| Days before, days after (the block's window) | 3, 21 |
| Soon, this week (colour thresholds, in days) | 3, 7 |
| Further-out chips | 8 |
| Bars start at | Earlier of start and scheduled |
| Lines for every timeline (query lines added to every block and the tab) | none |
| Drag to reschedule | on |
| Dependency arrows | on |
| Dim blocked tasks | on |
| Deadlines view zoom | Weeks |

A block's own lines override these.
