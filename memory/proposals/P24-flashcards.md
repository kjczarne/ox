---
aliases:
  - Ox flashcards
  - Flashcards and Anki
tags:
  - ox
  - proposals
  - plugins
  - flashcards
created: 2026-12-27
updated: 2026-12-28
status: implemented
---

# P24. Flashcards, and a Converter for Anki

[P24](P24-flashcards.md). Proposed on 2026-12-27, from the user's request: a flashcards plugin that works fully in the Android app, and a way to convert Anki's cards, as a program outside Ox.

Built on 2026-12-28, on the branch `feature/flashcards`, as OX-228 to OX-237 in the [design doc](../DESIGN_DOC.md); Refinery on the branch `rust` of its repository. Section 8 says what turned out differently.

It has two parts. **Part 1** is a Flashcards plugin in Ox. **Part 2** is [Refinery](https://github.com/kjczarne/refinery-api), the user's older flashcard converter, rewritten in Rust to turn Anki packages into Ox's cards and back. The two share one thing, the written format of a card (section 2).

The user's directions so far are the first rows of [Decisions](#6-decisions); the user then asked for it to be built, and the open ones were taken as recommended.

## 1. Today

### In Ox

- **There are no flashcards.** A note can hold questions and answers, but nothing asks them.
- **What the plugin can build on:**
  - fenced divs, attributes and `registerDivRenderer` (P13), in `.md` and `.qmd` notes;
  - the inbox's review (P8): a tab that goes through items one by one, a status bar item, and a system notification on Android that comes whether Ox is open or not (`app.schedule_review`, `ReviewAlarm.kt`);
  - images, audio, maths and code drawn as in any note.
- **What is missing:** Ox does not draw Pandoc's definition lists, nor give attributes on a span (`[text]{.class}`) a meaning of their own.

### In Obsidian vaults

- Flashcards come from community plugins. The best known, Spaced Repetition (MIT), reads `front::back`, `?` between longer sides and `==highlights==` as clozes, takes decks from tags, and writes each card's schedule into the note as an HTML comment.
- Every review therefore changes a note, and reviewing on two devices before they sync can conflict.

### Is there an open standard for cards?

None was found that is a formal standard. The candidates looked at:

| Format | What it is | Why not as it is |
| --- | --- | --- |
| `.apkg` (Anki) | What cards are exchanged in: a zipped SQLite database of HTML fields, with media | A package, not something to write by hand |
| CrowdAnki's JSON | Anki's own model as JSON, for decks kept in Git | HTML in JSON, tied to Anki's model |
| hashcards | Markdown with `Q:`, `A:` and `C:` lines | A card is known by the hash of its text, so editing it loses its progress |
| Spaced Repetition's Markdown | `::`, `?`, `==cloze==` | Separators of its own, highlights that turn into cards, and no IDs |
| Quarto | No cards of its own. One extension flips slides (`.flashcard-front`, `.flashcard-back`); another makes Anki cards through a separate program | Wordy, or not usable without that program |

So Ox gets a syntax of its own, made only of Pandoc's and Quarto's parts.

### Refinery

- The current code is TypeScript with CouchDB. It writes Markdown and CSV, and never converted Anki decks in earnest.
- Its `doc` folder says nothing about Anki. The Git history does: a deleted `src/anki/` holds an annotated schema of Anki's older database, and an unfinished reader and writer.

## 2. The format

```markdown
---
deck: spanish
---

::: {.flashcard #k7m2xa}
What is the capital of Kenya?

. . .

**Nairobi**
:::

::: {.flashcard #p3x9rd deck="geography/africa"}
[Nairobi]{.cloze n=1 hint="city"} is the capital of [Kenya]{.cloze n=2}.
:::

::: {.flashcards .both deck="spanish/animals"}
[perro]{#q8d1ve}
:   dog

[gato]{#w2f5ht}
:   cat
:::
```

A sample like this was run through Pandoc and Quarto: both read it as divs, spans and a definition list, with every attribute kept.

- **One card** is a `.flashcard` div. The first `. . .` on a line of its own, Quarto's pause in slides, ends the question; the rest is the answer. Both sides hold any Markdown: lists, code, maths, images, audio. The class is not `.card`, because the Bootstrap styles in Quarto's web pages already use that name.
- **A cloze** is a span, `[text]{.cloze}`, in a `.flashcard` div. `n` groups clozes: those with the same number are hidden together, and each number is a card. Without `n`, each cloze is a card of its own. `hint` shows in place of the hidden text. What follows `. . .` is an extra shown with the answer.
- **Many short cards** are a `.flashcards` div with a definition list: a term, then `:   ` and its definition.
- **`.both`**, on either kind of div, asks in both directions: two cards, each with its own progress.
- **The deck** is `deck` on the div, else `deck` in the note's frontmatter, else the note's name. `/` separates levels.
- **Tags** are `tags="verbs irregular"` on the div, beside the note's own.
- **The ID** ties a card to its progress, so a card can be edited, moved to another note or put in another deck without losing it.
  - It is `#id` on a `.flashcard` div, and on a span around the term in a list, as Pandoc has no attributes on a term.
  - Nobody has to type one. Ox adds it when one of its commands makes the card, or at the card's first review, and then numbers any clozes that have no `n`.
  - An ID used twice, as after copying a card, is marked in the editor, with a fix that gives the copy a new one. Until it is fixed, only the first of them is reviewed.
- **Rendered elsewhere:** Pandoc and Quarto show question and answer one after the other. Obsidian shows the source as plain text.

The format is written down as a short specification with test files (cards, and what a reader must find in them), in `standard/flashcards/`, under MIT like the plugin standard. Ox and Refinery each run the same files as tests, and share no code.

## 3. Part 1: the Flashcards plugin

### 3.1 The core (`crates/ox-core/src/flashcards.rs`)

- Finds cards, decks and problems (a card with no answer, a repeated ID) in `.md` and `.qmd` notes, and keeps them in the index as notes change.
- Schedules with FSRS, the algorithm Anki also offers, through the `rs-fsrs` crate (MIT). Its settings are the share of cards to remember (90%), the longest interval, new cards and reviews a day, and the hour a day starts.
- A build without the plugin leaves the crate out (P23).

### 3.2 Progress, in `.ox/flashcards/` only

- **An append-only log for each device,** `.ox/flashcards/<device>.jsonl`: a line for each review (card, time, grade), and for suspending, burying, undoing and resetting.
- **The schedule is worked out from all the logs together,** in order of time. No device writes another's file, so reviewing on a phone and a computer before they sync conflicts nowhere: both reviews count.
- The result is cached in the index, so starting does not read years of reviews.
- **Notes hold no progress.** The only thing a review can write to a note is a missing ID, through the normal save path, once for each card.
- Deleting the folder resets progress and touches no card. A deleted card's lines stay, so restoring the card restores its progress.

### 3.3 In the editor

- Live preview draws a card as a box with its question, its answer below a line, its deck and when it is due. The cursor inside shows the source, as for other divs.
- Definition lists are drawn in every note, and exported.
- Commands: new card, new two-way card, cloze from the selection, and cards from the selected list. Each has help text and a palette entry.

### 3.4 Reviewing

- **A Flashcards tab:** the decks as a tree with new and due counts, and a review of one deck, several or all of them.
- **Keys:** Space shows the answer, `1` to `4` grade it (Again, Hard, Good, Easy, each with its next interval), `u` undoes, `e` opens the card in its note, `b` buries it until tomorrow, `s` suspends it.
- **Siblings,** the other cards of the same div or term, wait until the next day.
- **Cramming** goes through a deck without changing its schedule.
- **Statistics:** reviews a day, what is due in the coming weeks, and the share remembered.
- A due count in the status bar, and a reminder at a time you set.

### 3.5 On Android

Everything above works on the phone, offline:

- the question fills the screen and a tap shows the answer; four large grade buttons sit at the bottom, within reach of a thumb, and swiping can be switched on to grade Again or Good;
- the back gesture leaves the review, and a review goes on where it stopped after the app was closed;
- a daily notification says how many cards are due, whether Ox is open or not; tapping it opens the review. It is an alarm like the inbox review's, with a count worked out when Ox last ran;
- cards can be edited, made and suspended there too.

## 4. Part 2: Refinery, in Rust

The rewrite is in the existing `refinery-api` repository. It is a command-line program that needs neither Ox nor a server.

- **The old version** gets a tag, and the rewrite is made on a branch. CouchDB, the REST server, iBooks and CSV go; they stay in the Git history. The licence stays Apache-2.0.
- **`refinery import deck.apkg ./Cards`** makes a folder of Markdown notes, one for each deck, with the media in a folder beside them.
  - It reads the older packages (`collection.anki2`, `collection.anki21`) and the current ones (`collection.anki21b`, compressed with Zstandard), and `.colpkg` files.
  - HTML becomes Markdown, Anki's maths becomes `$…$`, `[sound:…]` an embed, and `{{c1::text::hint}}` a cloze span.
- **`refinery export ./Cards deck.apkg`** makes a package of basic, two-way and cloze cards, with the media.
- **Only content is converted,** in both directions: no due dates, intervals or review history.
- **Importing or exporting again updates cards.** An imported card keeps Anki's own ID as an attribute (`anki-guid="…"`); a card written in Ox gets one worked out from its ID. Importing over existing notes changes only cards that differ, keeps their Ox IDs, and shows what it will do first (`--dry-run`).
- **Custom note types** keep their fields, each as an inner div (`::: {.field name="Example"}`), and their templates and styles go in a side folder, so that they can go back to Anki. Ox shows the first field as the question and the others as the answer, without running the templates.
- **A report** lists what was not converted, such as image occlusion, templates with scripts and unusual HTML. Nothing is dropped silently.
- **Anki's code is AGPL.** The package format can be learnt from it, but none of it is copied, so that Refinery can stay Apache-2.0.

## 5. Steps

The effort is an agent's time, test runs included; a rough guess.

| # | Step | Effort |
| --- | --- | --- |
| 1 | The specification and its test files | 10 minutes |
| 2 | The core: cards in the index, IDs, logs, FSRS, RPC methods | 20 minutes |
| 3 | The editor: cards, clozes and definition lists drawn; commands | 15 minutes |
| 4 | The Flashcards tab: decks, reviewing, cramming, statistics | 20 minutes |
| 5 | Android: layout, gestures, resuming, the notification; checked on the emulator | 20 minutes |
| 6 | Guide, help, parity table, design doc; every suite; WebKitGTK | 20 minutes |
| 7 | Refinery: the new program, reading and writing the format | 15 minutes |
| 8 | Importing: old and current packages, media, HTML to Markdown | 20 minutes |
| 9 | Exporting, updating, custom note types, the report; round trips on invented decks and through Anki's own importer | 25 minutes |

About an hour and three quarters for Part 1 and an hour for Part 2. The user's reviews and a check on a real phone are extra.

## 6. Decisions

| # | Question | Decision |
| --- | --- | --- |
| 1 | An existing card syntax, or Ox's own? | **Ox's own, from Quarto's parts** (the user, 2026-12-27). The first recommendation was the Spaced Repetition plugin's |
| 2 | Where does progress live? | **In `.ox` only** (the user, 2026-12-27) |
| 3 | What does the converter convert? | **Content in both directions, never progress** (the user, 2026-12-27) |
| 4 | Where does the converter live? | **In `refinery-api`, rewritten in Rust** (the user, 2026-12-27) |
| 5 | Is the syntax in section 2 right? | **As shown** (2026-12-28: as recommended, when the user asked for it to be built) |
| 6 | Ox or Refinery first? | **The specification, then Ox, then Refinery** (2026-12-28: as recommended) |
| 7 | Are the review logs committed to Git with the vault? | **Yes** (2026-12-28: as recommended), so that progress reaches devices that sync through Git |

## 7. Risks

- **Other tools do not know the format.** Obsidian shows the cards as text, and its flashcard plugins do not read them. Exporting to Anki is the way out.
- **Copied cards share an ID** until the copy is given a new one. Ox marks them, but a card copied outside Ox is noticed only when Ox reads the note.
- **A wrong clock** on one device puts its reviews in the wrong order. The schedule is then a little off, and no review is lost.
- **The logs only grow.** At about 100 bytes a review, 100 reviews a day make some 4 MB a year; the cached schedule keeps this from slowing Ox down.
- **HTML to Markdown and back** keeps the meaning of a card, not every colour or font.
- **Anki's package format changes** now and then. Refinery names the versions it knows and refuses others with a clear message.

## 8. What turned out differently

- **Sound was not drawn in notes,** as section 1 said it was. Embedded sound files now have a player, in every note, and exports hold them.
- **Clozes in maths and code do not count,** in the specification too: `[x]{.cloze}` there is maths or code. Anki allows a cloze inside a formula; Refinery leaves the whole formula out, and says so.
- **`.field` divs** are part of the specification, since cards from Anki's own note types need them.
- **The core's part is a folder,** `flashcards/`, with the reader (`format.rs`) always built and the scheduler (`review.rs`) only with the plugin.
- **A card being learnt** comes up to 20 minutes early when nothing else is left, so that a review does not end in waiting.
- **The Android notification** is worked out for two weeks ahead, and stops after two weeks without opening Ox.
- **Random cards** taken through Refinery and into Ox found faults the written tests had not. One was older, in Ox: a backslash before a letter such as `é` stopped the indexing of a vault.
- **Note types** of imported cards are all kept, also Anki's own, since Anki updates a card only if its note type has the same ID.
- **Exporting a card without an ID** works, but Anki takes it for a new one after its ID is added. Refinery names such cards and does not write IDs itself.
- **A notification that starts Ox** opened no review at first: Android gives the request before the plugins are loaded, and Ox then restores its tabs over what a plugin opened. Both are fixed, for the inbox's review and capture as well.
