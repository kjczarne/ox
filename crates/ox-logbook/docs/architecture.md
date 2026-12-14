# The Logbook's architecture

How the Logbook is built: the crate, what Ox adds around it, the gate's modes, the index, hooks
and agents' tools, and where each requirement is built and tested. `format-spec.md` is the file
format; Ox's proposal 15 (`memory/LOGBOOK.md`) is the plan and its decisions.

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
| `source` | Reading a logbook's files from a folder or from a Git commit (the `git` program) | 2 |
| `gate` | The checks: one file (Ox's check on save), a tree, a range of commits | 2 |
| `query` | The `Records` trait; `log`, `lineage` and `matrix` | 3 |
| `blobs` | The blob store; result-table checks | 3 |
| `describe` | Kinds in prose, for `ox logbook describe` and agents | 6 |
| `agents` | The Logbook's four MCP tools: names, input schemas, and their calls | 7 |
| `timestamps` | RFC 3161 requests and tokens; the offline queue | 11 |
| `import` | Plate import from CSV and XLSX (behind a feature, so `ox-gate` stays small) | 12 |
| `bin/ox-gate` | `validate`, `fmt`, `verify` and `hook` | 6 |

## 3. The gate

The gate checks files against `format-spec.md` and returns `Problem`s, each with a rule, a
path, and a line where one is known. It runs in three modes, with the same rules:

- **A file,** before Ox writes it (`Vault::commit`'s check): the new text, the text on disk (for
  sealed entries, locked keys and kind files), and the logbook's other records through
  `Records` (for references, duplicates and `produces`). A draft or an entity with errors is
  written anyway, with its problems shown. A change to a sealed entry, a locked key or a used
  kind file is refused, and so is sealing with errors.
- **A tree:** every record and kind file of a folder or a commit (`ox validate`,
  `ox-gate validate`).
- **A range** `old..new`: each commit against each of its parents for the rules about changes
  (LB303, LB401, LB402, LB409, LB501, LB504, LB701), with `git diff-tree`; then the final tree
  for every other rule. Files are read through the `git` program (`git cat-file --batch`), so
  hooks and CI need no index and no working tree.

A schema problem is reported under the rule for where it is (`format-spec.md`, section 13).

## 4. The `Records` trait and the queries (step 3)

```rust
pub trait Records {
    fn get(&self, id: &str) -> Option<RecordRow>;            // id, kind, type, status, date, path, label
    fn referring(&self, id: &str, keys: &[&str]) -> Vec<RefRow>; // who refers to `id`, by key
    fn results(&self, entry: &str) -> Vec<ResultRow>;
    fn of_kinds(&self, kinds: &[&str]) -> Vec<RecordRow>;
}
```

- **`log(id, depth, kinds)`** (FR-15): the entries whose subjects are the entity, or entities
  derived from it (`derived_from`, `produced_by`) to `depth`, newest first by `date`; drafts
  left out unless asked; superseded entries flagged.
- **`lineage(id, depth)`** (FR-6, FR-18): ancestors and descendants over `derived_from` and
  `produced_by`.
- **`matrix(kinds, measures, filter)`** (FR-16): entities by measures, each cell the latest
  value from a sealed entry that is not superseded.

Ox's index implements `Records`; so does a tree read by `source`, for `ox-gate` and tests.

## 5. The Logbook's tables in Ox's index (step 5)

In `.ox/index.sqlite`, beside Ox's full text, rebuilt by `ox index --rebuild`, and kept current
from Ox's file events:

```sql
CREATE TABLE lb_records(
  id TEXT PRIMARY KEY, logbook TEXT NOT NULL, path TEXT NOT NULL, kind TEXT NOT NULL,
  type TEXT NOT NULL,                 -- entity | entry
  status TEXT, date TEXT, label TEXT, identity_hash TEXT, hash TEXT NOT NULL);
CREATE TABLE lb_refs(
  src TEXT NOT NULL, key TEXT NOT NULL, dst TEXT NOT NULL, qualifier TEXT, ord INTEGER NOT NULL);
CREATE TABLE lb_results(
  entry TEXT NOT NULL, subject TEXT NOT NULL, measure TEXT NOT NULL, value TEXT NOT NULL,
  unit TEXT, qualifier TEXT, source TEXT NOT NULL,   -- inline | table
  ord INTEGER NOT NULL);
CREATE INDEX lb_refs_dst ON lb_refs(dst, key);
CREATE INDEX lb_results_subject ON lb_results(subject, measure);
```

A rebuild gives the same rows, sorted, as the updates that led to them (NFR-4).

## 6. Hooks and CI (phase B)

| Where | What |
| --- | --- |
| Ox's Git panel, before a commit | `fmt` on staged records; the gate on the staged tree |
| Ox's Git panel, before a push | `validate --range <remote>..HEAD` |
| `pre-commit` hook | `ox-gate hook pre-commit` (or `ox logbook hook pre-commit`) |
| `pre-push` hook | `ox-gate hook pre-push`, which reads Git's ref lines and checks each range |
| CI, required before a merge | `ox-gate validate --range "$BASE..$HEAD"` |
| A server, if one is ever wanted | `ox-gate hook pre-receive` |

## 7. Agents' tools (step 7)

Ox's own MCP tools serve records as notes: `read_note` (by ID once IDs are links), `search` and
`validate`. The Logbook adds four, offered when the plugin is on:

| Tool | Input | Output |
| --- | --- | --- |
| `logbook_log` | `{id, depth?, kinds?, drafts?}` | entries, newest first, with results |
| `logbook_matrix` | `{kinds?, measures?, filter?}` | rows of entities, columns of measures |
| `logbook_draft_entry` | `{kind, subjects, date?, label?, params?, results?, body?}` | the new draft's ID and path |
| `logbook_seal_entry` | `{id}` | the sealed entry, or its problems |

An agent's records are `recorded_by: {type: agent, agent, model, on_behalf_of}`, from MCP's
`clientInfo` and the user's name in the logbook. Agents never sign.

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
| OX-154 | Templates from a previous entry | FR-14 | `ox-core::logbook`, plugin | `ox_154_*` |
| OX-155 | Entity log | FR-15 | `query` | `ox_155_*` |
| OX-156 | Matrix | FR-16 | `query` | `ox_156_*` |
| OX-157 | Search | FR-17 | Ox's search | `ox_157_*` |
| OX-158 | Shared index | NFR-4 | `ox-core::logbook` | `ox_158_*` |
| OX-159 | Command line | FR-20, FR-24 | `ox-cli`, `ox-gate`, `describe` | `ox_159_*`, `crates/ox-cli/tests/` |
| OX-160 | Agents | FR-22, CR-8 | `agents`, `ox-core::mcp` | `ox_160_*` |
| OX-161 | The plugin | | `ui/src/plugins/logbook/` | unit and e2e |
| OX-162 | Blob store | CR-6, FR-26 | `blobs` | `ox_162_*` |
| OX-163 | Gate before commit and push, CI | CR-2, CR-3 | `gate`, hooks, Git plugin | `ox_163_*` |
| OX-164 | Signed commits and timestamps | CR-1, CR-4 | `timestamps`, `gate` | `ox_164_*` |
| OX-165 | Plate import | FR-13 | `import` | `ox_165_*` |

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
- **`produces` and `produced_by`** must agree in every tree the gate checks, rather than be
  added in the same commit: Ox's commands write both at once, and the rule holds for files
  edited by hand too.
- **A superseded entry** is superseded by at most one sealed entry: corrections form a chain,
  so the matrix's latest value is never ambiguous.
