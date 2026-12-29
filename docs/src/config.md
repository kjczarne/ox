# Configuration reference

Ox's settings live in `.ox/config.toml` in the vault. Every key is optional: a key you leave out takes the value from your Obsidian settings if there is one, else the default below. [Settings](settings.md) edits this file for you; `ox init` or `config:open-config` writes one with your current values to start from.

On Android, the `[editor]` and `[appearance]` settings are the phone's own: Settings writes them in the app, over the vault's, so the phone and your computer can differ ([Ox on Android](android.md)). `vim` starts off there.

A few settings belong to each device wherever Ox runs, because they say how to reach a program on it or are secrets: the Syncthing plugin's `address` and `api_key`, the Git plugin's `username`, `token`, `author_name` and `author_email`, the Logbook plugin's `user`, the Agent plugin's own harnesses (`agents`), and the [calendars from elsewhere](calendar.md#calendars-from-outlook-google-and-elsewhere) (`plugins.timeline.calendars`). Settings writes them to `~/.config/ox/device.toml` (`$XDG_CONFIG_HOME/ox/device.toml`) on a computer, and into the app on Android, never into `.ox/config.toml`; there they are ignored, with a warning.

## daily

| Key | Default | Meaning |
| --- | --- | --- |
| `folder` | `""` | Folder for daily notes (`""`: the vault root) |
| `format` | `"YYYY-MM-DD"` | File name, in Moment.js tokens; may contain `/` for subfolders |
| `template` | `""` | Template for new daily notes (`""`: none) |
| `open_on_startup` | `true` | Pin today's note on the left when the vault opens |

## templates

| Key | Default | Meaning |
| --- | --- | --- |
| `folder` | `""` | Templates folder (`.ox/templates/` is always searched too) |
| `date_format` | `"YYYY-MM-DD"` | Format of `{{date}}` |
| `time_format` | `"HH:mm"` | Format of `{{time}}` |

## citations

The reference library and how citations look; see [Citations](citations.md). The Citations plugin's settings in Obsidian give `library`, `notes_folder` and `note_name` their first values.

| Key | Default | Meaning |
| --- | --- | --- |
| `library` | `""` | A BibLaTeX, BibTeX or CSL JSON file (a vault path, an absolute path or `~/…`); used when it exists |
| `zotero` | `""` | Zotero's data folder (`""`: found as Zotero finds it; `"off"`: never read Zotero) |
| `notes_folder` | `"References"` | Where literature notes go |
| `note_name` | `"@{{citekey}}"` | A literature note's name |
| `note_template` | `""` | Template for literature notes (`""`: the Citations plugin's) |
| `style` | `"apa"` | A citation style's name, or a `.csl` file |
| `locale` | `"en-US"` | The language of citations and bibliographies |

## editor

| Key | Default | Meaning |
| --- | --- | --- |
| `vim` | `true` | Vim key bindings |
| `line_numbers` | `false` | Line numbers in the gutter |
| `tab_size` | `4` | Spaces per tab |
| `line_wrap` | `true` | Wrap long lines |
| `autosave_ms` | `1000` | Milliseconds after the last edit before saving; `0` turns autosave off |
| `readable_line_length` | `0` | Maximum text width in characters; `0` uses the full pane |

## files

| Key | Default | Meaning |
| --- | --- | --- |
| `new_file_location` | `"current"` | Where new notes go: `"current"` (the active note's folder), `"root"` or `"folder"` |
| `new_file_folder` | `""` | The folder, with `"folder"` |
| `attachment_folder` | `"/"` | Where [pasted images](editing.md#pasting-images) go, as Obsidian's `attachmentFolderPath`: `"/"` (the vault's root), `"./"` (the note's folder), `"./assets"` (a folder inside the note's) or a folder from the root, such as `"Attachments"` |

## appearance

Fonts and colours, also set in Settings → Appearance; see [Appearance](settings.md#appearance). Empty values keep Ox's own.

| Key | Default | Meaning |
| --- | --- | --- |
| `interface_font` | `""` | Font for menus, sidebars, tabs and dialogs: a family name or a CSS font list |
| `text_font` | `""` | Font for note text |
| `mono_font` | `""` | Font for code and the source view |
| `text_size` | `0` | Note text size in pixels (`0`: 16) |

`[appearance.heading_size]` holds the sizes of the six heading levels, `h1` to `h6`, in em of the note text (`1.6em`, at most `8em`) or in pixels (`26px`, at most `200px`). Ox's own are 1.6, 1.35, 1.18 and 1.06em, then 1em for levels 5 and 6.

`[appearance.light]` and `[appearance.dark]` hold each theme's colours as `#rrggbb`: `background`, `sidebar`, `text`, `accent`, and `h1` to `h6` for the six heading levels. A value that is not a colour (or a size) is reported, and the whole `[appearance]` table is then ignored until it is fixed.

```toml
[appearance]
text_font = "Literata"
text_size = 17

[appearance.heading_size]
h1 = "2em"
h2 = "22px"

[appearance.light]
background = "#fbf8f1"
h1 = "#8f3f00"

[appearance.dark]
h1 = "#f5c2e7"
h2 = "#89b4fa"
```

## tasks

| Key | Default | Meaning |
| --- | --- | --- |
| `format` | `"emoji"` | Field syntax for new fields: `"emoji"` or `"dataview"` |
| `set_done_date` | `true` | Add a done date when completing a task |
| `set_cancelled_date` | `true` | Add a cancelled date when cancelling |
| `set_created_date` | `false` | Add a created date to the next occurrence of a recurring task |
| `recurrence_on_next_line` | `false` | Put a recurring task's next occurrence below it, not above |
| `global_filter` | `""` | Only checkbox items containing this text are tasks |
| `global_query` | `""` | Query lines added to every `tasks` block |
| `push_waiting` | `"use_slack"` | What moving a task later does to the tasks waiting for it: `"use_slack"` (each moves only as far as it must), `"keep_gaps"` (all move by as much) or `"off"`; see [Dependencies](tasks.md#moving-a-task-pushes-the-tasks-waiting-for-it) |
| `graph_depth_before` | `1` | Levels of the task editor's graph before the task, through what it waits for (0: all); also Alt+click on the Deadlines graph |
| `graph_depth_after` | `1` | Levels after it, through the tasks waiting for it (0: all) |

Statuses (what `[/]`, `[-]` and others mean, and what each becomes when clicked) and presets:

```toml
[[tasks.statuses]]
symbol = "/"
name = "In progress"
next = "x"            # clicking it makes it done
type = "IN_PROGRESS"  # TODO, IN_PROGRESS, DONE, CANCELLED or NON_TASK

[tasks.presets]
work = "path includes Work\nnot done"   # use as `preset work`
```

Setting `statuses` replaces the whole list, so include `" "` and `"x"`.

## schemas

| Key | Default | Meaning |
| --- | --- | --- |
| `dirs` | `[".ox/schemas"]` | Folders with schema files |
| `rules` | none | For notes without `kind`, which schema to use |

```toml
[[schemas.rules]]
folder = "Projects/**"
schema = "project"

[[schemas.rules]]
tag = "meeting"
schema = "meeting"
```

See [Frontmatter schemas](schemas.md).

## links

| Key | Default | Meaning |
| --- | --- | --- |
| `id_key` | none; `id` in a vault with a logbook | A frontmatter key holding a note's ID: `[[ID]]` then finds the note wherever it is |
| `property_keys` | none; a logbook's reference keys in a vault with one | Frontmatter keys whose values are IDs; each is a link of that key's type. A logbook's keys are added to those listed |

```toml
[links]
id_key = "id"
property_keys = ["derived_from", "subjects"]
```

See [Links by ID](links.md#links-by-id) and [Links in the frontmatter](links.md#links-in-the-frontmatter).

## plugins

Each plugin has a table with `enabled` and its options.

**`[plugins.timeline]`** ([Deadline timeline](timeline.md))

| Key | Default | Meaning |
| --- | --- | --- |
| `enabled` | `true` | |
| `days_before`, `days_after` | `3`, `21` | A block's window around its date |
| `soon_days`, `week_days` | `3`, `7` | Due within this many days: "soon", "this week" |
| `later_chips` | `8` | Chips for tasks due after a block's window |
| `bar_from` | `"earliest"` | Where bars start: `"earliest"`, `"start"` or `"scheduled"` |
| `query` | `""` | Query lines added to every timeline |
| `drag` | `true` | Drag bars to reschedule |
| `arrows` | `true` | Dependency arrows |
| `dim_blocked` | `true` | Fade tasks waiting for others |
| `default_zoom` | `"week"` | The Deadlines tab's starting zoom: `"day"`, `"week"` or `"month"` |
| `step` | `15` | Minutes a drag or a key moves a time by in the [calendar](calendar.md) |
| `event_minutes` | `30` | How long something with no end time is drawn, and a new item is |
| `work_start`, `work_end` | `"08:00"`, `"18:00"` | The working day; the hours outside it are shaded |
| `planner_heading` | `"Day planner"` | The heading in daily notes for new events and tasks, and under which a task's time counts for that day; `""`: the whole note |
| `repeating_note` | `""` | The note that lists repeating events; `""`: asked when one is made |
| `events_folder` | `"Events"` | Where event notes go |
| `event_template` | `""` | A template for new event notes |
| `calendar_interval` | `30` | Minutes between fetches of the calendars from elsewhere; `0`: only by `calendars:refresh` |
| `calendars.<id>` | | This device only: a [calendar from elsewhere](calendar.md#calendars-from-outlook-google-and-elsewhere), with its `name`, `address`, `color`, `meetings` (its meetings get headings) and `on` |

**`[plugins.inbox]`** ([Capture and review](inbox.md))

| Key | Default | Meaning |
| --- | --- | --- |
| `enabled` | `true` | |
| `folder` | `"Inbox"` | Where captures go, a note each |
| `sources` | `""` | More folders the review goes through, separated by commas (`"Clippings, Readwise"`) |
| `daily_tasks_after` | `7` | Open tasks in daily notes older than this many days are reviewed too; `0`: none |
| `work_log` | `"Work Log"` | The daily note's heading that done items go under |
| `review_day` | `"monday"` | The day a review is due each week, `"monday"` … `"sunday"`, or `"never"` |
| `review_time` | `"09:00"` | When on that day |
| `system` | `true` | Also a notification from the system when a review is due |

A folder outside the vault, a day that is not a weekday or a time that is not `HH:MM` is refused when saved. When the inbox was last reviewed is in `.ox/review.toml`.

**`[plugins.flashcards]`** ([Flashcards](flashcards.md))

| Key | Default | Meaning |
| --- | --- | --- |
| `enabled` | `true` | |
| `retention` | `90` | Percent of cards to remember when they come up, 70 to 97 |
| `new_per_day` | `20` | New cards a day |
| `reviews_per_day` | `200` | Cards due a day, at most |
| `max_interval` | `3650` | The longest a card waits, in days |
| `day_start` | `4` | The hour a day of reviews starts |
| `reminder` | `"18:00"` | When to say how many cards are left; `""`: never |
| `system` | `true` | Also a notification from the system |
| `swipe` | `false` | On a touch screen, swipe an answer right for Good, left for Again |

Progress is in `.ox/flashcards/`, not here.

**`[plugins.comments]`** ([Comments](comments.md))

| Key | Default | Meaning |
| --- | --- | --- |
| `enabled` | `true` | |
| `agents_resolve` | `false` | Agents (through MCP) may resolve comments, not only add them and reply |

**`[plugins.reminders]`** ([Reminders](reminders.md))

| Key | Default | Meaning |
| --- | --- | --- |
| `enabled` | `true` | |
| `time` | `"09:00"` | When a reminder with a date and no time comes |
| `snooze` | `"15m"` | How long Snooze puts a reminder off: `10m`, `1h`, `1d`, or a time such as `"tomorrow 9am"` |
| `missed_days` | `7` | Show a reminder missed while Ox was closed if it was due within this many days (`0`: only those that come while Ox is open) |
| `system` | `true` | Also show reminders as notifications from the system |

**`[plugins.terminal]`** ([Terminal](terminal.md))

| Key | Default | Meaning |
| --- | --- | --- |
| `enabled` | `true` | |
| `shell` | `""` | The shell to run (`""`: `$SHELL`) |
| `claude_command` | `"claude"` | What `terminal:claude` runs |
| `placement` | `"right"` | Where new terminals open: `"right"`, `"down"` or `"tab"` |
| `font_size` | `13` | In pixels |
| `scrollback` | `5000` | Lines |

**`[plugins.calendar]`** ([Daily notes](daily.md#the-calendar))

| Key | Default | Meaning |
| --- | --- | --- |
| `enabled` | `true` | |
| `week_start` | `"monday"` | `"monday"` or `"sunday"` |
| `week_numbers` | `true` | ISO week numbers beside each week |
| `confirm_create` | `true` | Ask before creating a daily note for a day that has none |
| `words_per_dot` | `250` | One dot per so many words (up to five); `0` shows one dot for any note |

**`[plugins.mermaid]`** ([Code blocks](views.md#mermaid-diagrams))

| Key | Default | Meaning |
| --- | --- | --- |
| `enabled` | `true` | Off: diagrams show as code, in exports too |
| `theme` | `"auto"` | `auto` follows Ox's light or dark theme; or `default`, `neutral`, `forest`, `dark`, `base` |
| `look` | `"classic"` | `classic` or `handDrawn`, in the kinds of diagram that support it |
| `layout` | `"dagre"` | What places the boxes: `dagre` or `elk` |

**`[plugins.kanban]`** ([Kanban boards](kanban.md))

| Key | Default | Meaning |
| --- | --- | --- |
| `enabled` | `true` | |
| `lane_width` | `272` | The width of a list, in pixels |
| `show_archive` | `false` | Show archived cards as a last list |

**`[plugins.team]`** ([Team planning](team.md))

| Key | Default | Meaning |
| --- | --- | --- |
| `enabled` | `true` | |
| `capacity` | `"30h"` | Hours a week, for people whose entry gives none |
| `day_hours` | `8` | Hours in a day, for estimates in days (`1.5d`) |
| `work_days` | `"mon tue wed thu fri"` | The days people work; a range such as `mon-fri` works too |
| `default_estimate` | `"2h"` | What a task without an estimate counts in a load |
| `my_work` | `""` | A Tasks query whose tasks count as mine as well as those assigned to me |
| `team` | `""` | The team the Team tab opens on (`""`: everyone) |
| `delegated` | `"Delegated"` | Moving a Kanban card into a list of this name asks who it is for |

**`[plugins.github]`** ([GitHub Projects](github.md))

| Key | Default | Meaning |
| --- | --- | --- |
| `enabled` | `false` | |
| `interval` | `10` | Minutes between pulls while Ox is open (never closer than a minute); `0`: only on `github:sync` |
| `token` | `""` | This device only: a GitHub token (`""`: the `gh` program's, for github.com) |
| `api` | `""` | This device only: the API's address (`""`: `https://api.github.com`; GitHub Enterprise Server: `https://<host>/api/v3`) |

**`[[plugins.github.projects]]`**, one table for each project, as `github:add-project` writes it:

| Key | Default | Meaning |
| --- | --- | --- |
| `owner`, `number` | | The user or organization, and the project's number |
| `status` | `"Status"` | The single-select field of statuses |
| `todo`, `in_progress`, `done`, `cancelled` | `[]`, `["In Progress", "In progress"]`, `["Done"]`, `[]` | Its options for each status type; an option in none is *to do* |
| `priority` | none | `{ field = "Priority", P0 = "highest", P1 = "high", … }`: a single-select field and what its options mean |
| `estimate` | none | `{ field = "Hours" }` for a number field of hours, or `{ field = "Size", S = "2h", M = "4h", … }` for sizes |
| `start`, `due`, `scheduled` | `""` | Date fields |
| `iteration` | `""` | The iteration field |
| `repository` | `""` | Where `github:task-to-item` makes issues (`owner/repo`); `""`: drafts |

**`[[plugins.github.searches]]`**: `name` (for `source is github:search/<name>`) and `query`, in GitHub's search syntax.

**`[plugins.banners]`** ([Banners](banners.md)). The Banners plugin's settings in Obsidian give `height`, `style`, `field` and `drag_modifier` their first values.

| Key | Default | Meaning |
| --- | --- | --- |
| `enabled` | `true` | |
| `height` | `250` | How tall a banner is, in pixels (at most 45% of the window) |
| `style` | `"solid"` | `"solid"`, or `"gradient"`: the image fades into the page at the bottom |
| `field` | `"banner"` | The frontmatter key naming the image; the others are this with `_x`, `_y`, `_icon` and `_lock` |
| `drag_modifier` | `"none"` | The key to hold while dragging the image: `"none"`, `"shift"`, `"ctrl"` or `"alt"` |

**`[plugins.database]`** ([Databases](database.md)) has only `enabled` (default `true`).

**`[plugins.notebook]`** ([Notebooks](notebooks.md))

| Key | Default | Meaning |
| --- | --- | --- |
| `enabled` | `true` | |
| `search_outputs` | `true` | Search the outputs of notebooks' code cells; a notebook's `search-outputs: false` turns it off for that notebook |
| `output_lines` | `40` | Fold printed text longer than this many lines |
| `kernel_dirs` | `""` | More folders to find Jupyter kernels in, one per line (or a list) |

**`[plugins.templates]`** ([Templates](daily.md#templates))

| Key | Default | Meaning |
| --- | --- | --- |
| `enabled` | `true` | |
| `folder_templates` | `""` | Rules, one per line: `Folder = Template` |
| `folder_templates_on` | `true` | Use the rules |

**`[plugins.export]`** ([Exporting notes](export.md))

| Key | Default | Meaning |
| --- | --- | --- |
| `enabled` | `true` | |
| `folder` | `""` | Where exports go (`""`: your Downloads folder, on Android the phone's Download folder; `~` works) |
| `format` | `"pdf"` | The format the export dialog starts with: `"gfm"`, `"commonmark"`, `"html"` or `"pdf"` |
| `embeds` | `true` | Copy embedded notes in |
| `queries` | `true` | Replace `tasks`, `query` and `timeline` blocks with their results |
| `frontmatter` | `false` | Keep the frontmatter (Markdown formats) |
| `title` | `true` | The note's name as a title (HTML and PDF) |

**`[plugins.sendto]`** ([Sending a note to a program](send-to.md))

| Key | Default | Meaning |
| --- | --- | --- |
| `enabled` | `true` | |
| `allowed` | `"pandoc"` | The programs notes may be sent to, one per line (or a list) |
| `allow_all` | `false` | Any frontmatter key holding options may name a program on `PATH` |

**`[plugins.sendto.programs.<name>]`**: a program's own settings; a program with a table is allowed too.

| Key | Default | Meaning |
| --- | --- | --- |
| `command` | the name | What to run: a name on `PATH` or a full path (`~` works) |
| `args` | `[]` | Arguments before the options (and before the note's file), such as `["render"]` for Quarto |
| `timeout` | `300` | Seconds a run from the app or an agent may take |
| `every_note` | `false` | Offered for every note, with no key in its frontmatter |
| `title` | the name | How Send to's list names it, such as `"Count the words"` |
| `at_root` | `false` | Runs at the vault's root and is given the note's vault path (`Notes/Talk.md`), not in the note's folder with its file name |
| `ask_once` | `false` | On a note without options of its own, approved once on this device for every note: for the command and its arguments |
| `hidden` | `false` | Runs only by name (`ox send-to`, agents), not offered in Send to's list |
| `file_first` | `false` | The note's file goes right after `args`, before the note's options, for a program that takes its input first (Quarto's always does) |

**`[plugins.quarto]`** ([Quarto documents](quarto.md#rendering-and-previewing))

| Key | Default | Meaning |
| --- | --- | --- |
| `enabled` | `true` | While on, Send to allows `quarto` and runs it as `quarto render` |
| `command` | `"quarto"` | The quarto program: a name on `PATH` or a full path |
| `timeout` | `300` | Seconds a render may take |

A `[plugins.sendto.programs.quarto]` table, if there is one, is used instead of these.

**`[plugins.lint]`** ([Linting notes](lint.md))

| Key | Default | Meaning |
| --- | --- | --- |
| `enabled` | `true` | While on, Send to allows `lint` (the linter on a note) and `lint-fix` (with its fix arguments) |
| `preset` | `"markdownlint-cli2"` | The linter: `"markdownlint-cli2"`, `"rumdl"` or `"other"` |
| `command` | the preset's | The linter: a name on `PATH` or a full path; needed with `"other"` |
| `args` | the preset's | Arguments before the note's path, in one line as a shell takes them (rumdl: `"check --color never --flavor quarto"`) |
| `fix_args` | the preset's | Arguments that fix what can be fixed (`"--fix"`; rumdl: `"check --fix --color never --flavor quarto"`) |
| `pattern` | `""` | For another linter: a regular expression matching one problem's line, with groups named `path`, `line`, `message` and maybe `column` and `rule` |
| `timeout` | `30` | Seconds a run may take |
| `on_save` | `false` | Lint a note again each time it is saved, while it is open |

`[plugins.sendto.programs.lint]` and `.lint-fix` tables, if there are any, are used instead of these.

**`[plugins.agent]`** ([Agent chat](agent-chat.md))

| Key | Default | Meaning |
| --- | --- | --- |
| `enabled` | `true` | |
| `access` | `"vault"` | What **New** starts: a conversation on the whole vault (`"vault"`), or one that sees only the notes you choose, the open note to start (`"notes"`; see [notes-only conversations](agent-chat.md#notes-only-conversations)) |
| `agent` | `"ollama"` | Who the first conversation is with, and who comes first when Ox asks: `ollama` (Ox's own), `hermes`, `claude-code`, `opencode`, or the ID of one of this computer's own. One not found on this computer falls back to `ollama` |
| `url` | `"http://localhost:11434"` | Ollama's address |
| `model` | `""` | Ox's own agent's model (the first one Ollama lists, when empty) |
| `models.<agent>` | | The model last chosen for a harness, such as `models.claude-code = "opus"`; set from the menu below the question box |
| `allow_writes` | `true` | Offer Ox's own agent the tool that writes notes; each change is asked for |
| `include_note` | `true` | Send the open note's text with each question |
| `num_ctx` | `16384` | The model's context window in tokens (`0`: the model's default) |
| `idle_timeout` | `300` | Seconds without a word from Ollama before an answer is given up |

Harnesses you add yourself are this computer's own, in `~/.config/ox/device.toml`, never in `.ox/config.toml` (where they are ignored, with a warning), so a synced vault cannot make Ox start a program:

```toml
[plugins.agent.agents.gemini]
name = "Gemini CLI"                 # shown in the panel
command = "gemini"                  # a path, or a program on PATH
args = ["--experimental-acp"]       # or one string, split at spaces
env = { GEMINI_MODEL = "pro" }      # optional
```

Folders that the sandbox of [notes-only conversations](agent-chat.md#notes-only-conversations) hides from a harness, besides the vault and Ox's own folders, belong to the computer too (in `.ox/config.toml` they are ignored):

```toml
[plugins.agent]
hide = ["~/Backups/notes"]          # copies of the vault elsewhere; ~ is your home folder
```

**`[plugins.logbook]`** ([Logbooks](cli.md#logbooks)). Switching the plugin off leaves a logbook's rules in force: they are the logbook's own, in its `.logbook/` folder.

| Key | Default | Meaning |
| --- | --- | --- |
| `enabled` | `true` | Offer agents the Logbook's tools ([Claude Code and MCP](mcp.md#logbooks)) |
| `user` | `""` | This device only: who records an entry made in Ox or with `ox logbook` (`""`: your name in Git, `user.name` through `.mailmap`) |

**`[plugins.syncthing]`** ([Syncing with Syncthing](syncthing.md))

| Key | Default | Meaning |
| --- | --- | --- |
| `enabled` | `false` | |
| `folder` | `""` | The vault's folder ID in Syncthing (`""`: the folder whose path holds the vault) |
| `scan_after_save` | `true` | Ask Syncthing to scan each note a moment after Ox writes it |
| `address` | `""` | This device only: Syncthing's address (`""`: from Syncthing's settings on this computer, else `http://127.0.0.1:8384`) |
| `api_key` | `""` | This device only: Syncthing's API key (`""`: from Syncthing's settings on this computer) |

**`[plugins.git]`** ([Syncing with Git](git.md))

| Key | Default | Meaning |
| --- | --- | --- |
| `enabled` | `false` | |
| `commit_message` | `"vault backup: {{date}} {{time}}"` | The commit message template: `{{date}}`, `{{time}}` (in the templates' formats), `{{hostname}}`, `{{numFiles}}` |
| `auto_sync` | `0` | Minutes between automatic syncs while Ox is open (`0`: none) |
| `sync_on_start` | `false` | Sync when Ox opens |
| `sync_when_hidden` | `false` | Sync when Ox goes to the background or closes |
| `backend` | `"auto"` | `"git"` (the program), `"library"` (Ox's own Git) or `"auto"` (the program where there is one) |
| `username`, `token` | `""` | This device only: HTTPS credentials for Ox's own Git |
| `author_name`, `author_email` | `""` | This device only: the author of commits where the repository names none |
| `repos` | none | The repositories to sync, as below; with none, the vault's root. An empty list (`repos = []`) syncs nothing |

**`[[plugins.git.repos]]`**: one table for each repository to sync, in the panel's order. Each may set its own values of the keys above; what it does not set comes from `[plugins.git]`. Ox writes these when you add a repository or change its options in the Git panel.

| Key | Meaning |
| --- | --- |
| `folder` | Its folder in the vault: `""` for the root, else a path such as `"Group/Shared"` |
| `name` | Its name in the panel (default: the folder's name, or the vault's for the root) |
| `commit_message`, `auto_sync`, `sync_on_start`, `sync_when_hidden`, `backend` | Its own, as in `[plugins.git]` |

```toml
[[plugins.git.repos]]
folder = ""

[[plugins.git.repos]]
folder = "Group/Shared"
name = "Team"
commit_message = "team notes from {{hostname}}"
auto_sync = 15
```

**`[plugins.git.device."<folder>"]`**, on this device only (never in the vault): one repository's own `username`, `token`, `author_name` and `author_email`, over the plugin's. Set them in the repository's options.

## people

People by the name they go by (for Git, the name after the vault's `.mailmap`), one table each, edited under Settings → People. See [Who wrote what](authorship.md) and [Team planning](team.md#people).

| Key | Default | Meaning |
| --- | --- | --- |
| `color` | `""` | Their colour, for their lines, comments and tasks, as `#rrggbb`; empty: one of eight, picked from their name. A colour that is not a hex colour is dropped, with a warning |
| `aliases` | `[]` | Other names for them in `[assignee:: …]`, matched without regard to case |
| `github` | `""` | Their GitHub login |
| `email` | `""` | Their address, joining them to Git and `.mailmap` |
| `team` | `""` | The team they are in |
| `capacity` | `""` | Hours a week (`30h`, `4d`); empty: `[plugins.team] capacity` |
| `away` | `[]` | Days (`2027-01-15`) and ranges (`2026-12-22..2027-01-02`) they are away |

```toml
[people."Jane Doe"]
color = "#2a9d8f"
github = "janedoe"
team = "Platform"
capacity = "30h"
away = ["2026-12-22..2027-01-02"]
```

## Other files in `.ox/`

Hotkeys are in `keymap.toml` and Vim mappings in `vimrc` (see [Hotkeys and vimrc](keys.md)), the tag registry in `tags.yaml`, schemas in `schemas/`. See [Files Ox uses](files.md).
