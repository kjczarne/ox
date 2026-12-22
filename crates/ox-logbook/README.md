# ox-logbook

The Logbook's rules, for Ox. A logbook is a folder of auditable records in a Git repository:
entities, things with permanent IDs, and entries, what happened to them, which never change once
sealed. Each record is a Markdown note with YAML frontmatter.

This crate is the format, the strict YAML loader, the canonical writer, the kinds, the gate's
rules and the queries. It depends on nothing else in Ox. Ox links it in-process, so a save is
checked by the same rules as a push. It also builds alone as `ox-gate`, for Git hooks and CI.

- [`docs/format-spec.md`](docs/format-spec.md): the file format, normative.
- [`docs/architecture.md`](docs/architecture.md): modules, the gate's modes, the index, hooks,
  agents' tools, and where each requirement is built and tested.
- Ox's guide, `docs/src/logbook.md`: the Logbook for its users.
- Ox's P15, `memory/proposals/P15-logbook.md`: the plan and its decisions.

## Invariants

No change may break these. They come from Hydrox's design, rewritten for a logbook kept on Git
alone.

1. **The files are the truth.** Ox's index is disposable: nothing exists only in it, and a
   rebuild from the files gives the same rows.
2. **One set of rules.** Every write goes through this crate: Ox's save path, `ox logbook`, the
   MCP tools and `ox-gate` alike. No client has a shortcut.
3. **What is sealed stays sealed.** Sealed entries, entities' locked keys, kind files that
   records use, and timestamp tokens never change. Corrections are new files: an entry that
   `supersedes`, an entity `derived_from` the old one, a kind's next version.
4. **Audit time is the timestamp token's.** Not Git's author or committer dates, which the
   client sets, and not the entry's `date`, which says when the work was done.
5. **Records' frontmatter is written only by the canonical writer** (`canon`).
6. **Bulk data and binaries go to the blob store** by SHA-256, never into Git's history:
   when Git LFS keeps the store, Git holds only pointers to them.
7. **Agents never sign,** and every agent's record names the person it acts for
   (`recorded_by.on_behalf_of`).
8. **Every test name carries the OX- requirement it covers,** and no dependency is added
   without its reason in `Cargo.toml`.
9. **Strictness stays in logbooks.** An ordinary note, inside a logbook's folder or not, never
   meets the Logbook's rules.

## Using it

- **`Logbook::open(dir)`** reads a logbook: `.logbook/config.toml` and its kinds.
  `Logbook::is_root` says whether a folder is one.
- **The gate** (`gate`), in three modes over the same rules: `check_save` and `check_delete`
  before Ox writes or removes a file (a `Verdict`: the problems, whether it is refused, and
  the canonical text to write), `check_record` for one record, and `check_tree` for every
  record of a tree, a folder or a Git commit (`source`).
- **Records** (`tree::Records`): what the gate and the queries ask of a logbook's records.
  `Tree` holds them in memory; Ox's index answers the same questions from its tables in
  `.ox/index.sqlite`, and tests check that the two agree.
- **Git** (`source`, `hooks`): a logbook's files from a folder or a commit; the gate over a
  range of commits (`check_range`, `check_commits`), what is staged (`check_staged`), a push
  (`check_push`) and a server's receiving end (`check_receive`). History is read through the
  `History` trait: `GitProgram` runs the `git` program, and Ox implements it with libgit2.
  `hooks::install` puts the hooks in a repository. `verify_dir` checks a folder and, in a
  repository, its whole history and each commit's signature.
- **Timestamps** (`timestamps`): RFC 3161 requests, and tokens read and checked against an
  entry without the network; `verify_signature` checks one with `openssl ts -verify`.
- **Queries** (`query`): `log`, `lineage` and `matrix`.
- **Making records** (`make`): `new_record`, `derive`, `seal`, `supersede`, `attach` and
  `set_property`, as `ox logbook` and Ox's editor make them, each returning the canonical
  text to write.
- **Plate import** (`import`): an instrument's export read (CSV and TSV; XLSX, XLS and ODS with
  the `xlsx` feature), its columns mapped to a kind's subjects, measures and result columns by
  their names, each row checked as the gate would check it, and the result table to attach.
- **`ox-gate`**, the rules alone, for Git hooks and CI:

  ```sh
  ox-gate validate [DIR] [--range OLD..NEW] [--json]   # every logbook in DIR, or each commit
  ox-gate fmt [--check] [PATH...]                      # canonical form (never a sealed entry)
  ox-gate verify [DIR] [--json]                        # every rule, blob and token; the history
  ox-gate hook install [DIR]                           # the pre-commit and pre-push hooks
  ox-gate hook pre-commit|pre-push|pre-receive         # what the hooks run, as Git calls them
  ```

  It exits 0 without errors, 1 with errors and 2 for a usage error.

The requirements it serves are OX-145 to OX-165 in Ox's design doc (`memory/DESIGN_DOC.md`),
with a table from Hydrox's IDs.

## Tests

```sh
cargo test -p ox-logbook          # every test
cargo test -p ox-logbook ox_148   # the tests of one requirement
cargo test -p ox-logbook --features xlsx   # with spreadsheets read, as Ox builds it
```

Fixtures are invented: no sequences, names or data from any real lab or company.
