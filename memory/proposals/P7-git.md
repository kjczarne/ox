---
aliases:
  - A Git plugin
tags:
  - ox
  - proposals
  - git
created: 2026-12-01
updated: 2026-12-22
status: implemented
---

# P7. A Git plugin

Proposed on 2026-12-01, from the same decision as P6. A simple plugin that makes Git easier to use from the Ox window, as Obsidian Git does in Obsidian; the repository and its remote are set up outside Ox.

**Status: implemented** on 2026-12-02, and added to [the design document](../DESIGN_DOC.md) as OX-74–78. The guide page is `docs/src/git.md`.

- **Decisions** (2026-12-02), taken from the recommendations below when the user asked for the plugin to be built:
  - **Automatic sync:** off by default, with settings: every N minutes, when Ox opens, when it goes to the background.
  - **Git on the phone:** a library in the core (libgit2, through `git2`).
  - **Authentication on the phone:** a personal access token over HTTPS, kept on the device.
- **Built:**
  - **The core** (`git/`): one set of operations with two backends, the `git` program (`cli.rs`) and libgit2 (`libgit.rs`), chosen by the `backend` setting ("auto": the program where there is one). `git.status`, `git.sync`, `git.commit`, `git.pull`, `git.push`, `git.show`, `git.resolve`, `git.abort` and `git.message`; one operation at a time, and a rescan after any that changes files.
  - **libgit2's HTTPS** (`http.rs`): Git's smart HTTP protocol over ureq (rustls), with Basic credentials from the plugin's settings, so libgit2 is built without OpenSSL or libssh2. The token, user name and author are device keys.
  - **The UI** (`ui/src/plugins/git/`, its model tested in node): the status item, seven commands, the changed files and conflicts in the compare view (now shared with the Syncthing plugin: `noteForCompare`, `saveCompared`), and automatic sync.
  - **Tests:** both backends through the same round trip (changes, commit, push, fast-forward, a conflict resolved, a pull given up, a commit left empty by its resolution) against local repositories; sync, conflicts and a vault in a folder of a repository through the RPC; libgit2's HTTPS against `git http-backend` behind a token; four end-to-end checks through the `git` program.
  - **Checked** against GitHub (libgit2 fetching a public repository over HTTPS), in WebKitGTK (a conflict's status and compare view), and on the Android 16 emulator: sync over HTTP with a token to `git http-backend` on the host, a conflict resolved by touch, pushed.
- **Different from the plan, or settled while building:**
  - **Clicking the status item** shows the changed files, as proposed, but the conflicts when there are some and the options when something is wrong.
  - **Pull refuses uncommitted changes** rather than stashing them (`git:sync` commits first): the two backends behave the same, and a stash that will not apply is not left behind.
  - **Conflicts are compared side against side, not against the files' versions:** the file with Git's markers is split into yours and the remote's, so what merged cleanly is in both and only the clashes differ. In a rebase (a pull) the first side of a marker is the remote's.
  - **The machine's own files** (`.ox/index.sqlite*`, `.ox/workspace.json`) are never staged, `.gitignore` or not, and only the vault's files are staged when it is a folder of a bigger repository.
  - **A rebase libgit2 stopped is carried on by libgit2 only:** it keeps the state in an older form (`rebase-merge` without a todo list) that today's `git` does not read. One device uses one backend, so this does not arise in use.
  - **On Android**, libgit2's check that a repository belongs to the current user is off: shared storage reports an owner of its own for every file. libgit2 runs nothing from a repository's settings, which is what the check guards. Found on the emulator, as was a repository copied without its empty `objects/pack` folder, where libgit2 could not fetch; Ox now makes the folder.
  - **Automatic sync runs in the editor**, not in the core: on a timer while Ox is open, when it opens, and when its window is hidden or closed (best effort on closing: the window may be gone before the sync ends).
  - **Not done:** cloning from Ox (the repository is put on the phone once with a Git app, or copied); SSH remotes with libgit2; a repository with no commits yet is not checked out to its remote's branch.

## 7.1 Today

- **On the desktop** the `git` program is there; Ox has no Git code. **On Android** there is no `git` program (unless Termux is installed), and apps such as MGit keep their own clone.
- **Pieces to build on:** the plugin API, the compare view and merging of changes from disk, `Vault::rescan` (after a pull changes many files), and the core's process handling (`term.rs`, `kernel.rs`).

## 7.2 Proposal

- **A status bar item:** the branch, how many files changed, and how far ahead or behind the remote it is. Clicking it shows the changed files.
- **Commands:**
  - `git:sync`: commit every change with a message from a template (`vault backup: {{date}} {{time}}`), pull with rebase, push;
  - `git:commit` (asks for the message), `git:pull`, `git:push`;
  - `git:changes`: the changed files, each opening its diff in the compare view.
- **Automatic sync** on a timer (every N minutes) and when Ox opens and closes, off unless switched on.
- **Conflicts** from a pull open in the compare view; until they are resolved, the plugin will not commit.
- **How it runs Git:** on the desktop, the `git` program in the vault's folder, so the user's own credentials and settings (SSH keys, credential helpers) apply. On Android, a Git library in the core, with HTTPS and a personal access token, behind the same commands.

## 7.3 Steps

1. The desktop, through `git`: status item, commands, the changes list and diffs, with a local bare repository in the tests. 2 days.
2. Automatic sync and conflicts. 1 day.
3. Android, through a Git library in the core (in builds without the `desktop` feature), with a token in the device's settings. 2–3 days.
4. Guide section and the parity table.

## 7.4 Decisions

- **Automatic sync:** off by default with a setting (recommended, as Obsidian Git), or on.
- **Git on the phone:** a library in the core (recommended; nothing else to install), or Termux's `git`, or leave the phone to a Git app and build the plugin for the desktop only.
- **Authentication on the phone:** a personal access token over HTTPS (recommended), or SSH keys.

## 7.5 Risks

- **Git and Syncthing on the same folder** fight each other; each plugin should notice the other and say so.
- **Git libraries on Android** differ in what they can do: gitoxide's push support is young, and libgit2 brings OpenSSL for HTTPS.
- **Conflicts on a phone** are harder to resolve on a small screen; the compare view must work in the phone layout.
