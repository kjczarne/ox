---
aliases:
  - Ox task dependencies
  - Ox task graph
tags:
  - ox
  - proposals
  - tasks
  - timeline
created: 2026-12-22
updated: 2026-12-22
status: implemented
---

# P20. Ox task dependencies: writing them, keeping them in order, and a task graph

P20. Proposed on 2026-12-22. It comes from the user's request, made after a look at what Ox does with dependencies today: "Yes, I need the listed things fixed. Consider the fact that one task can depend on multiple tasks to finish and one task can block multiple other tasks from starting. Going a step further, because task dependencies can be complex, it would be good to add a task graph view whenever opening a task modal (clicking a node in the graph would open a modal for the respective task and going back and forward within the modal window would be useful). Also a task graph view in the deadlines plugin as an alternative to the classical Gantt chart view would be beneficial to have."

That look found five things to fix:

1. **Nothing helps you write dependencies.** There is no command to link two tasks, no suggestions after `⛔` or `dependsOn::`, and no field for them in the task editor. Kanban cards hide the fields.
2. **Dragging a bar on the timeline moves that task alone.** The tasks waiting for it keep their dates, and the arrow just turns red.
3. **The Team forecast follows dependencies among one person's own tasks only.** A task waiting for a colleague's is not held up.
4. **Bad links go unreported.** Nothing reports a `dependsOn` that names no task, two tasks sharing an ID, or a loop.
5. **`is blocked` and `is blocking` differ from the Tasks plugin's.** A finished task can count as blocked. A task that only finished tasks wait for counts as blocking.

The request adds two new things:

- **A graph in the task editor.** Clicking a node shows that task in the editor, and Back and Forward move through the tasks shown.
- **A Graph layout in the Deadlines tab,** beside the timeline (the Gantt chart) and the calendar.

**Many to many throughout.** A task can wait for any number of tasks and block any number. Every part below is built for that:

- the editor has lists for both directions;
- a push waits for the latest of everything a task waits for;
- the graph is a directed graph whose nodes can have many parents and many children.

Every decision was taken on 2026-12-22 (section 1), and the user asked for it to be built. It was built the same day on the branch `task-dependencies`, and is in the design doc as OX-189 to OX-196. Section 6 says what turned out differently from the plan.

## 1. Decisions

**Taken on 2026-12-22:**

| Question | Decision |
| --- | --- |
| How far a push moves a waiting task | **A three-way setting,** *Push waiting tasks* in Settings → Tasks (`[tasks] push_waiting`). Some people want tasks to stay at fixed intervals from each other; others want the room between them to absorb a change. Either way a task keeps its length: its start, scheduled and due dates move by the same number of days. Ox starts on *Use up the slack*. The three choices:<br>• **Off:** nothing else moves.<br>• **Keep the gaps** (`keep_gaps`): every open task further down the chain moves by as many days as the task that moved, so the intervals stay fixed.<br>• **Use up the slack** (`use_slack`): a waiting task moves only as far as it must, to start the day after the latest due date of everything it waits for. A task with enough room does not move. |
| Moving a task earlier | **Nothing is pulled along.** The waiting tasks keep their dates; pulling them would make a mess. |
| When a push happens | **Whenever a task moves later in Ox:** dragging a bar or its end, `h` and `l`, and the task editor's dates, in the mode the setting gives. **Shift+drag** moves only the bar. Typing a date into a note never pushes, and nor does an agent writing a note. |
| IDs that Ox makes | **Ox makes its own,** six lowercase letters and digits and unique in the vault, in the line's own format. **The user can always override them:** type any ID into the line, set one in the task editor, or rename one there. |
| The ID in the task editor | **Shown and editable.** Renaming an ID rewrites every task that names it, in the same save. |
| How much the editor's graph shows | **The immediate neighbours by default:** one level of what the task waits for, and one level of what waits for it. Two settings in Settings → Tasks change this: *Graph depth before* and *Graph depth after* (`graph_depth_before`, `graph_depth_after`). |
| Unsaved changes when you go to another task in the editor | **Ask first:** *Save and go*, *Discard and go* or *Stay*. |
| Which tasks the tab's Graph shows | **The full dependency view,** from the tab's own choices without its dates: the filter, *Whose*, the sources and *Finished*. Only tasks with a dependency are drawn. Tasks they link to that fall outside the filter are drawn faded, so no chain is cut short, and a line says how many tasks without dependencies are not shown. **Alt+click** on a node (or `f` on the selected one) focuses on it, cut off at the depths set in Settings → Tasks. Esc, or Alt+click on the background, goes back to the full view. |
| How the graph is laid out | **In layers, by Ox's own code:** prerequisites on the left, or at the top at phone width. It needs no new library, and the layout is a DOM-free module with unit tests. |
| The graph in a `timeline` block | **Yes:** a `layout graph` line draws the block's tasks as a graph. |
| A recurring task with an ID, when it is completed | **The next occurrence's ID is `<id>-<occurrence number>`.** Completing `wr` makes the next occurrence `wr-2`, then `wr-3`, and so on: an ID that already ends in `-<number>` counts up, to the next number not in use. The finished occurrence keeps its ID, so the tasks waiting for it are free. The next occurrence keeps what it waits for. |
| In the forecast, a task waiting for a task nobody is assigned | **It waits for that task's due date.** When there is none, it is not held up, and its forecast says it waits for an unplanned task. |
| Tasks from sources (GitHub, Planner) | **Later.** They hold no IDs in the vault, so they cannot take part. GitHub's issues have *blocked by* links of their own, which a later proposal could read. |
| A critical path (the chain that sets the end date) | **Now,** in this proposal (3.8). |

## 2. Today

### In Ox (1.10.1)

- **Both formats are read** (`tasks.rs`). Several IDs are separated by commas (`⛔ a1,b2`, `[dependsOn:: a1, b2]`):

  | | Dataview fields | Tasks plugin emoji |
  | --- | --- | --- |
  | ID | `[id:: a1]` | `🆔 a1` |
  | Depends on | `[dependsOn:: a1]` | `⛔ a1` |

- **The index** keeps each task's `id` and `depends_on`. Nothing builds the graph once for every use. The queries, the timeline and the forecast each build their own view of it.
- **Queries** (`taskquery.rs`) have `is blocked`, `is not blocked`, `is blocking` and `is not blocking`:
  - `is blocked` ignores the task's own status.
  - `is blocking` counts finished tasks among those waiting.
- **The timeline and its calendar** (`timeline.rs`, `plugins/timeline/`):
  - An arrow runs from each task to the tasks waiting for it. It is red when the waiting task starts on or before the day the other is due.
  - A task waiting for an open task is faded and marked ⛔, and hovering over it shows what it waits for.
  - The *Dependencies* layer counts the arrows.
  - When an ID is shared, the arrows use the first task that holds it.
- **The Team forecast** (`team/plan.rs`):
  - It works through one person's tasks at a time, and waits for `dependsOn` among them only.
  - A task in a loop never becomes ready, so it is at risk with no reason given.
- **The task editor** (`components/TaskEditor.tsx`):
  - It has fields for the description, status, priority, recurrence, dates, reminder, estimate and assignees, with a preview of the line.
  - It has no ID or dependency fields, and `set_fields` refuses `id` and `dependsOn` (they are in `OWN_KEYS`).
  - It shows one task at a time and keeps no history.
- **Edits from views** (`taskedit.ts`) write one line each, with an Undo for that line.
- **Recurring tasks:** completing one with an ID writes the next occurrence with the same ID. A block ID is dropped from the next occurrence, but a task ID is not, so two tasks share it from then on.
- **Kanban cards** hide `id` and `dependsOn`, and do not mark a blocked card.
- **The local graph pane** (`components/Panes.tsx`) draws links between notes with `d3-force`. A force layout suits a web of notes; it does not show the order a chain of tasks runs in.
- **Settings** has no section for tasks: the `[tasks]` options are in `.ox/config.toml`, imported from the Tasks plugin's settings.

### In Obsidian

- **The Tasks plugin** (dependencies since 6.1) uses `🆔` and `⛔`; Dataview's format uses `[id:: …]` and `[dependsOn:: …]`.
  - An ID is made of letters, digits, `_` and `-`.
  - IDs are meant to be unique across the vault, but nothing checks this. A task depending on a shared ID depends on every task that has it.
  - Several dependencies are separated by commas. One page of its documentation allows spaces after the commas and another says there are none, so Ox should read both and write none.
- **Its edit dialog** has *Before this* (tasks that must be finished first) and *After this* (tasks that can start only once this one is finished), each searching task descriptions. When the dialog is applied, IDs are added to tasks that are newly depended on, and the `dependsOn` fields are adjusted.
- **Its suggestions** (since 7.4):
  - After `⛔`, it searches open tasks by description, and gives the chosen task an ID if it has none.
  - After `🆔`, it offers a generated unique ID.
- **Its `is blocked` and `is blocking`** need both tasks to be open (to do, in progress, or on hold). A finished, cancelled or non-task status is never blocked or blocking. Only direct dependencies count.
- **Loops:** its documentation says not to create circular dependencies, and nothing checks for them.
- **Nothing draws dependencies as a graph** or moves the tasks waiting for one that moved. People who want a picture draw a Mermaid chart by hand, or use a Gantt plugin.

## 3. Design

### 3.1 One dependency graph (core `taskgraph.rs`)

- **Built from the index's tasks,** and cached for each version of the index, as the link graph is.
  - Its nodes are tasks with an ID or a `dependsOn`.
  - Its edges run from a prerequisite to the task waiting for it.
  - A `dependsOn` naming an ID that several tasks share links to all of them, as in the Tasks plugin.
- **Problems found:**
  - a `dependsOn` that names no task;
  - an ID held by more than one open task;
  - a task that waits for itself;
  - a loop, found as the strongly connected parts of the graph.
- **Everything uses it:** the query filters, the timeline's arrows and ⛔, the forecast, the checks, pushing, the critical path and the graph views.
- **The filters follow the Tasks plugin:**
  - `is blocked`: the task is open, and waits for an open task.
  - `is blocking`: the task is open, and an open task waits for it.

### 3.2 Writing dependencies (core `tasks.rs`, `rpc.rs`)

- **`FieldEdits` gains `id` and `depends_on`** (a list). Each is written in the line's format, as `🆔 a1` and `⛔ a1,b2`, or `[id:: a1]` and `[dependsOn:: a1,b2]`. Only that field changes.
- **New IDs** have six lowercase letters and digits, and are unique in the vault. Any ID the user gives is kept as given, if it is made of letters, digits, `_` and `-`.
- **Recurring tasks:** the next occurrence's ID is `<id>-<n>` (section 1).
- **`tasks.link` makes one change across several tasks:**
  - what it does:
    - sets a task's *waits for* and *blocks* lists;
    - adds IDs to the tasks that need one;
    - renames an ID, together with every `dependsOn` naming it.
  - how it writes:
    - It checks every line against the hash of its version before it writes any of them.
    - It refuses a change that would make a loop, and says how: "That makes a loop: Draft budget waits for Review, which waits for Draft budget."
    - It returns the lines written, and the edits that undo them all, for one Undo.
- **A small batch call, `tasks.update_many`,** puts several lines back, for that Undo and for pushes (3.7).
- **Agents** keep writing task lines through the note tools. MCP's `query_tasks` already shows each task's line, IDs included, and `task_graph` (3.6) adds the graph.

### 3.3 Help while writing (UI)

- **Suggestions** (`registerCompletionSource`):
  - After `⛔ `, `[dependsOn:: ` or a comma inside either, Ox lists open tasks by description, fuzzily, with the note each is in.
  - Picking one inserts its ID. A task with none is given one first, by one write to its line with an Undo.
  - After `🆔 ` or `[id:: `, Ox offers a fresh ID.
- **Hovering over an ID** in a task line shows the tasks it stands for: "Waits for: Draft the budget (Plans)", or "Blocks 2 tasks: …".
- **Commands,** each with help text and a palette entry, and no default hotkey:
  - `tasks:wait-for`: pick the tasks that the task at the cursor waits for;
  - `tasks:block`: pick the tasks it blocks;
  - `tasks:graph`: open the task editor at its graph.
- **Checks** on the task's line, from the core's `lint.note` with a new source, `tasks`. They cover an unknown ID, a shared ID and a loop. They show in the editor, in the Problems list (`lint.all`) and in MCP's `validate`.

### 3.4 The task editor: dependencies and a graph

- **Two fields,** like the Tasks plugin's *Before this* and *After this*: **Waits for** and **Blocks**.
  - Each holds chips with the task's description and note. **✕** removes a chip, and finished tasks are struck through.
  - **+** opens a picker of open tasks, searched by description.
- **ID:** shown, and editable (a rename rewrites the tasks that name it).
- **Saving makes one call,** `tasks.link` together with the other fields. The preview names the other lines that change: "Also changes 2 lines in 2 notes", or "Moves 3 waiting tasks later" (3.7).
- **The graph** sits under the fields, in a section that folds; the editor remembers whether it was folded.
  - It shows the task with its neighbours to the depths in Settings → Tasks (one level each way unless changed), with the task itself picked out.
  - It is drawn by the same code as the tab (3.5).
- **Going from task to task:**
  - A click on a node, or Enter on it, shows that task in the editor.
  - **Back** and **Forward** (‹ › beside the title, and Alt+← and Alt+→) move through the tasks shown in this editor, as a browser does. The history lasts until the editor closes.
  - Ctrl+click or a middle click opens the task's note in a new tab, as elsewhere.
- **Unsaved changes:** going to another task asks *Save and go*, *Discard and go* or *Stay*.
- **At phone width,** the fields come first and the graph below, laid out top to bottom. A finger pans the graph and a pinch zooms it, and ‹ › are buttons.
- **Tasks from sources** show no dependency fields and no graph (section 1).

### 3.5 Drawing the graph (UI `plugins/timeline/graph-model.ts`, `graph.ts`)

- **The layout** (`graph-model.ts`, pure and unit-tested):
  - Layers run from left to right: a task's column is the length of the longest chain leading to it.
  - Within a column, tasks are ordered to cross fewer edges (a few sweeps by barycentre), and then by due date.
  - Separate groups are stacked, the one with the earliest due date first.
  - At phone width, the layers run from top to bottom.
- **A node** shows:
  - the description, shortened;
  - the due date and the days left, in the timeline's colours (late, today, soon, this week, later);
  - ✓ when finished, ◐ in progress, ⛔ when it waits for an open task;
  - the assignees, and ⚠ for a problem.

  It is faded when it falls outside the filter, and outlined when it is on the critical path.
- **An edge** is an arrow:
  - red when the waiting task starts on or before the other is due (the timeline's rule);
  - grey and dashed when the prerequisite is finished;
  - thick when it is on the critical path;
  - marked when it is part of a loop.
- **Keys:**
  - `h` and `l` move along the edges, to what the task waits for and to what waits for it; `j` and `k` move within a column;
  - Enter edits the task, `x` completes it, `o` opens its note, `a` assigns it;
  - `f` focuses on the selected task (in the tab), and Esc goes back to the full view;
  - `p` shows or hides the critical path;
  - `+` and `-` zoom, and `0` fits the graph to the view.
- **The mouse:**
  - Dragging the background pans and the wheel zooms.
  - A click edits a task, and Ctrl+click or a middle click opens its note.
  - Alt+click focuses on a task (in the tab).

### 3.6 A Graph layout in the Deadlines tab

- **The layout switch** becomes *Timeline | Calendar | Graph*:
  - `g` switches to the graph and back, as `c` does for the calendar;
  - the tab saves the layout, and the task in focus, with its other settings;
  - zoom, ‹ Today ›, and the lanes do not apply to the graph, and are hidden.
- **Which tasks:** the full dependency view, and Alt+click to focus (section 1).
- **In a note,** a `timeline` block with `layout graph` draws its tasks as a graph.
- **`tasks.graph`** serves both the tab and the editor:
  - it is given a query, or a task and the depths before and after;
  - it returns the nodes, edges, groups, critical path and problems.

  MCP's `task_graph`, which is read-only, gives agents the same.

### 3.7 Pushing waiting tasks along (core `tasks.reschedule`; UI)

- **The modes** (section 1), each used when a change moves a task's due date later:
  - **Use up the slack:** an open task waiting for open tasks should start after the latest of their due dates, the timeline's rule the other way round. Every open task waiting for the moved one that would now start on or before its new due date is moved later, just far enough. This goes on along the chain, each task waiting for the latest of everything it waits for.
  - **Keep the gaps:** every open task waiting for the moved one, directly or further down the chain, moves by the same number of days. A task waiting for several moved tasks moves by the largest of their moves.
- **What a push leaves alone:**
  - finished tasks;
  - a waiting task with no dates, and what waits for it;
  - tasks from sources, which take no part (section 1).
- **One call, `tasks.reschedule`,** does it:
  - It takes the task's new dates and the mode (`push`), which the UI takes from the setting.
  - It works out the moves over the whole vault, so tasks off screen and in other notes are moved too.
  - It writes them as `tasks.link` does, checking every line before it writes any.
  - It returns the moves and one undo. A `dry_run` works out the moves without writing them.
- **While dragging,** the tip says "Due Fri 9 · moves 3 waiting tasks" (a dry run as the day changes), and the bars on screen that would move are drawn as outlines at their new dates.
- **Afterwards,** one notice says "Due Fri 9 · moved 3 waiting tasks", and its Undo puts every line back.

### 3.8 The critical path (core `taskgraph.rs`)

- **What it is:** in each group of linked open tasks, the chain that sets the group's end. Moving any task on it later moves the end later.
- **How it is found:**
  - A task's end is its due date, else its scheduled date, else its start. A task with none of them ends when the latest of what it waits for ends.
  - The path starts from the open task that ends last (on a tie, the one at the end of the longer chain).
  - It goes back one step at a time, each time to the prerequisite that ends last, the one with the least room, until it reaches a task that waits for nothing open.
- **Where it shows:**
  - in the graph, in the tab and in the editor (3.5), with `p` to show or hide it;
  - on the timeline, as a layer, *Critical path*, which outlines its bars and thickens its arrows;
  - in `tasks.graph` and `timeline.query`, as a mark on each task and arrow;
  - in queries, as a filter, `is critical`.

### 3.9 The forecast across people (core `team/plan.rs`)

- **Everyone is forecast together,** day by day, each with their own hours. A task becomes ready once everything it waits for is forecast to finish, whoever has it.
- **A prerequisite that nobody is assigned** is handled as decided in section 1.
- **A task in a loop** gets no finish. It is at risk, and the reason given is "in a loop".
- **`team.forecast`** gives, for each task waited for, whose task it is.

### 3.10 Kanban cards

- **A blocked card** shows ⛔, and hovering over it shows "Waiting for: …".
- **A card others wait for** shows "blocks 2".
- **The IDs** stay hidden.
- **Enter** opens the task editor, with its graph.

### 3.11 Settings → Tasks

A new section of Settings for the task options that belong to no plugin, written to `[tasks]` in `.ox/config.toml`:

| Setting | Key | Default |
| --- | --- | --- |
| Push waiting tasks | `push_waiting`: `off`, `keep_gaps` or `use_slack` | `use_slack` |
| Graph depth before (levels of what a task waits for) | `graph_depth_before` | 1 |
| Graph depth after (levels of what waits for it) | `graph_depth_after` | 1 |

### 3.12 Not in this proposal

- **Dependencies on tasks from sources,** and GitHub's *blocked by* links (section 1).
- **Other kinds of link,** such as start to start, or a gap of some days: every link is *finish before start*, as in the Tasks plugin.
- **Linking tasks by dragging** from one node to another. The editor's fields and the commands do it for now.

## 4. Steps

| # | Step | Effort |
| --- | --- | --- |
| 1 | The core's dependency graph (3.1): problems, the critical path (3.8), the Tasks plugin's `is blocked` and `is blocking`, `is critical`, and checks in `lint.note`, with unit tests | 2 days |
| 2 | Writing links (3.2): `id` and `depends_on` in both formats, new IDs, `tasks.link` and `tasks.update_many` with one Undo, loops refused, and recurring tasks' IDs. Round-trip tests on lines in both formats | 1.5 days |
| 3 | Help while writing (3.3): suggestions, hovers, the three commands with help texts | 1 day |
| 4 | The task editor's Waits for, Blocks and ID (3.4), and Settings → Tasks (3.11) | 1.75 days |
| 5 | The graph (3.5): the layout in `graph-model.ts` with unit tests, drawing, keys, panning and zoom | 2 days |
| 6 | The graph in the task editor (3.4): its depths, Back and Forward, unsaved changes, phone width | 1.5 days |
| 7 | The Graph layout in the Deadlines tab with focus by Alt+click, `layout graph` in blocks, the timeline's *Critical path* layer, `tasks.graph` and MCP `task_graph` (3.6, 3.8) | 1.75 days |
| 8 | Pushing waiting tasks (3.7): `tasks.reschedule` in both modes with a dry run; dragging, keys and the task editor; outlines, the tip, one Undo | 2 days |
| 9 | The forecast across people, and loops (3.9) | 1 day |
| 10 | Kanban cards (3.10) | 0.25 days |
| 11 | The guide (`tasks.md`, `timeline.md`, `team.md`, `kanban.md`, `commands.md`, `settings.md`), the parity table, the README; e2e checks; checks in WebKitGTK and on the Android emulator | 1.5 days |
| | **Total** | **about 16 days** |

Steps 1 and 2 come first, since everything else uses them. Step 5 comes before steps 6 and 7. Steps 8 and 9 need only steps 1 and 2.

## 5. Risks

- **One action writes to many notes.** A push, a new ID or a renamed ID can change lines in several notes, and one of them may change on disk part-way through. Every line is checked against its hash before any is written. If a write still fails, Ox says what was written, and Undo puts it back. Tests check that only the changed field differs, on lines in both formats.
- **A push moves tasks you cannot see,** in other notes or outside the dates shown. Four things guard against surprises: the tip gives the count while dragging, the notice gives it afterwards, Undo puts everything back, and Shift+drag or the setting turns pushing off.
- **Large groups are hard to read.** The editor shows one level each way unless set otherwise, and the tab has focus, fit and zoom. The layout is checked for speed on a generated vault of a few thousand linked tasks.
- **Obsidian has to read what Ox writes.** Ox uses the Tasks plugin's marks, commas without spaces, and IDs from its character set. It reads commas with or without spaces, since the plugin's documentation says both.
- **Alt+← and Alt+→** are the browser's Back and Forward, and move by words in some text fields. The task editor takes them while it is open. **Alt+click** can be taken by the window manager on some desktops; `f` does the same from the keyboard. Both are checked in WebKitGTK and in headless Chrome.
- **Occurrence numbers can meet an ID of the user's own.** An ID the user wrote as `step-2` counts as an occurrence number when its recurring task is completed, so the next occurrence is `step-3`. The guide says so; the next free number is used if `step-3` is taken.

## 6. As built

What turned out differently from the plan, or was added to it:

- **Fast keys and slow pushes.** Pressing `l` twice on the timeline before the first push had been written worked out the second date from the bar as drawn, so one day was lost. Each change from a key or a drag now works out its dates when its turn in the queue comes, from the task as it is then. A change of dates that links nothing new skips the second look at the graph for loops, so a push is no slower than a plain save.
- **Top to bottom in a narrow pane, too.** The graph runs top to bottom below 560 pixels, whatever the device, so a Deadlines tab in a narrow split reads like the phone's.
- **Kanban reads the graph.** Cards get their *⛔ waiting* and *blocks N* chips from `tasks.graph`, so a card knows about tasks in other notes, and the chips go once the other task is done.
- **An MCP tool.** Agents get `task_graph` (a query, or one task with a depth), so they see what tasks wait for and the problems, as the user does.
- **The forecast across people** simulates everyone's queue together, and a task waiting for a colleague's starts after it ends in the colleague's queue.
- **Found on the phone.** Typed at a phone's pace, the ⛔ suggestions were asked for right after the comma, before the next letter. With another field after the list, the place to insert began one character past the cursor, and picking a suggestion failed. The place now starts at the cursor, with a unit test and an end-to-end check that types the comma first. The Graph layout also showed an empty *Around* box when no task was focused, on every platform: its style overrode `hidden`.
- **Speed.** The layout takes under 100 ms for 3,000 tasks with 8,000 links, and about 110 ms for 6,000 tasks (measured in Node on the development machine).
