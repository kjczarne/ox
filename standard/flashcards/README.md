# Flashcards in Markdown, version 1

A way to write flashcards in Markdown notes, made only of Pandoc's and Quarto's syntax: fenced divs, attributes, spans and definition lists. Ox reviews such cards, and [Refinery](https://github.com/kjczarne/refinery-api) converts them to and from Anki packages. This page and the files in `tests/` are under the [MIT licence](LICENSE), so that any program can read the format.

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

The words *must* and *may* say what a reader and a writer of the format have to do and are free to do.

## Cards

**Divs.** A card is a fenced div with the class `flashcard`; a div with the class `flashcards` holds many short ones. A fence has three or more colons, and up to three spaces before it. Divs may be nested: `:::` closes the one opened last. A fence inside a code block is code. A card's div may be inside other divs, but not inside another card's.

**Question and answer.** In a `.flashcard`, the first line that is `. . .` (spaces around it aside), outside code blocks and inner divs, ends the question. The rest is the answer. Later ones are part of the answer. Both sides hold any Markdown. Blank lines at the ends of a side are not part of it.

**Fields.** Without a `. . .`, a card may hold inner divs with the class `field` (`::: {.field name="Example"}`), as cards converted from another program do. The first field is the question and the others, joined by blank lines, the answer; empty ones are left out. On a card with clozes, the first field that has one is the text, and the others the extra.

**Clozes.** A span with the class `cloze`, `[text]{.cloze}`, in a `.flashcard`'s question makes it a cloze card. Its attributes:

- `n`, a whole number from 1: clozes with the same number are hidden together, and each number is a question of its own.
- `hint`, shown in place of the hidden text.

Clozes without `n` are given the numbers after the highest one used in the card, in order, a number each. Clozes may be nested. What follows `. . .` is an extra, shown with the answer. In code and in maths (`$…$`), `[text]{.cloze}` is code and maths. `[[…]]` with no bracket inside is a wikilink.

**Lists.** A `.flashcards` div holds a definition list: a term on a line of its own, then, on the next line or after one blank line, its definition, which starts with `:` or `~` and at least one space. A term comes first in the div, or after a blank line. A definition's further lines are indented by two spaces or more, or follow it without a blank line; a term may have several definitions, which together are the answer, joined by blank lines. The term is the question. Anything else in the div is not a card.

**Both directions.** With the class `both`, a question and answer (or each term) are asked in both directions. On a cloze card it has no effect.

## Attributes

- **`deck`**: the deck, on the div, else in the note's frontmatter, else the note's name without its extension. `/` separates levels.
- **`tags`**: tags on the div, separated by spaces or commas, without `#`.
- A value in quotes may hold the quote and a backslash with a backslash before them: `hint="a \"b\""`.
- Others are kept, and ignored by a reader that does not know them. `anki-guid` is a card's ID in Anki.

## IDs

A card's ID ties it to its progress: a card may be edited, moved to another note or put in another deck, and keeps its progress as long as it keeps its ID.

- It is `#id` on a `.flashcard` div. In a list, it is on a span around the whole term, `[perro]{#q8d1ve}`, as Pandoc has no attributes on a term.
- A new ID should be six characters of `a`–`z` and `2`–`9`, the first a letter, chosen at random. A reader must take any ID Pandoc takes.
- A card without an ID is a card. A program that keeps progress must write an ID before it keeps any, and give every cloze of the card its `n` at the same time.
- An ID used twice belongs to the first card with it: by the notes' paths, then by line.

What is asked, and has progress of its own, is named by the ID and a suffix:

| Card | Asked as |
| --- | --- |
| A question and answer, or a term | `k7m2xa` |
| The same with `.both` | `k7m2xa` and, from the answer to the question, `k7m2xa/r` |
| A cloze card | `p3x9rd/1`, `p3x9rd/2`: one for each number, in order |

## Problems

A reader that reports problems uses these codes:

| Code | Problem | Read as |
| --- | --- | --- |
| `no-answer` | No `. . .`, no fields and no cloze, or nothing after the `. . .` | Not a card |
| `no-question` | Nothing before the `. . .` | Not a card |
| `not-closed` | The div has no closing fence | Not a card |
| `empty-list` | A `.flashcards` div with no terms | No cards |
| `bad-cloze-number` | `n` is not a whole number from 1 | As if it had no `n` |

## Tests

Each `tests/<name>.md` is a note, and `tests/<name>.json` what a reader must find in it. The note's path is `tests/<name>.md`, so `<name>` is the deck of a card that names none.

- `cards`, in order: `kind` (`basic`, `cloze` or `term`), `line` and `end` (the first and last line, from 0; a term's last line is its last definition's last that is not blank), `id` (or null), `deck`, `tags` (the div's own), `front` and `back` (for a cloze card the text, with its spans, and the extra), `asks` (the suffixes), and for a cloze card `clozes`: `n`, `text` and `hint` of each, outer ones first.
- `problems`, by line: `line` and `code`.
