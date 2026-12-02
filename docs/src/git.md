# Syncing with Git

With the vault in a Git repository, the **Git** plugin commits, pulls and pushes it from the Ox window, as Obsidian Git does in Obsidian: a status in the status bar, a sync in one command or on a timer, and changed files and conflicts in the compare view. It works in the desktop app, in the app window or browser, and on [Android](android.md).

Ox does not make the repository or its remote: set those up outside Ox (`git init`, then `git remote add origin <url>` and a first push, or `git clone`).

## Setting it up

1. Have the vault in a Git repository with a remote. The vault can also be a folder inside a bigger repository: Ox then commits only the vault's own files.
2. Switch the plugin on: Settings → Plugins → **Git**.

**On a computer**, Ox runs the `git` program in the vault's folder, so your own Git settings, SSH keys and credential helpers apply. Ox never waits for a password: if Git would have to ask for one, the command fails with Git's message. Use an SSH agent or a credential helper.

**On Android**, or on a computer without `git`, Ox uses its own Git (libgit2). It reaches remotes over HTTPS: in the plugin's options, set your **HTTPS user name** at the Git host and an **access token** that may read and write the repository (on GitHub, a fine-grained personal access token with *Contents: read and write* for that repository). Remotes with `git@…` (SSH) addresses need an `https://` address there. Get the repository onto the phone once with a Git app, or copy the vault's folder with its `.git` folder; Ox then keeps it in sync. If the repository names no author, set **Author name** and **Author email**.

The user name, token and author are kept on this device only, never in the vault ([Configuration reference](config.md)).

## The status bar

| It says | Meaning |
| --- | --- |
| Git: main ✓ | Nothing to commit, push or pull (as of the last fetch) |
| Git: main · 3 changed | Files changed since the last commit |
| Git: main · ↑2 ↓1 | Commits to push, and commits the last fetch found to pull |
| Git: main · not pushed yet | The branch has no upstream; a sync pushes it to `origin` |
| Git: main · no remote | The repository has no remote: commits only |
| Git: main · 1 conflict | A pull stopped at conflicts (below) |
| Git: syncing… | Ox is at work |
| Git: no repository | The vault is not in a Git repository |

Hover the item for the details: the branch it follows, what is to push or pull, and how the last operation went. Clicking it shows the changed files (or the conflicts, when there are some).

## Sync

`git:sync` saves every open note, commits every change in the vault with a message from the template (`vault backup: {{date}} {{time}}` by default; also `{{hostname}}` and `{{numFiles}}`), pulls the remote's commits, and pushes. Pulling replays your commits on top of the remote's, as `git pull --rebase` does, so the history stays a line.

`git:commit` commits with a message you write, `git:pull` brings the remote's commits in (commit your changes first), and `git:push` pushes.

Ox's own files for this machine, `.ox/index.sqlite` and `.ox/workspace.json`, are never committed. Add them to `.gitignore` too, so `git` on the command line leaves them alone:

```text
.ox/index.sqlite*
.ox/workspace.json
```

### Automatically

In the options: **Sync every** so many minutes while Ox is open, **Sync when Ox opens**, and **Sync when Ox goes to the background** (its window is hidden or closed, or the app leaves the screen on a phone). They are off until you switch them on. An automatic sync says nothing unless it did something or failed.

## Changed files

`git:changes` (or a click on the status item) lists the files changed since the last commit. A changed note opens beside its committed version in the compare view: edit it on the left, take parts back with the arrows, or **Use the committed version** to go back to it. A new note opens; a deleted one can be restored.

## Conflicts

When a note changed both here and on the remote, the pull stops at it, with Git's conflict markers in the file, and the status bar says *1 conflict*. Nothing is committed until the conflicts are resolved.

`git:conflicts` (or a click on the status item, or **Resolve** on the notice) opens each file in the compare view: **yours** on the left, which you can edit, and **the remote's** on the right. What did not clash is in both already, so only the clashing parts differ. **Keep the left side**, or **Use the remote's**. Settings files that both devices changed (in `.obsidian/` or `.ox/`) open the same way. A file deleted on one side and changed on the other asks whether to keep it; a file that is not text is left to resolve outside Ox.

When the last file is settled, the pull carries on, and a sync that stopped for the conflicts pushes. `git:abort` gives up the pull instead: your commits stay as they were, and the remote's are not taken in.

## Git and Syncthing

Don't let Syncthing sync a Git repository's `.git` folder: the two would fight over it. If both are in use, add `.git` to the Syncthing folder's ignore patterns (`.stignore`). Each plugin warns in its status item when the other syncs the same vault without that.

## Options

| Option | Default | Kept | Meaning |
| --- | --- | --- | --- |
| Commit message | `vault backup: {{date}} {{time}}` | In the vault | For sync, and the message `git:commit` suggests |
| Sync every | 0 (off) | In the vault | Minutes between automatic syncs |
| Sync when Ox opens | off | In the vault | |
| Sync when Ox goes to the background | off | In the vault | |
| Git to use | Automatic | In the vault | The `git` program, Ox's own Git, or the program where there is one |
| HTTPS user name, Access token | `""` | On this device | For Ox's own Git |
| Author name, Author email | `""` | On this device | For commits, where the repository names no author |

## Commands

| Command | Does |
| --- | --- |
| `git:sync` | Commit every change, pull and push |
| `git:commit` | Commit every change, with a message |
| `git:pull` | Pull the remote's commits |
| `git:push` | Push |
| `git:changes` | The changed files, each beside its committed version |
| `git:conflicts` | Resolve the files a pull left in conflict |
| `git:abort` | Give up a pull stopped at conflicts |
