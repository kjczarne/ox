---
aliases:
  - Ox team tasks
tags:
  - ox
  - proposals
  - tasks
  - github
created: 2026-12-09
updated: 2026-12-18
status: implemented
---

# P14. Ox Team Tasks: GitHub Projects, People, Priority and Capacity

P14. Proposed on 2026-12-08, from the user's request: "I would like to more effectively manage tasks aggregated from multiple sources, primarily from GitHub project boards, extend the task tracking ability to see and track tasks of other people on my team and to manage the tasks with urgency and prioritization and capacity of people on the team considered directly from Ox."

It has three aims:

- **Sources:** tasks from GitHub Projects boards, and from GitHub issue searches, sit beside the vault's own tasks: in queries that ask for them, on the deadline timeline, and on a board of their own.
- **People:** tasks have assignees, so a teammate's work can be seen and followed, and work handed to someone in a note no longer disappears into prose.
- **Planning:** estimates in hours and each person's weekly capacity let a Team tab show three things:
  - who has too much;
  - what will be late;
  - what still needs triage.

  The fix (reassign, reprioritise, move a date) is a key press, written back to GitHub when the task is GitHub's.

**Deferred** on 2026-12-17: the user put it off as low priority. **Agreed and started** on 2026-12-18: the user accepted every open recommendation and asked for it to be built.

**Implemented** on 2026-12-18, as OX-176 to OX-186 in [the design document](../DESIGN_DOC.md); what turned out differently from the plan is in section 6.

Four main decisions were taken on 2026-12-08 and the other eleven on 2026-12-18 (section 1). When it is built, it takes the next free IDs in [the design document](../DESIGN_DOC.md) (OX-176 onward as of 2026-12-17; OX-128 to OX-175 went to other proposals meanwhile).

## 1. Decisions

**Taken on 2026-12-08:**

| Question | Decision |
| --- | --- |
| Where GitHub items live | **In a cache outside the notes,** kept on each device. Items are shown as tasks from a *source*, in queries, on the timeline, in the Team tab and on a project board. Nothing from GitHub is written into notes. |
| Edits made in Ox | **Two-way.** Status, dates, priority, assignees, estimate, iteration and title are pushed to GitHub. |
| The unit of capacity | **Hours per week,** less time away. Estimates are written `[estimate:: 4h]`. |
| Where teammates are defined | **In Ox's settings.** The `[people."Name"]` table in `.ox/config.toml`, which holds colours today, gains `aliases`, `github`, `email`, `team`, `capacity` and `away`. There are no person notes. |

**Taken on 2026-12-18** (the recommendations, accepted as written):

| Question | Decision |
| --- | --- |
| Which queries see GitHub items | **Only those that ask,** with a new statement, `source is notes\|github\|<source>\|any`. A block without one sees notes only, so existing `tasks` and `timeline` blocks are unchanged. The Deadlines tab and the Team tab show every source, with a layer toggle for each. |
| How notes are tied to items | **`gh_ticket`:** an issue URL or `owner/repo#N`, in frontmatter or inline. A note or task carrying it is the item's companion, and the two are shown together. |
| The assignee field on tasks | **`[assignee:: Name, Name]`,** a Dataview field like the others. `[[links]]` are allowed. Names are matched without regard to case and through aliases. |
| New items and deletions | **Never implicit.** `github:new-item` makes a draft in a project. `github:task-to-item` makes an issue or draft from a task line and writes `[gh_ticket:: …]` onto it. Ox never deletes anything on GitHub. |
| Ticking a GitHub item | **Sets the project's Status** to the option mapped to done. Closing the issue is left to the project's own workflows, which GitHub runs. |
| The token | **A device key,** `plugins.github.token`, a secret like the Git plugin's. On a computer with the `gh` program and no token set, `gh auth token` is used. |
| Sources in this proposal | **GitHub Projects and GitHub issue searches** (`review-requested:@me`, say). Jira, Linear and GitLab come later, in the same shape. |
| Tasks without an estimate | **Count a default,** 2h (a setting), and are listed in Triage. Every load figure shows how many tasks were unestimated. |
| What "my work" is | **Tasks assigned to me, plus a Tasks query** in the settings (the work boards, say). It is never every open task in the vault. |
| A board view of a project | **Yes:** a tab that reuses the Kanban plugin's board over the cache, with one list per Status option. Moving a card changes its Status. |
| Edits made offline | **Queued on the device** and pushed when it is back online. The status item says how many are waiting. |

## 2. Today

**In Ox:**

- **Tasks** are read in the Tasks emoji format and the Dataview format (`crates/ox-core/src/tasks.rs`):
  - status, the six dates, priority, recurrence, `id` and `dependsOn`, and Ox's own `[remind::]`;
  - **no assignee and no estimate.** An `[assignee:: …]` field is neither parsed nor removed: it stays in the description. Only the Dataview-like `query` block can filter on it, through `task_field`'s fallback to any field on the line (`query.rs`).
- **The index** keeps tasks in memory (`index.rs`), and every query scans every file (`taskquery::run`). The design doc's Architecture section still says SQLite holds tasks; only full-text search is in SQLite.
- **The Tasks language** (`taskquery.rs`):
  - it already sorts by urgency, with the Tasks plugin's formula (`tasks::urgency`), and filters by priority;
  - it has Ox's own `has reminder`, a precedent for Ox-only statements;
  - it knows nothing of people, estimates or other sources.
- **Edits** go through `FieldEdits`/`set_fields` and `Vault::edit_line`. They are line-exact and hash-checked, and they keep the line's format. The UI's `setTaskFields` (`ui/src/taskedit.ts`) adds Undo.
- **The deadline timeline** (`timeline.rs`, `ui/src/plugins/timeline/`) draws open tasks as bars from start to due. Its lanes come from `group by`: tag, note, folder, priority or board list. It cannot show lanes by person, and it knows nothing of capacity or iterations.
- **Kanban boards** are parsed and written by the UI (`ui/src/plugins/kanban/model.ts`, `board.tsx`). Their cards are task lines, and other `[key:: value]` fields show as chips.
- **People** (`people.rs`, P9) means only:
  - who you are (`people.me`, from Git);
  - `.mailmap`;
  - `[people."Name"] color` (`config.rs`, `PersonConfig`).

  There is no roster. The settings writer (`config::with_values`) takes only dotted keys made of letters, digits, `_` and `-`, so it cannot write `[people."Two Words"]`.
- **Network and secrets:**
  - the core has an HTTP client, `ureq` with rustls, used by Syncthing and libgit2's HTTPS;
  - device-only secrets are `DEVICE_KEYS` (`config.rs`), kept in `~/.config/ox/device.toml` or the Android device folder;
  - the Git plugin never stages Ox's machine files (`.ox/index.sqlite*`, `.ox/workspace.json`);
  - **there is no GitHub code,** and the `gh` program is not used.

**GitHub** (checked 2026-12-08):

- **Projects have REST endpoints** (API version 2026-03-10) for projects, fields, items, drafts and views, beside GraphQL's `projectV2`. Conditional REST requests answered "not modified" do not count against the rate limit.
- **Token scopes:**
  - a classic token, or the `gh` program's, needs `project` (`read:project` to read only) and `repo`;
  - fine-grained tokens reach org-owned projects (the organisation's Projects permission), but not projects a user owns;
  - an organisation may require approval of fine-grained tokens.
- **The `gh` program:** a sign-in without the project scope gets it with `gh auth refresh -s project`, once.

## 3. Design

### 3.1 People (core `people.rs`, `config.rs`; a People page in settings)

`[people."Name"]` grows from a colour to a roster:

```toml
[people."Jane Doe"]
color = "#2a9d8f"
aliases = ["Jane", "jane"]
github = "janedoe"
email = "jane@example.com"
team = "Platform"
capacity = "30h"                    # a week; empty: [plugins.team] capacity
away = ["2026-12-22..2027-01-02"]
```

- **One person, many names.** A name written in `[assignee::]`, a GitHub login, or an email resolves to one person through:
  - names and `aliases`;
  - `github` and `email`;
  - `.mailmap`.

  Case is ignored. A name no entry knows is still a person, shown as written in a colour picked from it, and the Team tab offers to add it.
- **Me:**
  - `people.me` (the Git identity) is joined to its entry by email or name;
  - `me` in a query or an `[assignee:: me]` means that person.
- **A People page in settings** lists, adds and edits the entries. The settings writer learns quoted table names, which it refuses today.
- **`[plugins.team]`** holds:
  - `capacity` (default `30h` a week);
  - `day_hours` (8, for estimates in days);
  - `work_days` (Monday to Friday);
  - `default_estimate` (2h);
  - `my_work` (a Tasks query);
  - the team the Team tab shows first.
- **RPC:** `people.list` and `people.resolve(name | login | email)`.

### 3.2 Assignees and estimates on tasks (core `tasks.rs`, `taskquery.rs`)

- **Assignees:**
  - `Task` gains `assignees`, read from `[assignee:: A, B]` (or `assignees`), with links allowed;
  - a task with none takes its note's frontmatter `assignee:` or `assignees:`.
- **Estimates:** `Task` gains `estimate`, in hours, read from `[estimate:: …]`:
  - `90m`, `4h`, `1.5d`, `1d 2h`;
  - a bare number is hours, and a day is `day_hours`.
- **Other fields:** `Task` gains `fields`, every other `[key:: value]` on the line, in order (`project`, `epic`, `gh_ticket`…).
  - The description keeps its text, so edits keep the fields where they are.
  - Results show the fields as chips.
  - Malformed fields (a misspelt key, a value written twice) are kept and shown, never dropped.
- **The Tasks language gains** Ox-only statements:
  - `assignee is|is not|includes <name|me>`, `has assignee`, `no assignee`;
  - `estimate above|below <hours>`, `has estimate`, `no estimate`;
  - `field <key> is|includes <value>`, `has field <key>`;
  - `source is …` (3.3);
  - `group by` and `sort by` `assignee`, `estimate`, `source` and `field <key>`.

  A task with two assignees appears in both groups, as a task with two tags does under `group by tags`.
- **Editing:**
  - `FieldEdits` learns assignees, the estimate and any field.
  - The task editor gets Assignee (completing people, several allowed) and Estimate boxes.
  - Fields are written in the Dataview form, in either format, since the emoji format has no emoji for them.
- **`task:assign`** (and `a` in task views) picks a person for the task. Each person is listed with their free hours in the task's week, and `me` comes first.
- **The deadline timeline:**
  - the Deadlines tab gets lanes by Person (`group by assignee` in a block), and a person filter: me, a team, or one person;
  - Kanban cards show their assignees' initials in their colours.
- **The `Delegated` list:** moving a card into a list named in a setting (default `Delegated`) asks who it is for.

### 3.3 Sources: tasks from outside the vault (core `crates/ox-core/src/sources/`)

A **source** gives tasks that are not lines in notes. Each source has a name: `github:owner/5` for a project, and `github:search/<name>` for an issue search.

- **External tasks:**
  - the same `Task`: status, description, dates, priority, assignees, estimate and fields;
  - plus `source`, `id` (the item's), `url` and `updated`;
  - plus the item's own values (its Status option, its iteration, its labels as tags).
- **In the index:** `Index` holds external tasks per source, beside the files.
  - They are loaded from the cache when Ox opens and replaced on each pull.
  - They are not files: no path, no line, no backlinks, and they are not in full-text search.
- **Queries:**
  - `source is notes` is the default when a block says nothing;
  - `source is github`, `source is github:owner/5`, `source is any`, and `source includes …`;
  - `group by source` and `sort by source`.
- **`timeline` blocks** follow the same rule. The Deadlines tab has a Sources layer, on by default, with a toggle per source.
- **`TaskOut`** gains `source`, `id` and `url`. Its `path` is the source's display name, and it has no `line`.
- **Edits:** `tasks.toggle`, `tasks.set_date` and `tasks.set_fields` take either the note's path, line and text, as today, or `source` and `id`.
  - The second form goes to the source.
  - The source updates the cache at once, so the task shows its new value, and queues the change to push.
  - The UI's `setTaskFields` and its Undo serve both.
- **Other users of tasks:**
  - Jinja's `tasks()` and MCP's `query_tasks` take the same `source` statement;
  - reminders, the inbox review and Dataview-like `query` blocks stay with notes.

### 3.4 The GitHub source (core `crates/ox-core/src/github/`, plugin `ui/src/plugins/github/`)

**Adding a project.** `github:add-project` asks for an owner (a user or an organisation), lists its projects, and reads the chosen one's fields. It then proposes a mapping, which the user can change:

| Ox | GitHub project | Example |
| --- | --- | --- |
| Status type | The Status field's options | `Todo` → to do, `In Progress` → in progress, `Done` → done |
| Priority | A single-select field | `P0` → highest, `P1` → high, `P2` → medium, `P3` → low |
| Estimate (hours) | A number field, or a single-select size | `XS` 1h, `S` 2h, `M` 4h, `L` 1d, `XL` 3d |
| Start, due | Date fields | Start date, Target date |
| Iteration | The iteration field | Sprint 12, with its start and length |
| Assignees | The issue's or the draft's assignees | Logins become people through `github` |
| Description | The item's title | |
| Tags | Labels | `bug` → `#bug` |

The mapping is saved in `[plugins.github]`:

```toml
[plugins.github]
interval = 10                          # minutes between pulls; 0: only on github:sync

[[plugins.github.projects]]
owner = "an-org"
number = 5
done = ["Done"]
cancelled = ["Won't do"]
priority = { field = "Priority", P0 = "highest", P1 = "high", P2 = "medium", P3 = "low" }
estimate = { field = "Size", XS = "1h", S = "2h", M = "4h", L = "1d", XL = "3d" }
start = "Start date"
due = "Target date"
iteration = "Iteration"

[[plugins.github.searches]]
name = "Reviews"
query = "is:open is:pr review-requested:@me"
```

**The token:**
- It is `plugins.github.token`, added to `DEVICE_KEYS` and marked secret in the settings page.
- Where it is empty and the `gh` program is on the path, `gh auth token` is used.
- The settings page says which scopes are needed, and says so again when GitHub refuses.

**Pull:**
- Pulls use REST, with `X-GitHub-Api-Version: 2026-03-10`, asking for the mapped fields, page by page.
- They use conditional requests (ETags), so an unchanged project costs no rate limit.
- GraphQL's `projectV2` covers anything REST lacks; which parts, if any, is found in step 3.
- Pulls run when Ox opens, every `interval` minutes, and on `github:sync`. They are never closer together than a minute.

**The cache:**
- One file per project or search, `.ox/github/<owner>-<number>.json`, plus `.ox/github/pending.json` for edits not yet pushed.
- These are machine files, like `.ox/index.sqlite`:
  - the Git plugin never stages them;
  - the Syncthing page of the guide adds `.ox/github` to the files to ignore.
- Each device pulls its own copy, and GitHub's data stays out of the synced notes.

**Push:**
- A pending edit records the item, the field, the value it was based on, and the new value.
- **Pushing:**
  - Edits are pushed one at a time, two seconds after the last edit.
  - If GitHub's value is still the one the edit was based on (from the latest pull, or read just before), the edit is sent.
  - The calls by field:
    - project fields: the item update;
    - assignees: the Issues API, or the draft's own;
    - the title: the issue or the draft.
- **Conflicts:** if GitHub's value has changed, GitHub's value stays, and a notice says what it is now and offers **Push mine**.
- **Offline:** the edit stays queued, and is retried after the next pull that succeeds.
- **Undo** queues the reverse edit.
- **Issue searches** take assignees and closing (ticking); their other fields are read-only.

**Notes tied to items** through `gh_ticket` (frontmatter or `[gh_ticket:: …]`, a URL or `owner/repo#N`):

- **Shown together:** an item lists its companion notes and tasks, in the Team tab, on its board card, and in the task editor.
- **A strip in the note:** a note with `gh_ticket:` shows a strip under its title with the item's Status, assignees, iteration and due date. `g` opens the item on GitHub.
- **Joined, not merged:** a vault task with `[gh_ticket:: …]` is a note about the item, not the item. Both are shown, joined.
- **`github:link-note`** sets `gh_ticket` on the current note, from a picker of items.
- **`github:task-to-item`** turns the task line under the cursor into an item:
  - it makes an issue (in a repository chosen once per project) or a draft;
  - it adds the item to the project with the line's dates, priority, estimate and assignees;
  - it writes `[gh_ticket:: owner/repo#N]` onto the line.

**The project board** (`github:open-board`, tab `ox:github-board`):
- **The board:** the Kanban plugin's board component over one project's items, with a list for each Status option in the project's order.
- **Moving and editing:**
  - moving a card changes its Status;
  - ticking a card marks it done;
  - a card is edited as a task, and each edit is pushed.
- **Cards** show assignees' initials, priority, estimate, iteration and due date.
- **A filter** by person and iteration.
- **What it leaves alone:** lists are not added, renamed or archived here, because the project's Status field belongs to GitHub.

**Commands:**

| Command | What it does |
| --- | --- |
| `github:sync` | Pull and push now |
| `github:add-project` | Add a project, with its field mapping |
| `github:open-board` | A project as a board |
| `github:open-item` | The item at the cursor, or the selected one, in the browser |
| `github:new-item` | A draft in a project: title, then fields |
| `github:task-to-item` | The task line at the cursor becomes an issue or draft |
| `github:link-note` | Tie the current note to an item |
| `github:pending` | Edits not pushed yet, with Push and Drop |

**The status item:** when the last pull was, how many edits are waiting, and whether Ox is offline or there are conflicts. A click shows the pending edits.

### 3.5 Capacity, urgency and priority (core `team.rs`)

- **Capacity:**
  - a person's hours per work day are their weekly `capacity` divided by the work days;
  - it is nothing on days in `away` and on days that are not work days.
- **Load.** Each open task assigned to someone in scope adds its estimate, or the default:
  - **Spread:** the hours are spread evenly over the work days from its start (the start date, else the scheduled date, else today, and never before today) to its end (the due date, else the end of its iteration);
  - **Late:** an overdue task puts its hours on today;
  - **No end:** a task without one counts in the person's backlog total, not in a week;
  - **Shared:** a task with several assignees splits its hours evenly between them.
- **Columns** are weeks, or the iterations of a project when the Team tab is showing one project.
- **The forecast,** for each person:
  - **Order:** their open tasks by priority (highest first), then urgency (the Tasks formula, as `sort by urgency`), then due date. Priority comes first, as it is set by hand; urgency settles ties.
  - **Walking the days:** from today, each day's capacity is filled in that order.
  - **Waiting:** a task does not start before its start date, nor before the tasks it depends on (`dependsOn`) are forecast to finish, where both are in the forecast.
  - **Results:** the day a task's hours run out is its forecast finish. A forecast finish after the due date marks it **at risk**.
  - **Testing:** the forecast is pure and deterministic, so it is tested in the core with fixed dates.
- **RPC:**
  - `team.load(team, from, weeks)` returns people × columns: capacity, load, the unestimated count and the tasks;
  - `team.forecast(person)` returns their ranked tasks with forecast finishes.
- **MCP:** a `team_load` tool, and the new statements in `query_tasks`, so an agent can help plan ("who can take this next week?").

### 3.6 The Team tab (`team:open`, tab `ox:team`; plugin `ui/src/plugins/team/`, with a DOM-free `model.ts`)

**The scope:**
- the people of a team (`team` in their entries), with their tasks from every source and every note;
- an Unassigned row for the team's sources;
- `my_work` added to my own row.

It has three layouts:

- **Load:**
  - **The grid:** people (grouped by team) × weeks or iterations.
  - **Each cell:** hours against capacity as a bar, amber from 85% and red over 100%, with the unestimated count beside it.
  - **Keys:** `Enter` on a cell opens Queue for that person and week; `[` and `]` move through time.
- **Queue:** one person's tasks, ranked as the forecast ranks them.
  - **Each row:** due date, forecast finish, an at-risk mark, the estimate and the source.
  - **Reordering** means changing priority: `+` and `-`.
- **Triage:** tasks in scope that lack an assignee, a priority, an estimate or a due date. There is one key for each, and the list empties as they are filled in.

**Keys in every layout:**
- `a` assign, `+`/`-` priority, `e` estimate;
- `h`/`l` move the due date, `i` the iteration;
- `Enter` edit, `o` open the note or companion note, `g` open on GitHub.

Every action goes through the task edit path, with an Undo notice. A GitHub item's edits are pushed; a note's are line edits.

**On the deadline timeline,** with lanes by person:
- a thin capacity strip under each lane, coloured by that week's load;
- a forecast mark on each bar, with a dashed tail when it falls after the due date;
- iterations as bands behind the bars, when the source has them.

**At phone width:**
- Load shows one person at a time;
- Queue and Triage are lists.

### 3.7 Not in this proposal

- **Writing GitHub items into notes:** decided against (section 1).
- **Other trackers** (Jira, Linear, GitLab): the source shape allows them.
- **Time actually spent:** comparing estimates with time recorded in notes can come once estimates exist.
- **GitHub's own issue dependencies** as timeline arrows.
- **Webhooks and GitHub's notifications:** they need a server. Ox pulls.
- **Remaining time on tasks in progress:** a task counts its whole estimate until it is done.

## 4. Steps

| Step | What | Effort |
| --- | --- | --- |
| 1 | People in settings (3.1); assignees, estimates and fields on tasks, the new statements, the editor's boxes, `task:assign`, lanes by person (3.2) | 2.5 days |
| 2 | Sources in the core: external tasks in the index, `source` in queries and the timeline, edits routed to a source; tests with a fake source (3.3) | 2 days |
| 3 | The GitHub source in the core: client, token, projects and fields, pulls into the cache, pending edits, pushes with their check, issue searches; tests against a fake HTTP server with recorded answers (3.4) | 4 days |
| 4 | The GitHub plugin: settings and mapping, status item, commands, the project board, the strip in tied notes (3.4) | 2.5 days |
| 5 | Capacity, load and the forecast in the core; RPC and MCP (3.5) | 2 days |
| 6 | The Team tab, and on the timeline the capacity strip, forecast marks and iteration bands (3.6) | 3 days |
| 7 | Docs: new pages `docs/src/team.md` and `docs/src/github.md`; the tasks, timeline, Kanban, commands, configuration and Syncthing pages; the README; help texts | 1 day |

About 17 days in all. Steps 1, 2 and 5 are useful without GitHub: assignees, estimates and the Team tab work on the vault's own tasks.

**Each step:**
- **Tests:**
  - core unit tests;
  - DOM-free UI modules (`plugins/github/model.ts`, `plugins/team/model.ts`) with tests in `ui/test/unit/`;
  - checks in `ui/test/e2e.mjs`, against a fake GitHub server on a local port.
- **Platforms:** checked in WebKitGTK and on the Android emulator.
- **Before release:** checked once against a real project of the user's.

**When all are built:** the next free IDs in [the design document](../DESIGN_DOC.md).

## 5. Risks

- **Every user of tasks needs the second source.** The core's `taskquery` and `timeline` cover queries, the timeline, Jinja and MCP. The guide must say what stays notes-only: reminders, the review and `query` blocks.
- **A GitHub item's edits do not go through the save path:** there is no file hash to check. The check against the value an edit was based on stands in for it. Undo, conflicts and the offline queue need tests of their own.
- **Each device has its own copy:**
  - a phone needs its own token to see GitHub items at all;
  - two devices can push conflicting edits, which that same check catches.
- **The organisation's rules:** it may require approval of fine-grained tokens, or forbid them.
- **GitHub's API is still moving:**
  - the REST Projects endpoints are new (2026-03-10);
  - fine-grained tokens still cannot reach projects a user owns.

  The recorded answers in the tests show when GitHub changes.
- **Large projects and rate limits:** pull in pages, ask conditionally, and keep at least a minute between pulls.
- **Hours look more exact than they are.** Show the unestimated count beside every load figure, and keep the forecast's rules simple enough to state in one paragraph of the guide.
- **Obsidian:** its Tasks plugin shows Ox's new statements as errors. Use them in blocks only Ox reads, as with `has reminder`.
- **The settings writer** must learn quoted table names and lists of tables, which it refuses today, without disturbing the file's comments and layout.
- **It must not become a second task manager.** The vault's tasks stay task lines in the vault's own format. GitHub's items stay GitHub's, and Ox only shows and edits them.

## 6. Progress

- **Step 0, the proposal (2026-12-09):**
  - this file;
  - row P14 in [PROPOSALS.md](../PROPOSALS.md);
  - *Proposed* rows in `docs/src/platforms.md`.
- **Steps 1 to 7, built (2026-12-18)** on the branch `team-tasks`, as OX-176 to OX-186:
  - **Step 1:** people and the People page in Settings; assignees, estimates and fields on tasks, the new statements, the task editor's boxes, `task:assign`, `task:estimate`, the Delegated list, lanes by person and a Whose filter on the timeline.
  - **Step 2:** sources in the index, `source` statements, edits routed to a source with Undo; tested with a source kept in memory.
  - **Step 3:** the GitHub source in the core, tested against a stand-in for GitHub's APIs on a local port.
  - **Step 4:** the GitHub plugin: settings, the mapping dialog, the status item and pending queue, the commands, the project board and the strip in tied notes.
  - **Step 5:** capacity, load and the forecast (`team/plan.rs`), with `team.load`, `team.forecast`, `team.forecasts`, `team.free` and the MCP tool `team_load`.
  - **Step 6:** the Team tab (Load, Queue, Triage) and, on the timeline, the load strips, forecast marks and iteration bands.
  - **Step 7:** the guide's new pages, [Team planning](../../docs/src/team.md) and [GitHub Projects](../../docs/src/github.md), and the tasks, timeline, Kanban, commands, configuration, files, Git, Syncthing, MCP and settings pages; the parity table; the README; help texts.
- **What turned out differently:**
  - **GraphQL for projects.** Projects are read and changed through GraphQL's `projectV2`, page by page, which has every field type, drafts and iterations, with a mutation for each change; the REST endpoints for projects were not needed. Issue searches and issues use REST with ETags, as planned, with `X-GitHub-Api-Version: 2022-11-28`. The guide names no API version.
  - **The board is its own view** (`ox:github-board`) drawn with the Kanban plugin's styles, not the Kanban plugin's board component, which is bound to a Markdown file.
  - **Edits only sources have:** `status_name` (an option of the project's Status, which a board's move sets) and `iteration` (by title, `i` in the Team tab), beside the fields of 3.2.
  - **Added commands:** `github:add-search` and `github:remove` (taking a project or search out of Ox), `task:estimate` (`e`), `team:open`. The RPC gained `team.forecasts` (each task's forecast finish, for the timeline) and `team.free` (free hours, for `task:assign`), and `github.new_item` a `line` parameter for `github:task-to-item` and a `draft` flag for `github:new-item`, which makes a draft whatever the project's repository.
  - **The statement `assignee in team <team>`** was added, for the Deadlines filter and agents.
  - **The API's address** (`plugins.github.api`) is a device key as well as the token, for GitHub Enterprise Server.
  - **A draft's ticket** is its project item ID (`PVTI_…`), as drafts have no number.
  - **Closing a pull request** from a search is refused: a pull request is merged or closed on GitHub.
  - **Iteration bands** on the timeline show with any lanes, not only by person, as they belong to the dates.
  - **This week's capacity** counts from today: days gone have no hours left to plan in, which the end-to-end check found (on a Friday, a day's 8 hours of work showed against the whole week's 20).
  - **Bugs found on the way:** a pull that asked for the status while holding its own lock (a deadlock, found by a test); a view saving its state from an effect, which came to depend on the tab it wrote and ran itself without end, crashing the Team tab and the next start (fixed in the host, for every view); the People page drawing its entries again on each reload of the settings, which lost what was being typed; the Deadlines tab dropping a filter typed less than a quarter of a second before another control (Lanes, say) was changed; and the forecast marks left off when a refresh found the timeline unchanged (after an estimate changed, say).
- **Checked:** core unit tests, UI unit tests, and end to end in headless Chrome against a pretend GitHub, at desktop and phone width.
- **Not checked yet:** against github.com and a real project of the user's (step 7's "before release"), in WebKitGTK, and on the Android emulator.
