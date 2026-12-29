# Files Ox uses

## In the vault

Everything Ox keeps is in a `.ox/` folder in the vault, hidden from the file tree, the switcher and search.

| File | Holds | Safe to delete? |
| --- | --- | --- |
| `.ox/config.toml` | Settings; see the [configuration reference](config.md) | Yes: settings go back to Obsidian's and the defaults |
| `.ox/keymap.toml` | Hotkeys; see [Hotkeys and vimrc](keys.md) | Yes: Obsidian's hotkeys and the defaults apply |
| `.ox/vimrc` | Vim mappings | Yes: `.obsidian.vimrc` applies if there is one |
| `.ox/tags.yaml` | The [tag registry](tags.md) | Yes: no tag warnings |
| `.ox/schemas/` | [Frontmatter schemas](schemas.md) | Yes: notes get only the base checks |
| `.ox/templates/` | Extra templates | Yes |
| `.ox/extensions/` | The vault's [own plugins](plugins.md), a folder each, with what each keeps (`data.json`) | Yes: the plugins are gone, and what they kept |
| `.ox/workspace.json` | Your layout, open tabs, sidebars, theme, recent notes, named workspaces | Yes: the default layout returns |
| `.ox/index.sqlite` | The full-text search index, and the records of any logbooks in the vault: a cache | Yes: Ox rebuilds it. Leave it out of sync and backups |
| `.ox/agents.json` | The notes agents changed on this device, until a commit names them ([Who wrote what](authorship.md#agents)) | Yes: the next commit names no agent |
| `.ox/sendto.json` | The command lines this device has approved for [Send to](send-to.md#asking-first) | Yes: each is asked about again |
| `.ox/review.toml` | When the inbox was last reviewed, for every device ([Capture and review](inbox.md)) | Yes: a review is due on the next review day |
| `.ox/flashcards/` | Your progress with [flashcards](flashcards.md#where-progress-is-kept), a log for each device: sync it and commit it | Your progress is gone; the cards stay in their notes |
| `.ox/chats/` | The [Agent panel](agent-chat.md#conversations)'s conversations, a file each (`<date>-<time>-<code>.jsonl`): synced, never committed | Yes: the conversations are gone |
| `.ox/github/` | This device's copy of its [GitHub projects and searches](github.md#the-cache), and the edits not pushed yet: never committed | Yes: the next pull fills it again, but edits not pushed yet are lost. Leave it out of sync |
| `.ox/kernels/` | While a [notebook](notebooks.md)'s kernel runs, its connection file (with the key that signs its messages) and process ID: never committed | Not while a kernel runs: Ox removes them when it stops one, and uses them to stop a kernel left over from a crash the next time the vault opens |
| `.ox/.gitignore` | Keeps the files above that are never committed out of Git, for the `git` program too; written by [`ox gitignore`](cli.md#setting-up-a-vault) | Yes: Ox's Git panel still leaves them out, but `git` on the command line does not |

Ox also uses:

- `.trash/` in the vault: where deleted notes go. Empty it yourself when you are sure.
- `Inbox/` in the vault (or the folder set in the Inbox plugin): captures, a note each; see [Capture and review](inbox.md).
- `.obsidian/`: read for daily notes, templates, hotkeys, the vimrc and the Tasks plugin's settings; never written.
- `.markdownlint.jsonc` at the vault's root: written only when you ask for a [starting lint config](lint.md#a-starting-config), and never over a linter config that is there. It is the linter's own file, yours to change.

### In Git

If the vault is a Git repository, `.ox/index.sqlite*`, `.ox/workspace.json`, `.ox/agents.json`, `.ox/sendto.json`, `.ox/chats/`, `.ox/github/` and `.ox/kernels/` belong to this machine and are never committed. Ox's [Git plugin](git.md) leaves them out by itself. For the `git` program, its hooks and CI, run this once in the vault:

```sh
ox gitignore
```

It writes them into `.ox/.gitignore`, between two marker lines it keeps up to date, and says if Git already tracks any of them. Run it again after updating Ox. The rest of `.ox/` (settings, hotkeys, the vimrc, tags, schemas, templates, the review date) is meant for every device, and stays in Git. See [`ox gitignore`](cli.md#setting-up-a-vault). `ox logbook init` writes the same file, unless there is one already, because a logbook is often kept with the `git` program, its hooks and CI as well.

`.mailmap` at the vault's root (Git's own file) joins one person's several names and addresses; see [Who wrote what](authorship.md#one-person-several-names).

## Outside the vault

While a vault is open, Ox writes a small file in `$XDG_RUNTIME_DIR/ox/` (or a private folder in the system temp folder) with the address and token of its [MCP](mcp.md) endpoint, readable only by you. It is removed when Ox closes. `ox mcp` reads it to find the running Ox.

The desktop and Android apps remember the vault they opened last in their own config folder (`~/.config/local.ox.editor/app.json` on Linux).

`~/.config/ox/device.toml` (in `$XDG_CONFIG_HOME` if set) holds settings that belong to this computer rather than to any vault: the [Syncthing plugin](syncthing.md)'s address and API key, and the [Git plugin](git.md)'s HTTPS user name, token and author, and the [Agent panel](agent-chat.md#harnesses-hermes-claude-code-opencode)'s harnesses that you added yourself (the programs it may start) and the folders its sandbox hides, and the addresses of your [calendars from elsewhere](calendar.md#calendars-from-outlook-google-and-elsewhere). Settings writes it; it holds nothing else.

`~/.config/ox/calendars/` holds this computer's copy of each of those calendars, for when you are offline. Taking a calendar out deletes its copy.

`~/.local/state/ox/agents/` (in `$XDG_STATE_HOME` if set) has a folder for each [notes-only conversation](agent-chat.md#notes-only-conversations) with a harness. The folder is where the harness works, outside the vault, and holds whatever the harness leaves there. It is deleted with the conversation.

On Android, the phone's own editor and appearance settings, the Syncthing plugin's address and API key, the Git plugin's token and author, the calendars from elsewhere with their copies, and its layout are in the app's private storage, one folder per vault (`vaults/<vault folder name>/config.toml` and `workspace.json`), not in `.ox/`. See [Ox on Android](android.md).

`ox mcp install` changes Claude Code's own configuration (through `claude mcp add`), not anything in the vault, unless you choose `--scope project`, which writes `.mcp.json` into the vault.
