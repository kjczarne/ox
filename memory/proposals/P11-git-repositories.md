---
aliases:
  - Git: chosen folders, several repositories, and a panel
tags:
  - ox
  - proposals
  - git
created: 2026-12-07
updated: 2026-12-22
status: implemented
---

# P11. Git: chosen folders, several repositories, and a panel

Proposed on 2026-12-07, from the user's note: "I would like the Git plugin to have the ability to select a particular subdirectory for sync and enable multiple repos within one vault. The `.ox` config directory at the root of the vault would be taking effect. Also, the Git plugin deserves its own sidebar panel for control." It extends P7.

**Status: implemented** on 2026-12-07, and added to [the design document](../DESIGN_DOC.md) as OX-92–95. Agreed the same day (11.4): every recommendation taken, except that the panel starts in the right sidebar, beside the outline. The guide is `docs/src/git.md` (Several repositories, The Git panel).

- **Built:**
  - **The core:** the list and its settings (`git/repos.rs`); state, scope and paths per repository in `git/mod.rs`; `log` in both backends; `repo` on every `git.*` method, and `git.repos`, `git.repos.set` and `git.log`; the watcher ignoring `.git` at any depth; the Syncthing check per repository.
  - **The editor:** `ui/src/plugins/git/` split into `ops.tsx` (state and operations), `panel.tsx` (the panel), `options.tsx` (a repository's options) and `index.tsx` (commands, status item, timers); the model's summary, `repoFor`, letters and times tested in node.
  - **Tests:** both backends with the vault a repository, one inside it with its own remote, a folder of the vault's repository synced on its own, a conflict in the inner one and the history of each; the list written into a settings file and read back; a token for each repository over HTTPS (libgit2 against `git http-backend`); five end-to-end checks (the panel, a second repository added from the list, the commands per repository, the phone's drawer, the chosen tab in sight).
  - **Checked** in WebKitGTK off screen with GDK key events: the status item opening the panel, `j`/`k` across repositories, Enter comparing, typing in a commit box and Ctrl+Enter, Escape, `h`/`l`, Sync all.
- **Different from the plan, or settled while building:**
  - **The root is kept** when the first folder is added to a vault whose root is a repository, so adding a folder never stops the root syncing; and taking the last repository off leaves `repos = []`, so the root does not come back on its own.
  - **A repository's own options** are a dialog (the panel's ⋯ menu, `git:repo-options`); with no list, the plugin's settings page. A token field left empty keeps the token; `-` clears it.
  - **Commands act on the panel's repository** when the focus is in the panel, before the active note's.
  - **A folder of the outer repository** is also left alone when it is a folder (an embedded repository Git would commit as a pointer), whatever Git calls it.
  - **The sidebar's chosen tab scrolls into sight:** with Agent on, the right sidebar's tabs did not fit, and the Git tab was past the edge.
  - **Not done:** the Android emulator check (two repositories with two tokens), put off until P11, P9, P8 and P10 were built (2026-12-07) and not run since; the core's side is tested above.

## 11.1 Today

- **In Ox** (P7, OX-74–78):
  - **One repository:** the one that holds the vault's folder, found from the vault's root (`git rev-parse` in `git/cli.rs`, `Repository::discover` in `git/libgit.rs`). The vault may be a folder of a bigger repository; Ox then commits only the vault's files (the `prefix`). A repository in a folder *of the vault* is not seen.
  - **A repository inside the vault's own** would be committed as an embedded repository. `git status` lists it as one untracked folder, and `git add -A` makes it a gitlink, which clones elsewhere as an empty folder.
  - **Settings:** flat keys in `[plugins.git]` of the vault's `.ox/config.toml`. The token, user name and author are one set per device. The settings writer takes dotted keys of letters, digits, `_` and `-` only, so it cannot name a folder such as `My Notes`.
  - **State:** one lock, one last report and one waiting push for the vault.
  - **Interface:** a status item, seven commands, and pickers for the changed files and conflicts. No panel.
  - **The watcher** drops events from `.git` at the vault's root only. A `.git` in a folder reaches it on every fetch, and is dropped later as hidden.
  - **Machine files** (`.ox/index.sqlite*`, `.ox/workspace.json`) are left out at the vault's root only.
- **A folder shared with a team** is the typical case: its own repository, with the team's remote, while the rest of the vault syncs another way.
- **Obsidian Git** keeps one repository per vault; its "custom base path" setting points it at a folder of the vault. Its Source Control view in the sidebar lists the changes and has a box for the commit message and buttons to commit, pull and push.

## 11.2 Proposal

**Repositories are folders of the vault.** The plugin keeps a list of folders to sync, each with its repository:

- **A folder at the top of its own repository** (its `.git` is in it), such as `Team/Shared`: the team's repository, inside the vault.
- **A folder inside a bigger repository:** Ox commits only that folder's files, as it does today for a vault inside a bigger repository. This is how part of a repository is synced.
- **The vault's root** (`""`): the one repository of today.

Each repository is opened at its folder, so the backends work as they do now, with paths relative to where they start. The core puts the folder in front of every path, so the editor sees vault paths everywhere. A path belongs to the repository with the longest folder that holds it, so comparing and resolving a file need no repository named.

**Settings at the vault's root.** The list lives in the root's `.ox/config.toml`, and only that file is read:

```toml
[plugins.git]
enabled = true
commit_message = "vault backup: {{date}} {{time}}"   # every repository's, unless it sets its own
auto_sync = 0

[[plugins.git.repos]]
folder = "Team/Shared"
name = "Team"                                     # optional: else the folder's name
commit_message = "{{hostname}}: {{numFiles}} notes"
auto_sync = 15
sync_on_start = true
```

- **With no list,** as now, the vault's root is the one repository, so nothing changes until a folder is added. With a list, exactly its folders are synced; the root only if it is listed.
- **Each repository** may set its own commit message, automatic sync (every N minutes, when Ox opens, when it goes to the background) and backend. What it does not set comes from `[plugins.git]`.
- **Written by the core:** adding, changing and removing a repository goes through a core method that edits `[[plugins.git.repos]]` with `toml_edit` and leaves the rest of the file as it is.
- **A `.ox` folder inside a repository's folder** (someone opened that repository as a vault of its own) is not read: the vault root's `.ox` takes effect.
  - Its machine files (`.ox/index.sqlite*`, `.ox/workspace.json`) are never committed, at any depth.
  - Its `config.toml` is the repository's own file, and is committed like any other.
- **On each device:** the HTTPS user name, token and author may be set per repository, falling back to the plugin's. They stay in the device's settings (`device.toml` on Android), keyed by folder, never in the vault. A GitHub fine-grained token belongs to one owner, so a team's repository and a personal one need two.

**Repositories inside repositories.** How the repositories are laid out is the user's to decide, and Ox does not guard against unusual setups: whoever nests repositories is expected to know Git well enough to do it safely. Ox does only two cheap things:

- An outer repository never stages another repository's folder: neither a listed folder nor any folder with its own `.git`. Neither appears among its changes.
- A submodule is synced as a repository of its own. Ox does not move the outer repository's pointer to it.

**The core:**

- **`git.status`** answers for every repository at once (asked in parallel), each with its folder and name.
- **The other `git.*` methods** take a `repo` (its folder), needed only when there are several and no path says which.
- **New methods:**
  - `git.repos`: the list, and the folders with a `.git` that are not in it yet;
  - `git.repos.set`: add, change or remove a repository;
  - `git.log`: a repository's last commits, for the panel. P9's history of a note builds on it.
- **One operation at a time in each repository;** different repositories may run at once. After an operation that changed files, the vault reads that folder again.
- **The watcher** drops events from a `.git` folder at any depth.

**The Git panel** (`registerPanel`; `git:panel` shows and focuses it). It starts in the right sidebar's upper section, as a tab beside the outline, backlinks, graph and tags; on a phone it is in the right drawer, as every panel there.

- **At its top:** **Sync all**, and **Add a repository** (a folder picker, with the folders that have a `.git` first).
- **A section for each repository,** folded or open (no heading when there is only one):
  - **Its heading:** its name, the branch, `↑2 ↓1`, and buttons for **Sync**, **Pull** and **Push**, with a menu to give up the pull, open the repository's options, or take it off the list.
  - **A commit box:** the message, with the template's as its placeholder. Ctrl+Enter commits.
  - **Conflicts first, then the changed files,** each with its kind (M, A, D, R, ?):
    - Enter or a click compares a file with the last commit, as `git:changes` does now;
    - middle-click or Ctrl+click opens it in a new tab;
    - its menu goes back to the committed version, or restores a deleted file.
  - **Its last ten commits:** message, author, when. Clicking one shows what it changed, once P9's history is built.
  - **At its foot:**
    - the last operation, and how it went;
    - a problem and what to do about it (no repository yet, no remote, a sign-in refused);
    - the warning when Syncthing syncs its `.git`.
- **Keyboard:** `j`/`k` and the arrows move through the rows, Enter opens, as in the file tree. Every button is a command as well.

**Commands and the status item:**

- `git:sync` syncs every repository, one after another. One's failure does not stop the rest, and the notice sums them up.
- `git:commit`, `git:pull`, `git:push`, `git:changes`, `git:conflicts` and `git:abort` act on the active note's repository. Where the note is in none, they ask which; with one repository they never ask.
- New commands: `git:panel`, `git:sync-repo` (the active note's repository), `git:add-repo` and `git:remove-repo`.
- **The status item** sums up. With one repository it reads as now. With several it reads `Git: 2 repos · 3 changed · ↑1`, with the worst state first (a conflict anywhere shows), and each repository on hover. A click shows the panel.
- **Automatic sync:** a timer for each repository that has one. When Ox opens or goes to the background, every repository that asks for it syncs, in turn.

**On Android** libgit2 handles several repositories as it handles one, each with its token from the device's settings. Cloning is still not in Ox: each repository is put on the phone once with a Git app, or copied.

## 11.3 Steps

1. **The list and its settings** in the core: `[[plugins.git.repos]]`, defaults from `[plugins.git]`, `git.repos` with the folders that have a `.git`, `git.repos.set` keeping the file's layout, and device keys per repository. Tests on a settings file with comments and an odd layout. 1 day.
2. **Several repositories in the core:**
   - state per repository, and paths in the vault's terms;
   - the outer repository leaving inner ones alone, and machine files at any depth;
   - the watcher, `repo` in the RPC, and `git.log`;
   - tests with both backends: two repositories side by side, the vault's root holding another repository, a folder inside a bigger repository, and a conflict in each.

   1.5 days.
3. **The editor:** the model for several repositories (the summary, which repository holds a path), the commands on the active note's repository, `git:sync` across all, and automatic sync per repository. Unit tests. 1 day.
4. **The Git panel:** the sections, the commit box, changes and conflicts, the last commits, adding and removing repositories, the keys, and the phone's drawer. End-to-end checks with two repositories. 1.5 days.
5. **Checks and documents:** WebKitGTK; the Android emulator with two repositories and two tokens; the guide (`docs/src/git.md`), the parity table, the commands and the README. 1 day.

About 6 days in all. After steps 1 to 3, several repositories work through the commands, without the panel.

## 11.4 Decisions

Taken on 2026-12-07:

| Question | Answer |
| --- | --- |
| What a folder can be | Both: the top of its own repository, or a folder inside a bigger repository, whose other files Ox leaves alone. The vault itself can be a repository too. How the repositories are laid out is the user's to work out; Ox does not try to make unusual setups safe. |
| How repositories are found | Opt-in: only folders added to `[[plugins.git.repos]]` are synced. The panel offers the folders that have a `.git`. |
| With no list | The vault's root, as now. |
| Settings per repository | Commit message, automatic sync and backend in the vault; user name, token and author on the device; each falling back to the plugin's. |
| A repository inside another | The outer never commits the inner's folder. Submodules are synced as repositories of their own, and their pointer in the outer is left to the user. |
| What `git:sync` syncs | Every repository. `git:sync-repo` syncs the active note's. |
| Clicking the status item | Shows the panel. |
| Where the panel starts | The right sidebar's upper section, in the same group as the outline (not the left sidebar, as recommended). |
| Last commits in the panel | Shown now, ten per repository. |

## 11.5 Risks

- **The same folder synced twice.** A folder that both Git and Obsidian Sync (or Syncthing) sync gets every change twice: one device's commit reaches the other as uncommitted changes, which then meet the same commit when it pulls. Leave the folder out of the other sync (Obsidian Sync's excluded folders, `.stignore`).
  - The panel warns where Ox can tell: Syncthing's plugin is on, or Obsidian's Sync plugin is on in `.obsidian/core-plugins.json`.
  - Ox cannot see Obsidian Sync's excluded folders, so the guide says to check them.
- **A folder inside a bigger repository:** a pull updates the whole repository, so uncommitted changes outside the folder stop it (Git will not rebase over them). Ox names the files.
- **Nested repositories** are left to the user (11.4). Ox skips the folders of listed repositories and of any folder with its own `.git`, but makes no other checks.
- **Moving a note between repositories** is a deletion in one and a new file in the other: its history does not follow it.
- **Many repositories** mean a `git status` each every 10 seconds. The core asks them in parallel, and the poll slows down while nothing changes.
- **Commits by device, not by person** (P9's risk) matter more in a team's repository: everything this device commits there carries this device's identity.
