# Frontmatter schemas

A schema says what a kind of note should have in its frontmatter: which keys are required, what values they take, and what they mean. Ox checks notes against their schema as you type, completes keys and values from it, and shows its descriptions on hover.

## Writing a schema

A schema is a [JSON Schema](https://json-schema.org/) (draft 2020-12), written in YAML or JSON, in `.ox/schemas/`. The file name is the schema's name, optionally with a version:

```yaml
# .ox/schemas/project.yaml
type: object
required: [status, owner]
properties:
  status:
    description: Where the project stands
    enum: [planned, active, done]
  owner:
    type: string
    description: Who runs it
  due:
    type: string
    format: date
  budget:
    type: number
    default: 0
```

`project.yaml` is the schema `project`; `sample@1.2.yaml` is version 1.2 of the schema `sample`. A schema's versions can also live in a folder of their own, one level down: `lot/1.yaml` and `lot/2.yaml` are `lot@1` and `lot@2`. To keep schemas elsewhere, list the folders in the [configuration](config.md#schemas):

```toml
[schemas]
dirs = [".ox/schemas", "Meta/Schemas"]
```

## Which notes a schema applies to

**By kind.** A note with `kind:` in its frontmatter uses that schema: `kind: project` uses `project.yaml`, `kind: sample@1.2` uses `sample@1.2.yaml`, and `kind: sample` uses the unversioned file if there is one, else the highest version.

**By rule.** For notes without `kind`, rules in `.ox/config.toml` pick a schema; the first rule that matches wins:

```toml
[[schemas.rules]]
folder = "Projects/**"   # a path pattern: ** any folders, * any name; a plain folder means everything in it
schema = "project"

[[schemas.rules]]
tag = "meeting"           # notes tagged #meeting, or a tag under it
schema = "meeting"
```

Other notes have no schema and only get the base checks.

## Base checks

Every note, with or without a schema, is checked for:

- YAML that parses,
- frontmatter that is a set of `key: value` lines,
- `tags` and `aliases` that are a list of strings or one string (empty entries are ignored; numbers and tags with spaces get a warning),
- dates that are real dates: `date: 2026-02-30` is an error, and a date-like key (`date`, `created`, `updated`, `due` and so on) holding something other than a date (`2026-11-27`, a date and time, or a period such as `2026-W48`, `2026-11` or `2026-Q4`) gets a warning.

Values containing `{{` are template placeholders and are not checked, so templates do not show problems.

## In the editor

- **Problems** are underlined as you type; hover for the message. The status bar counts errors (●) and warnings (▲) in the note; click the count to list them (`problems:note`).
- **Completion** in frontmatter offers the schema's keys you have not used yet (required ones first), then enum and boolean values after `key: `, tags under `tags:`, and schema names under `kind:`.
- **Hover** over a key to see its description, type, whether it is required, and its default.
- **`frontmatter:insert-required`** adds the required keys the note is missing (with the schema's `default` where it has one), creating the frontmatter if there is none.

A [section's metadata](sections.md) gets the same help, with the schema its `kind:` names.

## Problems

`problems:vault` lists every problem in every note; type to filter, Enter to jump to it. From the command line, `ox validate` prints the same list (and `ox validate NOTE` one note's), and exits with status 1 when there are problems, so you can use it in scripts or a Git hook. Agents get the same answers from the MCP `validate` tool.
