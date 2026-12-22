# The Logbook's architecture

How the Logbook is built: the crate, what Ox adds around it, the gate's modes, the index, hooks
and agents' tools, and where each requirement is built and tested. `format-spec.md` is the file
format; Ox's P15 (`memory/proposals/P15-logbook.md`) is the plan and its decisions.

## 1. Layers

| Layer | What | Where |
| --- | --- | --- |
| The rules | Format, strict YAML, canonical writer, kinds, the gate, queries over a `Records` trait, blobs, timestamps. Nothing else from Ox | `crates/ox-logbook` |
| General Ox features | Links by ID, typed links in the frontmatter, checks on save, sealed notes and locked keys, rules for renames, moves and trashing, nested schema folders | `crates/ox-core`, `ui/` |
| The Logbook in Ox | Logbooks found by `.logbook/config.toml`, their protection, the Logbook's tables in Ox's index, RPC and MCP | `crates/ox-core/src/logbook.rs` |
| The plugin | Commands, record bar, log panel, matrix tab, code blocks, `sha256:` links | `ui/src/plugins/logbook/` |
| Command lines | `ox logbook …`, `ox validate [--range]` through `ox-core`; `ox-gate` on `ox-logbook` alone | `crates/ox-cli`, `crates/ox-logbook/src/bin/ox-gate.rs` |

`ox-logbook` depends on nothing else in Ox, and `ox-core` depends on it. The compiler keeps
Ox's leniency (Obsidian's YAML, kinds without versions, schemas by folder) out of the gate.

## 2. Modules of `ox-logbook`

| Module | What | Step |
| --- | --- | --- |
| `rules` | Every rule's code, name and severity; `Problem` | 1 |
| `yaml` | The strict loader: YAML 1.2 core schema, event by event, with each value's place | 1 |
| `frontmatter` | Splitting a note into frontmatter and body | 1 |
| `canon` | The canonical writer, and `format` (`ox logbook fmt`) | 1 |
| `id` | ULIDs and IDs | 1 |
| `hash` | `sha256:` addresses, canonical JSON, identity hashes | 1 |
| `config` | `.logbook/config.toml`, path templates | 1 |
| `kinds` | Kind files, the generated frontmatter schemas, validation | 1 |
| `packs` | The starter packs, and the files `init` writes | 1 |
| `record` | Finding and reading records; their references | 1 |
| `lib` (`Logbook`) | A logbook: its root, config and kinds; finding the logbook a file belongs to | 1 |
| `links` | Links in a record's body and frontmatter, for LB209 and LB210 | 2 |
| `tree` | The `Records` trait, what the gate and the queries ask of a logbook's records; `Tree`, its implementation in memory | 2 |
| `gate` | The checks: one record, one change, Ox's check on save and delete, a tree | 2 |
| `source` | Reading files from a folder or a Git commit (`History`: the `git` program, or Ox's libgit2); every logbook in them; a range of commits, what is staged, a push, a server's receiving end; `verify` over a folder and its whole history, with each commit's signature | 2, 10, 11 |
| `hooks` | Git hooks: installing `pre-commit` and `pre-push`, and running them and `pre-receive` | 10 |
| `pattern` | Regular expressions with a copy for each thread, so records are read on every core | 10 |
| `date` | RFC 3339 dates and the instants they name, for ordering across offsets | 3 |
| `query` | `log`, `lineage` and `matrix`, over `Records`; the matrix as CSV | 3 |
| `blobs` | The blob store; result tables read and checked against their kind; Git LFS pointers and attributes | 3, 11 |
| `make` | Making records: new, derived, sealed, superseding, with a blob attached; values from a command line | 6 |
| `describe` | Kinds in prose, for `ox logbook describe` and agents | 6 |
| `agents` | The Logbook's four MCP tools: names, input schemas, and their calls | 7 |
| `timestamps` | RFC 3161: requests, and tokens read with a small DER reader of its own (status, `SignedData`, `TSTInfo`, imprint, `messageDigest`); signatures checked with `openssl ts -verify` | 11 |
| `import` | Plate import: CSV and TSV read, and spreadsheets (XLSX, XLS, ODS, through `calamine`, behind the `xlsx` feature so `ox-gate` stays small); the header found, columns mapped by their names, subjects found by ID or label, each row checked, the result table written | 12 |
| `bin/ox-gate` | `validate`, `fmt` and `verify` (6); `hook` (10) | 6 |

## 3. The gate

The gate checks files against `format-spec.md` and returns `Problem`s, each with a rule, a
path, and a line where one is known. It runs in three modes, with the same rules:

- **A file,** before Ox writes it (`gate::check_save`, called from `Vault::commit`): the new
  text, the text on disk (for sealed entries, locked keys and kind files), and the logbook's
  other records through `Records` (for references, duplicates and `produces`). It returns a
  `Verdict`: the problems, whether the save is refused, and the canonical text to write
  instead. A draft or an entity with errors is written anyway, with its problems shown. A change
  to a sealed entry, a locked key, a used kind file or a timestamp token is refused, and so is
  sealing with errors. `gate::check_delete` does the same before a delete or a trash. Ordinary
  notes pass untouched.
- **A tree:** every record and kind file of a folder or a commit (`ox validate`,
  `ox-gate validate`).
- **A range** `old..new` (`source::check_range`, or `check_commits` over the commits reachable
  from a tip and from none of a list): each commit against each of its parents for the rules
  about changes (LB303, LB402, LB409, LB501, LB504, and LB701 in phase B), following a record
  that moved by its ID; then the final tree for every other rule, as Hydrox's gate validates
  "the resulting tree". History is read through the `History` trait: `GitProgram` runs the
  `git` program (`git ls-tree`, `git cat-file --batch`, `git diff-tree`, `git rev-list`), so
  hooks and CI need no index and no working tree; Ox implements it with libgit2, for its
  library backend. A problem from a commit says which commit. What is staged
  (`check_staged`, the `pre-commit` hook) is checked as a commit of the index's tree (`git
  write-tree`) against `HEAD`.
- **Every logbook:** a folder or a commit may hold several logbooks, and a file belongs to the
  nearest one above it (`source::roots`, `source::owner`). Problems are reported by path from
  the folder's or the repository's root.

A schema problem is reported under the rule for where it is (`format-spec.md`, section 13).

## 4. The `Records` trait and the queries

```rust
pub trait Records {
    fn get(&self, id: &str) -> Option<Row>;                     // id, path, kind, status, date, label, identity hash, tags, refs
    fn paths(&self, id: &str) -> Vec<String>;                   // every record with the ID (duplicates)
    fn referring(&self, id: &str, key: &str) -> Vec<Row>;       // who refers to `id` under `key`
    fn with_identity(&self, name: &str, hash: &str) -> Vec<Row>; // entities of a kind with one identity
    fn using_kind(&self, kind: &str) -> Option<Row>;            // whether a kind file is used
    fn resolves(&self, target: &str, from: &str) -> bool;       // a link's target, as Ox resolves it
    fn results(&self, entry: &str) -> Vec<ResultValue>;         // `results`, then the table's rows
    fn results_about(&self, subject: &str) -> Vec<ResultValue>; // every result about a subject
    fn of_kinds(&self, names: &[String]) -> Vec<Row>;           // the records of some kinds
}
```

The gate's checks ask only the first six (step 2); the queries add the last three (step 3).
A result table's rows reach `results` once something has read the table: `Tree::add_results`
in memory, the index in Ox (step 5).

- **`log(id, {depth, kinds, drafts})`** (FR-15): the entries about the entity and, to `depth`
  generations, about what came from it: entities `derived_from` it, and entities an entry
  about it `produces`. Newest first by the instant `date` names, whatever its offset; each
  item says which entity it is about (`via`), at which generation, what supersedes it, and
  its results. Drafts are left out unless asked; superseded entries are flagged, not hidden.
  Asked of an entry, it is an error.
- **`lineage(id, depth)`** (FR-6, FR-18): ancestors (negative generations) and descendants
  (positive), over `derived_from` and `produced_by`, with the entries that produced them and
  each reference as an edge (`from`, `to`, `key`, the relation as `qualifier`).
- **`matrix({entity_kinds, entry_kinds, measures, tag})`** (FR-16): entities by measures,
  each cell the latest value from a sealed entry that nothing supersedes, with its unit,
  qualifier, entry and date. Columns are the measures asked for, or else every measure with a
  value; entities without a value are left out. `Matrix::to_csv` writes it with units in the
  header and qualifiers before values (`<0.1`).

Ox's index implements `Records`; so does a tree read by `source`, for `ox-gate` and tests.

## 4a. The blob store and result tables

`.logbook/blobs/sha256/aa/bb/<hex>`, git-ignored, files named by the SHA-256 of their bytes
(CR-6, FR-26). `Store::put` and `put_file` (streamed) write a file once, read-only: a temporary
file is hard-linked into place (never over an existing file), so a blob already there is kept. An entry's `results_table`
names a CSV blob; the table is read with the `csv` crate and each row checked against the
kind's `results_row` (LB408, at most 20 rows reported). The gate checks blobs only where a
store exists, so a fresh clone without blobs still validates:

- **A draft:** a missing blob is a warning (LB601); a table that is there is checked.
- **Sealing:** the blob must be there (LB601 as an error), match its hash (LB602), and the
  table must be valid; otherwise the seal is refused.
- **`check_tree_with(store)`** and `ox logbook verify`: every blob a record names is re-hashed.

## 5. The Logbook's tables in Ox's index (step 5)

`crates/ox-core/src/logbook.rs` finds the logbooks and keeps their tables;
`logbook/index.rs` holds the tables and answers `Records` from them.

- **Logbooks** are the vault's root and every indexed folder that holds `.logbook/config.toml`,
  looked for when the vault opens, in new folders when folders come, go or are renamed, and
  in every folder again when a logbook's config or kinds change. A file belongs to the
  nearest one above it (`Vault::logbook_of`).
- **The tables** are in `.ox/index.sqlite`, beside Ox's full text, on a connection of their
  own, with their layout's version under its own key in `meta`. Paths are the vault's;
  `logbook` is the logbook's folder ("" for the vault's root).

```sql
CREATE TABLE lb_files(path TEXT PRIMARY KEY, logbook TEXT NOT NULL, hash TEXT NOT NULL);
CREATE TABLE lb_records(
  path TEXT PRIMARY KEY, logbook TEXT NOT NULL, id TEXT NOT NULL, kind TEXT NOT NULL,
  kind_name TEXT NOT NULL, status TEXT, date TEXT, label TEXT, identity_hash TEXT,
  hash TEXT NOT NULL, tags TEXT NOT NULL,              -- tags as JSON
  results_table TEXT, table_read INTEGER NOT NULL);    -- the table's blob, and whether it was read
CREATE TABLE lb_refs(
  src TEXT NOT NULL, ord INTEGER NOT NULL, key TEXT NOT NULL, dst TEXT NOT NULL,
  qualifier TEXT, pointer TEXT NOT NULL, PRIMARY KEY (src, ord));
CREATE TABLE lb_results(
  entry_path TEXT NOT NULL, ord INTEGER NOT NULL, entry TEXT NOT NULL, subject TEXT NOT NULL,
  measure TEXT NOT NULL, value TEXT NOT NULL,          -- value as JSON
  unit TEXT, qualifier TEXT, source TEXT NOT NULL,     -- inline | table
  PRIMARY KEY (entry_path, ord));
-- and indexes on (logbook, id), (logbook, kind_name, identity_hash), (dst, key), (entry),
-- (subject, measure) and the tables' blobs
```

- **Kept current** as the full text is: every file event in a logbook marks its path, and the
  marks are applied before the listeners hear of the event, or, when the tables are busy,
  before their next answer. A file is read again only when Ox's hash of it, or its logbook,
  changed. `lb_files` holds every Markdown file in a logbook, records or not, so a note is not
  parsed again on every open.
- **Built** the first time something asks (the gate, a query, `ox index`), and in the
  background when `ox serve` or the desktop app starts. Opening compares each file's hash with
  `lb_files`, reads the changed files in parallel and writes them in one transaction.
- **A result table** is read when its entry is, if its blob is in the store. A blob that
  arrives later (a watched file under `.logbook/`, or found at the next open through
  `table_read`) brings its entries' rows in.
- **A cache:** damaged tables, or a layout of another version, are made anew; tables the
  file can't hold are kept in memory; deleting the file (`ox index --rebuild`, or Ox's own
  repair of its full text) rebuilds them.
- **`Records`** for one logbook is a `View` over the tables, with paths relative to the
  logbook, in the order `Tree` gives. `resolves` asks Ox's own link resolver.
- **Without the vault** (step 6): `ox logbook`'s questions (list, log, lineage, matrix,
  describe, verify), when no Ox is running, open the tables alone (`Tables`): the vault's
  files are listed as Ox's scan lists them, those in a logbook hashed, and only the changed
  ones read. Every note is not parsed, and no link is resolved, which no question asks. Both
  an open vault and `Tables` are a `Reader`, and the questions are written once over it
  (`crates/ox-core/src/logbook/ops.rs`).
- **Tests:** the tables answer every `Records` question, and the log, lineage and matrix, as a
  `Tree` read from the same files does; after edits, a new record, a rename, a file to the
  trash, changes from outside and a late blob, a rebuild gives the same rows (NFR-4).
- **Measured** (release build, a logbook of small entity records, one machine): Ox opens a
  vault of 100,000 records in 0.3 s, builds the tables in 1.0 s and opens them again in 0.06 s
  (`cargo test --release -p ox-core --lib ox_158_timing -- --ignored --nocapture`, with
  `OX_LB_RECORDS`).
- **Measured at Hydrox's targets** (step 6; release build; 20,000 VHHs, 80,000 lots derived
  from them and 250,000 sealed BLI entries, 350,000 files):

  | What | Time | Memory |
  | --- | --- | --- |
  | `ox index`, first: Ox's scan, the full text and the Logbook's tables | 8.2 s (tables 3.7 s) | 2.7 GB |
  | `ox index` again | 2.3 s (tables 0.3 s) | 2.3 GB |
  | `ox logbook log`, `lineage` or `list`, no Ox running | 0.67 s | 0.27 GB |
  | The same through a running Ox | 0.03–0.04 s (0.37 s the first time) | |
  | `ox logbook matrix` of 80,000 lots | 2.2 s (10.3 s before step 8) | 0.94 GB |
  | The same through a running Ox | 2.5 s | |
  | The matrix view, from a filter changed to the rows shown | 4.2 s | 0.2 GB of the page's heap |
  | `ox serve` opening the vault | 1.0 s | 3.0 GB held |
  | `ox-gate validate`, the working tree | 10.7 s (step 10: 4.1 s) | 3.1 GB (3.8 GB) |
  | `ox-gate validate --range` over a commit of 100 entries | 12.7 s (step 10: 5.1 s) | 3.2 GB (3.9 GB) |
  | `ox-gate hook pre-commit` over 100 staged files (step 10) | 5.2 s | 3.9 GB |

  An entity's log meets Hydrox's NFR-3 (under 500 ms) and the rebuild its NFR-4 (under 10
  minutes). The gate over a 100-file push took 12.7 s, over NFR-3's 10 s. Step 10 measured
  where: reading the 350,000 files through `git cat-file` took 1.4 s, parsing them 7 s,
  indexing them 1.2 s, and checking them all 1.2 s. Checking only the changed files would have
  saved little, and the gate checks the resulting tree, as Hydrox's design asks. So records
  are now parsed, indexed and checked on every core (`tree::in_parallel`), with a copy of each
  regular expression for each thread (`pattern`), since a shared one kept the threads
  waiting: 5.1 s on 16 threads, holding 0.7 GB more while the threads read. Ox holds 3 GB for 350,000 notes, which a lighter index of
  records would reduce (section 5 of the proposal's risks). The matrix asked the
  tables once per entity and entry; since step 8 it asks for the sealed results about a kind's
  entities in one query (`Records::sealed_results_about`), and a record's references for a
  whole query at once. Its answer for 80,000 lots is 73 MB as `--json` prints it, each row
  with its entity's record; the view draws the first 500 rows, since drawing all of them took
  minutes.

## 6. Hooks and CI (step 10)

| Where | What |
| --- | --- |
| Ox's Git panel, before a commit | Changed drafts and entities into canonical form through the save path; then each changed file of a logbook checked as a save of it over its last commit would be (`gate::check_save`, `check_delete`, and `check_change` for a record that moved), against Ox's index (`ox-core/src/git/gate.rs`). The index reads the files first, since another program may have changed them |
| Ox's Git panel, before a push | `check_commits` from `HEAD`, hiding the upstream (or, without one, every remote-tracking branch), through the backend's `History`: the `git` program, or libgit2 |
| `pre-commit` hook | `ox-gate hook pre-commit` (or `ox logbook hook pre-commit`): `check_staged` |
| `pre-push` hook | `ox-gate hook pre-push`: reads Git's ref lines and checks each pushed ref's commits the remote lacks (`check_push`) |
| CI, required before a merge | `ox-gate validate --range "$BASE..$HEAD"` (`ci/github-actions.yml`, `ci/forgejo-actions.yml`) |
| A server of one's own | `ox-gate hook pre-receive` (`check_receive`), with `receive.denyNonFastForwards` and `receive.denyDeletes` |

`ox-gate hook install` writes the `pre-commit` and `pre-push` hooks, marked as the gate's, and
never replaces a hook that is not. A hook prints problems as `ox-gate validate` does, then a
line saying what is refused; `Problem::from_line` reads them back, with Git's `remote: ` before
them, so Ox lists a hook's or a remote's refusal by rule in the Git panel as it lists its own.

## 6a. Timestamps, signatures and Git LFS (step 11)

| Where | What |
| --- | --- |
| Sealing (`logbook.seal`) | After the file is written, the core asks the logbook's authorities in order (`ox-core/src/logbook/timestamps.rs`, `ureq`, 5 s to connect, 20 s in all). An answer is kept only if `timestamps::check_answer` passes (status, imprint, our nonce) and `openssl` verifies it against the logbook's certificates; then it is written once (`create_new`) and synced. A failure leaves the entry waiting, and says why |
| The queue | Derived, never stored: the sealed entries of a logbook with an authority that have no token (`Vault::logbook_waiting`). `ox logbook timestamp`, the `logbook:timestamp` command and each commit ask for them; the first authority out of reach ends the round, so an offline commit is not slowed once a request has failed |
| A commit in the Git plugin | Waiting tokens first, then the LFS guard (`git::gate::lfs_ready`), then the gate, then the commit, signed (`git::sign`). Its summary notes what was timestamped, what still waits, and why a commit went unsigned |
| Signing | `sign::signer`: Git's `user.signingkey` and `gpg.format`; else an SSH public key in `~/.ssh`; else the first key in ssh-agent (`key::…`). The `git` program backend passes `-c commit.gpgsign=true` with them to commit, rebase and merge; the libgit2 backend builds the commit buffer, signs it with `ssh-keygen -Y sign -n git`, and writes it with `commit_signed`, re-signing what a rebase rewrote (`sign_ahead`) |
| The gate | Tokens added in a commit, or staged, are checked against their entries (`source::check_token`, LB703); a commit that touches a logbook unsigned is LB701; a blob file added or changed must be the blob its name says, as a pointer or as bytes (LB602) |
| `verify` | `source::verify_dir`: the folder's checks, tokens' signatures with `openssl` in parallel, and, in a Git repository, `verify_history`: every commit from the start, as `--range` checks them, and `git log --format=%G?` over the signed ones, in parallel chunks, with an empty allowed-signers file so a sound SSH signature by any key is `U` |
| Git LFS | `ox logbook lfs` writes `.logbook/.gitattributes` and takes `blobs/` out of `.logbook/.gitignore`. A pointer in the store counts as missing (`blobs::is_pointer_file`). Ox refuses to commit blobs the library backend would store whole, and, with the `git` program, those Git LFS is not set up to take (`filter.lfs.process` or `filter.lfs.clean` unset) |

## 6b. Plate import (step 12)

An instrument's export becomes a draft entry in two calls, which `ox logbook import` and the
Plate import view both make:

| Step | Where | What |
| --- | --- | --- |
| Read | `import::read` | The file's sheets as rows of text, each with its row number as the file has it. CSV: a BOM dropped, UTF-8 or refused, the delimiter the most common of `,` `;` and tab (`;` means decimal commas). A spreadsheet's numbers without a trailing `.0`, its dates in ISO 8601 (`2026-11-20`) |
| Map | `import::preview` | The sheet, then the header: the best of the first 30 rows by the names it matches. A `Mapping` given by the user, with what it leaves out guessed from the columns' names (`KD (nM)` is the measure KD); a column in `ignore` is never guessed |
| Check | `import::preview` | Each row's subject found by ID, or by label (case aside, refused when two entities share it), of a kind the entry allows; its role; each value a number, with a qualifier (`<0.1`); then the kind's `results_row` and the gate's result rules. Each problem names its row of the file and its column |
| Preview | `logbook.import_preview` | The mapping used, each column's first values, the subjects, the first 200 rows of the table, the problems and notes. Writes nothing |
| Make | `logbook.import` | Refused while a problem stands, unless `skip` leaves out its rows. The table (`results.csv`) and the file itself go to the blob store; the draft is made by `make::new_record` with its subjects, `results_table` and the attachment, and written as any record is |

## 7. Agents' tools (step 7)

Ox's own MCP tools serve records as notes: `read_note` (by ID, since IDs are links), `search`
and `validate`. The Logbook adds five, named and described in `agents.rs` here and answered in
`ox-core`'s `logbook/agents.rs`. They are offered while the plugin is on (`[plugins.logbook]
enabled`, default true) and the vault has a logbook; `at` names the logbook where there are more.

| Tool | Input | Output |
| --- | --- | --- |
| `logbook_describe` | `{kind?, at?}` | the kinds in prose, as `ox logbook describe` |
| `logbook_log` | `{id, depth?, kinds?, drafts?}` | the entries, newest first, one line each |
| `logbook_matrix` | `{kinds?, entry_kinds?, measures?, tag?, at?}` | CSV: rows of entities, columns of measures |
| `logbook_draft_entry` | `{kind, subjects, results?, date?, label?, params?, body?, model?, at?}` | the draft's ID and path, and its problems |
| `logbook_seal_entry` | `{id}` | the sealed entry, or why it was refused |

Answers are text for the model, not JSON: a refusal carries its problems, with their codes.

Who records:

- An agent's records are `recorded_by: {type: agent, agent, model, on_behalf_of}`. `agent` is
  the name the MCP client gave in `initialize` (or the bridge's `x-ox-agent`), `model` the
  draft tool's `model` argument (`unknown` when missing or blank: MCP's `clientInfo` names the
  client, not its model), and `on_behalf_of` the user as `ox logbook` names them.
- `logbook_draft_entry` drafts entry kinds only; an entity kind is refused with a pointer to
  `ox logbook new`, since a new entity is the user's to make.
- `write_note` on a record in a logbook goes through `may_write`: a new record, or one whose
  `recorded_by` changes, must say `type: agent` with the caller's own name. Every other rule is
  the gate's, as for any writer.
- `ox/logbook`, the way `ox logbook` reaches a running Ox, answers an agent's reads (`list`,
  `log`, `lineage`, `matrix`, `describe`, `verify`) and refuses its writes, which would record
  in the user's name.
- Agents never sign (phase B).

## 7a. The plugin (step 8)

The Logbook plugin is `ui/src/plugins/logbook/`, built on Ox's public plugin API as every
built-in plugin is. Its logic without a DOM is `model.ts`, tested in
`ui/test/unit/logbook.test.ts`; what a user sees is checked in `ui/test/e2e.mjs`.

| File | What |
| --- | --- |
| `index.tsx` | The plugin: its setting, and what it registers |
| `bar.tsx` | The record bar: a CodeMirror top panel (`registerEditorExtension`), asked of the core when the editor opens and when the index changes |
| `panel.tsx` | The Log panel (`registerPanel`) |
| `blocks.tsx` | The `logbook` and `logbook-matrix` blocks (`registerRenderer`) and the matrix view, `ox:logbook-matrix` (`registerView`) |
| `import.tsx` | The Plate import view, `ox:logbook-import` (`registerView`) |
| `views.tsx` | What those share: the log, the matrix table, the bar's contents, the blob modal |
| `commands.ts` | The commands (`registerCommand`) |

It asks the core through `logbook.*` RPC methods, the same ones `ox logbook` calls:
`list`, `describe` (`json`), `log`, `matrix`, `new`, `derive`, `seal`, `supersede`,
`attach`, `timestamp`, `import_preview` and `import` (section 6b), and five for the editor:

| Method | Answers |
| --- | --- |
| `logbook.bar` `{path}` | The record at `path`: ID, kind and its title, type, label, status (`superseded` once a sealed entry supersedes it, with that entry), the entry it corrects, problems counted, blobs, an entity's identity, a sealed entry's token (its time and authority, or that it waits). `null` for a note that is no record |
| `logbook.note_log` `{path, depth?}` | The notes that link to `path` from their frontmatter, and to `depth` the notes that link to those, newest first |
| `logbook.blob` `{address, from}` | A blob of the store: whether it is there, its size, what a record calls it, and its text if it is text up to 512 KiB |
| `logbook.packs` | The starter packs, for `init` |
| `logbook.last` `{kind, at?}` | The newest record of a kind, by date: what a new entry may start from (OX-154; `new` takes it as `from`, and copies its `params` and `protocol`) |

`new` and `supersede` take `fields` as well as `set`: `KEY=VALUE` with the value in YAML, as
`--set` takes them, so a prompt's line goes to the core as typed.

## 8. Requirements, modules and tests

Test names carry the requirement they cover, so `cargo test ox_148` runs the strictness
tests. Hydrox's IDs are those of its design document.

| ID | What | Hydrox's | Built in | Tests |
| --- | --- | --- | --- | --- |
| OX-139 | Links by ID | | `ox-core` (index, links) | `ox_139_*` |
| OX-140 | Frontmatter links, typed | | `ox-core` (parse, index, graph), UI | `ox_140_*`, e2e |
| OX-141 | Checks on save | | `ox-core::vault` | `ox_141_*` |
| OX-142 | Sealed notes and locked keys | | `ox-core`, UI | `ox_142_*`, e2e |
| OX-143 | Rename, move and trash rules | | `ox-core::vault` | `ox_143_*`, e2e |
| OX-144 | Nested schema folders | | `ox-core::schema` | `ox_144_*` |
| OX-145 | Logbooks, config, discovery | FR-27 | `config`, `record`, `lib` | `ox_145_*` |
| OX-146 | Kinds | FR-1, FR-2 | `kinds`, `gate` | `ox_146_*` |
| OX-147 | Starter packs | FR-3 | `packs` | `ox_147_*` |
| OX-148 | Strict YAML and canonical form | NFR-5, NFR-6 | `yaml`, `canon`, `rules` | `ox_148_*` |
| OX-149 | Entities | FR-4, FR-5, FR-7 | `id`, `hash`, `gate` | `ox_149_*` |
| OX-150 | Lineage | FR-6, FR-18 | `record`, `query` | `ox_150_*` |
| OX-151 | Entries | FR-8, FR-10 | `gate` | `ox_151_*` |
| OX-152 | Lifecycle and supersede | FR-9, FR-11 | `gate` | `ox_152_*` |
| OX-153 | Result tables | FR-12 | `kinds`, `blobs`, `gate` | `ox_153_*` |
| OX-154 | Templates from a previous entry | FR-14 | `ox-core::logbook` (`new` with `from`, `logbook.last`), plugin | `ox_154_*` |
| OX-155 | Entity log | FR-15 | `query` | `ox_155_*` |
| OX-156 | Matrix | FR-16 | `query` | `ox_156_*` |
| OX-157 | Search | FR-17 | Ox's search | `ox_157_*` |
| OX-158 | Shared index | NFR-4 | `ox-core::logbook` | `ox_158_*` |
| OX-159 | Command line | FR-20, FR-24 | `ox-cli`, `ox-gate`, `describe` | `ox_159_*`, `crates/ox-cli/tests/` |
| OX-160 | Agents | FR-22, CR-8 | `agents`, `ox-core::mcp` | `ox_160_*` |
| OX-161 | The plugin | | `ui/src/plugins/logbook/` | unit and e2e |
| OX-162 | Blob store | CR-6, FR-26 | `blobs` | `ox_162_*` |
| OX-163 | Gate before commit and push, CI | CR-2, CR-3 | `gate`, hooks, Git plugin | `ox_163_*` |
| OX-164 | Signed commits and timestamps | CR-1, CR-4 | `timestamps`, `source`, `blobs`; `ox-core::logbook::timestamps`, `ox-core::git::sign` | `ox_164_*` |
| OX-165 | Plate import | FR-13 | `import`; `ox-core::logbook::import`, `ox-cli`, plugin | `ox_165_*`, unit and e2e |

Not built, as decided: Hydrox's REST API (FR-21) and web UI (FR-23, NFR-9), whose place Ox and
`ox` take; its server, ingest log and hooks on a server (CR-1 and CR-2 as written), replaced by
signed commits, tokens and a protected branch; its accounts and signatures (CR-7 to CR-9, phase
C); kind plugins (FR-19); webhooks (FR-25); Parquet.

## 9. Choices made in building

Where the code settles what the proposal left open, or departs from it:

- **The YAML loader** is `yaml-rust2`'s event parser, and builds the values itself: one pass
  refuses what NFR-5 refuses and records each value's line. No second YAML library.
- **IDs** are minted with `getrandom` and the clock, without the `ulid` crate, and errors are
  `Problem`s, without `thiserror`: two dependencies fewer than the proposal's list.
- **Kind files** are the Logbook's own small format around JSON Schemas (section 9 of the
  spec), not whole-frontmatter schemas: the keys every record has are generated, so a kind
  file holds only what varies. Ox reads the generated schema, so completion and hover work as
  for `.ox/schemas/`.
- **Path templates** live in the config only (`[paths.kinds]`), not also in kind files.
- **Timestamp tokens** live at `.logbook/timestamps/<ID>.tsr`, not beside the entry: the
  content tree stays the users', a moved entry needs no token moved with it, and the gate's
  write-once rule for `.logbook/` covers them.
- **The queue is derived** (step 11), not a file: a sealed entry without a token, in a logbook
  that names an authority, is waiting. A file would be one more thing to keep in step, and to
  conflict in Git.
- **The authorities' certificates are kept beside the tokens** (`.logbook/timestamps/*.pem`),
  written once by the same rule, so the logbook carries what it takes to check it, and a clone
  checks the tokens without asking anyone.
- **Signatures are checked with the `openssl` program,** not a Rust crate: CMS signature and
  chain checks are where a hand-written check goes wrong, and `openssl ts -verify` is the
  reference. The structure (status, imprint, `messageDigest`) is read in Rust, so the gate
  checks a token with no program beside it.
- **The library backend signs with SSH keys only,** with `ssh-keygen`, and re-signs the
  commits a rebase rewrote, since libgit2's rebase writes them unsigned. A GPG key needs the
  `git` program backend.
- **`verify` ignores the repository's allowed signers:** it checks that each signature is
  sound, which needs no list of keys; who may sign is for Git's own tools, and for phase C.
- **Blobs go through Git LFS only with the `git` program:** libgit2 has no LFS filter, so a
  commit of the store through it would put whole blobs in the history. It is refused, not
  done.
- **An import attaches the file it read** (step 12), beside the table it made: the table is
  the entry's results, and the file is where they came from, so a sealed entry can be checked
  against the instrument's own output.
- **Columns are guessed by name, and the guess is shown, never applied silently:** the preview
  says what each column is taken as, and a mapping given wins. A column set aside stays unused,
  so the next guess does not take it back.
- **A row with a problem stops the import** unless the user leaves such rows out, and then the
  entry's text names the file's rows left out: nothing is dropped without a record of it.
- **Spreadsheets are read with `calamine`,** pure Rust, behind the `xlsx` feature: Ox turns it
  on, and `ox-gate`, which never imports, stays without it.
- **`produces` and `produced_by`** must agree in every tree the gate checks, rather than be
  added in the same commit: Ox's commands write both at once, and the rule holds for files
  edited by hand too.
- **A superseded entry** is superseded by at most one sealed entry: corrections form a chain,
  so the matrix's latest value is never ambiguous.
- **Dates are ordered by the instant they name** (`date`), not as text: `2026-11-20T14:30:00-05:00`
  comes after `2026-11-20T09:00:00Z`. Entries at the same instant are ordered by their ID's
  ULID. No date crate: the arithmetic is a dozen lines.
- **An entity's log and lineage reach entities an entry produced** (`produces`), as well as
  those derived from it: `derived_from` and `produced_by` say the same thing from two sides,
  and either is enough to follow.
- **The matrix's columns** are the measures with a value that counts: a measure whose only
  values were superseded makes no empty column.
- **Blobs are checked where a store exists**, and strictly only when sealing: blobs are not in
  Git, so a clone without them must still validate (section 4a).
- **The index's tables are keyed by path,** not by ID as first drawn: a file is what changes,
  and two records with one ID (which the gate refuses) must still both be held until one is
  fixed. `kind_name` is stored beside `kind` for the questions by kind; the drawn `type`
  column is left out, since the kind says it.
- **Links that climb (`../`) are read from the linking file's folder,** in `Tree` as in Ox.
  `Tree` read them from the logbook's root before; comparing it with Ox's index found the
  difference.
- **The test fixtures** (`testing.rs`, an invented `biologics` logbook) are public behind the
  `testing` feature, so Ox's tests of its index use the same logbook.
- **The guard came with the command line** (step 6), not with step 7: `ox logbook` writes
  through Ox's save path, so its writes are checked by the same rules as the editor's from the
  first. The guard is registered for every vault, and covers files in a logbook only
  (`crates/ox-core/src/logbook/guard.rs`).
- **A sealed entry may move within its logbook, not out of it:** a move out would lose it
  from the logbook as trashing would, so guards gained `check_move`.
- **Who recorded it** is the person's name in Git (`user.name`, through `.mailmap`), as in
  Ox's authorship, or `--user`. There is no list of a logbook's users.
- **`ox logbook` reaches a running Ox through its MCP endpoint,** with one method,
  `ox/logbook`, that carries any `logbook.*` RPC method and answers as the RPC does. Without a
  running Ox it opens the vault and calls the same functions.
- **The Logbook's own files are not written through Ox's save path:** `.logbook/` is hidden,
  and Ox writes no hidden file but its own. `init` writes them directly, and the gate checks
  them when they are committed. `init` also writes `.ox/.gitignore` (the block `ox gitignore`
  keeps), so the `git` program leaves out Ox's index as Ox's Git panel does; two clones would
  otherwise conflict over it.
- **A duplicate identity is refused by `new` and `derive`,** naming the entity that has it, as
  Hydrox's acceptance list asks. The editor still saves a draft with that problem, shown as an
  error, so typing is never lost.
- **`derive` refuses a relation its kind does not list,** rather than writing a record with
  the problem.
- **`attach` came in step 6,** not with step 7's RPC methods, so the blob store's acceptance
  tests go through the command line. A file comes as its bytes or as a path in the vault,
  never as a path outside it, so an agent reaches no file it could not read already.
- **A record's frontmatter follows its kind, not Ox's schemas:** a guard that owns a note's
  frontmatter (`Guard::owns_frontmatter`) turns off Ox's schema check for it, so a record's
  `kind` does not ask `.ox/schemas/` for a schema.
- **`ox-gate`'s tests are in `crates/ox-logbook/tests/`,** beside the program; the acceptance
  tests through `ox` are in `crates/ox-cli/tests/logbook.rs`.
- **`referring` goes from the references to the records:** SQLite chose to read every record
  of the logbook for it, by the index that starts with the logbook, and the matrix asks it once
  an entry: the matrix of 80,000 lots took over ten minutes. A `CROSS JOIN` fixes the order.
- **Property edits on a record go through the Logbook's writer** (step 7): Ox's property
  writer (`note.set_property`, used by a Bases cell and by the alias button of a refused
  rename) asks the guards first (`Guard::set_property`), so a record stays canonical, with
  timestamps quoted, and a locked key or a sealed entry is refused as any write is. Ordinary
  notes keep Ox's own writer, in Obsidian's style.
- **The person recording** is `--user`, else the plugin's `user`, else the name in Git; the
  plugin's `enabled` turns off the agents' tools only, never the rules. `user` is a setting of
  the device (`config::DEVICE_KEYS`), not of the vault: a vault shared by several people would
  otherwise record them all under one name.
- **Agents' tools answer in text,** and the model they record comes from the tool's argument:
  MCP's `clientInfo` names the client (`claude-code`), not the model behind it.
- **A refusal by the logbook itself** (a sealed entry moved out or trashed) is shown as the
  refused renames are: a notice that stays, not an error from the command.
- **The record bar is the plugin's, and the sealed banner Ox's** (step 8): the banner says why a
  note is read-only, which holds with the plugin off, so it stays where step 4 put it; the bar
  says what the record is, and comes and goes with the plugin.
- **The matrix view draws a page** (step 8): its first 500 rows, with how many there are, and
  Copy CSV for all of them. The view and the blocks ask the core again when notes change, but
  only one question at a time: notes saved while a large matrix is answered ask once more
  after it.
- **Links to blobs are `sha256:` links,** opened by the plugin: the plugin API gained
  `registerUrlHandler(scheme, open)`, which the editor and the reading view ask before handing
  a link with a scheme to the browser. A link in a note outside any logbook finds the blob in
  the logbook whose store has it, and its name in a record that lists it.
- **A new entity whose identity has an error is refused,** as a duplicate is, rather than made
  with its problem as steps 3 and 6 did: the identity is locked from the start, so such an
  entity could never be put right. What it is derived from and produced by are checked once
  written, since the entry that produces it lists it only after.
- **An entity's identity is asked for as one line of YAML** (`{batch: B12}`), from a skeleton of
  the kind's required keys; a derived entity's starts from its parent's. `recorded_by` went
  into the index's tables (schema version 2), so the log says who recorded each entry.
- **Records' links need no setting** (step 9): in a vault with a logbook, `id` is the ID key
  unless `[links] id_key` names another, and the references (`record::REF_KEYS`) join
  `[links] property_keys` (`logbook::links_with_logbooks`, applied whenever logbooks are looked
  for and when the configuration changes). Before, a link by ID to a renamed record broke and
  an entity's backlinks lacked its entries, unless the vault set both keys, as the e2e vault
  does; the check in WebKitGTK, on a vault without them, found it. A record's title, for the
  switcher, completion and links by ID, is its `label`.
- **FR-17 is Ox's search** (step 9): `ox_157` finds a record by its ID, label, tag, kind, a
  field (`id=`, `label=`, `kind=`), its body's text and its identity hash, which full-text
  search finds in the frontmatter.
