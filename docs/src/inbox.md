# Capture and review

Notes taken elsewhere (on paper, on the phone, in a hurry) pile up. The Inbox plugin (*Inbox and review*, on by default) gives them one place to land, quickly, from anywhere, and a weekly review that goes through them and puts each where it belongs: a task where tasks live, a done task in the day's work log, an idea under a heading of the note it belongs to.

## Capturing

Each capture is a note of its own in the inbox folder (`Inbox/` unless you change it), named by when it was taken:

```markdown
---
captured: 2026-12-07T14:03
source: ox
---
Call the plumber about the boiler
- [ ] buy milk
```

A note per capture is what Obsidian sees too, and two devices capturing at once never write to the same file. A line that begins with `[ ]` becomes a task. A picture goes beside the note, in the attachment folder, named by the same time, and is embedded at the top.

There are several ways in:

- **In Ox:** `capture:quick` (Alt+C) opens a small box over whatever is open. Type and press Enter; Shift+Enter starts a new line, and Esc gives up. Paste or drop a picture into the box, or choose one with *a picture*. A file copied in a file manager, such as GNOME Files, pastes too: in the desktop app, Ox reads it from the clipboard, as WebKitGTK does not hand a page the files that were copied. The tabs stay as they were.
- **From the command line:**

  ```sh
  ox capture "Call the plumber"            # in the current folder's vault
  ox capture -v ~/notes "[ ] buy milk"
  ox capture -v ~/notes --file page.jpg "typed up later"
  echo "an idea" | ox capture -v ~/notes
  ```

  `ox capture` writes the files directly, without opening the vault, so it is quick; a running Ox sees the new note at once.
- **With a keyboard shortcut of the desktop's own:** `ox-desktop --capture [VAULT]` opens a small capture window, which closes once it has captured. GNOME on Wayland does not let an app take a shortcut for the whole system, so give it one of GNOME's own: *Settings → Keyboard → View and Customise Shortcuts → Custom Shortcuts*, the command `ox-desktop --capture /home/you/notes`, and a shortcut such as Super+I. Without a vault, it captures into the vault the app opened last.
- **On Android:**
  - Share text, a link or a picture from another app to Ox. The capture box opens with it, with room to add words.
  - Long-press Ox's icon for its **Capture** shortcut, which opens the box (and **Review**, which starts the review).
  - In the box, *a picture* takes a photo, of a page of paper notes, say.
- **Agents:** the MCP `capture` tool puts what an agent wants you to decide about into the inbox, with the agent as its source. See [Claude Code and MCP](mcp.md).

## The review

`review:inbox` (*Review the inbox*) opens the review in a tab of its own. It goes through, in order:

1. the inbox, oldest capture first;
2. the folders added in the plugin's settings (*More folders to review*, such as `Clippings`);
3. the open tasks left in daily notes older than a week (*Open tasks in daily notes*).

It shows one item at a time, with where it is from. Each item takes one key:

| Key | What happens to the item |
| --- | --- |
| `t` | **A task** in a note: pick the note (and a heading), then say when. It is written as a task there, `- [ ] buy milk ⏳ 2026-12-11`, in your tasks format, so your Tasks queries find it. |
| `x` | **Done already:** written as a done task, `- [x] … ✅ date`, under **Work Log** in the daily note of the day it was captured (made from the daily template if there is none). A task in an old daily note is marked done where it is. |
| `c` | **Cancelled:** a task in an old daily note is marked cancelled where it is, `- [-] … ❌ date` (or `[cancelled:: date]`, in your tasks format). A capture is written as a cancelled task under **Work Log** in the daily note of the day it was captured, as `x` writes a done one. |
| `m` | **Move** it under a heading of a note (or to the end of the note). |
| `n` | **A new note** of its own: say its folder and name (the item's first line is offered), and choose a template if you like. A whole note keeps its frontmatter. |
| `s` | **Skip** it: it stays for the next review. Shift+S goes back to the item before. |
| `d` | **Delete** it, to the vault's trash. A task in an old daily note is not deleted: it is marked cancelled where it is, as `c` does. |
| `e` | **Edit** its text first: type up a photo, fix a word. Esc keeps the change. |
| `u` | **Undo** the last action: both notes go back as they were. |
| `o` | **Open** its note beside the review. |

**Splitting an item.** One page of notes often holds a task, something done and an idea. Select a part of the text (with the mouse, or Shift and the arrow keys) and press a key: that part alone goes, and the rest stays for the next key. When nothing is left, the capture goes to the trash.

**Where things go.** When `t` or `m` asks for a note, it offers first the places you used last, then notes found by searching for the item's words. Type to find any note; `note#heading` finds a heading in it, and Alt+Enter makes a new note of what you typed.

**When a task is due.** `t` asks *When?*:

| You type | The task gets |
| --- | --- |
| `fri`, `tomorrow`, `+3d`, `2w`, `2026-12-11` | that scheduled date (⏳) |
| `due fri` | that due date (📅) |
| `fri due 12-24`… `+1w due 2026-12-24` | both |
| nothing | no date |

**Safe edits.** Each action is two changes through Ox's save path, written as a pair: the item put where it goes, then taken out of where it was. Only those lines change. An item whose note changed since the review began (on another device, say) is skipped, with a notice, and stays for the next review.

When you reach the end, the review is done: its date is kept in the vault (`.ox/review.toml`), so every device knows it.

## When a review is due

A review is due each week, on Monday at 09:00 unless you change it (*Review day*, *Review time*; *Never* turns it off). A review done in the three days before the review day counts for it.

- **The status bar** shows how many items wait (📥 6), and *review due* when one is. Click it to start the review. With nothing waiting, it shows nothing.
- **When a review falls due,** Ox says so once, with a notice that has a **Start** button, and a notification from the system (*System notification*):
  - in the desktop app and a browser, while Ox is open;
  - on Android, from the system at the review time, whether Ox is open or not, and again after the phone restarts. Android asks once whether Ox may show notifications. It is not an exact alarm, so Android may bring the notification up to an hour after the review time.

## Settings

In *Settings → Plugins → Inbox and review*, kept in `[plugins.inbox]` in `.ox/config.toml`:

| Setting | Default | What it does |
| --- | --- | --- |
| Inbox folder (`folder`) | `Inbox` | Where captures go |
| More folders to review (`sources`) | none | Folders the review goes through as well, separated by commas |
| Open tasks in daily notes (`daily_tasks_after`) | 7 days | The review takes in open tasks in daily notes older than this; 0 leaves them out |
| Work log heading (`work_log`) | `Work Log` | The heading done items go under; added at the end of the daily note if it has none |
| Review day (`review_day`) | Monday | `monday` … `sunday`, or `never` |
| Review time (`review_time`) | `09:00` | When on that day the review falls due |
| System notification (`system`) | on | Also a notification from the system |

## Commands

| Command | Does |
| --- | --- |
| `capture:quick` (Alt+C) | The capture box, over whatever is open |
| `review:inbox` | The review, in a tab of its own |
