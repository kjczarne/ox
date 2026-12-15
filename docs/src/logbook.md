# Logbooks

A logbook is a folder of the vault whose notes are records, kept under rules so that what was recorded does not change afterwards. A lab notebook is the usual example: the things worked on (clones, lots, datasets) and the entries about them (an assay, a training run, an observation), each linked to what it is about.

- An **entity** is a thing: a VHH clone, a lot of protein, a model. Its **identity** (the keys that make it what it is, such as a sequence or a batch number) is set when it is made and never changes. A changed thing is a new entity **derived** from the old one.
- An **entry** is a record of something done, about one or more entities (its **subjects**), with its **results**. It starts as a draft. When it is **sealed** it never changes again; a correction is a new entry that **supersedes** it.
- A record's **kind** (`vhh@1`, `binding_bli@1`) says what it holds. Kinds are YAML files in the logbook's `.logbook/schemas/`; a logbook starts with a starter pack's (`biologics`, `ml`), or none.

Each record is a Markdown note named by its ID (`VHH-01J…`, `EXP-01J…`), with its fields in the frontmatter. Link to one by its ID (`[[VHH-01J…]]`), from any note: such a link never breaks, whatever the record's file is called, and shows the record's label. The keys by which records refer to each other (`subjects`, `derived_from` and the rest) are links too, so an entity's backlinks list its entries by key. Neither needs any setting (see [Links by ID](links.md#links-by-id)). Ox checks records as you type and as they are saved, and refuses what would break the rules: an edit to a sealed entry or to an entity's identity, a rename that would change a link in a sealed entry, a sealed entry moved to the trash. These rules are the logbook's own: they hold with the plugin off, and in Git (below). The command line has every operation too: see [`ox logbook`](cli.md#logbooks).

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

## Sharing a logbook through Git

A logbook is shared through any Git remote, and its history is its audit trail. The same rules hold at each step, so a change that would break them is caught before it leaves your computer, and again where it arrives. On every step a problem names its rule by code (`LB402 sealed-changed`) and its file and line.

**In Ox.** The [Git plugin](git.md) checks every commit and push in a repository that holds a logbook, with either of its backends:

- **Before a commit,** it puts changed drafts and entities in canonical form (as `ox logbook fmt` does; a sealed entry never), then checks each changed file against its last commit and the logbook's other records. A commit is refused if it would change or delete a sealed entry, change an entity's identity, change a kind in use or a timestamp token, or leave an error in a record. This catches what another program changed, which the editor never saw. A sealed entry may still be moved or renamed.
- **Before a push,** it checks each commit the remote lacks against its parents, and the tree pushed, as `ox validate --range` does. A commit made outside Ox, even one put right by a later commit, is refused: the remote would keep it in its history.

A refusal says why in a notice, and the Git panel lists every reason under **Refused by the Logbook's gate**; Enter on one (or a click) opens the file at the line. When the remote refuses a push with the gate's reasons, they are listed the same way.

**With `git`.** In each clone, `ox-gate hook install` (or `ox logbook hook install`) puts the same checks in Git's `pre-commit` and `pre-push` hooks, so `git commit` and `git push` refuse what Ox would:

```text
$ git commit -m "Fix a typo"
entries/EXP-01JDA9R2K7M4Q8V1T5N3W6X0PD.md:1: error LB402 sealed-changed: EXP-01JDA9R2K7M4Q8V1T5N3W6X0PD is sealed and never changes: to correct it, supersede it with a new entry
the Logbook's gate: 1 error: the commit is refused
```

A hook already there is kept: add the line the install names to it. `git commit --no-verify` skips the hooks, which is why the remote checks too.

**On the remote.** The remote holds the shared history: protect the branch everyone pushes to, so it never loses a commit, and make the gate a check that must pass before anything is merged into it.

- **The check:** a CI job that runs `ox-gate validate --range "$BASE..$HEAD"` over the commits of each push and pull request. Copy the job for your host from Ox's repository: [`github-actions.yml`](https://github.com/kjczarne/ox/blob/main/crates/ox-logbook/ci/github-actions.yml) into the logbook repository's `.github/workflows/`, or [`forgejo-actions.yml`](https://github.com/kjczarne/ox/blob/main/crates/ox-logbook/ci/forgejo-actions.yml) into `.forgejo/workflows/`. The job is called `logbook-gate`.
- **On GitHub:** in the repository's **Settings**, add a ruleset (or a branch protection rule) for the main branch that restricts deletions, blocks force pushes, requires a pull request before merging, and requires the `logbook-gate` status check to pass.
- **On Forgejo:** in the repository's **Settings → Branches**, add a protection rule for the main branch: leave force pushes off, allow pushes only by merging pull requests (or by the people who may), and enable the status check with `logbook-gate` as its pattern. A protected branch cannot be deleted.
- **A server of your own:** a bare repository over SSH refuses force pushes and deletions with `git config receive.denyNonFastForwards true` and `git config receive.denyDeletes true`, and checks every push as it arrives with a `hooks/pre-receive` that runs `exec ox-gate hook pre-receive`. Ox and `git push` show what it refuses, with the rules' codes.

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
