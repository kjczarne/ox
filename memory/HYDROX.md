---
aliases:
  - Ox and Hydrox
tags:
  - ox
  - proposals
  - hydrox
created: 2026-12-09
updated: 2026-12-09
status: proposed
---

# Ox and Hydrox: Building the Ledger, and Ox as Its Editor

Proposal 15. Proposed on 2026-12-09, from the user's request: "Prepare another proposal on how to build and integrate Hydrox into the tool." The reference is Hydrox's own design document, kept outside this repository and here called *Hydrox's design*.

Hydrox is a ledger of auditable entities:
- things with permanent IDs, and the experiments done to them;
- each record is a Markdown file with YAML frontmatter, in a Git repository;
- a validation gate checks every write, and an index can be rebuilt from the files at any time.

Hydrox's design makes it a Python project of its own, with Ox as one client among several, calling `hydrox fmt` and `hydrox validate` on save (OX-41–46 here). This proposal recommends a different route:

- **Hydrox's core is written in Rust,** as crates in Ox's workspace: `hydrox-core` and the `hydrox` binary.
- **Ox links the core in-process.** The rule engine that checks a push on the server is the one that checks a save in Ox, on the desktop, in the browser and on Android.
- **Hydrox keeps its own identity:** its own crates, invariants, requirement IDs and command line. Its core never depends on Ox's, so it can move to a repository of its own later.

The work comes in three phases:
- **A, a ledger in a folder:** the format, the gate's rules, the index, the command line, and Ox as the editor.
- **B, a shared server:** the gate as Git hooks, the ingest log, a REST and MCP server, and plate import.
- **C, people and signatures:** accounts, e-signatures, and a web UI for bench scientists. It is outlined here, and gets a proposal of its own once B is built.

Nothing is built until the user says to start. All decisions are open (section 1).

## 1. Decisions

All open, each with a recommendation:

| Question | Recommendation |
| --- | --- |
| The language of Hydrox's core | **Rust,** not the Python of Hydrox's design. Ox already has most of what the core needs in Rust (JSON Schema 2020-12, YAML, SQLite, Git, MCP). One engine in one language means Ox's checks on save can never disagree with the gate's, and it runs on Android, where Python does not. Hydrox's reasons for Python (one rule engine, scriptable by scientists) are met by the one Rust engine, its command line, and later its REST API. Python bindings (PyO3) can come if scientists want to script against the core directly. |
| Where the code lives | **In Ox's repository,** as `crates/hydrox-core`, `crates/hydrox-cli` (the `hydrox` binary) and, in phase B, `crates/hydrox-server`. `hydrox-core` depends on nothing in Ox, and `ox-core` depends on it, so Hydrox can move to its own repository later. The empty `~/repos/hydrox` folder is not used. |
| Hydrox's requirements | **Copied into the repository** as `memory/HYDROX_DESIGN_DOC.md`, as Hydrox's handoff notes ask (they say `docs/requirements.md`), with their FR, CR and NFR IDs kept, the stack table rewritten for Rust, and its two open decisions settled (below). The original stays the user's to update. Ox's design doc keeps the OX- requirements for the editor's side. |
| Where a Hydrox repository sits in Ox | **Either the vault itself, or a folder of the vault** that is its own Git repository (proposal 11's several repositories). Any folder with `.hydrox/config.yaml` is an instance. Its rules apply only inside it, while its IDs resolve across the whole vault, so a daily note can link `[[SMP-01J…]]` and embed an entity's timeline. |
| Scope of this proposal | **Phases A and B now.** Phase C (accounts, signatures, the bench scientists' web UI) is a proposal of its own once B is built: it is where the compliance work lies (21 CFR Part 11), and it needs a real server to test against. |
| The ingest log (Hydrox's open decision) | **On the server, outside every branch,** written only by the gate, as Hydrox's design suggests. `hydrox verify` reads it from there. A log inside the repository would diverge between branches and clash on merge. |
| Which refs the index covers (Hydrox's open decision) | **The active branch only,** as in Hydrox's design. Other refs can come later. |
| How Ox writes records | **Only through Hydrox's canonical serializer,** in-process (OX-45 without the subprocess). Every Ox path that changes frontmatter goes through it for records, and refuses frozen fields: the editor, Bases' property cells, `note.set_property`, templates and MCP's `write_note`. |
| Checking in Ox | **Every save runs the gate's file rules,** shown inline with their error codes. A draft is saved even when invalid, since drafts are free to edit. A change to a recorded experiment or a frozen field is refused. Before a commit the Git plugin runs `hydrox fmt` on staged records, and before a push `hydrox validate --range`, so a push the gate would refuse is caught on the device. |
| Hydrox's index | **Its own SQLite file, `.hydrox/cache/index.sqlite`,** git-ignored like the blob store, shared by Ox and the `hydrox` command line. Ox's views ask it, so they do not scan Ox's in-memory index (Hydrox's scale target is 350,000 records). |
| Result tables | **CSV in phase A,** Parquet later: the Rust Parquet crates are large, and plate exports are CSV or XLSX. |
| Where Ox's own schemas live (Ox's open decision) | **`.ox/schemas/` stays** for ordinary notes, and an instance's records use its `.hydrox/schemas/`. One schema format, two places, as now. |
| Android | **Records can be read, drafted and checked,** with the core in-process. Recording through the gate's server, attaching large files and (later) signing need the server's address and a token on the device. The `hydrox` command line is not on the phone. |
| Starter packs and test data | **As in Hydrox's design:** `biologics` and `ml`, with invented entities only. Tests never use sequences or data from any employer. |

## 2. Today

**Hydrox:**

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

  The README lists "Hydrox (M5)" under *Not yet*. The design doc says the two "share one thing, the schema format".
- **Built pieces Hydrox can use:**

  | Piece | Where |
  | --- | --- |
  | Schemas chosen by `kind: name@version`, Hydrox's convention (OX-33), with frontmatter completion and diagnostics (OX-34) | `schema.rs`, `jsonschema` 0.63 (2020-12), `lint.rs` |
  | YAML reading, and a writer in Obsidian's style (not Hydrox's canonical form) | `serde_yaml_ng`, `yamlw.rs` |
  | SQLite | `rusqlite`, bundled |
  | Git through the `git` program and through libgit2, several repositories in folders of the vault | `git/`, `git/repos.rs` |
  | Who wrote what, agents named (from MCP's `clientInfo`) | `people.rs`, `agent_changes.rs` (proposal 9) |
  | A table over notes' frontmatter, close to a results matrix | `bases.rs` |
  | The local graph | `graph.rs` |
  | An MCP server, and a web server (`ox serve`, axum) | `mcp.rs`, `crates/ox-cli` |
  | The core in-process on Android, where there is no Python | `desktop/` |

- **Not there:**
  - links resolve by file name and aliases (`links.rs`), not by frontmatter `id`;
  - there are no IDs, no canonical frontmatter, no immutability, no blob store;
  - the problems pane (OX-35) is a palette list only.




## 3. Design

### 3.1 Where each part of Hydrox's design goes

| Hydrox's design | Built as | Phase |
| --- | --- | --- |
| `hydrox-core` (Python) | `crates/hydrox-core` (Rust) | A |
| CLI | `crates/hydrox-cli`, the `hydrox` binary | A |
| The gate's rules | `hydrox-core::gate`, with an error code for each rule | A |
| The index (SQLite) | `hydrox-core::index`, `.hydrox/cache/index.sqlite`, incremental, with `hydrox index --rebuild` | A |
| Blob store | `hydrox-core::blobs`, `.hydrox/blobs/sha256/…` (git-ignored); S3 later | A |
| Pre-receive and post-receive hooks | `hydrox hook pre-receive` and `post-receive` (the same binary) | B |
| Ingest log | On the server, outside the branches; `hydrox verify` reads it | B |
| REST API, MCP server | `crates/hydrox-server` (axum, as `ox serve` uses), `hydrox serve` | B |
| Plate import | `hydrox-core::import`, and a wizard in Ox | B |
| Accounts, signatures, web UI | A later proposal: the web UI built from Ox's UI components, served by `hydrox serve` | C |
| The Ox client (OX-41–46) | `ox-core` links `hydrox-core`; the plugin `ui/src/plugins/hydrox/` | A |

**Hydrox's invariants** (the eight in its handoff notes) go into a `crates/hydrox-core/README.md`, and AGENTS.md points to it.
- **Test names:** every test name carries the FR, CR or NFR ID it covers (Hydrox's NFR-8).
- **Acceptance tests:** Hydrox's list becomes integration tests in `crates/hydrox-cli/tests/`.

### 3.2 `hydrox-core` (phase A)

- **The format:**
  - **Finding records:** a Markdown file outside `.hydrox/` whose frontmatter has `id` and `kind` is a record, wherever it sits (FR-27).
  - **IDs:** `<PREFIX>-<ULID>`, minted from the prefixes in `.hydrox/config.yaml`.
  - **Kinds:** `kind: sample@1` resolves to `.hydrox/schemas/entity/sample/1.yaml`.
  - **A strict YAML loader:** `serde_yaml_ng` resolves anchors and aliases silently, so an event-level pass first rejects anchors, aliases, custom tags, several documents and unquoted timestamps (NFR-5).
  - **A canonical writer** with a fixed key order (NFR-6): identical content gives identical bytes.
- **The gate:**
  - **Records:**
    - entity and experiment checks against their schemas (FR-1, FR-4, FR-8);
    - `identity_hash`, and rejecting duplicates (FR-5);
    - frozen fields (FR-7);
    - the lifecycle and byte-for-byte freezing (FR-9);
    - `produces` and `produced_by` in one change (FR-10);
    - `supersedes` with a `reason` (FR-11);
    - result tables checked against their columns, subjects and units (FR-12);
    - references resolving to records.
  - **Everything else:**
    - schema versions that are used never change (FR-2);
    - moves that keep the bytes are accepted.
  - **Modes:** it checks one file (for Ox's saves), or a range of commits, `validate --range old..new` (for hooks and before a push).
- **The index:** records, references, lineage, results and full text, in SQLite with FTS5. It is updated from file changes, or from a commit range. A rebuild gives the same rows (NFR-4).
- **Queries:**
  - `timeline(id, depth, kinds)` (FR-15);
  - `lineage(id, depth)` (FR-6, FR-18);
  - `matrix(kinds, measures, filter)`, the latest value that is not superseded (FR-16);
  - `search` (FR-17).
- **Blobs:** written once under their SHA-256, and never overwritten (CR-6).
- **Agents:** the MCP tools of FR-22 are defined once here: `get_entity`, `timeline`, `search`, `results_matrix`, `draft_experiment`, `record_experiment` and `validate`. Ox's MCP server and `hydrox serve` both expose them.
- **About twelve direct dependencies,** all compatible with the AGPL (NFR-7): `serde`, `serde_json`, `jsonschema`, a YAML event parser, `ulid`, `sha2`, `rusqlite`, `csv`, `chrono`, `thiserror`.

### 3.3 The `hydrox` command line (phase A)

The commands of FR-20 and FR-24: `init --pack biologics|ml`, `new`, `fmt`, `validate`, `record`, `supersede`, `timeline`, `matrix`, `lineage`, `describe`, `index --rebuild` and `verify`.

- **Offline:** it works against a clone (blobs only, until phase B's log).
- **For agents and scripts:** `--json` everywhere.

### 3.4 Ox as Hydrox's editor (core `crates/ox-core/src/hydrox.rs`, plugin `ui/src/plugins/hydrox/`, phase A)

**In the core:**

- **Instances:**
  - every folder with `.hydrox/config.yaml`, at the vault's root or below it, is one;
  - its `.hydrox/` is hidden from the tree and the switcher (OX-41);
  - file changes under it update `hydrox-core`'s index.
- **Schemas:** an instance's kinds feed Ox's schema registry for the records inside it. Completion, hover and diagnostics (OX-34) then work unchanged, with the gate's problems and their codes added.
- **IDs as links** (OX-42):
  - `[[SMP-01J…]]` resolves by `id`, before file names;
  - `[[` completes records by label and writes `[[SMP-01J…|sample B7]]`;
  - frontmatter references (`subjects`, `derived_from`, `produces`, `supersedes`) count as links, for backlinks and the graph;
  - links by ID survive moves, so renames have nothing to rewrite.
- **Saving a record** (OX-45, in-process):
  - the canonical writer, then the gate's file check;
  - problems inline;
  - refused for a recorded experiment, or for a change to a frozen field.

  Other Ox paths that change frontmatter (Bases' property cells, `note.set_property`, templates, MCP's `write_note`) go through the same check.
- **RPC:**
  - writing records: `hydrox.instances`, `hydrox.kinds`, `hydrox.new`, `hydrox.derive`, `hydrox.record`, `hydrox.supersede`, `hydrox.attach`;
  - reading and checking: `hydrox.entity`, `hydrox.timeline`, `hydrox.lineage`, `hydrox.matrix`, `hydrox.validate`.
- **Agents:**
  - Ox's MCP server gains the FR-22 tools, named `hydrox_*` so they don't clash with Ox's own `search` and `validate`.
  - An agent's records are filled in as `recorded_by: {type: agent, agent, model, on_behalf_of}`. The agent and model come from MCP's `clientInfo`, as proposal 9 already records them, and `on_behalf_of` is the user.
  - Agents cannot sign (signing is phase C's, and human only).
- **Who records:** `[plugins.hydrox] user`, the name Hydrox knows the user by, defaulting from the Git identity. `performed_at` is filled in with the local offset.

**In the editor:**

- **A record strip** under the title shows:
  - kind, label and ID (with a copy button);
  - status: draft, recorded, or superseded (with a link to its successor);
  - the number of problems.
- **Read-only** (OX-44):
  - a recorded experiment opens read-only;
  - in an entity, the frozen keys (`id`, `kind`, `identity`, `derived_from`, `produced_by`) are read-only ranges, with the hint "Frozen: derive a new entity".
- **Live preview:** an ID link shows the record's label and kind, with the ID on hover.

**Commands:**

| Command | What it does |
| --- | --- |
| `hydrox:new-entity` | Pick a kind, mint an ID, fill in the required keys, place the file by the kind's path template (OX-43) |
| `hydrox:new-experiment` | The same, with the open entity (or the selected IDs) as subjects; offers to copy `params` from the last experiment of the kind (FR-14) |
| `hydrox:derive` | A new entity `derived_from` the open one, with a relation to pick |
| `hydrox:record` | Check the draft, then set `status: recorded`; from then on it is read-only |
| `hydrox:supersede` | A new draft that `supersedes` the open record, asking for the reason (FR-11) |
| `hydrox:attach` | A file into the blob store, referenced under `attachments` |
| `hydrox:copy-id` | The open record's ID |
| `hydrox:entity` | The entity panel (below) |
| `hydrox:lineage` | The lineage graph |
| `hydrox:matrix` | The results matrix tab |
| `hydrox:problems` | Every gate problem in the instance, from the index |

**Views:**

- **The entity panel** (OX-46, a side panel beside the record):
  - the timeline newest first, with results inline;
  - a filter by kind, and a depth of 0, 1, n or all;
  - superseded reports flagged;
  - who recorded each (person or agent);
  - links to blobs;
  - descendants.
- **Lineage:** the local graph, drawn from `derived_from` and `produced_by` edges, ancestors and descendants to a depth.
- **The results matrix** (`ox:hydrox-matrix`):
  - entities × measures, filtered by kind and tag;
  - each cell is the latest value that is not superseded, with its unit and a link to its experiment;
  - export to CSV.
- **Code blocks for notes:** `hydrox-timeline` (an ID, a depth, kinds) and `hydrox-matrix` (kinds, measures, a filter). They let a daily note or a report show live ledger data.
- **Blobs:** a `sha256:` link opens the file from the blob store, or says it is missing.

### 3.5 A shared server (phase B)

- **The canonical repository:**
  - **Where:** a bare repository over SSH (Forgejo optional).
  - **Refusals:** `receive.denyNonFastForwards` and `receive.denyDeletes` (CR-2).
  - **Hooks:** `hydrox hook pre-receive` runs the gate over each ref update, merges included (CR-3). `post-receive` updates the server's index.
- **The ingest log:**
  - one entry per accepted push or API write: server UTC time, actor, on whose behalf, commit, and each changed file's SHA-256, chained by hash (CR-1);
  - kept in the server's directory outside the refs, appended only by the gate's account;
  - `hydrox verify` replays it (CR-4).
- **`hydrox serve`** (axum):
  - a REST API with an OpenAPI description (FR-21);
  - scoped personal and agent tokens;
  - MCP over HTTP;
  - blob upload and download;
  - the server's search, timeline and matrix;
  - each record's acceptance time from the log.
- **In Ox:**
  - **Settings:** an instance's `server` address in its settings, and a token as a device key (`plugins.hydrox.token`).
  - **Status:** the record strip shows "accepted by the gate at …" from the log.
  - **Blobs:** uploaded when a push is accepted, and fetched when one is opened.
  - **Rejections:** a push the gate refuses shows its rule codes in the Git panel, through both Git backends.
- **Plate import** (FR-13):
  - `hydrox import` reads CSV or XLSX (`calamine`);
  - it maps columns to subjects and measures, and previews the errors;
  - it writes one experiment report and a normalised result table.
  - Ox gets a wizard tab for it.
- **Deployment:** `docker compose up` on one Linux host (NFR-1). The compose file and a fake server for tests are part of the work.

### 3.6 Later: people and signatures (phase C, a proposal of its own)

These are outlined here so phases A and B leave room for them:
- **Accounts:** OIDC and local accounts (Argon2, lockout) (CR-9).
- **Signatures:**
  - signature files made only by the server after the password is entered again (CR-7);
  - reviewers who cannot approve their own records (CR-8);
  - a sign dialog in Ox.
- **A web UI for bench scientists** (FR-23): entity pages, forms generated from kinds' schemas, import, signing and search. It would be built from Ox's UI components (the entity panel, matrix and forms), served by `hydrox serve`, rather than the separate Jinja and HTMX UI in Hydrox's design.
- **Records as documents** (CR-11): human-readable PDF and JSON of a record with its signatures and log entries, through Ox's export.
- **Webhooks** (FR-25).

## 4. Steps

| Step | What | Effort |
| --- | --- | --- |
| **Phase A** | | |
| 1 | `hydrox-core`'s format: the format spec and architecture first (`crates/hydrox-core/docs/format-spec.md` and `architecture.md`, as Hydrox's handoff asks), then record discovery, IDs, the strict loader, the canonical writer, the schema registry, and the starter packs (3.2) | 3 days |
| 2 | The gate's rules, with error codes; file and commit-range checks; tests named by requirement (3.2) | 4 days |
| 3 | The index and queries (timeline, lineage, matrix, search), the blob store, result-table checks; rebuild determinism (3.2) | 3 days |
| 4 | The `hydrox` command line, and Hydrox's acceptance tests that need no server (3.3) | 2 days |
| 5 | Ox's core: instances, schemas, IDs as links, saves through the canonical writer and the gate, RPC, MCP tools with agents' identity (3.4) | 3 days |
| 6 | Ox's plugin: record strip, read-only ranges, commands, entity panel, lineage, matrix tab, code blocks, attachments (3.4) | 4 days |
| 7 | Docs: `memory/HYDROX_DESIGN_DOC.md`, `crates/hydrox-core/README.md`, the guide page `docs/src/hydrox.md` and the command line's page; commands, schemas, README | 1.5 days |
| **Phase B** | | |
| 8 | Hooks, the ingest log, `verify` against it; the compose file; a test server (3.5) | 3 days |
| 9 | `hydrox serve`: REST, tokens, MCP over HTTP, blobs; Ox's server settings, acceptance times, blob sync, rejected pushes (3.5) | 4 days |
| 10 | Plate import in the core and Ox's wizard (3.5) | 2 days |

**Phase A** is about 20 days, and gives a working ledger in a folder, edited in Ox. **Phase B** is about 9 more. **Phase C** is perhaps 8–10 days, in its own proposal. Hydrox's design estimated 2–3 weeks for M0–M4. This plan is longer because Ox's half is included, and because the editor replaces most of a separate web UI.

**Each step:**
- **Tests:**
  - **Hydrox's crates:** unit tests named by requirement, and the acceptance list as integration tests against throwaway repositories.
  - **Ox:** a DOM-free `plugins/hydrox/model.ts` with unit tests, and checks in `ui/test/e2e.mjs` against an invented `biologics` instance.
- **Platforms:** checked in WebKitGTK and on the Android emulator (reading and drafting).
- **Scale:** a generated repository at Hydrox's targets (100,000 entities, 250,000 experiments) measures the index, a rebuild, and Ox opening it.

**When built:** OX-41–46 are rewritten to match (OX-45 in-process), new OX- IDs follow from the next free one, and Ox's open decision on schema folders is settled. Hydrox's FR, CR and NFR IDs stay in `memory/HYDROX_DESIGN_DOC.md`.

## 5. Risks

- **Leaving Hydrox's chosen stack.** Its design chose Python for familiarity and for scientists' scripting.
  - **Lost:** Python's science libraries inside the core (for FR-19's kind plugins).
  - **Answered by:** the command line with `--json`, the REST API, and PyO3 bindings if they are wanted.
  - **To record:** the reasons, in `HYDROX_DESIGN_DOC.md`.
- **One repository, two products.** Hydrox is strict and organisation-facing; Ox is permissive and personal. The dependency rule (`hydrox-core` never depends on Ox) and its own README keep them apart. Splitting the repository later should be a move, not a rewrite.
- **Scale.** Ox keeps every note in memory and scans for queries. An instance at Hydrox's targets is 350,000 files.
  - Hydrox's views use its SQLite index.
  - Ox's own parse of so many notes needs measuring in step 3, and may need instance records indexed more lightly (frontmatter and links only).
- **YAML strictness.** The loader Ox uses accepts what Hydrox must refuse. The event-level check must come before any parse, and be tested with every case NFR-5 names.
- **Obsidian and other editors.** They write frontmatter in their own style. The Git plugin runs `hydrox fmt` on staged records before it commits, so a draft edited elsewhere is committed in canonical form. A recorded file edited elsewhere is refused at the push.
- **What a local check is worth.** Ox's checks on save are a convenience. The control is the server's gate (phase B). The guide must not suggest that a folder without a server is Part 11-ready.
- **Hook rejections through libgit2.** The phone pushes with libgit2. A pre-receive hook's rejection messages must reach the Git panel through it as well as through the `git` program.
- **Lab records in a personal vault.** An instance in a folder of the vault travels with whatever syncs the vault. Its Git remote is its sync, so leave it out of Syncthing or Obsidian Sync. An organisation's records follow the organisation's rules.
- **Size.** About six weeks for A and B. Phase A alone is a usable result, so B can wait for a real need for a shared server.

## 6. Progress

- **Step 0, the proposal (2026-12-09):**
  - this file;
  - row 15 in [PROPOSALS.md](PROPOSALS.md);
  - *Proposed* rows in `docs/src/platforms.md`.
