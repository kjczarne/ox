---
aliases:
  - Comments
tags:
  - ox
  - proposals
  - comments
created: 2026-12-06
updated: 2026-12-22
status: implemented
---

# P10. Comments

Proposed on 2026-12-06, from the user's note: "We would need a way to include comments in the notes. A smart way of doing that would be to simply rely on footnotes and an aggregate sidebar viewer for comments so you can easily respond. Highlights are already supported with custom colors in Obsidian Markdown, so this would be simply leveraging the same language. A similar system must be used for HTML notes and for Notebooks." It builds on P9 for who wrote each comment.

**Status: implemented** (2026-12-07), as OX-104–108 in the [design document](../DESIGN_DOC.md), and step 7's comments on code on 2026-12-17, as OX-173–174; the guide page is `docs/src/comments.md`. Its main decisions were taken on 2026-12-06 (10.4). The five left open were taken as recommended on 2026-12-07, when the user asked for P11, P9, P8 and P10 to be built in that order; the user may overrule them.

**Built**, with what turned out differently from the plan:

- **The core** (`comments.rs`) works on the text it is given, the editor's with its unsaved edits, and returns changes in editor offsets; the editor applies them as one transaction, so undo takes a comment back. A highlight that was there before gets the reference inside it (`==words[^c1]==`), which is how resolving knows to leave it: the risk in 10.5, settled without recording anything in the comment. A selection over several lines, or one holding `==`, gets the reference alone. Refused: frontmatter, code blocks, inline code, a comment's own definition, inside an HTML tag, and a note whose code fence is never closed (where Obsidian and Ox would disagree on what is code). Checked byte for byte on scratch copies of a real vault's notes: adding and then resolving a comment at thousands of places gave each note back unchanged.
- **The editor and the panel:** as planned, plus `comment:edit` (the panel's `e` as a command), Resolve on `x` in the panel, a click on a marker opening the panel at its thread (a phone has no hover), and *as written* on the folded definitions. The definitions fold only while the plugin is on. No default hotkey: Ctrl+Alt+M, the comment key in Google Docs and Word, is the vault's Obsidian hotkey for workspaces.
- **The vault's list** reads the notes on disk (newest remark first), not the index, so it needs no new index table; it follows saves and changes on disk.
- **Notebooks:** a Markdown cell's comments go at the end of that cell.
- **Code** (step 7, built 2026-12-17): a code cell's threads are kept in `metadata.ox.comments`, as planned, each with its id, the line within the cell's code (from 0), the words it is on, and its remarks. Settled while building:
  - **Labels are shared** with the note's footnotes (`c1`, `c2`…), so one label names one thread whether it is on text or code, and a new footnote skips the labels code holds.
  - **A paired note's code blocks** keep theirs in the outputs notebook's matching cell (the note's blocks matched to the cells as outputs are). The first comment on a block makes the outputs notebook, or brings it up to date with the note, and the notebook is sealed again after each change.
  - **Lines follow the code:** when a cell's source changes, each thread moves with its line (`line_map`, the one that keeps outputs), and stays where a deleted line was.
  - **Not undoable with `u`:** a comment on code is written by the core to the notebook (the note saved first), not as a change in the editor; resolving says that Git keeps the history.
  - **Strict when writing:** a cell whose `metadata.ox.comments` Ox cannot read is refused rather than overwritten.
  - **Drawn** as marks in the author's colour with initials, like footnote comments, with the hover card and the panel; the panel and `comment:next` take them in the note's order with the footnote threads.
- **Agents:** `comments`, `add_comment` (the passage quoted exactly, `nth` for which occurrence), `reply_comment` and `resolve_comment`, the last refused unless `[plugins.comments] agents_resolve` is on.
- **Exports:** comments left out by default, with an option in the export box and the plugin's settings, and `ox export --comments`.

## 10.1 Today

- **In Ox:**
  - **Highlights:** `==highlights==` are drawn in live preview.
  - **Hidden comments:** `%%comments%%` are hidden there.
  - **Footnotes:**
    - are read only by exports (the core's Markdown renderer);
    - in the editor, `[^1]` and its definition are plain text;
    - there is no footnote panel.
  - **Agents:** they can read and write notes, but cannot leave a remark beside the text.
- **In Obsidian:**
  - footnotes are numbered (`[^1]`) or inline (`^[…]`);
  - `==highlights==` have one colour, unless a plugin such as Highlightr writes `<mark style=…>`;
  - `%%` hides Kanban settings and remarks to self;
  - the Linter plugin can renumber footnotes, when its re-indexing is on.
- **Jupyter** has no comment format of its own. Cell metadata is the place it leaves for tools, and Ox already keeps its own keys there (`metadata.ox`).

## 10.2 Proposal

**A comment is a footnote**, so it reads in Obsidian and in any Markdown tool:

```markdown
Periods ranged from ==1.0–5.7 d==[^c1], with false-alarm probabilities below 0.005.

[^c1]: **Chris Czarnecki**, 2026-12-06 14:03: The table says 5.4 d at most.
    - **Ana Nowak**, 2026-12-07 09:12: Fixed in the table; 5.7 is right.
```

- **Telling comments from footnotes:**
  - comment footnotes are labelled `c1`, `c2`, and so on;
  - ordinary footnotes keep their numbers;
  - Obsidian numbers footnotes, so a `c` label does not clash with them.
- **The anchor** is the highlighted text before the reference: `==…==`, the highlight Obsidian already has. A comment with no selection is a reference alone. A comment's highlight is coloured by its author (P9) when Ox draws it; nothing about colour is written into the file.
- **Replies** are indented list items in the footnote, each with its author and time.
- **In live preview:**
  - **References:** a comment reference is a small marker; hovering shows the thread.
  - **Definitions:** comment definitions at the foot of the note are folded away and shown in the panel instead.
  - **Ordinary footnotes** are drawn too, as superscripts with their text on hover, which Ox lacks today.
- **The Comments panel** (a sidebar panel; a drawer on a phone):
  - the active note's threads, in the order they come in the note, each with its anchor;
  - click one to go to it, `r` to reply, `e` to edit your own, and `Enter` in a reply box to send;
  - **Resolve** removes the thread: the reference, the definition and the highlight around the anchor (Git keeps the history);
  - a filter for **all comments in the vault**, open threads newest first, from the index.
- **Commands:**
  - `comment:add`, on the selection or the cursor;
  - `comment:reply` and `comment:resolve`;
  - `comment:next` and `comment:prev`;
  - `comment:panel` and `comment:all`.
- **Agents:**
  - MCP tools list a note's comments, add one on a quoted passage, and reply;
  - an agent can review a note and leave its remarks as comments, under its own name;
  - resolving is left to people by default; a setting lets agents resolve too.
- **Exports** leave comments out by default: the references, the definitions, and the highlights they added. An option keeps them, as footnotes.
- **HTML notes** follow Pandoc's footnote markup, with a class that says they are comments:
  - **The markup:** `<mark>…</mark><a class="comment-ref" href="#c1">`, and the threads in a `<section class="comments">` at the end.
  - **Adding:** in source view, the way HTML notes are edited.
  - **Showing:** the panel lists the threads, and the rendered note shows the marks.
- **Notebooks:**
  - **Markdown cells** take comments as Markdown notes do.
  - **Code cells** keep theirs in the cell's metadata (`metadata.ox.comments`: the thread, its author, time and the line it is on), as code has no room for footnotes.
  - **Paired notes:** the same goes for code blocks in a paired note, whose comments go in the sidecar's cells.

## 10.3 Steps

1. The core: comment threads read from and written to footnotes (add, reply, edit, resolve), with round-trip tests on copies of real notes. 2 days.
2. The editor: comment markers, folded definitions, coloured anchors, and ordinary footnotes drawn. 1.5 days.
3. The Comments panel and the commands, and the vault-wide list from the index. 2 days.
4. Exports without comments, and the option. 0.5 day.
5. MCP tools for agents. 1 day.
6. HTML notes. 1.5 days.
7. Notebooks: code cells' comments in metadata, Markdown cells as notes, paired notes. 2 days.
8. A guide page and the parity table. 0.5 day.

About 11 days in all; steps 1 to 5 make it useful for Markdown notes, in about 7.

## 10.4 Decisions

Taken on 2026-12-06:

| Question | Answer |
| --- | --- |
| Resolving | Removes the thread: the reference, the definition and the highlight around the anchor. Git keeps the history. |
| Agents | May add comments and reply, but not resolve, by default; a setting lets them resolve. |
| Order | After P9: who wrote what has to be settled before comments can be built. |

Taken as recommended on 2026-12-07 (the user may overrule them):

| Question | Answer |
| --- | --- |
| How comments are told apart | A `c` label (`[^c1]`), not a mark in the definition. |
| Author and time | Written in the comment as `**Name**, date time:`, readable in Obsidian. |
| Colour | By author when Ox draws the note; nothing about colour in the file. |
| Code cells | Comments in the cell's metadata, not a comment line in the code (built 2026-12-17). |
| Exports | Without comments by default; an option keeps them, as footnotes. |

## 10.5 Risks

- **Removing a highlight on resolving.** If the commented text was highlighted before the comment, resolving would take the user's own highlight with it. Ox can leave an existing highlight alone when the comment is added (adding only the reference), but it cannot tell later which highlight it made, unless it records that in the comment.
- **Edits in other apps.**
  - **Highlights:** Obsidian keeps the `==` and the reference as text, but someone editing there can break a highlight pair or move a reference away from its text. Comments must still be listed, with the anchor shown as missing.
  - **Replies:** Obsidian's reading view must show the indented replies under the footnote. Check this before settling the format.
- **Long threads** make long footnotes at the foot of the note; they are folded in Ox, but not in Obsidian.
- **Jupyter and metadata.** Tools that strip metadata (nbstripout, some exports) drop code cells' comments, and JupyterLab does not show them.
- **Comments wait for P9**, and for its answer on who signs a comment where the vault is not in Git (9.4).
