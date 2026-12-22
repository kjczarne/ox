---
aliases:
  - Ox Planner source
tags:
  - ox
  - proposals
  - tasks
  - planner
created: 2026-12-21
updated: 2026-12-22
status: shelved
---

# P19. Ox and Microsoft Planner: a second source of tasks

> **Shelved on 2026-12-22: not to be built until further notice.**

P19. Proposed on 2026-12-21, from the user's request: "Could you evaluate whether we could connect to MS Planner and enable tasks display from both GH and MS Planner in one view? My teams use a combination of the two."

[P14](P14-team-tasks.md) made GitHub Projects a *source* of tasks: items in a cache on each device, seen by queries that ask for them, shown in the Team tab and on the timeline, and edited both ways. This proposal adds Microsoft Planner as a second source of the same kind. One view of both then mostly follows from what is there:

- **One Team tab:** a person with a GitHub login and a work address is one row, with their tasks from both.
- **One timeline:** the Deadlines tab shows every source, with a switch for each.
- **One query language:** `source is any`, or `source includes planner`.

What has to be built is the Planner source itself, signing in to Microsoft, estimates kept on Ox's side, and the parts of P14 that are GitHub's alone today made common to every source.

Four decisions were taken on 2026-12-21 (section 1). The rest have recommendations. Nothing is built until the user says to start.

## 1. Decisions

**Taken on 2026-12-21:**

| Question | Decision |
| --- | --- |
| Which plans | **Basic plans.** Premium plans are not in Microsoft Graph's Planner API; the user's teams use basic plans. |
| Signing in | **An app registration of the user's own,** in their organisation's Entra ID, which they can make themselves. Ox asks for its tenant and client ID. |
| Estimates | **Kept on Ox's side,** since Planner's basic plans have no field for one. |
| Status | **From the task's progress:** 0% to do, 50% in progress, 100% done. Buckets, which the user's teams name after people, are never read as status. |

**Open, with recommendations:**

| Question | Recommendation |
| --- | --- |
| Where Ox keeps estimates | **`.ox/estimates.toml` in the vault,** synced and committed, so every device and the vault's history have them: a table per source, the task's ID to its estimate. It serves any source without an estimate field, GitHub projects with none mapped included. |
| Where the tenant and client ID go | **The vault's `.ox/config.toml`:** they are not secret, and every device uses the same. The tokens are each device's own, as GitHub's token is. |
| How Ox signs in | **The device code flow:** Ox shows a code and opens `microsoft.com/devicelogin`. It needs no address to come back to, so it works the same in the browser, the desktop app and on Android. If the organisation's Conditional Access blocks it, the fallback is the authorisation code flow with PKCE on a loopback port (desktop only). |
| Buckets | **Shown as a field, `bucket`:** a chip on the task, `field bucket is …` and `group by field bucket` in queries. Never status or assignees. |
| Priority | **Planner's four:** urgent ↔ highest, important ↔ high, medium ↔ medium, low ↔ low. Ox's *lowest* is written as low, and *none* as medium, Planner's default, so every Planner task has a priority. |
| A board for a plan | **Lists by progress** (Not started, In progress, Completed), moving a card setting its progress: the GitHub board made common to both sources. |
| Notes tied to Planner tasks, a task line made a Planner task | **Later:** this proposal makes new tasks (`planner:new-task`) but does not tie notes to them. `gh_ticket` can grow into a general ticket when it is wanted. |
| Checklists and descriptions | **Left out** of this proposal: they are in the task's details, a second request for each task. |
| The status item | **One for each plugin,** as Syncthing and Git have, with the same pending dialog. |

## 2. Today

- **In Ox (1.10.0):**
  - Sources hold tasks from outside the vault in the index, one per GitHub project or issue search (`sources/`, `github/`).
  - Edits to them wait in a queue on the device and are pushed after a check against the source's value. The queue, the check, conflicts and the pending dialog are written for GitHub alone.
  - The Team tab's source and iteration pickers, the project board and the status item call the GitHub plugin.
  - People are matched by name, alias, GitHub login and address (`people.rs`).
  - Estimates come from `[estimate:: …]` on a note's task, or from a project's mapped field.
- **In Obsidian:** nothing ties a vault to Planner. Some people copy tasks by hand, or use community plugins for Microsoft To Do.
- **Microsoft Planner (December 2026):**
  - **Basic plans** belong to a Microsoft 365 group (a team). Microsoft Graph's Planner API (v1.0) reads and changes their tasks, buckets, labels and assignments.
    - A task's fields: title, progress (0, 50 or 100), priority (0 to 10; the app uses 1 urgent, 3 important, 5 medium, 9 low), start and due date-times, assignees by user ID, labels, and its bucket.
    - **No estimate, no sprints, no custom fields** in the API.
  - **Every task has an ETag,** and a change must send it in `If-Match`. A stale one is refused with 412.
  - **Premium plans** live in Dataverse and are not in the Graph Planner API.
  - **Unified plans:** in November 2026 Microsoft announced one foundation for To Do, basic and premium plans. Basic plans moved there in February 2026; Graph APIs for unified plans are in beta. The v1.0 Planner API is not deprecated.
  - **Planner APIs take delegated permissions only:** Ox acts as the signed-in user. By the published lists, `Tasks.ReadWrite` and `User.ReadBasic.All` need no admin consent, though an organisation's policy can still require it.

## 3. Design

### 3.1 Sources made common (core `sources/`; UI)

- **A remote source.** The queue, the check and conflicts move out of `github/sync.rs` into `sources/`, behind a trait the GitHub and Planner sources both implement:
  - `pull`;
  - `read` (one item as the source has it now);
  - `send` (one change).
- **`.ox/pending/`** holds each source's waiting edits (a machine file, as `.ox/github/pending.json` is now, which moves there).
- **RPCs:** `sources.status`, `sources.sync`, `sources.push`, `sources.drop` and `sources.push_mine` serve every source. `github.*` keeps what is GitHub's own: projects, searches, fields, items and tickets.
- **Ox-side estimates:** `.ox/estimates.toml`:

  ```toml
  # Estimates for tasks from sources that have no field for one.
  ["planner:<plan id>"]
  "<task id>" = "4h"
  ```

  - **Use:** a source task's estimate is its source's field when one is mapped, else this file's. `task:estimate` and the task editor write the file for such tasks, and Undo puts it back.
  - **Pruning:** entries for tasks gone from a source are dropped only after a complete pull.
- **In the UI:**
  - The Team tab's Source picker lists every project and plan.
  - The pending dialog and the board take any source.
  - The GitHub plugin keeps its commands and strip.

### 3.2 Signing in to Microsoft (core `planner/auth.rs`)

- **Settings:**
  - `[plugins.planner] tenant` (the directory's ID or domain) and `client_id`;
  - on each device, `plugins.planner.token`: the refresh token, kept secret.
- **`planner:sign-in`:** asks Microsoft for a device code with the scopes `Tasks.ReadWrite User.ReadBasic.All offline_access`. Ox shows the code with *Copy* and *Open the page*, and waits for the sign-in. The refresh token is kept; access tokens are made from it as they run out (about an hour).
- **When the token is refused** (expired, revoked, or the organisation's policy changed), pulls stop, and the status item says *Sign in again*.
- **The guide** walks through registering the app:
  - App registrations → New registration, single tenant, no redirect URI;
  - Authentication → *Allow public client flows*;
  - API permissions → Microsoft Graph, delegated: `Tasks.ReadWrite`, `User.ReadBasic.All`, `offline_access`.

### 3.3 The Planner source (core `planner/`)

- **Plans:**
  - **Adding:** `planner:add-plan` lists the plans of the groups the user is in, and adds the chosen one as `[[plugins.planner.plans]] id = "…"`. Its source is `planner:<plan id>`; its title is the plan's.
  - **Removing:** `planner:remove` takes one out.
- **Pull:** every `interval` minutes (default 10), and on `planner:sync`, Ox reads:
  - each plan's tasks, page by page;
  - its buckets and details (for the labels' names);
  - the users its tasks are assigned to (name and address, kept in the device's cache).

  Planner has no conditional reads for these, so each pull reads the plan whole. On 429, Ox waits as `Retry-After` says.
- **The cache:** `.ox/planner/<plan id>.json` (on Android, the app's own storage), with each task's ETag. It holds machine files, never committed.
- **Mapping:**

  | Ox | Planner |
  | --- | --- |
  | Description | Title |
  | Status | Progress: 0 to do (*Not started*), 50 in progress (*In progress*), 100 done (*Completed*). There is no cancelled |
  | Priority | 0–1 highest, 2–4 high, 5–7 medium, 8–10 low |
  | Start, due | Start and due date-times, as dates in the device's time zone |
  | Assignees | Assignments, by user ID, as people through their address, then their name |
  | Tags | Labels, by the plan's names for them |
  | Fields | `bucket` (its name) |
  | Estimate | `.ox/estimates.toml` (3.1) |
  | URL | The task in Planner on the web |

- **People:** a Planner user is matched to an entry in People by `email`, then by name and aliases. To assign someone, Ox finds their user ID from their address (`/users/{address}`), and says so when it cannot.
- **Push:**
  - **A change:** a PATCH of the changed fields with the task's ETag in `If-Match`.
  - **On 412,** the task changed meanwhile: Ox reads it again. If the changed field still holds the value the edit was based on, the edit is sent again with the new ETag. If not, it is a conflict, kept as GitHub's are, with *Push mine*.
  - **Sent this way:** progress, priority, dates, title and assignments (an assignment removed is sent as `null`).
- **New tasks:** `planner:new-task` asks for a plan and a title, makes the task in the plan's first bucket, and opens it in the task editor.

### 3.4 The Planner plugin (`ui/src/plugins/planner/`, off by default)

- **Settings:**
  - in the vault: the tenant, the client ID and the interval;
  - on each device: the token.
- **Commands:** `planner:sign-in`, `planner:sync`, `planner:add-plan`, `planner:remove`, `planner:open-board`, `planner:new-task`, `planner:open-task` and `planner:pending`.
- **The status item:** when the last pull was, waiting edits, conflicts, *Sign in*.
- **The board:** the common board (3.1) over one plan, with three lists by progress.

### 3.5 One view

Nothing more is needed for one view beyond 3.1:

- **The Team tab:** shows every note and source by default, or one project or plan. A person's row holds both sources' tasks, joined through People (`github` and `email`).
- **The Deadlines tab:** a switch for each source.
- **Queries:** `source is any`, `source includes planner`, `source is planner:<id>`.
- **MCP:** `team_load` and `query_tasks` see Planner's tasks as they see GitHub's.

## 4. Steps

| Step | What | Effort |
| --- | --- | --- |
| 1 | A check with the user's tenant: the app registered, a device code sign-in, and the calls Ox needs (plans of the user's groups, tasks, users), run by the user with a small `ox planner check` | 0.5 day |
| 2 | Sources made common: the queue, check, conflicts and status in `sources/`, the GitHub source moved onto them, Ox-side estimates in `.ox/estimates.toml`, and the Team tab, pending dialog and board for any source (3.1) | 2.5 days |
| 3 | Signing in to Microsoft, and a Graph client: paging, `Retry-After`, `If-Match` and 412 (3.2) | 1.5 days |
| 4 | The Planner source: plans, tasks, buckets, labels and users, the mapping, pulls into the cache, pushes with their check, new tasks (3.3) | 2.5 days |
| 5 | The Planner plugin: settings, sign-in, commands, status item, board (3.4) | 1.5 days |
| 6 | Docs: a new page, `docs/src/planner.md`, with the app registration; the team, tasks, configuration, files, Git, Syncthing and commands pages; the parity table; the README; help texts | 1 day |

About 9.5 days in all. Step 2 stands on its own: estimates on Ox's side help GitHub projects without an estimate field too.

**Each step:**
- **Tests:**
  - core unit tests against a stand-in for Microsoft's sign-in (device code and token endpoints) and for Graph (tasks with ETags, a 412, a 429, pages, users);
  - DOM-free UI modules with tests in `ui/test/unit/`;
  - checks in `ui/test/e2e.mjs` against the same stand-ins.
- **Platforms:** checked in WebKitGTK and on the Android emulator.
- **Before release:** checked against one of the user's basic plans.

**When all are built:** the next free IDs in [the design document](../DESIGN_DOC.md) (OX-189 onward as of 2026-12-21).

## 5. Risks

- **The organisation's policy:**
  - Conditional Access can block the device code flow, or require a compliant device; the loopback flow is the fallback on a computer.
  - Admins can require consent for any app. Step 1 finds out before anything else is built.
- **Planner's API is moving:**
  - unified plans have their own Graph APIs, in beta;
  - the v1.0 Planner API is not deprecated, but may be.

  The client is kept small, so that moving to the unified APIs is a change of one module. The recorded answers in the tests show when Graph changes.
- **Whole-plan pulls:** a large plan costs a full read each time, and Graph throttles. Keep the interval at minutes, honour `Retry-After`, and say when a pull was cut short.
- **Dates:** Planner keeps date-times in UTC, and its app sets them at a time of day. Reading them as dates in the device's time zone, and writing them back without moving a day, needs tests across time zones.
- **Estimates on Ox's side are Ox's alone:** Planner's app never shows them. Two devices changing one estimate at once are a Syncthing conflict on `.ox/estimates.toml`, or a Git merge.
- **People matched by address:** a teammate whose People entry has no `email`, or a different one, shows as a second person. The Team tab offers to add the address.
- **Premium plans stay out.** A team that moves a plan to premium loses it from Ox until Microsoft's unified APIs reach premium plans.

## 6. Progress

- **Step 0, the proposal (2026-12-21):**
  - this file;
  - row P19 in [PROPOSALS.md](../PROPOSALS.md);
  - *Proposed* rows in `docs/src/platforms.md`.
