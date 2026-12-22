---
aliases:
  - Quick capture and a review cycle
tags:
  - ox
  - proposals
  - inbox
created: 2026-12-06
updated: 2026-12-22
status: implemented
---

# P8. Quick capture and a review cycle

Proposed on 2026-12-06, from the user's note: "When I take notes in different sources, e.g. on paper, I periodically go over all of the notes collected and sort the content out into different destination locations. Some are tasks that are actionable and have to be scheduled, some are tasks that were already completed. Some are thoughts and ideas that need to be fit into my second brain framework so I can act on these in the future." Obsidian, and Ox with it, has no quick way to capture something without opening a note, and nothing that says when it is time to go through what was captured.

**Status: implemented** (2026-12-07), as OX-100–103 in the [design document](../DESIGN_DOC.md); the guide page is `docs/src/inbox.md`. Its main decisions were taken on 2026-12-06 (8.4). The four left open were taken as recommended on 2026-12-07, when the user asked for P11, P9, P8 and P10 to be built in that order; the user may overrule them.

**Built**, with what turned out differently from the plan:

- **The plugin:** *Inbox and review* (`inbox`), on by default, its settings in `[plugins.inbox]` (folder, more folders, the age of daily notes' tasks, the work log heading, review day and time, the system notification), checked when saved.
- **Capture:** `capture:quick` got Alt+C as its default hotkey. `ox capture` and `ox-desktop --capture` write the files directly instead of opening the vault (indexing a large vault would make a shortcut slow); a running Ox sees the new note through its watcher. Files are written through a hard link from a temporary file, so a capture never replaces a file. A picture is captured with the same name as its note, in the attachment folder. `[x]` at the start of a line becomes a done task too.
- **The review:** a tab (`ox:review`) with the item in a read-only text box, so a part can be selected with the keyboard or the mouse; `e` makes it editable. Added `o` (open the item's note beside the review) and Shift+S (back one). Places: the last eight used, then notes found by searching each of the item's four longest words (the inbox and daily notes left out), then the switcher with headings (`note#heading`). `t` takes dates as the task editor does, with `due` before a due date. When every line of an item is a list item, each becomes a task; otherwise the first line is the task and the rest go beneath it.
- **Due:** weekly on the day at the time, with one rule added: a review done up to three days before the review day counts for it, so a Saturday review is not asked for again on Monday. The notice comes once per due time and only with something waiting; the status item shows nothing when nothing waits.
- **Android:** `CapturePlugin.kt` takes shares (text and one picture, up to 25 MB) and the launcher's Capture and Review shortcuts; the UI asks for them when it starts and when it comes back to the front, and opens the capture box with what came, so words can be added. `ReviewAlarm.kt` sets an alarm (not an exact one, which needs a special permission; on the emulator Android gave an alarm three hours ahead a window of an hour, which a weekly review allows) and shows the notification, set again after a restart or an update; Android asks once for leave to notify. Checked on the Android 16 emulator: text shared from another app, both shortcuts, the alarm set once a review is done and again after a reboot, and the notification, which opens the review; not yet a shared picture, the camera, or the user's phone.

## 8.1 Today

- **In Ox:**
  - Daily notes and templates, tasks with scheduled and due dates (Tasks and Dataview formats), Tasks queries, Kanban boards, and full-text search.
  - Two ways in from outside: the MCP server, whose `write_note` can append to a note, and the Android app.
  - **Missing:**
    - Capturing without opening a note.
    - An inbox, and a way to go through it.
    - Reminders: Ox's notices show only inside its window, while it is open.
- **Without an inbox,** captures land in the daily note or in a few notes kept for ideas, tasks are left behind in daily notes, and nothing says when it is time for a review.

## 8.2 Proposal

**Capture** is quick, from anywhere, into one inbox:

- **The inbox** is a folder, `Inbox/` by default. Each capture is a note of its own, named by when it was taken (`2026-12-06 14.03.md`), with `captured:` and `source:` in its frontmatter. Notes are what Obsidian sees, and one file per capture never clashes when two devices sync.
- **`capture:quick`** opens a small box over whatever is open. Type, press Enter, and it is in the inbox. The tabs are left as they were. A leading `[ ]` makes the capture a task.
- **From outside Ox:**
  - **The command line:** `ox capture "text"`, or `ox capture --file photo.jpg`, or from stdin.
  - **The desktop app:** a small capture window (`ox-desktop --capture`) that a GNOME keyboard shortcut can open. GNOME on Wayland does not let an app take a shortcut for the whole system, so GNOME's own custom shortcuts are the way in.
  - **Agents:** an MCP `capture` tool.
- **On Android:**
  - Ox is a share target: text, links and images from other apps go into the inbox.
  - A launcher shortcut opens the capture box.
  - A photo of a paper note is captured as an image, with room for words.

**The review** goes through the inbox one item at a time, from the keyboard (`review:inbox`, a view of its own). Each item takes one key:

| Key | What happens to the item |
| --- | --- |
| `t` | **Task**: asks for a scheduled or due date and the note it belongs in (a project in `Projects/Tasks`, say), and writes `- [ ] … ⏳ 2026-12-08` there, as the Tasks plugin writes it. |
| `x` | **Done already**: written as `- [x] … ✅ date` under **Work Log** in the daily note of the day it was captured, so the log and the Tasks queries see it. |
| `m` | **Move into a note**: under a heading of an existing note. Suggested: notes found by searching the item's words, and the last places used. |
| `n` | **New note** from the item, in a chosen folder, with a template. |
| `s` | **Skip**: leave it for the next review. |
| `d` | **Delete**: to the trash. |
| `u` | **Undo** the last item. |

- An item can be split first: one paper page often holds a task, a done task and an idea.
- **What the review covers:**
  - the inbox;
  - folders added in the settings (a web clipper's folder, say);
  - open tasks left in daily notes older than a week. Each goes where a task should go, or is marked done or dropped.
- **Every move goes through the save path:**
  - each item is two edits, taken out of the inbox and written where it goes;
  - only those lines change;
  - an item whose source changed since the review began is skipped, with a notice.

**The reminder** makes it a cycle:

- **A setting** says how often: weekly on a chosen day by default.
- **A status bar item** shows how many items are waiting, and that a review is due. Click it to start the review.
- **The last review's date** is kept in the vault (`.ox/review.toml`), so every device knows it.
- **When a review is due:**
  - on the desktop, a notification while Ox is open;
  - on Android, a notification from the system, whether Ox is open or not.

## 8.3 Steps

1. The inbox, `capture:quick`, `ox capture` and the MCP tool. 1.5 days.
2. The review view: the keys above, splitting, undo, search suggestions. 2.5 days.
3. More sources: folders, and tasks left in daily notes. 1 day.
4. The reminder: the setting, the status item, the last review's date, notifications (and Android's scheduled one). 1.5 days.
5. Android: the share target and the launcher shortcut. The desktop app's capture window. 1.5 days.
6. A guide page and the parity table. 0.5 day.

About 8 days in all.

## 8.4 Decisions

Taken on 2026-12-06:

| Question | Answer |
| --- | --- |
| The inbox | A folder, `Inbox/`, with a note per capture, not one `Inbox.md` or a heading in the daily note. On some platforms, sharing into Ox as a note of its own is much easier than appending to the daily note. |
| Tasks left in daily notes | In the review: the open tasks in daily notes older than a week. |
| Done tasks | Under **Work Log** in the daily note of the day they were captured. |

Taken as recommended on 2026-12-07 (the user may overrule them):

| Question | Answer |
| --- | --- |
| How often | Weekly, on a chosen day (a setting; "never" turns the reminder off). |
| A record of each review | None in the weekly note; only the last review's date, in `.ox/review.toml`. |
| Suggestions for where an item goes | Full-text search on the item's words, and the last places used; an agent may come later. |
| Paper notes | Photos captured as they are, typed up in the review; a vision model may come later. |

## 8.5 Risks

- **A tool that nags is ignored.** One reminder when a review is due, and the count in the status bar, not a notice on every start.
- **A review that takes too long is put off.** Every action has to be one key and quick. Skipping must cost nothing.
- **Notifications on Android** have to survive restarts and the battery saver. Check this on the phone, not only on the emulator.
- **Two ways in, one inbox.** The share target and the capture window are new code on each platform (Kotlin on Android, a second window in Tauri), and each has to reach the same core call.
- **It must stay a review, not a task manager.** Tasks go where tasks already live, in the Tasks format, and the queries the user already has find them.
