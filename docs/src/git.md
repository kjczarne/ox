# Syncing with Git

The **Git** plugin commits, pulls and pushes Git repositories in the vault from the Ox window, as Obsidian Git does in Obsidian. It gives you a Git panel in the sidebar, a status in the status bar, a sync in one command or on a timer, and changed files and conflicts in the compare view. It works in the desktop app, in the app window or browser, and on [Android](android.md).

A repository can be the whole vault, or a folder of it: a team's notes in a repository of their own, say, while the rest of the vault syncs another way. One vault can hold several.

Make the repository and its remote outside Ox (`git init`, then `git remote add origin <url>` and a first push), or [clone one](#cloning-a-repository) from the app's welcome screen.

## Setting it up

1. Have the vault, or a folder of it, in a Git repository with a remote.
2. Switch the plugin on: Settings → Plugins → **Git**.
3. With the vault itself in a repository, that is all: Ox syncs it. To sync folders instead, or as well, add them in the Git panel ([Several repositories](#several-repositories)).

**On a computer**, Ox runs the `git` program in each repository's folder, so your own Git settings, SSH keys and credential helpers apply. Ox never waits for a password: if Git would have to ask for one, the command fails with Git's message. Use an SSH agent or a credential helper.

**On Android**, or on a computer without `git`, Ox uses its own Git (libgit2). It reaches remotes over SSH, with a [key of this device's own](#ssh-keys-and-servers), or over HTTPS:

- For HTTPS, in the plugin's options, set your **HTTPS user name** at the Git host and an **access token** that may read and write the repository. On GitHub, that is a fine-grained personal access token with *Contents: read and write* for that repository.
- A repository on another host or of another owner can have its own user name and token, in its own options (below).
- Clone the vault's repository from the welcome screen. Get any other onto the phone once, with a Git app or by copying its folder with its `.git` folder; Ox then keeps it in sync.
- If a repository names no author, set **Author name** and **Author email**.

The user names, tokens and authors are kept on this device only, never in the vault ([Configuration reference](config.md)).

## Cloning a repository

The app, on a computer or a phone, asks for a vault when none is open. **Clone with Git…** there gets one from its repository:

1. Give the **address**: SSH (`git@host:me/notes.git`, or `ssh://…`), or one that starts with `https://`.
2. With Ox's own Git (on a phone), add what the address needs:
   - **SSH:** copy this device's public key, add it at your Git host, and press **Clone**. At the first connection Ox shows the server's fingerprint; compare it with those your host publishes, then press **Accept and clone**.
   - **HTTPS:** your user name and an access token. A public repository needs neither to be cloned.
3. Choose the folder to clone into and the new folder's name, and **Clone**. **Cancel** stops it.

The vault then opens with the Git plugin on, and the token, your name and your email kept on this device. That switches the plugin on in the vault's `.ox/config.toml`, so the first sync commits that file, unless the vault had it on already.

On a computer with the `git` program, Ox clones with it, and with your own keys and credentials. If SSH does not know the server yet, connect to it once in a terminal.

The whole history is fetched. A clone that fails or is stopped leaves nothing behind. Ox's own Git does not fetch submodules or Git LFS files.

## SSH keys and servers

This is for Ox's own Git. The `git` program uses your own SSH settings.

`git:ssh` (also **SSH key and server…** in the Git panel's ⋯ menu) shows:

- **This device's public key**, made the first time it is needed (Ed25519). Add it to your account at the Git host, or to the one repository as a deploy key that may write. The private key stays on this device: in the app's private storage on a phone, and in `~/.config/ox/ssh/` on a computer. Uninstalling the Android app removes it: take the old key off your Git host, and add the new one.
- **The server** of the repository's remote, with its fingerprint. Ox connects only to servers accepted here or while cloning.

If a server shows another key than before, Ox stops: something may be between you and it. If its owner really replaced the key, **Forget the old key**, and check the new one.

Ox's own Git uses Ed25519 keys only, its own and the server's. GitHub, GitLab, Codeberg and Bitbucket have them. Hosts with RSA only, such as Azure DevOps and AWS CodeCommit, need an `https://` address.

## Several repositories

The plugin syncs the repositories on its list. Each is a folder of the vault:

- **The vault's root** (shown as the vault's name): the vault is a repository, or a folder of a bigger one.
- **A folder at the top of its own repository**, such as `Group/Shared` with its own `.git`: a repository inside the vault.
- **A folder inside a bigger repository**, such as `Daily` in the vault's repository. Ox commits only that folder's files.

With no list, the vault's root is the one repository, as before there were lists. **Add a repository** in the Git panel (or `git:add-repo`) offers the folders that have a `.git` first, then any folder. When the first folder is added to a vault whose root is a repository, the root stays on the list, so it keeps syncing; take it off if you don't want it. **Stop syncing this repository** (the panel's ⋯ menu, or `git:remove-repo`) takes one off the list, and leaves its folder and repository as they are.

The list is kept in the vault root's `.ox/config.toml` (`[[plugins.git.repos]]`), with each repository's own settings. Only the root's `.ox` is read: a `.ox` folder inside a repository's folder (from opening that repository as a vault of its own) is one of that repository's files.

**Repositories inside repositories.** How the repositories are laid out is up to you. Ox only keeps them apart:

- A repository never commits the folder of another one on the list, nor any folder with a `.git` of its own: Git would record it as a pointer, which clones elsewhere as an empty folder. Add the inner folder to the outer repository's `.gitignore` too, so `git` on the command line leaves it alone.
- A submodule is synced as a repository of its own; Ox does not move the outer repository's pointer to it.
- A note moved from one repository to another is deleted in one and new in the other; its history does not follow it.

**One folder synced two ways.** A folder that Git syncs must not also be synced by Obsidian Sync or Syncthing: every change would arrive twice, and clash with itself on the next pull. Leave it out of the other: Obsidian Sync's excluded folders, or Syncthing's `.stignore`.

## The Git panel

`git:panel` (or a click on the status item) shows the Git panel, in the right sidebar beside the outline; on a phone it is in the **Panels** drawer. At its top are **Sync all**, **Add repository…** and a button to ask Git again. Below is a section for each repository (with only one, it has no fold):

- **Its heading:** its name, its branch, and `↑2 ↓1` for commits to push and to pull. Hover it for the details.
- **Sync**, **Pull** and **Push**, and a **⋯** menu: give up the pull, the repository's options, stop syncing it.
- **A commit box:** type the message and press Ctrl+Enter (or **Commit**). Left empty, the commit gets the message from the template, shown in the box.
- **Refused by the Logbook's gate:** when a commit or a push would break a logbook's rules, the reasons, each with its rule's code (`LB402`) and its file and line. Click one (or Enter) to open the file at the line; middle-click or Ctrl+click opens it in a new tab. A refusal by a Git hook or by the remote is listed the same way ([Sharing a logbook through Git](logbook.md#sharing-a-logbook-through-git)).
- **In conflict:** the files a pull left in conflict. Click one to resolve it.
- **Changes:** the files changed since the last commit, each with a letter: M changed, ? or A new, D deleted, R renamed, and the name of any agent that changed it ([Agents](authorship.md#agents)). Click one to compare it with its last commit; middle-click or Ctrl+click opens it in a new tab; right-click for a menu, which can take it back to the last commit, restore a deleted file, or show the note's history.
- **Last commits:** the last ten, with who made each (in their colour, as `.mailmap` names them), with whom, and when.
- **At its foot:** the last operation and how it went, and any problem.

**Keys:** `j` and `k` (or the arrows) move through the rows, `g` and `G` to the first and last, Enter opens (Ctrl+Enter in a new tab), `h` and `l` fold and unfold a repository. In the commit box, Escape goes back to the rows. The commands that act on one repository (`git:commit`, `git:pull`…) act on the one the panel's focus is in.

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
| Git: 2 repos · 3 changed · ↑1 | Several repositories, summed up: conflicts and problems first |
| Git: no repositories | The list is empty: add one in the Git panel |

Hover the item for the details: with one repository, the branch it follows, what is to push or pull, and how the last operation went; with several, a line for each. Clicking it shows the Git panel.

## Sync

`git:sync` syncs every repository on the list, one after another, and one notice sums them up. For each, it saves every open note, commits every change in its folder with a message from its template (`vault backup: {{date}} {{time}}` by default; also `{{hostname}}` and `{{numFiles}}`), pulls the remote's commits, and pushes. Pulling replays your commits on top of the remote's, as `git pull --rebase` does, so the history stays a line.

`git:sync-repo` syncs one repository. It, `git:commit` (with a message you write), `git:pull` (commit your changes first) and `git:push` act on the repository the Git panel's focus is in, else the active note's; with several and neither, they ask which.

Ox's own files for each machine, `.ox/index.sqlite`, `.ox/workspace.json`, `.ox/agents.json`, `.ox/sendto.json`, the [GitHub plugin](github.md#the-cache)'s `.ox/github/` and running kernels' `.ox/kernels/`, and the Agent panel's conversations in `.ox/chats/`, are never committed, wherever they are. Your progress with [flashcards](flashcards.md#where-progress-is-kept), `.ox/flashcards/`, is. So that `git` on the command line leaves them alone too, run `ox gitignore` in the vault once, and again after updating Ox. It keeps them in `.ox/.gitignore`, and says if Git already tracks one of them ([`ox gitignore`](cli.md#setting-up-a-vault)).

A commit of notes an agent changed names the agent in a `Co-authored-by:` line and lists the notes in its message ([Agents](authorship.md#agents)).

In a repository that holds a [logbook](logbook.md), each commit and push goes through the Logbook's gate first, and one that would break its rules is refused ([Sharing a logbook through Git](logbook.md#sharing-a-logbook-through-git)). There, too ([Timestamps and signatures](logbook.md#when-and-by-whom-timestamps-and-signatures)):

- A commit first asks for the timestamp tokens of sealed entries still waiting for one, and takes those it gets with it. The summary says how many were timestamped, and how many still wait.
- Ox signs the commit, with the key Git signs with or else your SSH key, unless the repository says `commit.gpgsign = false`. The summary says when it could not sign, and why. The library backend signs with SSH keys only.
- A commit of the blob store is refused unless Git LFS keeps it: always with the library backend, and with the git program when Git LFS is not set up ([Files in Git](logbook.md#files-in-git-git-lfs)).

### Automatically

In the options: **Sync every** so many minutes while Ox is open, **Sync when Ox opens**, and **Sync when Ox goes to the background** (its window is hidden or closed, or the app leaves the screen on a phone). They are off until you switch them on. Each repository can have its own (its options in the Git panel), and takes the plugin's where it has none. An automatic sync says nothing unless it did something or failed.

## Changed files

`git:changes` lists one repository's files changed since the last commit, as the panel does. A changed note opens beside its committed version in the compare view: edit it on the left, take parts back with the arrows, or **Use the committed version** to go back to it. A new note opens; a deleted one can be restored.

## Conflicts

When a note changed both here and on the remote, the pull stops at it, with Git's conflict markers in the file, and the status bar says *1 conflict*. Nothing is committed in that repository until the conflicts are resolved.

The panel lists the files in conflict first; click one (or run `git:conflicts`, or **Resolve** on the notice) to open it in the compare view: **yours** on the left, which you can edit, and **the remote's** on the right. What did not clash is in both already, so only the clashing parts differ. **Keep the left side**, or **Use the remote's**. Settings files that both devices changed (in `.obsidian/` or `.ox/`) open the same way. A file deleted on one side and changed on the other asks whether to keep it; a file that is not text is left to resolve outside Ox.

When the last file is settled, the pull carries on, and a sync that stopped for the conflicts pushes. `git:abort` gives up the pull instead: your commits stay as they were, and the remote's are not taken in.

## Git and Syncthing

Don't let Syncthing sync a Git repository's `.git` folder: the two would fight over it. If both are in use, add `.git` to the Syncthing folder's ignore patterns (`.stignore`); a plain `.git` line covers repositories in folders of the vault too. Each plugin warns when the other syncs the same vault without that, and the panel says which repository.

## Options

The plugin's options apply to every repository that does not set its own:

| Option | Default | Kept | Meaning |
| --- | --- | --- | --- |
| Commit message | `vault backup: {{date}} {{time}}` | In the vault | For sync, and the message `git:commit` suggests |
| Sync every | 0 (off) | In the vault | Minutes between automatic syncs |
| Sync when Ox opens | off | In the vault | |
| Sync when Ox goes to the background | off | In the vault | |
| Git to use | Automatic | In the vault | The `git` program, Ox's own Git, or the program where there is one |
| HTTPS user name, Access token | `""` | On this device | For Ox's own Git |
| Author name, Author email | `""` | On this device | For commits, where the repository names no author |

**A repository's own options** (the panel's ⋯ menu, or `git:repo-options`) are its name in the panel, the same settings as above, and its own HTTPS user name, token and author on this device. An empty field takes the plugin's. A token already set shows as *set*; type a new one to replace it, or `-` to clear it.

## Commands

| Command | Does |
| --- | --- |
| `git:sync` | Sync every repository: commit every change, pull and push |
| `git:sync-repo` | Sync one repository |
| `git:commit` | Commit every change in one repository, with a message |
| `git:pull` | Pull the remote's commits |
| `git:push` | Push |
| `git:changes` | The changed files, each beside its committed version |
| `git:conflicts` | Resolve the files a pull left in conflict |
| `git:abort` | Give up a pull stopped at conflicts |
| `git:panel` | Show the Git panel |
| `git:add-repo` | Add a folder of the vault to the repositories to sync |
| `git:remove-repo` | Stop syncing a repository |
| `git:repo-options` | A repository's own options |
| `git:history` | The active note's commits; each one's change in the compare view |
| `git:blame` | Who wrote each line: a gutter, on or off in this tab |
| `git:line-history` | What last changed the line at the cursor |

A note's history, who wrote each line, `.mailmap` and agents in commits are in [Who wrote what](authorship.md).
