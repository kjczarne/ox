---
aliases:
  - Logbook
  - Ox and Hydrox
  - Hydrox
tags:
  - ox
  - proposals
  - logbook
  - hydrox
created: 2026-12-09
updated: 2026-12-17
status: implemented
---

# P15. Logbook: Hydrox's Ledger, Built into Ox

**Status: implemented** on 2026-12-15 (phases A and B), and added to [the design document](../DESIGN_DOC.md) as OX-139–165. Phase C is documented (3.8) for a proposal of its own; Android is left out, as decided. The guide pages are `docs/src/logbook.md` and the `ox logbook` section of `docs/src/cli.md`. Phase C was deferred on 2026-12-17: it stays documented here until the user takes it up.

P15. Proposed on 2026-12-09 as "Ox and Hydrox", from the user's request: "Prepare another proposal on how to build and integrate Hydrox into the tool." Revised on 2026-12-11 and 2026-12-14. On 2026-12-14 the user took all its decisions and dropped the border between the two: Hydrox's ideas are built into Ox as the **Logbook**, with no product of their own. The source is Hydrox's own design document, kept outside this repository and here called *Hydrox's design*. Its requirement IDs (FR, CR, NFR) are quoted where they apply.

A logbook is a folder of auditable records:
- **entities:** things with permanent IDs;
- **entries:** what happened to them, in order: an experiment, a measurement, a repair, a decision. Once sealed, an entry never changes;
- each record is a Markdown note with YAML frontmatter, in a Git repository;
- strict schemas and a gate check every write, and the index can be rebuilt from the files at any time.

Hydrox's design makes this a Python product of its own, with Ox as one client among several (OX-41–46 here). This proposal builds it into Ox:

- **One product, one command line.** The Logbook is part of Ox, and `ox` gains its commands. People who don't want the editor use `ox` alone.
- **The rules are a crate of their own,** `ox-logbook`, in Rust, depending on nothing else in Ox. Ox links it in-process, so the rules that check a push are the ones that check a save. The checks also build alone, as `ox-gate`, a small binary for Git hooks and CI.
- **One index.** Records are notes, and Ox's index holds the Logbook's tables. Ox's links, backlinks, graph, search, schemas, problems and MCP tools serve records as they serve any note.
- **General features first:** what the Logbook needs from an editor is built as features any vault can use: links by ID, links in the frontmatter, checks on save, and sealed notes and locked keys.
- **Strictness comes from the folder.** A folder with `.logbook/config.toml` is a logbook. Its strict schemas, sealed entries and the rules for renames and trashing apply whatever the plugin's switch says.
- **A light plugin,** `logbook`: commands that make entities and entries and seal them, an entity's log in order, and the results matrix. The log works on any note, not only in a logbook.

The work comes in three phases:
- **A, a logbook in a folder:** the format, the gate's rules, the shared index, the commands, Ox's new general features, and the plugin.
- **B, a logbook shared through Git:** the gate before every push and on the remote, an audit trail of signed commits and trusted timestamps with no central service, blobs, and plate import.
- **C, people and signatures:** accounts and access control built on Git alone, with no other authentication layer; e-signatures. It is documented here (3.8), and gets a proposal of its own once B is built.

Every decision is taken (1.1), and the proposal is agreed. The user said to start on 2026-12-14; it is being built on the branch `proposal-15-logbook`, a commit for each step (section 6).

## 1. Decisions

### 1.1 Taken

| Question | Decision | When |
| --- | --- | --- |
| The language of the rules | **Rust,** not the Python of Hydrox's design. One engine in one language means Ox's checks on save never disagree with the gate's. Scientists script against `ox`'s `--json` output; Python bindings (PyO3) can come if they are wanted. | 2026-12-11 |
| The border between Hydrox and Ox | **None: the Logbook is part of Ox.** Ox is its editor and `ox` its command line, and people who don't want the editor use `ox` alone. There is no `hydrox` binary, no Hydrox plugin and no desktop build of its own. Two lines stay inside Ox: the rules' crate, and strictness from the folder. | 2026-12-14 |
| The name | **Logbook,** for the plugin (`logbook`), the folder (`.logbook/`), the commands (`logbook:…`, `ox logbook …`) and the guide. Not *Timeline* (Ox's deadlines plugin), *Registry* (the tag registry), *History* (Git's, which Ox shows) or *Ledger* (plain-text accounting tools). The vocabulary is in the table below. | 2026-12-14 |
| How much of the Logbook is the plugin | **As little as possible.** What an editor needs is built as general Ox features (3.4), each useful without a logbook, and the plugin reuses them and the rest of Ox's logic (3.6). | 2026-12-14 |
| What turns the protection on | **The folder's own `.logbook/config.toml`,** not `[plugins.logbook]` in `.ox/config.toml`. Inside a logbook, strict schemas, sealed entries, locked keys, the checks on save and the rules for renames and trashing apply with the plugin on or off. The plugin's `logbook:init` makes a folder a logbook; after that the folder decides. The plugin's switch adds and removes commands, panels and views only. | 2026-12-14 |
| Renaming a file that a sealed entry links to | **Refused,** with a notice that says the file is linked to in a sealed entry, and suggests adding the other name to its aliases instead (3.5). | 2026-12-14 |
| Whether the rules are a crate of their own | **Yes:** `crates/ox-logbook`, depending on nothing else in Ox; `ox-core` depends on it. `ox` uses it through `ox-core`, and `ox-gate` is built from it alone. The empty `~/repos/hydrox` folder is not used. The reasons are below the table. | 2026-12-14 |
| Hydrox's requirements | **They become OX- requirements** in `memory/DESIGN_DOC.md`, in a section for the Logbook, rewritten for these decisions, with a table from Hydrox's FR, CR and NFR IDs to the new ones. Tests carry the OX- IDs (Hydrox's NFR-8). There is no separate design doc. The original stays the user's. | 2026-12-14 |
| Where a logbook sits in the vault | **As flexible as Git.** By default the whole vault is one (`ox logbook init` at the vault's root). A vault with a more complex set of repositories (P11) can make any folder one instead. A file belongs to the nearest `.logbook/` above it, as a file belongs to the nearest `.git`. IDs resolve across the whole vault, so a daily note outside a logbook can link `[[SMP-01J…]]` and embed an entity's log. | 2026-12-14 |
| Scope of this proposal | **Phases A and B are built.** Phase C is documented here (3.8) for a later proposal. Its accounts and access control are to be built on Git alone, with no other authentication layer. | 2026-12-14 |
| Which refs the index covers (Hydrox's open decision) | **The active branch only,** as in Hydrox's design. | 2026-12-14 |
| The ingest log (Hydrox's open decision) | **Signed commits and trusted timestamps, on Git alone,** with no central service to reach every time. Commits are signed with their authors' SSH keys. Sealing an entry gets a timestamp token over its hash from an RFC 3161 timestamp authority, queued while offline. A protected branch keeps the history append-only, and the gate runs before every push and as a required CI check. The options weighed are in 1.2, and how this meets Hydrox's CR-1 to CR-4 in 3.7. | 2026-12-14 |
| The index | **One index, Ox's.** `.ox/index.sqlite` gains the Logbook's tables (records, references and result values) beside its full text. The editor and `ox` both use it, through `ox-core`. | 2026-12-14 |
| How Ox writes records | **With the Logbook's own canonical writer,** for every frontmatter writer in Ox: Bases' property cells, `note.set_property`, templates and MCP. Text typed in the editor is put in canonical form by the check on save. | 2026-12-14 |
| Trashing a file that a sealed entry links to | **Refused like a rename.** Moving a file within the vault is allowed (3.5). | 2026-12-14 |
| Seal rules for ordinary notes | **Kept apart:** sealed notes are a general mechanism in Ox (3.4), but only logbooks give rules for it. A `[[seal]]` rule in `.ox/config.toml` can come when a vault wants one. | 2026-12-14 |
| Result tables | **CSV to start with,** Parquet later if wanted. | 2026-12-14 |
| Where schemas live (Ox's open decision) | **`.ox/schemas/` stays** for ordinary notes, and a logbook's records use its `.logbook/schemas/`. One schema format, two places, and Ox reads both layouts (3.4). | 2026-12-14 |
| Android | **Left out for now.** The plugin is not offered on the phone, and nothing of the Logbook's is checked on the emulator. The protection is core code, so it goes wherever the core goes, the phone included, but it is not tested there. | 2026-12-14 |
| Starter packs and test data | **As in Hydrox's design:** `biologics` and `ml`, with invented entities only. Tests never use sequences or data from any employer. Entity schemas allow `aliases`, outside `identity`, so an entity can always be given another name (3.5). | 2026-12-14 |

**From Hydrox's design to the Logbook:**

| Hydrox's design | The Logbook |
| --- | --- |
| A Hydrox repository (instance) | A logbook: a folder with `.logbook/` |
| `.hydrox/config.yaml`, `.hydrox/schemas/`, `.hydrox/blobs/` | `.logbook/config.toml` (TOML, as Ox's settings are), `.logbook/schemas/`, `.logbook/blobs/` |
| Entity | Entity |
| Experiment | Entry. An experiment is one kind of entry (`kind: assay@1`), as a repair or a decision can be |
| `status: recorded` | `status: sealed` |
| `performed_at` | `date`, a date and time with its offset, which Ox's calendar and queries already read as a note's date |
| The timeline | An entity's log |
| `hydrox-core` | `crates/ox-logbook` |
| The `hydrox` command line | `ox logbook …`, `ox validate`, and `ox-gate` for hooks and CI |
| FR, CR and NFR IDs | OX- IDs, with a table from the old ones |

Hydrox's other names stay: `id`, `kind`, `identity`, `properties`, `subjects`, `derived_from`, `produces`, `produced_by`, `supersedes`, `recorded_by`, results (subject, measure, value, unit, qualifier), blobs and signatures.

**Why the rules are a crate of their own,** rather than modules of `ox-core`:

- **The gate runs where the editor doesn't:** in a Git hook or a CI job, over a range of commits, with no vault, file watcher or index.
- **Ox is lenient on purpose,** and the gate must not be. Ox accepts `kind: name` without a version, applies schemas by folder and tag, skips `{{` placeholders and resolves YAML anchors. A change Ox makes for Obsidian's sake must not reach the gate, and a crate boundary has the compiler keep the two apart.
- **Validation:** once Part 11 work starts, what is validated is the gate (`ox-gate`) and the process around it, versioned apart from Ox's frequent releases, with about ten dependencies rather than `ox-core`'s 30.
- **Splitting later,** if a product of its own is ever wanted again: a crate moves to a repository of its own with `git mv`. Modules pulled out of `ox-core` would first need every `crate::` import found and cut.

### 1.2 The ingest log: the options weighed

The user would rather not depend on a central service that has to be reached every time. Hydrox's design keeps a hash-chained log on its server, written by the gate at each push (CR-1, CR-4). That gives a time the client cannot set, and a record no one can rewrite, but it needs a server reached on every push. The options:

| Option | Who wrote it | When | Why it can't be rewritten | What must be reached |
| --- | --- | --- | --- | --- |
| A Logbook server (Hydrox's design) | The pusher, as the server's account knows them | The server's clock | The log, outside the refs, appended only by the gate | The server, at every push |
| Git alone | Signed commits | The commit's time, which the client sets | A protected branch on the Git remote: no force pushes, no deletions | The Git remote, when pushing |
| Git with trusted timestamps | Signed commits | A timestamp token from an RFC 3161 timestamp authority, covering the entry's hash | The protected branch, and tokens that no one can backdate | The Git remote when pushing, and the timestamp authority when online |

**Chosen on 2026-12-14: Git with trusted timestamps.**
- **Who:** every commit is signed with its author's SSH key (phase C's keys; until then, Git's own signing).
- **When:** sealing an entry asks a timestamp authority for a token over its hash, and stores the token beside the entry (`EXP-01J….tsr`). Sealed offline, the entry waits for the next connection, and the record bar says "sealed, not yet timestamped".
- **Append-only:** a protected branch, which any Git host offers.
- **Accepted:** the gate runs on save, before a commit and before a push, and, where the Git host runs CI, as a required check before a merge.
- **Checked offline:** `ox logbook verify` checks the signatures, the tokens and the gate's rules over the history, with nothing to connect to.

Nothing needs reaching but the Git remote, on a push, and the timestamp authority now and then. A server stays possible later, for an organisation whose QA wants a server's time on every push. Whether signed commits and timestamp tokens meet an organisation's reading of Part 11 is that organisation's QA's call.

It shapes phase B (3.7): timestamps, a protected branch and a CI check, rather than a server's hooks and log. Blobs go to Git LFS or a synced folder. A REST API (Hydrox's FR-21) waits until a client other than Ox, `ox` and scripts needs one.

## 2. Today

**Hydrox's design:**

- **The design** (`status: draft`, updated 2026-11-26):
  - **Records:** five types, all files: entity, experiment, schema, blob (by SHA-256) and signature.
  - **Entities** split a frozen, hashed `identity` from revisable `properties`.
  - **Experiments** go from `draft` to `recorded` (frozen byte for byte) to optionally signed. A correction is a new report that `supersedes` the old one.
  - **Results** always have one shape: subject, measure, value, unit, qualifier.
  - **The timeline is a query:** never stored, and its depth can be set.
  - **Gate and index:** the gate is one validation library, called by the API and by Git's pre-receive hook. The SQLite index is derived.
  - **Audit:** server time and a hash-chained ingest log, for 21 CFR Part 11.
  - **Requirements:** FR-1 to FR-27, CR-1 to CR-13, NFR-1 to NFR-9, and milestones M0 to M4, "roughly 2–3 focused weeks".
  - **Stack:** Python 3.12, FastAPI with HTMX, and `ruamel.yaml`.
  - **Two open decisions:** where the ingest log lives, and which refs the index covers.
- **No code:** `~/repos/hydrox` is an empty folder, made on 2026-11-24.

**In Ox:**

- **The editor's side is planned and not built:** OX-41–46 ("Hydrox pairing"), milestone M5, "timed to follow Hydrox M1".
  - OX-41: read `.hydrox/` schemas.
  - OX-42: resolve IDs.
  - OX-43: new record.
  - OX-44: recorded records read-only, and supersede.
  - OX-45: run `hydrox fmt` and `hydrox validate` on save.
  - OX-46: the entity timeline.

  The README lists "Hydrox (M5)" under *Not yet*. The design doc says Ox "is a separate project from Hydrox" and that the two "share one thing, the schema format".
- **What Ox already has, and what this proposal does with it:**

  | The Logbook needs | In Ox today | Here |
  | --- | --- | --- |
  | Schemas chosen by `kind: name@version` | `schema.rs` (OX-33), already "the Hydrox convention": JSON Schema 2020-12 with `jsonschema` 0.63, files named `name@version.yaml` in `[schemas] dirs` | Reused; Ox also reads the layout `entity/sample/1.yaml` |
  | Problems with a line and column, completion and hover | `lint.rs` (OX-33, OX-34), `Vault::lint_all`, the commands `problems:note` and `problems:vault`, MCP's `validate`, `ox validate` | Reused: the gate's problems join a record's lint, so the editor, both commands, `validate` and `ox validate` show them |
  | An index | `index.rs`: every note's metadata in memory, rebuilt when a vault opens; `search.rs`: full text (FTS5) in `.ox/index.sqlite`; `ox index --rebuild` | Shared: `.ox/index.sqlite` gains the Logbook's tables (3.5) |
  | Full-text search | `search.rs`; MCP's `search`; `ox search` | Reused |
  | A command line on the core | `ox`, with `init`, `index`, `search`, `validate`, `export`…; it opens the vault itself, and `ox mcp` reaches a running Ox first (`instance.rs`) | Gains `ox logbook …` and `ox validate --range` (3.3) |
  | Lineage to a depth | `graph.rs`: the local graph, links and backlinks to a depth | Reused, over typed links from the frontmatter (3.4). No lineage view of its own |
  | One save path | `Vault::commit` in `vault.rs`, used by the editor, the command line and agents; it refuses only on a conflict | Gains checks (3.4) |
  | A rename that mends links | `Vault::rename`: `links::collect` finds every link a move could change before anything moves. The link updates are then written to disk directly, not through `commit` | The rules for renames, moves and trashing run on that list, before anything moves, and the updates go through `commit` (3.4, 3.5) |
  | Hiding `.logbook/` | `is_hidden` hides every path under a dot folder | Done |
  | Another name for a note | `aliases` feed the switcher and `[[` completion, which writes `[[file\|alias]]`. Links resolve by path and file name only | The rename rule's suggestion |
  | A note's date | Daily notes' names and a frontmatter `date` (`Vault::note_date`), read by the calendar and queries | An entry's `date` |
  | Who recorded it, person or agent | `people.rs` and `agent_changes.rs` (P9), MCP's `clientInfo` | Reused for `recorded_by` |
  | A table over frontmatter | `bases.rs`, and its table view in `ui/src/plugins/database/` | The matrix is drawn with the same table |
  | Git (the `git` program and libgit2, several repositories), MCP, `ox serve` (axum), notices with buttons | `git/`, `mcp.rs`, `crates/ox-cli`, `notify` in `ui/src/state.ts` | Reused |

- **Not there:**
  - links by frontmatter `id`;
  - links in the frontmatter: Obsidian counts `related: "[[Note]]"` as a link, but Ox's parser (`parse.rs`) finds links in the body only;
  - checks on save that can refuse a write or rewrite it;
  - read-only notes and keys;
  - canonical frontmatter, identity hashes, the lifecycle, a blob store.

## 3. Design

### 3.1 Layers

| Layer | What | Where |
| --- | --- | --- |
| The Logbook's rules | The format, the gate, the queries (over a `Records` trait), blobs, timestamps; nothing else from Ox | `crates/ox-logbook` |
| General Ox features | Links by ID, links in the frontmatter, checks on save, sealed notes and locked keys, the nested schema layout | `ox-core` and the UI, for every vault (3.4) |
| The Logbook in Ox | Logbooks, their protection and the Logbook's tables in Ox's index, always on (3.5); the plugin's commands, record bar, entity log and matrix, with its switch (3.6) | `crates/ox-core/src/logbook.rs`, `ui/src/plugins/logbook/` |
| The command line | `ox logbook …` and `ox validate --range`, on `ox-core`; `ox-gate`, on `ox-logbook` alone (3.3) | `crates/ox-cli` |

Where each part of Hydrox's design goes:

| Hydrox's design | Built as | Phase |
| --- | --- | --- |
| `hydrox-core` (Python) | `crates/ox-logbook` (Rust) | A |
| CLI | `ox logbook …` and `ox validate`; `ox-gate` for hooks and CI | A |
| The gate's rules | `ox-logbook::gate`, with an error code for each rule | A |
| The index (SQLite) | Ox's index: the Logbook's tables in `.ox/index.sqlite`, updated from Ox's file events, rebuilt by `ox index --rebuild` | A |
| Search (FR-17) | Ox's search | A |
| Blob store | `ox-logbook::blobs`, `.logbook/blobs/sha256/…` (git-ignored) | A; shared in B |
| Pre-receive and post-receive hooks | The gate before a commit and a push, and as a required CI check on the remote | B |
| Ingest log | Signed commits and timestamp tokens (1.2) | B |
| REST API, MCP server | MCP is Ox's (`ox serve`, `ox mcp`). A REST API waits for a client that needs it | Later |
| Plate import | `ox-logbook::import`, `ox logbook import`, and a wizard in Ox | B |
| Accounts, signatures, web UI | Keys and roles in the repository, signatures by SSH key, Ox's own UI (3.8) | C |
| The Ox client (OX-41–46) | General Ox features (3.4), the Logbook in Ox (3.5), and a light plugin (3.6) | A |

**Hydrox's invariants** (the eight in its handoff notes) go into `crates/ox-logbook/README.md`, and AGENTS.md points to it.
- **Test names:** every test name carries the OX- ID it covers (Hydrox's NFR-8).
- **Acceptance tests:** Hydrox's list becomes integration tests in `crates/ox-cli/tests/`, through `ox logbook` and `ox-gate`.

### 3.2 `ox-logbook` (phase A)

Only what must be strict, must run without the editor, or will be validated.

- **The format:**
  - **Finding records:** a Markdown file inside a logbook, outside `.logbook/`, whose frontmatter has `id` and `kind` is a record, wherever it sits in the logbook (FR-27).
  - **IDs:** `<PREFIX>-<ULID>`, minted from the prefixes in `.logbook/config.toml`.
  - **Kinds:** `kind: sample@1` resolves to `.logbook/schemas/entity/sample/1.yaml`, and `kind: assay@1` to `.logbook/schemas/entry/assay/1.yaml`.
  - **A strict YAML loader:** `serde_yaml_ng` resolves anchors and aliases silently, so an event-level pass first rejects anchors, aliases, custom tags, several documents and unquoted timestamps (NFR-5).
  - **A canonical writer** with a fixed key order (NFR-6): identical content gives identical bytes.
- **Strict schemas,** in a logbook, are:
  - the strict loader and the canonical form;
  - schema problems as errors: a draft with problems is saved, but cannot be sealed or pushed;
  - locked keys, and sealed entries;
  - links that survive moves (below).
- **Sealed and locked:** `ox-logbook` says which records are sealed (an entry with `status: sealed`; later, signed records and signature files) and which keys are locked (an entity's `id`, `kind`, `identity`, `derived_from` and `produced_by`). Ox asks it, rather than keeping its own list.
- **The gate:**
  - **Records:**
    - entity and entry checks against their schemas (FR-1, FR-4, FR-8);
    - `identity_hash`, and rejecting duplicates (FR-5);
    - locked keys (FR-7);
    - the lifecycle and byte-for-byte sealing (FR-9);
    - `produces` and `produced_by` in one change (FR-10);
    - `supersedes` with a `reason` (FR-11);
    - result tables checked against their columns, subjects and units (FR-12);
    - references resolving to records;
    - links that survive moves: a record links to other records by ID and to other files by name, without a folder. A link with a folder is a warning in a draft, and an error when the entry is sealed (3.5);
    - a warning for a link in a sealed entry that no longer resolves.
  - **Everything else:**
    - schema versions that are used never change (FR-2);
    - moves that keep the bytes are accepted.
  - **Modes:** it checks one file (Ox's check on save), or a range of commits, reading the files from Git through the `git` program, with no index (hooks, CI, and before a push).
- **Queries,** written once over the `Records` trait, which Ox's index implements (and, for the gate's reference checks, a Git tree):
  - `log(id, depth, kinds)`, an entity's entries in order (FR-15);
  - `lineage(id, depth)` (FR-6, FR-18);
  - `matrix(kinds, measures, filter)`, the latest value that is not superseded (FR-16).
- **Blobs:** written once under their SHA-256, and never overwritten (CR-6).
- **Agents:** of the MCP tools of FR-22, three are Ox's own: `get_entity` is `read_note`, which takes an ID once IDs are links; `search` is `search`; and `validate` is `validate`, which reports the gate's problems for records. `ox-logbook` defines the four that are the Logbook's own (`log`, `matrix`, `draft_entry` and `seal_entry`), and Ox's MCP server offers them (3.6).
- **About ten direct dependencies,** all compatible with the AGPL (NFR-7): `serde`, `serde_json`, `jsonschema`, a YAML event parser, `ulid`, `sha2`, `csv`, `chrono`, `thiserror`, and `toml` for the config. No SQLite: the index is Ox's.

### 3.3 The command line (phase A)

- **`ox logbook`:** the commands of FR-20 and FR-24, as subcommands: `init [folder] --pack biologics|ml`, `new`, `derive`, `fmt`, `seal`, `supersede`, `log`, `matrix`, `lineage`, `describe` and `verify` (and `import` and `hook`, phase B). `init` makes the vault's root a logbook unless given a folder.
- **`ox validate`** already checks notes. In a logbook it reports the gate's problems too, and `--range old..new` checks a range of commits.
- **`ox index --rebuild`** rebuilds the shared index, the Logbook's tables included.
- **Reaching the index:** `ox logbook` reaches a running Ox for the vault first, as `ox mcp` does, and otherwise opens the vault itself. The Logbook's tables in `.ox/index.sqlite` mean a call without a running Ox does not parse the whole vault.
- **`ox-gate`:** the checks alone, `validate`, `fmt`, `verify` and `hook`, built from `ox-logbook` with none of Ox's other dependencies: a small binary for Git hooks and CI, with the same rules and output as `ox`.
- **Offline:** everything works against a clone.
- **For agents and scripts:** `--json` everywhere.

### 3.4 General features in Ox (phase A)

Each is useful without a logbook and set in `.ox/config.toml` for ordinary notes; a logbook sets it for its own records (3.5). Each gets a section in the guide and a row in the parity table.

- **Links by ID** (OX-42, made general):
  - `[links] id_key` names a frontmatter key (unset: off). `Index::resolve` looks up IDs before names, so `[[SMP-01J…]]` resolves to the note with that `id`, wherever it is.
  - The switcher and `[[` completion find notes by ID and by title, and completion writes `[[SMP-01J…|sample B7]]`.
  - Live preview shows the link's text, or the note's title when it has none, and the ID on hover.
  - A move never rewrites a link by ID.
  - Without a logbook: Zettelkasten-style IDs, and notes that are renamed often.
- **Links in the frontmatter:**
  - Obsidian's `key: "[[Note]]"` (and lists of them) count as links, for backlinks, the graph, unresolved links and renames, as they do in Obsidian.
  - `[links] property_keys` names keys whose bare values are IDs (`subjects: [SMP-01J…]`).
  - Such a link carries its key as its type. The backlinks panel groups by it, and the local graph can be limited to some types. The Logbook's lineage is the local graph over `derived_from` and `produced_by`.
- **Checks on save:**
  - Every write goes through one place, `Vault::commit`. Rename's link updates, written directly today, go through it too.
  - A check can refuse a write (with a code and a message), report problems, or give the text to write instead, as a formatter does. The editor takes that text as it takes a file changed on disk.
  - A check's problems join the note's lint, so they show inline, in `problems:note` and `problems:vault`, in MCP's `validate` and in `ox validate`, each with its code.
  - Checks are registered by core modules. They are not part of the plugin API for now.
- **Sealed notes and locked keys:**
  - A sealed note opens read-only, with a line under the title saying why. A save that changes it is refused, whatever the writer: the editor, Bases' property cells, `note.set_property`, templates, MCP's `write_note` or the `ox` command line.
  - A rename, move or trash that would change a link in a sealed note is refused, with the notices of 3.5. A move that leaves its links as they are goes ahead.
  - A locked key is a read-only range in the frontmatter (a CodeMirror change filter), and a save that changes one is refused.
  - Rules for what is sealed and locked come from core modules; only logbooks give them for now.
- **Nested schema folders:** `schema.rs` also reads `<kind>/<version>.yaml` under a folder, as a logbook's `.logbook/schemas/` is laid out.

### 3.5 The Logbook in Ox: logbooks, the shared index and the protection (phase A)

Always on, whatever the plugin's switch says.

- **Logbooks:**
  - By default the vault's root is one. Any folder with `.logbook/config.toml` can be one instead, for a vault with several repositories, and a file belongs to the nearest one above it, as with Git.
  - Ox reads the logbook's own config there, as `ox-gate` does. Nothing in `.ox/config.toml` turns the protection off.
- **The shared index:**
  - `.ox/index.sqlite` gains the Logbook's tables: records (ID, kind, status, date, path), references (typed, from the frontmatter) and result values (from the result tables). Ox keeps them current from its file events, as it keeps its full text.
  - Ox's index implements `ox-logbook`'s `Records` trait, so the log, lineage and matrix are `ox-logbook`'s queries over Ox's data, in the editor and in `ox` alike.
  - A rebuild from the files gives the same rows (NFR-4).
- **What Ox applies to the records in a logbook,** through the features of 3.4:
  - `id` as the link key, and the Logbook's reference keys (`subjects`, `derived_from`, `produces`, `produced_by`, `supersedes`) as typed links;
  - the logbook's schemas, strictly (3.2);
  - the check on save: the Logbook's canonical writer, then the gate's file rules, with problems inline under their codes. A draft is saved even when it is invalid, since drafts are free to edit. A change to a sealed entry or a locked key is refused;
  - sealed entries and locked keys (an entity's frozen keys, with the hint "Frozen: derive a new entity").
- **Renames, moves and trashing:**
  - **The rule:** a rename, move or trash is refused when it would change a link in a sealed entry, either what the link says or what it points at. The file can be anywhere in the vault, in the logbook or outside it. Links by ID never change, so they never stand in the way.
  - **Renames** are refused, since a link by name would have to be rewritten. The notice, an error:

    > "Plate reader protocol" can't be renamed: it is linked to in a sealed entry, EXP-01J… (and 2 more). To give it another name, add the name to its aliases.

    Its button, **Add "Plate reader v2" as an alias**, adds the name the rename asked for to the file's `aliases`, through the property writer (Ox's for a note, the Logbook's for a record). The file then shows under that name in the switcher and in `[[` completion, which writes `[[Plate reader protocol|Plate reader v2]]`, so new links read the new name and old ones keep working. There is no button when the file is itself sealed.
  - **Trashing** is refused, since the link would point at nothing:

    > "Plate reader protocol" can't be moved to the trash: it is linked to in a sealed entry, EXP-01J… (and 2 more). Move it to another folder instead.
  - **Moves within the vault** go ahead: a link by name still finds the file, so Ox's link updater has nothing to change in the sealed entry. The gate keeps this true by having records link to files by name, without a folder (3.2). The rare move that would still change a sealed entry's link is refused, with a notice that names the other file. That happens when a file with the same name is nearer to the entry than the moved one would be, so the link would point at it.
  - **How:** Ox already lists every link a move could change before anything moves (`links::collect`). The rule runs on that list, so a refused operation changes nothing. A folder's rename is refused if a file in it would be.
  - **Elsewhere:** `ox` and RPC callers get the same refusal as an error with the code `sealed`, the entries' IDs and the suggestion.
  - **A sealed entry itself** can be renamed when no other sealed entry links to it by name, and moved freely: its bytes do not change, and the gate accepts moves that keep the bytes.
- **With the plugin off:** records can be read, drafts edited and checked, and Ox's own features (links, backlinks, graph, search, Bases) work on them. Making, deriving and sealing records needs the plugin's commands, or `ox logbook`.

### 3.6 The plugin, `logbook` (phase A)

Light: a core module that turns the Logbook's operations into RPC methods, and a UI plugin that offers them. Everything else is Ox's. It is not offered on Android for now.

**In the core** (`crates/ox-core/src/logbook.rs`, beside the logbooks of 3.5):

- **RPC,** with the plugin on: `logbook.list`, `logbook.kinds`, `logbook.init`, `logbook.new`, `logbook.derive`, `logbook.seal`, `logbook.supersede`, `logbook.attach`, `logbook.log` and `logbook.matrix`. Each calls `ox-logbook`, and writes through Ox's save path. New records get their required keys as OX-34's command fills them. `ox logbook` calls the same functions.
- **MCP,** with the plugin on: the Logbook's four tools (3.2), named `logbook_*` so they don't clash with Ox's.
  - An agent's records are filled in as `recorded_by: {type: agent, agent, model, on_behalf_of}`. The agent and model come from MCP's `clientInfo`, as P9 already records them, and `on_behalf_of` is the user.
  - Agents cannot sign (signing is phase C's, and human only).
- **Who records:** `[plugins.logbook] user`, the name the logbook knows the user by, defaulting from the Git identity (`people.rs`). An entry's `date` is filled in with the local offset.

**In the UI** (`ui/src/plugins/logbook/`, with its DOM-free logic in `model.ts`):

| Command | What it does |
| --- | --- |
| `logbook:init` | Make the vault, or a folder, a logbook, with a starter pack if wanted |
| `logbook:new-entity` | Pick a kind, mint an ID, fill in the required keys, place the file by the kind's path template (OX-43) |
| `logbook:new-entry` | The same for an entry, with the open entity (or the selected IDs) as subjects; offers to copy `params` from the last entry of the kind (FR-14) |
| `logbook:derive` | A new entity `derived_from` the open one, with a relation to pick |
| `logbook:seal` | Check the draft, then set `status: sealed`; from then on it never changes |
| `logbook:supersede` | A new draft that `supersedes` the open entry, asking for the reason (FR-11) |
| `logbook:attach` | A file into the blob store, referenced under `attachments` |
| `logbook:copy-id` | The open record's ID |
| `logbook:log` | The open note's log (below) |
| `logbook:lineage` | Ox's local graph of the open entity, limited to `derived_from` and `produced_by` |
| `logbook:matrix` | The results matrix tab |

- **The record bar** under the title: kind, label and ID (with a copy button); the status, draft, sealed or superseded (with a link to its successor); the number of problems. For a sealed entry it takes the place of the general line of 3.4.
- **The log** (OX-46, a side panel beside the note):
  - an entity's entries newest first, by `date`, with results inline;
  - a filter by kind, and a depth of 0, 1, n or all;
  - superseded entries flagged;
  - who recorded each (person or agent);
  - links to blobs;
  - descendants.
  - **On any note:** outside a logbook, the log lists the notes that link to the open note through frontmatter links, by their `date`, to a depth. A project's meetings or a device's repairs read in order without a logbook.
- **The results matrix** (`ox:logbook-matrix`), drawn with the table of Bases' views:
  - entities × measures, filtered by kind and tag;
  - each cell is the latest value that is not superseded, with its unit and a link to its entry;
  - export to CSV.
- **Code blocks for notes:** `logbook` (an ID, a depth, kinds: a log) and `logbook-matrix` (kinds, measures, a filter), drawn by the panel's and the matrix's components. They let a daily note or a report show live data.
- **Blobs:** a `sha256:` link, through `registerLinkHandler`, opens the file from the blob store, or says it is missing.

**Not in the plugin,** because Ox has it: links by ID and in the frontmatter, backlinks, lineage (the local graph), problems and their commands, search, `get_entity` and `validate` for agents, strict schemas, sealed entries and the rules for renames and trashing, schemas, completion and hover.

### 3.7 A logbook shared through Git (phase B)

A logbook is shared through any Git remote, with its audit trail kept on Git alone (1.2).

- **Before a commit and a push:** the Git plugin runs `ox logbook fmt` on staged records, and `ox validate --range` before a push, so a push the gate would refuse is caught in Ox. `ox logbook hook pre-commit` and `pre-push` (or `ox-gate hook …`) do the same for the `git` program.
- **A refused push or a failed check** shows its rule codes in the Git panel, through both Git backends.
- **Plate import** (FR-13):
  - `ox logbook import` reads CSV or XLSX (`calamine`);
  - it maps columns to subjects and measures, and previews the errors;
  - it writes one entry and a normalised result table.
  - Ox gets a wizard tab for it.

**The audit trail:**

- **The remote:** any Git host with a protected branch (no force pushes, no deletions). Setting it up is in the guide, for Forgejo and GitHub.
- **The gate on the remote:** a CI job that runs `ox-gate validate --range` as a required check before a merge. The job's definition is part of the work.
- **Signed commits:** the Git plugin signs commits in a logbook with the user's SSH key, and the gate warns on an unsigned one (phase C makes it an error).
- **Timestamps:** `ox logbook seal` and `logbook:seal` ask the logbook's timestamp authority (RFC 3161, its address in `.logbook/config.toml`) for a token over the sealed entry's hash, and store it beside the entry. Offline, the request waits in a queue that the Git plugin and `ox logbook` empty at the next connection. `ox logbook verify` checks tokens, signatures and the gate's rules over the history, offline.
- **Blobs:** through Git LFS on the remote (with the `git` program and `git-lfs`), or a folder synced some other way. The store is content-addressed, so any sync that copies files works.

**How this meets Hydrox's audit requirements,** which the design doc's section for the Logbook rewrites to match:

| Hydrox's design | The Logbook |
| --- | --- |
| CR-1: a hash-chained ingest log, with server time, for every accepted write | Signed commits (who), Git's own hash chain (what, in order), and a timestamp token for every sealed entry (when) |
| CR-2: no force pushes or deletions on the canonical repository | A protected branch on the Git remote |
| CR-3: the gate over every ref update, merges included | `ox-gate validate --range` as a required CI check, and before every push |
| CR-4: `verify` replays the log | `ox logbook verify` checks signatures, tokens and the gate's rules over the history, offline |

**Not built: a server.** Hydrox's design keeps a bare repository with a pre-receive hook and a log outside the refs, so that every push gets the server's time. It is left for an organisation whose QA asks for it; `ox-gate hook pre-receive` would serve it, so nothing here closes the door.

### 3.8 Phase C: people and signatures (documented for later)

This is the outline a later proposal starts from, so that phases A and B leave room for it. Hydrox's requirements are CR-7, CR-8, CR-9, CR-11, FR-23 and FR-25. The aim is accounts and access control built on Git alone, with no other authentication layer.

- **Accounts are keys.** A person is a Git identity with an SSH signing key.
  - `.logbook/allowed_signers` lists each person's keys, in Git's own format (`gpg.ssh.allowedSignersFile`), so `git log --show-signature` checks them as well.
  - `.logbook/config.toml` gives people roles: author, reviewer, approver and admin.
  - There are no passwords, accounts database or logins. This replaces Hydrox's CR-9 (OIDC, local accounts, Argon2).
- **Access control is the Git host's and the gate's.**
  - Who can read and push is the remote's business: its SSH keys and teams.
  - What a person may do in the logbook (seal, sign, review, change roles) is the gate's: it checks who signed each commit against the roles in its parent commit.
  - A commit that changes `allowed_signers` or the roles must be signed by an admin, as the parent commit lists admins. The chain of trust starts at the logbook's first commit, and anyone with a clone can check it offline.
- **E-signatures** (CR-7, CR-8):
  - A signature is a file, as in Hydrox's design, holding the record's hash, the signer, the meaning (authored, reviewed, approved) and the time. It is signed with `ssh-keygen -Y sign` in the namespace `logbook`, and timestamped as a sealed entry is (1.2).
  - To sign is to use the key again: its passphrase, or a touch and PIN on a hardware key (`ed25519-sk`). That is the re-authentication, with no second layer.
  - The gate refuses a reviewer's signature on their own record (CR-8), and a signature from a key without the role.
  - In Ox: a sign dialog that runs `ssh-keygen` (desktop first), and `ox logbook sign`.
- **Signed commits for every write,** so the history says who made each change, and the gate checks it.
- **The bench scientists' view** (FR-23) is Ox itself, with forms generated from kinds' schemas.
- **Records as documents** (CR-11): human-readable PDF and JSON of a record with its signatures and timestamps, through Ox's export.
- **Webhooks** (FR-25): the Git host's own, on pushes to the protected branch.
- **For that proposal to settle:**
  - whether SSH signatures with a hardware key meet an organisation's reading of Part 11's two identification components (§11.200);
  - losing and revoking keys: an admin's signed commit removes a key, and old signatures stay valid by the parent commit's list;
  - how someone outside the team verifies a record and its signatures.

## 4. Steps

| Step | What | Effort |
| --- | --- | --- |
| **Phase A** | | |
| 1 | `ox-logbook`'s format: the format spec and architecture first (`crates/ox-logbook/docs/format-spec.md` and `architecture.md`, as Hydrox's handoff asks), then record discovery, IDs, the strict loader, the canonical writer, the schema registry, and the starter packs (3.2) | 3 days |
| 2 | The gate's rules, with error codes, strict schemas, the sealed and locked rules and the rule for links; file and commit-range checks; tests named by requirement (3.2) | 4 days |
| 3 | The `Records` trait and the queries over it (log, lineage, matrix); the blob store and result-table checks (3.2) | 2 days |
| 4 | Ox's general features: links by ID; links in the frontmatter, typed, in backlinks and the local graph; checks on save in the one save path, rename's link updates included; sealed notes and locked keys, with the rules for renames, moves and trashing and their notices; nested schema folders (3.4) | 4 days |
| 5 | The shared index: the Logbook's tables in `.ox/index.sqlite`, kept current from file events; Ox's index as `Records`; rebuild determinism (3.5) | 2 days |
| 6 | The command line: `ox logbook`, reaching a running Ox or opening the vault; `ox validate --range`; `ox-gate`; Hydrox's acceptance tests that need no remote (3.3) | 1.5 days |
| 7 | The Logbook in Ox: logbooks and their protection from `.logbook/config.toml`; the Logbook's writer for records' property edits; RPC and MCP tools with agents' identity (3.5, 3.6) | 2 days |
| 8 | The plugin: commands, record bar, the log (on any note too), matrix tab, code blocks, blob links (3.6) | 3 days |
| 9 | Docs: the Logbook's OX- requirements in `memory/DESIGN_DOC.md` with the table from Hydrox's IDs, `crates/ox-logbook/README.md`, the guide page `docs/src/logbook.md` and its command-line section, and guide sections for the general features; commands, schemas, README | 1.5 days |
| **Phase B** | | |
| 10 | The gate before a commit and a push, in the Git plugin and as hooks; the CI job; the protected branch in the guide; refusals in the Git panel (3.7) | 2 days |
| 11 | Signed commits in a logbook; timestamp tokens on sealing, queued offline; `verify` over signatures, tokens and rules; blobs through Git LFS or a synced folder (3.7) | 3 days |
| 12 | Plate import in `ox-logbook`, `ox logbook import`, and Ox's wizard (3.7) | 2 days |

**Phase A** is about 23 days, and gives a working logbook in a folder, edited in Ox or kept with `ox` alone. **Phase B** is about 7 more. **Phase C** is a proposal of its own.
- **Against the plan with a `hydrox` command line** (23.5 days for A): half a day less, with one command line instead of two. `ox-gate` stays, and the log on any note adds a little.
- **Against Hydrox's design** (2–3 weeks for M0–M4): this plan is longer because the editor's half is included, and because the editor replaces most of a separate web UI.

**Each step:**
- **Tests:**
  - **`ox-logbook`:** unit tests named by requirement, and the acceptance list as integration tests against throwaway repositories, through `ox logbook` and `ox-gate`.
  - **Ox's general features:** unit tests in their modules, round trips on copies of real frontmatter with `"[[…]]"` properties, and e2e checks with ordinary notes, without a logbook.
  - **Renames, moves and trashing:** core tests for a rename, a trash and a folder's rename refused before anything changes; for a move allowed, and for the move refused when a same-named file is nearer; and for links by ID never standing in the way. An e2e check of both notices and the alias button.
  - **The shared index:** a rebuild gives the same rows, and `ox logbook` answers the same with Ox running and without.
  - **The plugin:** a DOM-free `plugins/logbook/model.ts` with unit tests, and checks in `ui/test/e2e.mjs` against an invented `biologics` logbook, with the plugin on and with it off, and the log on an ordinary note.
- **Platforms:** checked in headless Chrome and WebKitGTK. Not on Android, for now.
- **Scale:** a generated logbook at Hydrox's targets (100,000 entities, 250,000 entries) measures the shared index, a rebuild, `ox logbook` with and without a running Ox, and Ox opening it.

**When built:**
- OX-41–46 are replaced by the Logbook's OX- requirements, from the next free ID, with the table from Hydrox's FR, CR and NFR IDs.
- The design doc's "Hydrox pairing" section and its sentence that Ox "is a separate project from Hydrox" are rewritten: Ox is a personal editor that can also keep strict, auditable records in chosen folders. The README's "Hydrox (M5)" goes too.
- Ox's open decision on schema folders is settled.

## 5. Risks

- **Strict and lenient in one product.** Ox is personal, permissive and Obsidian-compatible, and now also keeps strict records. Strictness must stay inside logbooks, so that an ordinary note never meets a refusal: e2e checks with ordinary notes, and the guide keeps the Logbook in pages of its own.
- **Leaving Hydrox's design's stack.** It chose Python for familiarity and for scientists' scripting.
  - **Lost:** Python's science libraries inside the core (for FR-19's kind plugins).
  - **Answered by:** `ox` with `--json`, and PyO3 bindings if they are wanted.
  - **To record:** the reasons, in the design doc's section for the Logbook.
- **General features change every vault.** Links in the frontmatter change backlinks, the graph and renames in vaults without a logbook: a vault with `"[[…]]"` in its properties gains backlinks, and a rename now rewrites its properties too. That is what Obsidian does; it is tested with round trips on copies of real frontmatter, and the guide says so.
- **Scale.** Ox keeps every note's metadata in memory, and a logbook at Hydrox's targets is 350,000 files.
  - The Logbook's tables are on disk, so `ox logbook` need not parse the vault, and the matrix's values are not in memory.
  - Ox's own parse of so many notes needs measuring in step 5, and may need records indexed more lightly (frontmatter and links only). Measured: 100,000 records open in 0.3 s (section 6, step 5). At the full target (step 6), Ox opens 350,000 notes in 1.0 s and holds 3 GB for them; `ox logbook` without a running Ox reads the tables alone, in 0.67 s and 0.27 GB. Indexing records more lightly is still open, for the memory.
- **YAML strictness.** The loader Ox uses accepts what a logbook must refuse. The event-level check must come before any parse, and be tested with every case NFR-5 names.
- **Obsidian and other editors.** They write frontmatter in their own style. The Git plugin runs `ox logbook fmt` on staged records before it commits, so a draft edited elsewhere is committed in canonical form. A sealed file edited elsewhere is refused before the push, and by the remote's check.
- **Renames outside Ox.** The rules hold in Ox and `ox`, but a file manager, another editor or a `git pull` can still rename or delete a file a sealed entry links to by name. The link then dangles for good; `ox validate` warns about it. The guide says to link records by ID, and to rename in Ox. Moves elsewhere are harmless, as links in records carry no folder.
- **A refusal from an entry the user never opened.** A rename can fail because of a sealed entry far from the file. The notice names the entries, and the guide explains the rule and the alias.
- **What a local check is worth.** Ox's checks on save are a convenience. The control is what the remote enforces, the protected branch and the required CI check, with signed commits and timestamp tokens as the record. The guide must not suggest that a folder on its own is Part 11-ready.
- **Timestamps.** A timestamp authority can close. Its tokens stay verifiable with its certificate, which is stored beside them, and a logbook can name a second authority.
- **Git LFS and Ox's own Git.** libgit2 has no LFS. Blobs through LFS need the `git` program with `git-lfs`; where it is missing, the blob store is synced as a folder.
- **Two Git backends.** A refused push or a failed check must reach the Git panel through libgit2 as well as through the `git` program.
- **Android.** It is left out, but the protection is core code: a phone opening a logbook applies it, untested.
- **Lab records in a personal vault.** A logbook travels with whatever syncs the vault. Its Git remote is its sync, so leave it out of Syncthing or Obsidian Sync. An organisation's records follow the organisation's rules.
- **Size.** About six weeks for A and B. Phase A alone is a usable result, so B can wait for a real need to share a logbook.

## 6. Progress

- **Step 0, the proposal (2026-12-09):**
  - this file, then named `HYDROX.md`;
  - row P15 in [PROPOSALS.md](../PROPOSALS.md);
  - *Proposed* rows in `docs/src/platforms.md`.
- **Review (2026-12-11 and 2026-12-14):**
  - what Ox already has (section 2), and the layers (3.1);
  - five decisions taken: Rust, Ox as the primary editor, a light plugin over general Ox features, protection from the folder's own config, and refusing renames that would change a sealed entry, with an alias suggested;
  - *Proposed* rows in `docs/src/platforms.md` for the general features.
- **Decisions (2026-12-14):**
  - thirteen more taken: among them the crate, the shared index, logbooks placed as Git repositories are, phases A and B in scope with C documented (3.8), trashing refused and moves allowed, and Android left out;
  - open: the ingest log, with a recommendation of signed commits and trusted timestamps on Git alone (1.2);
  - parity rows: Android *No* for the Logbook's rows.
- **The Logbook (2026-12-14):**
  - the border between Hydrox and Ox dropped: one product, one command line, the rules in `ox-logbook`, strictness from the folder;
  - renamed: the plugin, folder, commands and file (`LOGBOOK.md`, now `P15-logbook.md`), with the vocabulary in 1.1; the question of a desktop build of Hydrox's own is gone.
- **Agreed (2026-12-14):**
  - the ingest log decided: signed commits and trusted timestamps on Git alone (1.1, 1.2), with how they meet Hydrox's CR-1 to CR-4 (3.7); the server route not built;
  - `status: agreed`, and the parity rows *Planned*.
- **Building (from 2026-12-14),** on the branch `proposal-15-logbook`, a commit for each step. The OX- IDs are planned as OX-139 to OX-165, in the table of `crates/ox-logbook/docs/architecture.md` (section 8), and go into the design doc in step 9.
  - **Step 1, the format:** `crates/ox-logbook` with `docs/format-spec.md` and `docs/architecture.md` written first, then the rules' codes, the strict loader, the canonical writer, IDs, hashes, the config, kinds and their generated schemas, the starter packs and records. 38 unit tests.
  - **Step 2, the gate:** every rule of the format spec for a record, a change, Ox's check on save and delete (`Verdict`: problems, refusal, and the canonical text to write), a tree, and a range of commits read through the `git` program, with several logbooks in one vault; the `Records` trait, and `Tree` in memory. 63 unit tests, the range tests against throwaway Git repositories.
  - **Step 3, queries and blobs:** an entity's log, lineage and the results matrix (with CSV) over `Records`, on Hydrox's acceptance scenario of an expression, a purification and a corrected binding assay; the blob store, written once by hash; result tables read and checked against their kind, strictly when sealing; dates ordered by the instant they name. 70 unit tests.
  - **Step 4, Ox's general features:** links by ID (`[links] id_key`: the index resolves IDs first, the switcher finds notes by ID and by title, completion writes `[[ID|name]]`, live preview shows the title with the ID on hover, renames leave links by ID alone); links in the frontmatter, Obsidian's `"[[…]]"` values and IDs under `[links] property_keys`, typed by their key in backlinks (grouped) and the local graph (a filter of types); checks on save through guards (`crates/ox-core/src/guard.rs`) in `Vault::commit`, with rename's link updates through them; sealed notes (read-only, a banner) and locked keys (a change filter); the rules for renames, moves and trashing, refused before anything changes, with the alias button; schemas one folder down. Core 279 tests (10 new), UI 162 unit tests (6 new) and 167 e2e checks (4 new).
    - Built differently: frontmatter values under `property_keys` are not parsed with positions; the index takes them from the frontmatter it already holds, and backlinks find their line when they read the note. This keeps the index small at a logbook's scale.
    - The rename rule reads where links would point after a move from a copy of the index with the moves applied, made only when a guarded note has a link that might change.
    - The e2e checks of sealed notes, locked keys and the refusal notices come with step 7, when logbooks register the first guard; the core's tests use a guard of their own. WebKitGTK and the phone are checked at the end of phase A.
  - **Step 5, the shared index:** the logbooks in a vault, found at its root and in any folder with `.logbook/config.toml`, a file belonging to the nearest, and found again when folders come, go or are renamed, or a logbook's config or kinds change; their records, references and results in tables of `.ox/index.sqlite`, kept current from Ox's file events and from blobs arriving, built when first asked for or in the background when Ox starts; Ox's index as `Records` for each logbook (`crates/ox-core/src/logbook.rs`); `ox index` reports and rebuilds them. Core 286 tests (7 new, and a timing test run by hand).
    - The tables answer every `Records` question, and the log, lineage and matrix, as a tree read from the same files does, and a rebuild gives the rows that edits, renames, trashing, changes from outside and a late blob gave (NFR-4).
    - Measured for the scale risk (section 5), with 100,000 small records: Ox opens the vault in 0.3 s, builds the tables in 1.0 s and opens them again in 0.06 s. Ox's own parse of records needs no lighter path for now. Hydrox's full target (350,000 files) and memory are measured with the command line in step 6.
    - Built differently: the tables are keyed by path rather than ID, and a `Tree`'s links that climb out of the logbook now resolve as Ox's do (`architecture.md`, sections 5 and 9).
  - **Step 6, the command line:** `ox logbook` with `init`, `list`, `describe`, `new`, `derive`, `attach`, `seal`, `supersede`, `log`, `lineage`, `matrix`, `fmt` and `verify`, each a `logbook.*` RPC method, called in the running Ox (through its MCP endpoint) or else in the vault opened by `ox`, with `--json` throughout; the questions answered from the Logbook's tables alone when no Ox runs; `ox validate` with rule codes, the logbooks' settings, `--json` and `--range`; `ox-gate validate`, `fmt` and `verify`; `ox-logbook`'s `make` (the records the commands make) and `describe`. Hydrox's acceptance list without a remote, as integration tests through `ox logbook`, `ox validate` and `ox-gate` (`crates/ox-cli/tests/logbook.rs`, `crates/ox-logbook/tests/ox_gate.rs`): 15 tests, among them `ox logbook` answering the same with Ox running and without.
    - Built differently: the Logbook's guard came now rather than in step 7, so `ox logbook`'s writes are checked from the start, with a rule that keeps a sealed entry in its logbook when moved; `attach` came now rather than with step 7's RPC, so the blob tests go through the command line; `new` and `derive` refuse a duplicate identity and an unknown relation before writing; `init` writes `.ox/.gitignore`, so two clones do not conflict over Ox's index; a record's frontmatter is checked against its kind only, not Ox's schemas (`architecture.md`, section 9).
    - Measured at Hydrox's targets (100,000 entities, 250,000 entries; `architecture.md`, section 5): an entity's log in 0.03 s through a running Ox and 0.67 s without one, a rebuild in 8 s. The matrix of 80,000 lots took over ten minutes until a query was fixed, and takes 10 s; the gate over a 100-file push takes 12.7 s against Hydrox's 10 s; and Ox holds 3 GB for 350,000 notes. Steps 8 and 10 take up the first two.
  - **Step 7, the Logbook in Ox:** property edits on records through the Logbook's writer (`Guard::set_property`, behind `note.set_property`, which a Bases cell and the alias button use), so a record stays canonical and a locked key or a sealed entry is refused; `[plugins.logbook]` with `enabled` and `user`; the agents' tools over MCP (`logbook_describe`, `logbook_log`, `logbook_matrix`, `logbook_draft_entry` and `logbook_seal_entry`), with which an agent records as itself for the user, `write_note` held to the same, and `ox/logbook` answering an agent's reads only; the e2e checks of a sealed entry, an entity's locked keys and the refusal notices with the alias button, on a logbook made with `ox logbook` while Ox runs. Core 298 tests (5 new), `ox-logbook` 79 (2 new), 171 e2e checks (4 new).
    - Built differently: the RPC methods came with step 6, so this step's RPC is the property writer; an agent's model comes from the draft tool's argument, since MCP's `clientInfo` names the client and not its model; `logbook_describe` is a fifth tool, so an agent learns the kinds before it drafts.
    - Found by the e2e checks: a refusal by the logbook itself (a sealed entry trashed) showed as a command's error, and now shows as a refused rename does; and `ox logbook init` through a running Ox refused a folder made a moment before, which Ox's index had not seen yet.
    - Found while running every suite: one-shot `ox` commands left a copy of the Zotero database in `/tmp` each time (fixed in a commit of its own, before this step's); the local graph could draw an earlier load over a filtered one; and the check of a tab's scroll compared raw offsets that CodeMirror's height estimates move, rather than what is in view.
    - A sealed entry links to an entity by ID or by name, never by path (LB209 is an error when sealing), so with IDs as links an entity can be renamed freely; the alias button meets a record only where IDs are not links.
  - **Step 8, the plugin** (`ui/src/plugins/logbook/`): the record bar above each record (its kind, name and ID, status, problems and files); the Log panel (an entity's entries to a depth, by kind, with or without drafts, and for any other note the notes that link to it from their properties, by date); the matrix (`ox:logbook-matrix`) with Copy CSV; the `logbook` and `logbook-matrix` blocks; `sha256:` links that open a blob (a CSV file or result table as a table); and eleven commands, `logbook:new-entry` offering to start from the newest entry of its kind (FR-14, OX-154: `new` with `from`, and `ox logbook new --from`). In the core: `logbook.bar`, `logbook.note_log`, `logbook.blob`, `logbook.packs` and `logbook.last` for the editor, `fields` on `new` and `supersede` (a prompt's `KEY=VALUE` as typed), `recorded_by` in the index's tables, and the matrix's results in one query (`Records::sealed_results_about`). Core 304 tests (6 new), UI 176 unit tests (14 new), 176 e2e checks (5 new).
    - Built differently: the plugin API gained `registerUrlHandler`, asked before a link with a scheme goes to the browser, since `registerLinkHandler` is for wikilinks that name no note; the record bar is a panel above the text, and the sealed banner stays Ox's own, since it holds with the plugin off; the plugin's `user` is a setting of the device, not of the vault, so people who share a vault are not recorded under one name; an entity's identity is asked for as one line of YAML from a skeleton of its kind's required keys (a derived one's from its parent's).
    - Found while building: a new entity with an error in its identity was made with the problem, though its identity can never change; `new` and `derive` now refuse it, as they refuse a duplicate. A link to a blob from a note outside any logbook found nothing where the vault had two logbooks; it now finds the blob in the logbook whose store has it, named by the record that lists it.
    - Measured for the scale risk, at Hydrox's targets: the matrix of 80,000 lots takes 2.2 s without Ox running (10.3 s in step 6) and 2.5 s through a running Ox; the matrix view shows it 4.2 s after a filter changes. The view drew every row and had drawn none after two minutes; it now draws the first 500, says how many there are, and copies them all as CSV, and it asks again once after any number of saves rather than once each.
  - **Step 9, docs:** the Logbook's requirements in the design doc, OX-139 to OX-165, in place of OX-41–46, with the table from Hydrox's IDs and the requirements not taken up; its purpose, architecture and milestones rewritten for the Logbook, and the open decision on schema folders settled; `crates/ox-logbook/README.md` with how to use the crate and `ox-gate`; the guide's links, configuration and Logbook pages; the README; phase A's rows in the parity table set to *Yes*. FR-17 got its test (`ox_157`). Core 306 tests (2 new), UI 176 unit tests, 176 e2e checks.
    - Checked in WebKitGTK at the end of phase A, off screen with GDK keys and clicks (16 checks): the record bar, the Log panel, an entry made from the palette (the offer to start from the last one turned down with `n`) and sealed, the three blocks, a blob shown as a table, the matrix view, a link by ID showing the record's label, locked identity lines that `x` leaves alone, backlinks grouped by key, and a refused rename whose alias button adds the name.
    - Found by that check: in a vault without `[links]`, a record's ID was no link key and its references no typed links (the e2e vault sets both), so a link by ID to a renamed record broke; a logbook now sets them, and a record's title is its label. The key that answered a confirmation (`n`, `y`) was also typed into the prompt that opened next, in Chrome as well, so the new entry's title began with "n"; the confirmation now keeps its keys, and the e2e check reads the title on disk. The blob dialog named its file twice.
    - Found while running every suite: a test of Ox's kernels timed out once in the full `cargo test`, and passed in three runs after. The tests that start a kernel now run one at a time, since a kernel's ports are found free and bound a moment later, so two starting at once can pick the same one. That is the likely cause, not a shown one.
  - **Step 10, the gate before a commit and a push** (phase B, OX-163):
    - In Ox's Git plugin, through both backends: before a commit, changed drafts and entities are put in canonical form through the save path, and each changed file of a logbook is checked as a save of it over its last commit would be, against Ox's index; before a push, the commits the remote lacks are checked against their parents, and the tree pushed. A refusal carries the gate's problems, by vault path, to a notice and to the Git panel, where each opens its file at its line. A refusal by a Git hook or by the remote (its `remote:` lines) is read back and listed the same way.
    - `ox-gate hook install`, `pre-commit`, `pre-push` and `pre-receive` (and `ox logbook hook`): the hooks Git runs, tested with `git commit`, `git push` and a bare server refusing a push.
    - CI jobs for GitHub Actions and Forgejo Actions (`crates/ox-logbook/ci/`), and the protected branch, the hooks and a server of one's own in the guide (`docs/src/logbook.md`).
    - Built differently: the plan was to check only the changed files in a range, to bring a 100-file push under 10 s. Measured, checking was 1.2 s of 12.7 s, and reading and indexing the 350,000 records most of the rest, so the gate still checks the resulting tree, as Hydrox's design asks, with records read and checked on every core and a copy of each regular expression for each thread (a shared one kept the threads waiting): 5.1 s on 16 threads, and 4.1 s for the whole working tree (was 10.7 s), holding 0.7 GB more while the threads read. Ox's own check before a commit does check only the changed files, against its index, as its checks on save do.
    - Built differently: reading history is a trait (`source::History`), with the `git` program behind it for hooks and CI and libgit2 behind it in Ox's library backend, so the gate before a push needs no `git` program. The server's hook, `pre-receive`, came now, since it was a few lines over the push's and lets the tests refuse a push as a remote would; the server itself is still not built (3.7).
    - Found while building: Ox's index had not always seen a file another program moved or changed when the commit's check ran, so a moved sealed entry looked like a duplicate ID; the index reads the commit's files of a logbook first.
  - **Step 11, signed commits, timestamps and Git LFS** (phase B, OX-164):
    - Timestamp tokens: sealing asks the logbook's RFC 3161 authorities, in order, for a token over the sealed file's SHA-256, kept once at `.logbook/timestamps/<ID>.tsr`; an entry sealed offline waits, and its token is asked for at the next commit in Ox's Git plugin, with `ox logbook timestamp`, or with the new command `logbook:timestamp`. The record bar shows *Timestamped … UTC*, with the authority in its tooltip, or *Not yet timestamped*. The gate checks each token added against its entry (LB703).
    - Signed commits: in a repository that holds a logbook, Ox signs with Git's signing key, else the user's SSH key, else the first key in ssh-agent, through both backends; `commit.gpgsign = false` turns it off, and the commit's summary says why one went unsigned. An unsigned commit is LB701, a warning.
    - `verify` (in Ox, `ox logbook verify` and `ox-gate verify`) checks each token's signature with `openssl` against the logbook's certificates, and in a Git repository the whole history: each commit's changes, as `--range` does, and its signature (LB704, a new rule, when one does not match its commit).
    - Git LFS: `ox logbook lfs` keeps the blob store in the repository; a commit of it is refused where Git LFS would not take it; a pointer in the store counts as a missing blob; the gate checks that each blob committed is the blob its name says. Checked by hand with `git-lfs` 3.7: a commit, a push to a bare repository, a clone without the blobs (LB601) and after `git lfs pull` (no problems).
    - Core 322 tests (10 new), `ox-logbook` 97 (13 new), UI 179 unit tests (2 new), 178 e2e checks (1 new: a local authority built on `openssl ts -reply`, out of reach and then back).
    - Checked in WebKitGTK, off screen with GDK keys (5 checks), against a local authority: a timestamped entry's bar and its tooltip, an entry sealed while the authority was out of reach (*Not yet timestamped*), and `logbook:timestamp` once it was back.
    - Built differently: the queue is derived, not a file (a sealed entry without a token, in a logbook with an authority); the authorities' CA certificates are kept beside the tokens, written once like them, so a clone can check its tokens unaided; signatures are checked with the `openssl` program, and the token's structure in Rust, so the gate needs no program; the library backend signs with SSH keys only, and re-signs the commits a rebase rewrites; `verify` checks that a signature matches its commit, not whose key made it (that is for allowed signers, and phase C); Git LFS works only with the `git` program, since libgit2 has none.
    - Found while running every suite: the test fixtures committed unsigned, so the gate's tests now met LB701; the fixtures sign with a throwaway key, and never reach the user's ssh-agent.
  - **Step 12, plate import** (phase B, OX-165):
    - `ox_logbook::import`: an instrument's export read as rows with the file's own row numbers (CSV and TSV; XLSX, XLS and ODS through `calamine`, behind the crate's `xlsx` feature, which Ox turns on and `ox-gate` leaves off); the header found as the best of the first 30 rows, below an instrument's title lines; columns mapped to the subject, the kind's measures and its result table's other columns by their names, with a mapping given winning and a column set aside never guessed; subjects found by ID or by label; each row checked against the kind's `results_row` and the gate's result rules, every problem named by row and column; the normalised table written as CSV.
    - In Ox: `logbook.import_preview` (writes nothing) and `logbook.import`, which makes the draft with its subjects, `results_table` and the file attached, refused while a problem stands unless its rows are left out, and then names them in the entry's text. `ox logbook import`, with `--dry-run` and `--skip-errors`; the Plate import view (`logbook:import`): each column with its first values and what it is taken as, to change, the problems, the rows as they would be imported, and the button that makes the entry and opens it.
    - Core 324 tests (2 new), `ox-logbook` 104 (7 new; 6 without the `xlsx` feature), `ox logbook`'s integration tests 14 (1 new), UI 183 unit tests (4 new), 179 e2e checks (1 new: a plate export with a title above its header, a sample by label and one by ID, one the logbook lacks, and a column mapped by hand).
    - Checked in headless Chrome at desktop and phone sizes, and in WebKitGTK, off screen with GDK keys and clicks (12 checks): the view opened from the palette, a file of the vault picked, the guessed columns and the header, the problem by row and column, a column set aside and taken again, the button kept off until the row is left out, and the entry made and opened with its table and file.
    - Built differently: TSV, XLS and ODS are read too, since `calamine` reads them all; the file read is attached to the entry beside the table it made, as where the values came from; a row with a problem stops the import unless the user leaves such rows out, rather than the import keeping what it can; a file whose values are separated by semicolons is read with decimal commas.
    - Found while building: the `csv` crate places a record that follows blank lines at the first blank line, so rows are numbered from where each record's text starts; `calamine` pads a sheet's rows to its widest, so trailing empty cells are dropped.
  - **Different from the plan** (listed in `architecture.md`, section 9):
    - the strict loader builds values from `yaml-rust2`'s events itself, with each value's line, rather than checking events before a second YAML library;
    - no `ulid` or `thiserror` crates;
    - kind files are a small format of the Logbook's own around JSON Schemas, and the schema of a record's whole frontmatter is generated from them;
    - path templates live in the config only;
    - timestamp tokens live in `.logbook/timestamps/<ID>.tsr`, not beside the entry;
    - `produces` and `produced_by` must agree in every tree the gate checks, rather than be added in one commit;
    - an entry is superseded by at most one sealed entry.
    - dates are ordered by the instant they name, entries at one instant by their ULID;
    - the log and the lineage follow `produces` as well as `derived_from`;
    - blobs are checked only where a store exists, and strictly only when sealing, so a clone without blobs validates.
    - an import attaches the file it read, and stops at a row with a problem unless such rows are left out (step 12).
- **Implemented (2026-12-15):** phases A and B, OX-139 to OX-165, in `memory/DESIGN_DOC.md`; phase C stays documented (3.8) for a proposal of its own. The parity rows in `docs/src/platforms.md` are *Yes* on the desktop and in the browser, and *No* on Android, as decided.
