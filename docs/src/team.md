# Team planning

Tasks can say who they are for and how long they take. With people's hours a week, Ox shows each person's load week by week, the order their tasks would be done in, and the tasks that still lack an owner, a priority, an estimate or a due date. The tasks come from your notes and, with the [GitHub plugin](github.md), from GitHub Projects.

All of it is the Team plugin's, which is on by default. Its settings are under Settings → Team.

## People

Settings → **People** lists your teammates and adds, edits and removes them. They are kept in `.ox/config.toml`, so they travel with the vault:

```toml
[people."Jane Doe"]
aliases = ["Jane", "jdoe"]
github = "janedoe"
email = "jane@example.com"
team = "Platform"
capacity = "30h"
away = ["2026-12-22..2027-01-02", "2027-01-15"]
color = "#2a9d8f"
```

| Key | Meaning |
| --- | --- |
| `aliases` | Other names for them in `[assignee:: …]`, matched without regard to case |
| `github` | Their GitHub login: GitHub items assigned to that login are theirs |
| `email` | Joins them to Git and `.mailmap` ([Who wrote what](authorship.md)) |
| `team` | The team they are in, for the Team tab and the Deadlines filter |
| `capacity` | Hours a week (`30h`, `4d`); empty: the plugin's *Hours a week* |
| `away` | Days (`2027-01-15`) and ranges (`2026-12-22..2027-01-02`) they are away |
| `color` | Their colour, for their tasks, lines and comments |

A name written on a task that no entry knows is still a person, shown as written.

**Me** is who Git says you are (`user.name` and `user.email`), joined to your entry by address or name. `[assignee:: me]` and `assignee is me` mean you.

## Assignees and estimates

```markdown
- [ ] Draft the budget [assignee:: Jane Doe] [estimate:: 6h] [due:: 2026-12-21]
- [ ] Review the slides [assignee:: Jane, Sam Lee] [estimate:: 1.5d]
```

- **Assignees:** `[assignee:: …]` (or `assignees`), several separated by commas; a `[[link]]` to a person's note works too. A task without one takes its note's `assignee:` or `assignees:` frontmatter.
- **Estimates:** `[estimate:: …]` takes `90m`, `4h`, `1.5d` or `1d 2h`. A bare number is hours, and a day is the plugin's *Hours in a day* (8).
- **Other fields** on a task line (`[project:: …]`, `[gh_ticket:: …]`) are shown as chips in task lists, and queries can ask for them.

These fields are written in the Dataview form in either task format, as the emoji format has no emoji for them.

**Setting them:**

- the [task editor](tasks.md#completing-rescheduling-and-editing) has Estimate and Assignees boxes, with everyone listed to pick from;
- `task:assign` (`a` in the Team tab and on boards) picks a person, each listed with their free hours in the task's week, you first;
- `task:estimate` (`e`) asks for an estimate.

**On boards and the timeline:**

- Kanban cards show their assignees' initials in their colours, and their estimate. A card's menu has *Assign to…*.
- Moving a card into the list named in *Delegated list* (default `Delegated`) asks who it is for.
- The [Deadlines tab](timeline.md#the-deadlines-tab) has lanes by person and a filter: me, a team, or one person.

**In queries:**

| Statement | Matches |
| --- | --- |
| `assignee is Jane Doe`, `assignee is me`, `assignee is not …`, `assignee includes …` | Tasks by who they are for |
| `assignee in team Platform` | Tasks for anyone in a team |
| `has assignee`, `no assignee` | Tasks with or without one |
| `estimate above 4h`, `estimate below 1d`, `has estimate`, `no estimate` | Tasks by their estimate |
| `field project is Atlas`, `field project includes atl`, `has field project`, `no field project` | Tasks by any other field |

`group by` and `sort by` take `assignee`, `estimate` and `field <key>`. A task with two assignees appears in both groups, as a task with two tags does under `group by tags`.

## Capacity and load

- **Capacity:** a person's hours per work day are their hours a week divided by the work days (*Work days*, Monday to Friday). There are none on days away, nor on days already gone.
- **Load:** each open task adds its estimate, or *Estimate for tasks without one* (2h), to its assignees' load:
  - **spread** evenly over the work days from its start (the start date, else the scheduled date, else today) to its end (the due date, else the end of its iteration);
  - **late:** a task past its due date counts today;
  - **no end:** a task without a due date or an iteration counts in the person's *No end* total, not in a week;
  - **shared:** a task for two people counts half for each.
- **The forecast** works through each person's open tasks in order of priority, then urgency (as `sort by urgency`), then due date, filling each work day's hours. A task waits for its start date, and for the tasks it depends on (`⛔` or `[dependsOn:: …]`, [Dependencies](tasks.md#dependencies)), whoever they are for: a task waiting for a colleague's starts the day after the colleague's forecast finish. A task waiting for one nobody is assigned to waits until that task's due date; one in a loop is never worked, and counts as at risk. The day its hours run out is its forecast finish; a finish after the due date marks it **at risk**.

## The Team tab

`team:open` opens the Team tab. At the top, a team (or Everyone), and, with GitHub projects, a source. Each person's row holds their tasks from every note and source; tasks matching *My work* (a Tasks query, such as the tasks on a work board) count as yours too. Tasks from GitHub that nobody has are in a *Nobody* row.

It has three layouts, switched with `1`, `2` and `3`:

- **Load:** people (grouped by team) against weeks: each cell is their hours against their capacity (this week's from today on), as a bar that turns amber from 85% and red over 100%, with `+2?` for tasks counted at the default estimate. The last column is the *No end* total. With a project chosen as the source, the columns are its iterations. `h` `j` `k` `l` move, `Enter` shows that person's queue, `[` and `]` move through time.
- **Queue:** one person's open tasks in the order the forecast works them, each with its estimate, due date and forecast finish, `⚠` where it is at risk.
- **Triage:** the tasks that lack an assignee, a priority, an estimate or a due date, each marked with what it lacks. The list empties as they are filled in.

In Queue and Triage, `j` and `k` move, and these keys act on the selected task:

| Key | Does |
| --- | --- |
| `a` | Assign it |
| `+` `-` | Raise or lower its priority (reordering the queue) |
| `e` | Set its estimate |
| `h` `l` | Move its due date a day earlier or later |
| `d` | Type a due date (`fri`, `+3d`, a date; empty clears it) |
| `i` | Its iteration (GitHub items) |
| `Enter` | Edit it in the task editor |
| `o` | Open its note, or the note tied to a GitHub item |
| `g` | Open it on GitHub |

Every change is a task edit with an Undo notice: a note's line is rewritten, a GitHub item's change is pushed.

On a phone, Load shows one person at a time, a week to a row.

## On the timeline

In the Deadlines tab with lanes by person:

- a thin strip under each lane shows that person's load, week by week, in the Team tab's colours;
- a `◆` marks each task's forecast finish, red with a dashed tail when it falls after the due date;
- a GitHub project's iterations are bands behind the bars.

## For agents

The [MCP server](mcp.md) has a read-only `team_load` tool: each person's hours against their capacity, week by week, or with a person, their queue with forecast finishes. `query_tasks` takes the statements above. An agent can answer "who can take this next week?" or "what is at risk?".

## Settings

| Setting | Default | Meaning |
| --- | --- | --- |
| Hours a week | `30h` | For people whose entry gives none |
| Hours in a day | 8 | For estimates in days |
| Work days | `mon tue wed thu fri` | The days people work; a range such as `mon-fri` works too |
| Estimate for tasks without one | `2h` | What a task without an estimate counts |
| My work | (empty) | A Tasks query whose tasks count as yours |
| Team shown first | (empty) | The team the Team tab opens on |
| Delegated list | `Delegated` | Moving a Kanban card into a list of this name asks who it is for |
