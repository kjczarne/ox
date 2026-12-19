# GitHub Projects

The GitHub plugin brings GitHub Projects and issue searches into Ox as tasks beside your own. Their items appear in queries, on the timeline, in the [Team tab](team.md) and on a board, and changes made in Ox are pushed back to GitHub. Notes are tied to items by a `gh_ticket` field, and show the item at their top.

Items stay out of your notes: Ox keeps GitHub's data in a cache on each device, and nothing from GitHub is written into the vault unless you write it.

## Setting it up

1. Switch the plugin on under Settings → Plugins.
2. **A token.** In the plugin's options, *Token* takes a GitHub token. A classic token needs the `project` scope, and `repo` to change issues; a fine-grained one needs the organization's Projects permission, and cannot reach a user's own projects. Left empty, Ox uses the token of the `gh` program where it is signed in (`gh auth login -s project`).
3. **`github:add-project`** asks whose project (a user or an organization), lists their open projects, and reads the chosen one's fields. It then proposes how they map to Ox, for you to change:

| Ox | The project's | Example |
| --- | --- | --- |
| Status type | Status field's options | `Todo` to do, `In Progress` in progress, `Done` done |
| Priority | A single-select field | `P0` highest, `P1` high, `P2` medium |
| Estimate | A number field of hours, or a single-select size | `S` 2h, `M` 4h, `L` 1d |
| Start, due, scheduled | Date fields | Start date, Target date |
| Iteration | The iteration field | Sprint 12 |
| Repository | Where `github:task-to-item` makes issues | `an-org/app`; empty: drafts |

Assignees come from the item's (logins become people through `github` in their [People](team.md#people) entry), the description is its title, and its labels are tags. Other text, number, date and single-select fields are kept as fields (`field Area is auth`).

The token and the *API address* (for GitHub Enterprise Server, `https://<host>/api/v3`) are kept on this device only, never in the vault. The projects and their mappings are in `.ox/config.toml`, shared by your devices:

```toml
[plugins.github]
interval = 10                          # minutes between pulls; 0: only on github:sync

[[plugins.github.projects]]
owner = "an-org"
number = 5
done = ["Done"]
cancelled = ["Won't do"]
priority = { field = "Priority", P0 = "highest", P1 = "high", P2 = "medium" }
estimate = { field = "Size", S = "2h", M = "4h", L = "1d" }
start = "Start date"
due = "Target date"
iteration = "Iteration"

[[plugins.github.searches]]
name = "Reviews"
query = "is:open is:pr review-requested:@me"
```

**Issue searches.** `github:add-search` takes a search in GitHub's syntax and a name. Its issues and pull requests are tasks too: you can assign them and close them by ticking (a pull request is not closed from Ox); their other fields are read-only.

`github:remove` takes a project or search out of Ox. Nothing changes on GitHub.

## In queries

A query sees GitHub's items only when it names a source, so existing task blocks keep showing just your notes:

````markdown
```tasks
source is github:an-org/5
not done
assignee is me
group by status.name
```
````

| Statement | Tasks from |
| --- | --- |
| `source is notes` | Your notes (what a block shows when it names no source) |
| `source is github:an-org/5` | One project |
| `source is github:search/Reviews` | One search |
| `source includes github` | Every project and search |
| `source is any` | Notes and every source |

`group by source` and `sort by source` work too, as does `status.name is In Progress` for a project's own Status. The Deadlines tab shows each source with a switch of its own.

## Pulling and pushing

- **Pulls** run when Ox opens and then every *Pull every* minutes (10) while it is open and in view, and on `github:sync`. With *Pull every* at 0, only `github:sync` pulls.
- **Edits** made in Ox, from a task list, the task editor, the board or the Team tab, show at once and are pushed two seconds later.
- **Each edit is checked first:** Ox reads the item again, and sends the edit only if GitHub's value is still the one it was based on. If someone changed it meanwhile, GitHub's value stays, and a notice says so.
- **Offline,** edits wait, and are pushed after the next pull that works.
- **Undo** sends the edit back.

The **status item** says how it stands: `GitHub` when all is pushed, `GitHub ⇡2` with two edits waiting, `GitHub offline`, `GitHub ⚠1` with a conflict, `GitHub !` with an error. Hover for when the last pull was. A click (or `github:pending`) lists the waiting edits and conflicts:

- **Push mine** sends your value over GitHub's;
- **Keep GitHub's** drops yours;
- **Drop** forgets a waiting edit;
- **Push now** and **Pull and push** do so at once.

## The project board

`github:open-board` shows a project as a board, with a list for each Status option in the project's order. Cards show their assignees, priority, estimate, iteration and due date.

| Key | Does |
| --- | --- |
| `h` `j` `k` `l` | Move between cards |
| `H` `L` | Move the card to the list on the left or right (dragging works too) |
| `x` | Tick it done, or open it again |
| `Enter` | Edit it in the task editor |
| `a`, `e` | Assign it, set its estimate |
| `o` | Open it on GitHub |
| `/` | Filter by text; the boxes at the top filter by person and iteration |

Lists are not added or renamed here: the Status field is GitHub's.

## Notes tied to items

A note with `gh_ticket:` in its frontmatter (a URL, `owner/repo#12`, or a draft's ID) shows a strip under its title with the item's project, Status, assignees, iteration and due date. `g` or `Enter` on the strip opens the item on GitHub.

- **`github:link-note`** ties the current note to an item, from a picker.
- **`github:task-to-item`** turns the task line at the cursor into an item: an issue in the project's repository, or a draft, with the line's dates, priority, estimate and assignees. It writes `[gh_ticket:: owner/repo#N]` on the line.
- **`github:new-item`** makes a draft in a project, from a title, then opens it in the task editor for its fields.
- **`github:open-item`** opens the item at the cursor, or the note's, on GitHub.

A task with `[gh_ticket:: …]` is a note about the item, not the item: both are shown. In the Team tab, `o` on an item opens the note tied to it.

## The cache

Each device pulls its own copy into `.ox/github/` (on Android, the app's own storage): a file for each project and search, and `pending.json` for edits not pushed yet. These are machine files:

- the [Git plugin](git.md) never commits them;
- with [Syncthing](syncthing.md), add `.ox/github` to the folder's ignore patterns, so one device's waiting edits are not pushed again by another.

Deleting `.ox/github/` is safe: the next pull fills it again, but edits not pushed yet are lost.

## On Android

The plugin works the same on the phone, with a token in its options: the `gh` program is not there.
