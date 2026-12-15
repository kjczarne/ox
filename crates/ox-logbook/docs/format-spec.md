# The Logbook's file format

This is the normative description of a logbook's files: what `ox-logbook` reads, writes and
checks. Ox, `ox logbook`, `ox-gate` and anything else that writes a logbook follow it.
`architecture.md` says where each rule is built; Ox's guide (`docs/src/logbook.md`) explains
the Logbook to its users.

Every example here is invented. IDs are shortened to `…` where their length does not matter.

## 1. Terms

- **Logbook:** a folder with `.logbook/config.toml`, and everything under it that is not in a
  nearer logbook. Usually the root of a Git repository, which is also the root of an Ox vault.
- **Record:** a Markdown file in a logbook whose frontmatter has `id` and `kind` (section 3).
- **Entity:** a record of a thing with a permanent ID: a sample, a lot, a model, a device.
- **Entry:** a record of something that happened to entities: an experiment, a measurement, a
  repair, a decision. Once sealed, an entry never changes.
- **Kind:** what a record is, `name@version`, defined by a kind file (section 9).
- **Gate:** the checks of this document, with a code for each (`LB…`, section 13).

## 2. A logbook's folder

```text
<logbook>/
  .logbook/
    config.toml                        # marks the folder as a logbook (section 10)
    .gitignore                         # ignores blobs/, unless Git LFS keeps them
    .gitattributes                     # blobs/** through Git LFS, if it keeps them (section 11)
    schemas/
      entity/<name>/<version>.yaml     # one kind file per version (section 9)
      entry/<name>/<version>.yaml
    blobs/sha256/<aa>/<bb>/<hex>       # the blob store (section 11); in Git only through LFS
    timestamps/<ID>.tsr                # timestamp tokens of sealed entries (section 12)
    timestamps/<name>.pem              # the authorities' CA certificates (section 12)
  <any folders you like>/
    VHH-01JDAX3K9Q7M2V8T4N6R0P5W1C.md  # a record
    campaign-12/EXP-01JDB2W7….md       # a record, wherever it sits
    notes/meeting.md                   # no id and kind: an ordinary note
```

- **`.logbook/` is the only reserved place,** as `.git/` is for Git. Everything else is laid
  out as its users like: by project, by date, by kind, or flat. The Logbook reads no meaning
  from folders.
- **Nesting:** a file belongs to the nearest logbook at or above it, as a file belongs to the
  nearest Git repository. A logbook inside another is separate from it: its own kinds, config
  and IDs.
- **Write-once files:** kind files once a record uses them (LB501), and every file in
  `.logbook/timestamps/`, tokens and certificates (LB504). The config may change; a change to it applies to records written afterwards.

## 3. Finding records

A file is a record when:

1. its path, relative to the logbook, ends `.md`;
2. no folder in its path starts with `.` (so `.logbook/`, `.git/`, `.ox/` and `.trash/` hold
   none);
3. it starts with a line `---`, and its frontmatter, up to a line `---` or `...`, has the keys
   `id` and `kind`.

Anything else is an ordinary note, and the Logbook ignores it. An ordinary note in a logbook may
use YAML that records may not (anchors, unquoted dates); the strictness is for records.

A file that has top-level `id:` and `kind:` lines but cannot be read under section 5 is a
*broken* record: it is reported (with the rule that failed), never ignored.

```markdown
---
id: LOT-01JDA9R2K7M4Q8V1T5N3W6X0PC
kind: lot@1
---
```

That is a record. These are not:

```markdown
---
title: Lot overview          # no id or kind
---
```

```text
.logbook/notes/LOT-01JDA9….md  # in a hidden folder
lots/LOT-01JDA9….txt           # not Markdown
```

**Moving a record is not changing it.** Records may be moved or renamed freely; the gate
compares IDs and bytes, not paths.

## 4. IDs

```text
id     = prefix "-" ulid
prefix = UPPER *15(UPPER / DIGIT)                  ; 1 to 16 characters
ulid   = 26 characters of Crockford's base 32:
         0123456789ABCDEFGHJKMNPQRSTVWXYZ          ; no I, L, O or U
```

- The ULID is 48 bits of milliseconds since 1970, then 80 random bits, so IDs minted offline
  on different clones never collide, and sort by when they were minted.
- An entity's prefix is its kind's (`VHH-…` for `vhh@1`). An entry's is its kind's, or else
  `[ids] entry_prefix` (`EXP` by default).
- Different entity kinds have different prefixes; entry kinds may share one.
- An ID is unique in its logbook (LB202), and never reused.
- A record's `label` is a short name for people, and need not be unique.

Valid: `VHH-01JDAX3K9Q7M2V8T4N6R0P5W1C`. Invalid (LB201): `vhh-01JDAX3K9Q7M2V8T4N6R0P5W1C`
(lower case), `VHH-01JDAX3K9Q7M2V8T4N6R0P5WIL` (`I` and `L`), `VHH-01JDAX3K` (too short).

## 5. YAML

A record's frontmatter is YAML 1.2 under the core schema, with these restrictions, so that every
reader gets the same values:

| Rule | Refused | Instead |
| --- | --- | --- |
| LB101 yaml-syntax | YAML that does not parse | |
| LB102 yaml-anchor | anchors (`&a`) and aliases (`*a`) | the value written out |
| LB103 yaml-tag | tags (`!!str`, `!thing`) | quotes, for a string |
| LB104 yaml-documents | a second document (`---` inside the frontmatter) | |
| LB105 yaml-timestamp | an unquoted date or time (`date: 2026-11-20`) | `date: "2026-11-20T14:30:00-05:00"` |
| LB106 yaml-duplicate-key | a key twice in one mapping | |
| LB107 yaml-number | `.inf`, `.nan`, integers beyond 64 bits | a finite number, or a quoted string |
| LB108 frontmatter-mapping | frontmatter that is not a mapping, or is not closed | |

Under the core schema, `NO`, `yes` and `on` are strings, not booleans; `0x1F` is 31; `1e3`
is 1000.0. Keys are plain strings.

## 6. Canonical form

Records are written in one form, so identical content gives identical bytes and diffs stay
small (LB109, a warning: `ox logbook fmt` and Ox's check on save rewrite a record into it).

- **Key order:** at the top, `id`, `kind`, `label`, `status`, `date`, `recorded_by`,
  `identity`, `derived_from`, `produced_by`, `properties`, `protocol`, `subjects`, `params`,
  `results`, `results_table`, `attachments`, `produces`, `supersedes`, `reason`, `aliases`,
  `tags`; then any other key, sorted. Inside:
  - `derived_from` items: `id`, `relation`;
  - `subjects` items: `ref`, `role`;
  - `results` items: `subject`, `measure`, `value`, `unit`, `qualifier`, `derived`,
    `provenance`;
  - `results_table`: `blob`, `format`, `columns_schema`;
  - `attachments` items: `blob`, `name`;
  - `recorded_by`: `type`, `user`, `agent`, `model`, `on_behalf_of`;
  - `identity`: sorted, with `identity_hash` last;
  - everything else sorted by key (Unicode code points).
- **Layout:**
  - block style with two spaces of indent, and a list's `-` indented under its key;
  - a list of scalars on one line: `tags: [a, b]`;
  - a list item that is a mapping of scalars on one line: `- {ref: LOT-…, role: sample}`;
  - other list items in block style, the first key on the `-` line;
  - empty collections are `[]` and `{}`.
- **Scalars:**
  - `null`, `true` and `false`;
  - numbers as JSON writes them: `25`, `4.2`, `1000.0`;
  - a string is plain when every YAML reader (1.1 and 1.2) reads it back as the same string,
    and double-quoted otherwise, with `\"`, `\\`, `\n`, `\t`, `\r` and `\uXXXX` escapes. So
    `"NO"`, `"yes"`, `"1:20"`, `"1_000"`, `"="`, `"2026-11-20T14:30:00-05:00"`,
    `"- dash"`, `"a: b"`, and inside one-line collections anything with `,[]{}:`, such as
    `"sha256:…"`.
- **The body** after the closing `---` is kept byte for byte.

Canonical:

```yaml
---
id: EXP-01JDB2W7H3N9K5Q1R8T4V6M0YC
kind: binding_bli@1
status: draft
date: "2026-11-20T14:30:00-05:00"
recorded_by:
  type: human
  user: ana
subjects:
  - {ref: LOT-01JDA9R2K7M4Q8V1T5N3W6X0PC, role: sample}
params:
  instrument: BLI-2
  temperature_C: 25
results:
  - {subject: LOT-01JDA9R2K7M4Q8V1T5N3W6X0PC, measure: KD, value: 4.2, unit: nM, qualifier: "="}
produces: []
---
```

Not canonical: the same with `status` before `kind`, with `recorded_by` on one line, with
`subjects` written in block style, or with `unit: "nM"` quoted where it needs no quotes. Every
record in this document's examples is in canonical form, and a test checks it.

## 7. Entities

| Key | Required | Value | Locked |
| --- | --- | --- | --- |
| `id` | yes | the entity's ID (section 4) | yes |
| `kind` | yes | an entity kind, `name@version` | yes |
| `label` | | a short name | |
| `recorded_by` | yes | who made it (section 8.4) | |
| `identity` | yes | what the entity is, under the kind's `identity` schema, with `identity_hash` | yes |
| `derived_from` | | `[{id, relation}]`: the entities it was made from, and how | yes |
| `produced_by` | | the entry that produced it, or `null` | yes |
| `properties` | | what may be revised, under the kind's `properties` schema | |
| `aliases`, `tags` | | lists of strings, as in any Ox or Obsidian note | |

No other key is allowed (LB204).

- **Identity is frozen** (LB303). A changed identity is a new entity, `derived_from` the old
  one. `properties`, `label`, `aliases`, `tags` and `recorded_by` may be revised; Git keeps the
  history.
- **The identity hash** (LB301) is `sha256:` and the lowercase hex SHA-256 of the identity's
  canonical JSON, without `identity_hash`: UTF-8, keys sorted by code point at every level, no
  whitespace, strings and numbers as `serde_json` writes them. Two entities of one kind (any
  version) with one identity hash are refused (LB302), and the message names the existing ID.
- **Relations** (LB304) are the kind's `relations`. `derived_from` names entities only (LB208).
- **`produced_by`** names an entry whose `produces` lists this entity, and the other way round
  (LB405): the pair is consistent in every tree the gate checks.

```markdown
---
id: VHH-01JDAX3K9Q7M2V8T4N6R0P5W1C
kind: vhh@1
label: clone A7
recorded_by:
  type: human
  user: ana
identity:
  chains:
    - {aa: QVQLVESGGGLVQAGGSLRLSCAASG, role: VHH}
  identity_hash: sha256:3f0c…
derived_from:
  - {id: VHH-01JD9TQ2M8K4R7V1N5C3X6P0WB, relation: humanized_from}
properties:
  target: AG-01JC2…
aliases: [A7]
---
# Clone A7

Humanised from the parental clone.
```

Invalid: the same entity with `identity.chains[0].aa` changed in a later commit (LB303); a
second entity with the same chains (LB302); `relation: cloned_from` when the kind does not list
it (LB304).

## 8. Entries

| Key | Required | Value |
| --- | --- | --- |
| `id` | yes | the entry's ID |
| `kind` | yes | an entry kind, `name@version` |
| `label` | | a short title |
| `status` | yes | `draft` or `sealed` |
| `date` | yes | when the work was done: `"YYYY-MM-DDThh:mm:ss[.fff](Z\|±hh:mm)"`, quoted |
| `recorded_by` | yes | who recorded it (8.4) |
| `protocol` | if the kind says | the protocol entity followed, or `null` |
| `subjects` | yes | `[{ref, role}]`: the entities it is about |
| `params` | | under the kind's `params` schema |
| `results` | | `[{subject, measure, value, unit, qualifier, derived, provenance}]` (8.2) |
| `results_table` | | `{blob, format: csv, columns_schema: <kind>#/results_row}` (8.3) |
| `attachments` | | `[{blob, name}]`: files in the blob store |
| `produces` | | the IDs of entities it made |
| `supersedes` | | the sealed entry this one corrects, or `null` |
| `reason` | with `supersedes` | why |
| `aliases`, `tags` | | lists of strings |

No other key is allowed (LB204).

### 8.1 Lifecycle

- **`draft`:** free to edit. A draft with problems is saved, but cannot be sealed, committed
  through Ox's Git panel or pushed past the gate.
- **`sealed`:** the file never changes again, byte for byte (LB402), and is never deleted
  (LB409). Moving it with its bytes unchanged is allowed. A sealed entry cannot go back to
  `draft` (LB401). Sealing needs an entry with no errors.
- **Superseded** is not a status. An entry is superseded when a sealed entry names it in
  `supersedes`, with a `reason` (LB406). Only sealed entries are superseded, by an entry of the
  same kind name, and each by at most one: corrections form a chain. Views flag superseded
  entries; the matrix ignores them.
- **`date`** (LB403) is the author's account of when the work was done. It is not audit time:
  that is the timestamp token's (section 12).

### 8.2 Subjects and results

- **Subjects** (LB404) are entities of the kinds the entry kind allows, each with one of its
  roles. A subject appears once per role.
- **A result** (LB407) is one value of one measure for one subject:
  - `subject`: one of the entry's subjects;
  - `measure`: one of the kind's measures;
  - `value`: of the measure's type (a number unless the kind says `string` or `boolean`), in
    its range;
  - `unit`: the measure's unit, exactly;
  - `qualifier`: `=` (the default), `<`, `>`, `<=`, `>=` or `~`;
  - `derived`: `true` when calculated from other results;
  - `provenance`: where it comes from, as text.

### 8.3 Result tables

Large result sets go in a CSV file in the blob store (LB408), named by `results_table`:

- the first row is the header: the columns of the kind's row schema, in any order, with every
  required column;
- each later row, with empty cells left out and numbers read as numbers, is valid under the
  row schema;
- where the row has `subject`, `measure` and `unit` columns, they follow the rules of 8.2;
- UTF-8, comma-separated, `"` quoting (RFC 4180).

An import (`ox logbook import`, Ox's Plate import view) writes such a table from an
instrument's export: `subject`, `measure`, `value`, `unit` and `qualifier` first, where the row
schema has them, then the other columns by name; a subject by its ID. Informative: any table
that meets the rules above is valid, however it was made.

### 8.4 Who recorded it

LB205:

```yaml
recorded_by:
  type: human
  user: ana
```

```yaml
recorded_by:
  type: agent
  agent: plate-ingest
  model: claude-opus-5-5
  on_behalf_of: ana
```

A person has `user` and none of the agent's keys. An agent has `agent`, `model` and
`on_behalf_of`, the person it acts for, and no `user`. Agents may draft and seal entries; only
people sign (phase C).

### 8.5 An entry

```markdown
---
id: EXP-01JDB2W7H3N9K5Q1R8T4V6M0YC
kind: binding_bli@1
status: sealed
date: "2026-11-20T14:30:00-05:00"
recorded_by:
  type: agent
  agent: plate-ingest
  model: claude-opus-5-5
  on_behalf_of: ana
protocol: PROT-01JC7M3Q9V2K8T5N1R4W6X0YB
subjects:
  - {ref: LOT-01JDA9R2K7M4Q8V1T5N3W6X0PC, role: sample}
  - {ref: LOT-01JD84Q1V7K3M9R2T5N8W6X0BC, role: reference}
params:
  instrument: BLI-2
  temperature_C: 25
results:
  - {subject: LOT-01JDA9R2K7M4Q8V1T5N3W6X0PC, measure: KD, value: 4.2, unit: nM, qualifier: "="}
results_table:
  blob: sha256:3b1e…
  format: csv
  columns_schema: binding_bli@1#/results_row
attachments:
  - {blob: "sha256:a7c4…", name: run-2026-11-20.frd}
produces: []
---
## Summary

The sample binds with a KD of about 4 nM; the reference is within its usual range.
```

Invalid: `date: "2026-11-20"` (no time, LB403); a result for a lot that is not a subject
(LB407); `unit: pM` for `KD` in nM (LB407); `status: draft` in a later commit (LB401).

## 9. Kind files

A kind is one YAML file per version, read with the rules of section 5:
`.logbook/schemas/entity/<name>/<version>.yaml` for entity kinds and
`.logbook/schemas/entry/<name>/<version>.yaml` for entry kinds.

- `name`: a lower-case letter, then lower-case letters, digits and `_`. A name is an entity
  kind or an entry kind, not both.
- `version`: 1, 2, 3…; a record names it, `kind: lot@1`.
- **A kind file a record uses never changes** (LB501, Hydrox's FR-2): a change is a new
  version, and records keep the version they were written under. A kind file no record uses
  yet may change.
- Other files under `schemas/` (a README, say) are ignored.
- Problems in a kind file are LB502, or the YAML rules of section 5. A kind file with problems
  is left out, so its records report LB203.

**Entity kinds:**

| Key | Required | Value |
| --- | --- | --- |
| `title`, `description` | | for people, and for `ox logbook describe` |
| `prefix` | yes | the ID prefix (section 4) |
| `relations` | | the relations `derived_from` may use |
| `identity` | | JSON Schema (2020-12) for `identity`, without `identity_hash`; default `{type: object}` |
| `properties` | | JSON Schema for `properties`; default `{type: object}` |
| `$defs` | | schemas the others refer to as `#/$defs/<name>` |

**Entry kinds:**

| Key | Required | Value |
| --- | --- | --- |
| `title`, `description` | | |
| `prefix` | | the ID prefix; default `[ids] entry_prefix` |
| `subjects` | | `{kinds, roles, min, max}`: entity kind names allowed (empty: any), roles (empty: any), how many (`min` defaults to 1) |
| `protocol` | | `{kinds, required}`: what `protocol` may name, and whether it must |
| `params` | | JSON Schema for `params`; default `{type: object}` |
| `measures` | | `{NAME: {unit, type, min, max, description}}`: `unit` required (`"1"` for none), `type` `number` (default), `string` or `boolean` |
| `results_row` | | JSON Schema for one row of a result table; default, when there are measures, a row shaped like a result |
| `produces` | | the entity kind names it may produce |
| `$defs` | | as for entities |

- No other key is allowed.
- A kind's schemas refer only to themselves: a `$ref` is `#/$defs/…` or a pointer inside the
  file, never a URL or another file, so the gate answers the same offline.
- From a kind file the Logbook generates a schema for a record's whole frontmatter (sections 7
  and 8), which Ox also uses for completion and hover.

```yaml
# .logbook/schemas/entry/binding_bli/1.yaml
title: Binding by BLI
subjects:
  kinds: [lot, vhh]
  roles: [sample, reference]
protocol:
  kinds: [protocol]
params:
  type: object
  properties:
    temperature_C: {type: number}
measures:
  KD: {unit: nM, min: 0}
```

Invalid: a kind file named `v1.yaml`; a key `colour:`; a `measures` entry without a unit; a
`$ref` to `https://…`; a change to `1.yaml` once an entry uses `binding_bli@1` (LB501).

## 10. `.logbook/config.toml`

```toml
[ids]
entry_prefix = "EXP"          # entries whose kind names no prefix

[log]
depth = "all"                 # how far an entity's log reaches into descendants: 0, n or "all"

[paths]                       # where new records go: {kind} {id} {prefix} {label} {date} {year} {month}
entity = "{kind}/{id}.md"
entry = "{kind}/{id}.md"

[paths.kinds]                 # by kind name, before entity and entry
lot = "lots/{year}/{id}.md"

[blobs]
dir = ".logbook/blobs"        # relative to the logbook, or absolute

[timestamps]
authorities = []              # RFC 3161 timestamp authorities, tried in order
```

Unknown keys, a prefix that breaks section 4, a path template that is absolute, leaves the
logbook, goes into a hidden folder, does not end `.md` or uses an unknown placeholder, and an
authority that is not an `http(s)` address are LB503. A config with problems is replaced by the
defaults, and reported.

## 11. Blobs

- A blob is a file stored by the SHA-256 of its bytes, at
  `<blobs.dir>/sha256/<first two hex>/<next two hex>/<all 64 hex>`, and referred to as
  `sha256:<hex>`.
- It is written once and never overwritten; a write of bytes already stored is a no-op.
- The store is outside Git (`.logbook/.gitignore`), and travels by Git LFS or a synced folder
  (an absolute `blobs.dir`).
- **Through Git LFS** (`ox logbook lfs`): `.logbook/.gitattributes` holds
  `blobs/** filter=lfs diff=lfs merge=lfs -text`, and `.logbook/.gitignore` no longer names
  `blobs/`. Git then stores each blob as an LFS pointer, whose `oid sha256:<hex>` is the
  blob's own name. Only a store at `.logbook/blobs` can be kept this way.
- A pointer in the store, where Git LFS has not fetched the blob, is no blob: it is missing
  (LB601, with a hint to run `git lfs pull`), and writing the blob replaces it.
- `ox logbook verify` reports a blob that a record names and the store lacks (LB601), and one
  whose bytes do not hash to its name (LB602).
- The gate checks each blob file a commit adds or changes: its pointer's `oid`, or its bytes'
  SHA-256, must be its name (LB602).

## 12. Timestamp tokens

When an entry is sealed, the Logbook asks a timestamp authority (`[timestamps] authorities`,
tried in order) for an RFC 3161 token over the SHA-256 of the sealed file's bytes, with a
nonce and the authority's certificate requested, and stores the DER-encoded `TimeStampResp`
at `.logbook/timestamps/<ID>.tsr`. A bare `TimeStampToken` is read too.

- A token is written once (LB504).
- **The queue** is no file: it is every sealed entry without a token, in a logbook whose
  config names an authority. Such an entry is "sealed, not yet timestamped" (LB702, a
  warning). Its token is asked for at the next commit, or by `ox logbook timestamp`.
- **Certificates.** The CA certificates the logbook trusts are PEM files beside the tokens,
  `.logbook/timestamps/<name>.pem`, written once like them.
- **Checks.** A token is read without the network or a certificate: its status is granted,
  it holds a CMS `SignedData` whose content is a `TSTInfo`, the `TSTInfo`'s imprint is the
  SHA-256 of the entry's bytes, and the signer's `messageDigest` is the digest of the
  `TSTInfo`. A token that fails any of these, names no entry of the logbook, or names a
  draft, is LB703. When a token arrives, and in `verify`, its signature is checked too, with
  `openssl ts -verify` against the logbook's certificates, at the token's own time; a
  signature that does not verify is LB703, and so is a logbook whose tokens cannot be
  checked (no certificate, or no `openssl`).
- The token is the entry's audit time. Git's dates and the entry's `date` are not.

## 13. The gate's rules

Each rule has a code, a name and a severity. A warning never blocks; an error blocks sealing,
committing in Ox's Git panel, pushing, and the CI check. A draft or an entity with errors is
still saved.

| Code | Name | Severity | Section |
| --- | --- | --- | --- |
| LB101 | yaml-syntax | error | 5 |
| LB102 | yaml-anchor | error | 5 |
| LB103 | yaml-tag | error | 5 |
| LB104 | yaml-documents | error | 5 |
| LB105 | yaml-timestamp | error | 5 |
| LB106 | yaml-duplicate-key | error | 5 |
| LB107 | yaml-number | error | 5 |
| LB108 | frontmatter-mapping | error | 5 |
| LB109 | not-canonical | warning | 6 |
| LB201 | id-format | error | 4 |
| LB202 | id-duplicate | error | 4 |
| LB203 | kind-unknown | error | 9 |
| LB204 | schema | error | 7, 8 |
| LB205 | recorded-by | error | 8.4 |
| LB206 | id-prefix | error | 4 |
| LB207 | reference-unresolved | error | 14 |
| LB208 | reference-kind | error | 14 |
| LB209 | link-folder | warning; error in a sealed entry | 14 |
| LB210 | link-dangling | warning | 14 |
| LB301 | identity-hash | error | 7 |
| LB302 | identity-duplicate | error | 7 |
| LB303 | locked-key | error | 7 |
| LB304 | relation-unknown | error | 7 |
| LB401 | status | error | 8.1 |
| LB402 | sealed-changed | error | 8.1 |
| LB403 | date | error | 8.1 |
| LB404 | subjects | error | 8.2 |
| LB405 | produces | error | 7 |
| LB406 | supersedes | error | 8.1 |
| LB407 | results | error | 8.2 |
| LB408 | results-table | error | 8.3 |
| LB409 | sealed-deleted | error | 8.1 |
| LB501 | schema-changed | error | 9 |
| LB502 | schema-invalid | error | 9 |
| LB503 | config-invalid | error | 10 |
| LB504 | timestamp-changed | error | 12 |
| LB601 | blob-missing | error in `verify`; warning elsewhere | 11 |
| LB602 | blob-hash | error | 11 |
| LB701 | unsigned-commit | warning | 15 |
| LB702 | timestamp-missing | warning | 12 |
| LB703 | timestamp-invalid | error | 12 |
| LB704 | signature-invalid | error | 15 |

A schema problem is reported under the rule for where it is: in `status` LB401, in
`recorded_by` LB205, in a `derived_from` relation LB304, in `subjects` LB404, in `results`
LB407, in `results_table` LB408, anywhere else LB204.

## 14. References and links

- **References** are the frontmatter's IDs: `subjects[].ref`, `derived_from[].id`,
  `produced_by`, `produces[]`, `supersedes` and `protocol`. Each names a record in the logbook
  (LB207) of the right type and kind (LB208): entities for subjects, parents, produced entities
  and protocols (of the kind's `protocol.kinds`, if any), entries for `produced_by` and
  `supersedes`.
- **Links in the body** (`[[…]]`, `![[…]]`, `[…](…)`) are for people; only references count as
  data. A link to a record is best written by ID, `[[LOT-01JDA9…|lot B]]`, which never changes.
- **A link to another file** is written by name, without a folder: `[[Plate reader protocol]]`,
  not `[[methods/Plate reader protocol]]` (LB209). A link by name still finds the file after a
  move, so a sealed entry's links survive the vault being reorganised. The rule is a warning
  in a draft and an error in a sealed entry.
- **A link in a sealed entry that resolves to nothing** is LB210, a warning: the file was
  renamed or deleted outside Ox. Ox refuses renames and trashing that would cause it.

## 15. Commits (phase B)

- Commits that change a logbook are signed, with the key Git signs with or their author's
  SSH key. An unsigned one is LB701, a warning until phase C makes it an error. A signature
  is a `gpgsig` (or `gpgsig-sha256`) header in the commit object.
- `verify`, in a Git repository, walks every commit up to `HEAD` that touches the logbook:
  each change against the rules, as `--range` does; tokens added; and each signature, read
  by `git log --format=%G?`. A signature that does not match its commit is LB704; one that
  cannot be checked here (no `gpg`, an expired or revoked key) is a warning. It checks that a
  signature is sound, not whose key made it: that is for Git's allowed signers.
- The branch that holds the logbook is protected on the remote: no force pushes, no deletion.
- `ox-gate validate --range <old>..<new>` checks every commit of a push against its parents
  (changes to sealed entries, locked keys, kind files and tokens) and the final tree (every
  other rule).
