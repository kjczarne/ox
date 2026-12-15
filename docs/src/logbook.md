# Logbooks

A logbook is a folder of the vault whose notes are records, kept under rules so that what was recorded does not change afterwards. A lab notebook is the usual example: the things worked on (clones, lots, datasets) and the entries about them (an assay, a training run, an observation), each linked to what it is about.

- An **entity** is a thing: a VHH clone, a lot of protein, a model. Its **identity** (the keys that make it what it is, such as a sequence or a batch number) is set when it is made and never changes. A changed thing is a new entity **derived** from the old one.
- An **entry** is a record of something done, about one or more entities (its **subjects**), with its **results**. It starts as a draft. When it is **sealed** it never changes again; a correction is a new entry that **supersedes** it.
- A record's **kind** (`vhh@1`, `binding_bli@1`) says what it holds. Kinds are YAML files in the logbook's `.logbook/schemas/`; a logbook starts with a starter pack's (`biologics`, `ml`), or none.

Each record is a Markdown note named by its ID (`VHH-01J…`, `EXP-01J…`), with its fields in the frontmatter. Link to one by its ID (`[[VHH-01J…]]`), from any note: such a link never breaks, whatever the record's file is called, and shows the record's label. The keys by which records refer to each other (`subjects`, `derived_from` and the rest) are links too, so an entity's backlinks list its entries by key. Neither needs any setting (see [Links by ID](links.md#links-by-id)). Ox checks records as you type and as they are saved, and refuses what would break the rules: an edit to a sealed entry or to an entity's identity, a rename that would change a link in a sealed entry, a sealed entry moved to the trash. These rules are the logbook's own: they hold with the plugin off, and `ox-gate` holds them in Git. The command line has every operation too: see [`ox logbook`](cli.md#logbooks).

## In the editor

The Logbook plugin (on by default) makes Ox the editor of logbooks.

**The record bar.** Above a record: its kind, its name and ID (click the ID to copy it), its status (Draft, Sealed, or Superseded by the entry that corrects it, a click away), how many errors and warnings it has, and its files. A sealed entry also has the banner that says it is read-only.

**The Log panel** (`logbook:log`), in the right sidebar:

- For an entity: its entries, newest first, each with its kind, its results and who recorded it. Choose how deep it goes: the entity alone, the entries about what was derived from it (its lots, its mutants), or all of them. Filter by kinds of entry, and show or hide drafts.
- For an entry: nothing of its own; open one of its subjects.
- For any other note, in a logbook or not: the notes that link to it from their properties, newest first. A project note's log is then its meetings and reports, if they say `project: "[[Alpha]]"`.

**The matrix** (`logbook:matrix`): entities by measures, each cell the latest value from a sealed entry, with its entry a click away. Choose the kinds of entity and entry, the measures and a tag; **Copy CSV** copies the table. A large matrix shows its first 500 rows and says how many it has; Copy CSV copies them all.

**Blocks** show a log or a matrix in any note, kept up to date:

````markdown
```logbook
id: VHH-01JDA9R2K7M4Q8V1T5N3W6X0PC
depth: all
kinds: binding_bli, stability_dsf
drafts: yes
limit: 10
```

```logbook
id: [[Alpha]]
```

```logbook-matrix
kinds: vhh, lot
entries: binding_bli
measures: KD, kon
tag: campaign-a
```
````

`id` names a record by its ID, or any note by its name (the log of a note, as in the panel). Every key but `id` is optional.

**Files.** A file attached to an entry is kept in the logbook's blob store and named by its contents' SHA-256, so a sealed entry's files cannot change either. The record bar lists them; a link to one in any note, `[the plate](sha256:…)`, opens it too. A CSV file, or an entry's result table, shows as a table. A clone without the blob store has the records but not their files, and says so.

## Commands

| Command | What it does |
| --- | --- |
| `logbook:init` | Make a folder a logbook, with a starter pack's kinds or none |
| `logbook:new-entity` | A new entity: its kind, then its identity as one line of YAML (`{batch: B12}`), then a name |
| `logbook:new-entry` | A new draft entry; with an entity open, about it. If the logbook has an entry of the kind, it offers to start from the newest: its parameters and protocol |
| `logbook:derive` | A new entity derived from the open one: the relation, then its identity, starting from the parent's |
| `logbook:seal` | Seal the open draft entry, after asking |
| `logbook:supersede` | Correct the open sealed entry: a new draft that starts as a copy of it, with the reason |
| `logbook:attach` | Attach a file to the open draft entry (a CSV file can be its result table) |
| `logbook:copy-id` | Copy the open record's ID |
| `logbook:log` | Show the Log panel |
| `logbook:lineage` | The local graph with only `derived_from` and `produced_by` links |
| `logbook:matrix` | Open the matrix |

A new entity whose identity is another's is refused, naming the other; so is one whose identity is not what its kind asks for, since it could never be put right.

## Settings

| Setting | Default | Meaning |
| --- | --- | --- |
| Your name in records (`user`) | `""` | Kept on this device only: who records what you make in Ox or with `ox logbook` (`""`: your name in Git) |

Switching the plugin off removes the bar, the panel, the matrix, the blocks (they show as code) and the commands, and the tools it offers agents. The logbook's rules stay in force.
