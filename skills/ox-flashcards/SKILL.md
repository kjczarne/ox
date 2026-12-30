---
name: ox-flashcards
description: Write flashcards in Markdown notes for Ox, which reviews them with spaced repetition. Use when the user wants flashcards, a deck, cloze cards or something to memorise made from their notes, a text or a list, or when a note has .flashcard or .flashcards divs to add to or change.
license: MIT
---

# Writing flashcards for Ox

A flashcard is part of a Markdown note, in Quarto's syntax. Ox finds the cards in every note and asks them when they are due. There is no other place to register them.

## The three kinds

**A question and its answer.** A line with `. . .` (three dots with spaces) alone between them, with blank lines around it. Both sides may hold any Markdown.

```markdown
::: {.flashcard}
What is the capital of Kenya?

. . .

Nairobi
:::
```

`{.flashcard .both}` also asks for the question from the answer. Use it for pairs such as words and translations, not for questions.

**Words left out (cloze).** No `. . .` is needed; what follows one is shown with the answer. Each number is asked on its own, and the same number twice is left out together. `hint` is optional.

```markdown
::: {.flashcard}
[Quito]{.cloze n=1 hint="a city"} is the capital of [Ecuador]{.cloze n=2}.
:::
```

A cloze does not work inside maths (`$…$`) or code: put the whole formula in it, `[$E = mc^2$]{.cloze n=1}`.

**Many short cards.** A definition list: each term is a card, with its definition on the next line after a colon and three spaces, and a blank line between cards. The class is `.flashcards`, with an s.

```markdown
::: {.flashcards .both}
perro
:   dog

gato
:   cat
:::
```

## Decks and tags

A card's deck is the first of these: `deck="spanish/verbs"` on its div, the note's `deck` property in the frontmatter, the note's name. A slash makes a level. For a note of cards on one subject, set `deck:` once in the frontmatter. Use a deck the user has when one fits. Cards have their note's tags; `tags="irregular"` on the div adds more.

## Rules

- **Never write an ID on a new card.** Ox adds one (`#k7m2xa` in the div, `[perro]{#q8d1ve}` on a term) at its first review.
- **Keep the ID of a card you change or move.** The user's progress hangs on it. Never copy an ID to a second card, and keep the `n` of existing clozes.
- **Close every div** with `:::` on a line of its own, and leave a blank line before it opens. A card cannot be inside another card.
- **Never touch `.ox/flashcards/`:** it holds the user's progress.
- Other syntaxes (`Question::Answer`, `==cloze==`, `{{c1::…}}`, `#flashcard`) do nothing in Ox.

## Good cards

- One fact a card. Split a list or a long answer into several cards.
- The question has one right answer, and makes sense without the note around it.
- Keep answers short. Put context after the answer, or after the `. . .` of a cloze card.
- Only what the source says: do not add facts the user did not give without saying so.
- Put cards in the note the subject is in, under the passage or under a heading at the end, unless the user wants them elsewhere. Cards in the templates folder are not reviewed.

## Check

Read the problems Ox reports for the note after writing (`write_note` returns them; `validate` lists them): a card with no answer, a div not closed and an ID used twice are among them. Then tell the user how many cards you made, and in which deck.
