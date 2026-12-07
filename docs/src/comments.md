# Comments

A comment is a remark on a passage of a note: a question for whoever wrote it, a correction, a note to self. Ox keeps it in the note, as a footnote, so Obsidian and any Markdown tool show it too. The Comments plugin (*Comments*, on by default) lists them in a panel, where you reply, edit and resolve them; agents comment the same way.

## How a comment is written

```markdown
Periods ranged from ==1.0–5.7 d==[^c1], with false-alarm probabilities below 0.005.

[^c1]: **Chris Czarnecki**, 2026-12-06 14:03: The table says 5.4 d at most.
    - **Ana Nowak**, 2026-12-07 09:12: Fixed in the table; 5.7 is right.
```

- **Labels.** Comments are footnotes labelled `c1`, `c2`…, so they are never mistaken for your own footnotes, which keep their numbers (`[^1]`). A new comment takes the next free label.
- **The words it is on** are highlighted, `==…==`, the highlight Obsidian already has. With nothing selected, a comment is the reference alone, where the cursor is. A selection over several lines gets the reference alone too, at its end, as a highlight cannot span lines.
- **A highlight that was there before** stays yours: the reference goes inside it (`==already highlighted[^c2]==`), and resolving the comment leaves it.
- **Who and when.** Each remark starts with its author in bold and the time, in your time zone. Your name is the one Git commits under (see [Who wrote what](authorship.md)); with no name, Ox refuses to sign a comment and says where to set one.
- **Replies** are indented list items under the comment. A remark can run over several lines: the lines after the first are indented as the footnote's are.
- **Where the footnotes go:** at the end of the note, after any there already.

Ox writes only the lines a comment changes; the rest of the note stays byte for byte as it was.

## Adding, replying and resolving

Select some words (or put the cursor where the comment belongs) and run `comment:add`. A box asks for your words: Enter adds the comment, Shift+Enter starts a new line, Esc gives up.

| Command | Does |
| --- | --- |
| `comment:add` | Comments on the selection, or at the cursor |
| `comment:reply` | Replies to the comment at the cursor |
| `comment:edit` | Changes your words in the comment at the cursor: your last reply, or the comment if it is yours |
| `comment:resolve` | Resolves the comment at the cursor |
| `comment:next`, `comment:prev` | Go to the next or previous comment, round the note |
| `comment:panel` | The Comments panel, with the note's threads |
| `comment:all` | The Comments panel, with every thread in the vault |

"At the cursor" means on the comment's highlight, its marker or its footnote, or, failing those, the comment nearest the cursor on its line. None of the commands has a default key; give them one in `.ox/keymap.toml` (see [Hotkeys and vimrc](keys.md)).

**Resolving** takes the thread out of the note: its reference, its footnote and the highlight Ox added. Git keeps the history, and undo (`u`) brings it back. Every change goes through the editor as typing does, so undo works for adding, replying and editing too.

## In live preview

- A comment's highlight takes its author's colour (one of eight, picked from their name, or their own as set in `[people."Name"]`; see [Who wrote what](authorship.md#colours)), and its reference is a small marker with their initials.
- Hovering the marker or the highlight shows the thread, with buttons to reply and resolve.
- The comments' footnotes at the end of the note fold into one line, *💬 2 comments*: click it for the panel, or *as written* to see the footnotes as text (moving the cursor into them does the same).
- Ordinary footnotes are drawn as superscripts, their text on hover; inline footnotes (`^[text]`) as an asterisk.

With the plugin off, comment footnotes stay as text and the marker's tooltip gives the thread in a line.

## The Comments panel

The panel (on the right; in the *Panels* drawer on a phone) has two lists:

- **This note:** the open note's threads, in the order they come in it, each with the words it is on. The thread under the cursor is marked. A thread whose reference is gone (deleted, or moved in another app) is still listed, as one whose reference is missing.
- **All notes:** every thread in the vault, the newest first (by its latest remark). Type to find words, authors or notes.

Each thread shows its comment and replies, each with its author's initials and colour and the time. Click a thread to go to it (middle-click or Ctrl+click: its note in a new tab). From the keyboard:

| Key | Does |
| --- | --- |
| `j`, `k` (or the arrows), `g`, `G` | Move between threads |
| `Enter` | Go to the thread (`Ctrl+Enter`: in a new tab) |
| `r` | Reply |
| `e` | Edit your own last remark |
| `x` | Resolve |
| `/` | Find (in *All notes*) |
| `Esc` | Back to the note |

In a reply box, Enter sends, Shift+Enter starts a new line and Esc cancels.

## HTML notes

HTML notes take comments in Pandoc's footnote markup, with classes that say they are comments:

```html
<p>Periods ranged from <mark>1.0–5.7 d</mark><a class="comment-ref" href="#c1" id="c1-ref"><sup>c1</sup></a>.</p>
…
<section class="comments">
<div class="comment" id="c1">
<p><strong>Chris Czarnecki</strong>, 2026-12-06 14:03: The table says 5.4 d at most.</p>
<p class="reply"><strong>Ana Nowak</strong>, 2026-12-07 09:12: Fixed.</p>
</div>
</section>
```

Comment in the note's source (`Ctrl+E`), as HTML notes are edited; the rendered note shows the marks, and the panel lists the threads. The section goes before `</body>`, and resolving the last thread takes it away.

## Notebooks

A notebook's Markdown cells take comments as notes do, with each comment's footnote at the end of its own cell, so a cell keeps its comments when it moves. Code cells take none for now: a comment there is refused, with a message.

## Agents

Through [MCP](mcp.md), an agent can list a note's comments (`comments`), comment on a passage it quotes (`add_comment`) and reply (`reply_comment`), under its own name (`claude-code` for Claude Code). Asked to review a note, it can leave its remarks as comments for you to answer, without changing the note's words.

Resolving is left to people: `resolve_comment` is refused unless the plugin's setting *Agents may resolve comments* is on (`agents_resolve` in `[plugins.comments]`).

## Exports

[Exports](export.md) leave comments out by default: the references, the footnotes and the highlights they added (a highlight that was there before stays). *Keep comments*, in the export box or the plugin's settings, keeps them, as footnotes with who wrote them; from the command line, `ox export --comments`.

## In Obsidian

In Obsidian a comment is an ordinary footnote, with its highlight; reading view shows the footnotes at the end of the note. Editing there keeps them, but a highlight's `==` can be broken or a reference moved away from its words: Ox still lists the thread, as on no words, or as one whose reference is missing.
