# Flashcards

A flashcard in Ox is part of a note. You write a question and its answer where the subject is, and Ox asks you the question again just before you would forget the answer, on the computer and on the phone.

```markdown
::: {.flashcard}
What is the capital of Kenya?

. . .

Nairobi
:::
```

Live preview draws it as a box, with its deck and when it is due. Put the cursor in it to see and change its text. *New flashcard* (`flashcard:new`) in the command palette writes one under the cursor's line.

## Writing cards

The syntax is Quarto's: a fenced div, with `. . .` (Quarto's pause) between the question and the answer. Both may hold any Markdown: lists, code, maths, images, links and sound. Pandoc and Quarto show the two one after the other. Obsidian shows the text as it is written.

### Asked both ways

`.both` makes a second card, which asks for the question from the answer. Each way has a schedule of its own.

```markdown
::: {.flashcard .both}
perro

. . .

dog
:::
```

### Words left out

A card with a *cloze* is a text with a part left out:

```markdown
::: {.flashcard}
[Quito]{.cloze n=1 hint="a city"} is the capital of [Ecuador]{.cloze n=2}.
:::
```

Each number is asked on its own; two clozes with the same number are left out together. A hint stands where the words were. Whatever comes after a `. . .` is shown with the answer. In maths (`$…$`) and code, a cloze is not one.

To make one, select the words and run *Flashcard: leave the selection out* (`flashcard:cloze`). Outside a card, the paragraph becomes one.

### Lists of terms

Many short cards are quicker as a definition list, a card for each term:

```markdown
::: {.flashcards .both}
perro
:   dog

gato
:   cat
:::
```

A definition starts with a colon and a space, right under its term or after one blank line; its next paragraphs are indented by four spaces. *Flashcards from the selected list* (`flashcard:from-list`) turns a list such as `- perro: dog`, or one with the definitions in items under the terms, into such a block.

### Decks and tags

A card's deck is, in this order:

1. its own: `::: {.flashcard deck="spanish/verbs"}`;
2. the note's `deck` property;
3. the note's name.

A slash makes a level: reviewing `spanish` reviews `spanish/verbs` too. Cards have their note's tags, and more with `tags="irregular"`. Cards in the templates folder are not reviewed.

### IDs

A card's progress is kept under its ID, `#k7m2xa` in `::: {.flashcard #k7m2xa}` or `[perro]{#q8d1ve}` in a list. You need not write one: Ox adds it when a command makes the card, or at the card's first review. That, with the numbers of clozes, is the only thing a review writes to a note. A card can move to another note and be reworded, and keeps its progress as long as it keeps its ID.

A card copied with its ID gets a warning, in the box and in the text. Until it has an ID of its own, only the first of the two is reviewed (the first note by its path). Use *Give it a new ID* in the warning, or `flashcard:new-id`.

### Cards written by an agent

Ask Claude Code or the [agent chat](agent-chat.md) for cards: "make flashcards from this note". The MCP tool `flashcards_guide` tells an agent how Ox's cards are written and which decks you have, and `write_note` reports a card that is not one. In a notes-only conversation it leaves your decks out.

An agent that does not use Ox's [MCP server](mcp.md) can read the same guide as a skill: copy [`skills/ox-flashcards`](https://github.com/kjczarne/ox/tree/main/skills/ox-flashcards) into `~/.claude/skills/`.

## Reviewing

`flashcards:review` (*Review flashcards*), or a click on 🃏 in the status bar, reviews every deck. `flashcards:open` shows the decks in the Flashcards tab: Enter or a click reviews one with the decks under it, and `x` picks several.

| Key | |
| --- | --- |
| Space | Show the answer; after it, the same as `3` |
| `1` `2` `3` `4` | Again, Hard, Good, Easy: each shows how long until the card comes again |
| `u` | Undo |
| `e` | Open the card in its note, beside the review |
| `b` | Bury: not before tomorrow |
| `s` | Suspend: not until you bring it back, under *Set aside* below the decks |
| `p` | Play the card's sound |
| Esc | Back to the decks |

- **What comes first:** cards being learnt whose time has come, then those due, then new ones.
- **New cards** come again within minutes until you know them. The first review of one in a day keeps its siblings (its other way round, its other clozes) for another day.
- **Limits:** 20 new cards and 200 reviews a day, unless you set others. The end of a review says what they held back.
- **The schedule** is worked out with [FSRS](https://github.com/open-spaced-repetition), the algorithm Anki also offers. You choose the share of cards to remember, 90% to begin with: a higher one means more reviews.

**Cramming** (`c`) goes through all of a deck, due or not, without changing its schedule. A card you did not know comes again after a few others.

**Statistics** (`t`, or `flashcards:stats`) show the reviews of the last 30 days, what is due in the next 30, and the share of cards remembered.

**A reminder** says each day, at 18:00 unless you change it, how many cards are left. It comes while Ox is open.

## On the phone

Everything works offline. The question fills the screen, a tap shows the answer, and four large buttons grade it. *Swipe to grade*, in the plugin's settings, adds swiping: right for Good, left for Again. The back gesture goes back to the decks, and a review goes on where it stopped when Android closed Ox meanwhile.

The daily reminder is a notification from the system, whether Ox is open or not, and tapping it starts the review. Its number of cards was worked out when Ox last ran, for two weeks ahead; after two weeks without opening Ox, it stops.

## Where progress is kept

In `.ox/flashcards/`, a log for each device, with a line for each review. Notes hold none of it.

- **Several devices** never write the same file, so a review on the phone and one on the computer do not conflict: once the vault is synced, both count, in the order they were made.
- **In Git** the logs are committed with the vault. Someone you share the repository with sees them.
- **Deleting the folder** resets all progress and touches no card. A deleted card's lines stay, so putting the card back brings its progress back.

## Anki

[Refinery](https://github.com/kjczarne/refinery-api), a separate command-line program, turns Anki's packages (`.apkg`, `.colpkg`) into notes with these cards, and such notes into a package for Anki:

```sh
refinery import deck.apkg ./Cards
refinery export ./Cards deck.apkg
```

Doing either again updates the cards that are there. It converts what is on the cards, not their progress, and reports what it could not convert as it was.

The format is written down, with tests for other programs that read it, in [`standard/flashcards`](https://github.com/kjczarne/ox/tree/main/standard/flashcards), under the MIT licence.

## Commands and settings

| ID | |
| --- | --- |
| `flashcards:review` | Review what is due in every deck |
| `flashcards:open` | The decks |
| `flashcards:stats` | Statistics |
| `flashcard:new`, `flashcard:new-both` | A new card, or one asked both ways |
| `flashcard:cloze` | Leave the selected words out |
| `flashcard:from-list` | Cards from the selected list |
| `flashcard:new-id` | A new ID for the card at the cursor |

The settings are in Settings → Plugins → Flashcards, and in [`.ox/config.toml`](config.md) under `[plugins.flashcards]`.
