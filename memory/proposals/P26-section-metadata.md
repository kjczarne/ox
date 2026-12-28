---
aliases:
  - Ox section metadata
  - Metadata on headings
tags:
  - ox
  - proposals
  - metadata
created: 2026-12-27
updated: 2026-12-27
status: implemented
---

# P26. Metadata on Sections

[P26](P26-section-metadata.md). Proposed on 2026-12-27, from the user's request: meeting notes are often written in the daily note, under a heading for the meeting, and such a section should be able to say what it is, as a note does in its frontmatter. The first use is the calendar ([P25](P25-calendar.md)), where such a section is an event. Agreed the same day.

Built on 2026-12-27, on the branch `calendar`, as OX-213 to OX-215 in the [design doc](../DESIGN_DOC.md), before P25.

## 1. Today

- **Metadata belongs to a whole note:** YAML frontmatter, checked against schemas, completed, and changed one key at a time (`yamlw.rs`).
- **A heading can have Pandoc attributes** (P13): `## Results {#sec-results .class key=value}`. Ox leaves them out of the heading's name, and uses only the id.
- **Dataview's inline fields** (`key:: value` on a line) count for the whole note, wherever they stand. Two meetings in one daily note would mix their times.
- **Org mode** has what is asked for: a drawer of properties right under a heading, which belongs to that heading alone.
- **Markdown has no convention for it.** The candidates, with what Pandoc made of each when tried:

| Form, under or on the heading | In Pandoc | In Obsidian | |
| --- | --- | --- | --- |
| A second `---` YAML block | **Merged into the document's own metadata**, so a meeting's keys become the note's | Not frontmatter; `---` is a rule, or makes the line above a heading | No |
| A code block, `` ```yaml meta `` | Not read as a code block: its text runs into the page | A YAML code block | No |
| A code block, `` ```meta `` | A code block | A code block | **Recommended** |
| Attributes on the heading, `{.event startTime="14:00"}` | Kept, as attributes | Part of the heading's text, so also of links to it | A short form |
| `key:: value` lines | Text | Text; Dataview gives them to the whole note | No |

## 2. Proposal

A `meta` code block right under a heading is that section's frontmatter:

````markdown
## Project meeting

```meta
startTime: "14:00"
endTime: "15:00"
attendees: ["[[Jane Doe]]", "[[Sam Lee]]"]
```

- Agreed to move the launch
- [ ] Send the new dates to Sam 📅 2027-01-14
````

### 2.1 The rules

- **Its place** is directly after the heading, with only blank lines between. A `meta` block anywhere else is an ordinary code block, with a warning in the editor. A section has at most one.
- **Its content** is YAML, the same as frontmatter: text, numbers, dates, lists, links.
- **It covers the section:** down to the next heading of the same level or higher.
- **Nothing is inherited or mixed.** A subsection does not take its parent's keys, and a section's keys never count as the note's. The one thing a section takes from its note is the day, where a feature asks for one and the block has no `date`.
- **The heading is the title.** Its text is not touched, so links to it (`[[2027-01-12#Project meeting]]`) keep working when a time changes. This is why the time does not go in the heading.
- **The short form:** `key=value` attributes on the heading are read as well, as Ox already parses them. They hold plain text only. Where both have a key, the block wins. Ox changes a key where it is, and writes new ones in a block.

### 2.2 What Ox does with it

- **In the editor,** live preview shows the block as one quiet line under the heading (`14:00 – 15:00 · Jane Doe, Sam Lee`), and as YAML when the cursor is in it, like other blocks.
- **Help while writing,** as in frontmatter: keys and values completed, errors underlined, and schemas by `kind:` (`kind: meeting`).
- **Links and tags** in it count, as in frontmatter. Backlinks name the section.
- **Changing a key** from elsewhere, such as the calendar, rewrites that key only, through the usual save path, with Undo.
- **Commands:** `section:edit-metadata` goes to the block of the section the cursor is in, and makes one if there is none.
- **Exports** by Ox leave the block out, as they do frontmatter. Pandoc and Quarto run on the file itself, so they print it as code; the guide gives a short filter that drops it.
- **Plugins and agents** get each section's metadata with the note's (`note.meta`, MCP).

### 2.3 Later

- Sections as rows in databases and Dataview queries: every meeting with a person, whether a note or a section.
- Links by ID to a section.

## 3. Steps

The effort is an agent's time, test runs included; a rough guess.

| # | Step | Effort |
| --- | --- | --- |
| 1 | The core: blocks and attributes read into the index with the section's extent, links and tags, one key changed at a time | 10 minutes |
| 2 | The editor: the quiet line, completion, checks and schemas, the command | 10 minutes |
| 3 | Exports, `note.meta` and MCP; guide, help, parity table, design doc; every suite | 15 minutes |

About 35 minutes. P25 needs step 1; the rest can come before or after it.

## 4. Decisions

Taken by the user on 2026-12-27: the recommendations. Building waits for the user's word.

| # | Question | Decision |
| --- | --- | --- |
| 1 | How is a section's metadata written? | The `meta` block. It is safe in Obsidian, Pandoc and Quarto, and holds everything frontmatter can |
| 2 | Are heading attributes read too? | Yes, as the short form. They are Pandoc's own convention, and Ox parses them already |
| 3 | The word: `meta`, `section`, `properties`? | `meta`: short, and no renderer in Ox uses it |
| 4 | Do a section's tags count for the note? | Yes, as a `#tag` in its text would |
| 5 | Sections in databases and queries now? | Later. The index will hold what they need |

## 5. Risks

- **A form of Ox's own.** No other tool reads it as metadata. In Obsidian it shows as a small code block, and Obsidian's properties and Bases do not see it.
- **Sections move.** Cut and pasted with its heading, a section keeps its block. If only the text under the heading is moved, the block may stay behind.
- **Two places for metadata** can confuse: the same key in the frontmatter and in a section means two things. Nothing being mixed keeps that simple to explain.

