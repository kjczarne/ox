---
aliases:
  - A stronger template engine
tags:
  - ox
  - proposals
  - templates
created: 2026-11-27
updated: 2026-12-22
status: implemented
---

# P1. A stronger template engine

**Status: implemented** on 2026-11-28, and added to [the design document](../DESIGN_DOC.md) as OX-52–55; the agents' tool followed on 2026-12-17 as OX-175.

- **Decisions,** taken from the recommendations below:
  - The opt-in is the frontmatter key `ox-template: jinja`.
  - `tasks()` and `query()` read the index as it is, but the editor saves open notes before it renders a template (unless autosave is off), so they see pending edits.
  - Templater's JavaScript is not run. A pick from a list and a table of contents become `choose()` and a loop over `this.headings` (the guide shows both; both were tried in a scratch vault). A template that reshapes frontmatter objects in JavaScript has no equivalent, and no sandboxed JavaScript templates were added.
- **Different from the plan:**
  - MiniJinja is version 3.1. Its fuel (a cap on instructions) stops a runaway loop, and its whitespace options are set through `SyntaxConfig`.
  - Whitespace: a line holding only a block tag leaves no line (`trim_blocks` and `lstrip_blocks`), and the file's last newline stays. A missing value prints as nothing rather than "None".
  - The opt-in line becomes a Jinja comment rather than being cut, so the line numbers in error messages match the file.
  - Prompts are asked in rounds rather than in exactly two passes: an answer can lead the template to a question it had not reached, and the editor asks that in the next round (at most ten rounds).
  - The clipboard is a question of its own: the editor reads it only when the template uses it.
  - `choose()` takes `question=` as well as the list and a default. `note()` returns an object whose fields are read only when used; a field it does not know is looked up in the frontmatter (`note("Alpha").status`); printed, it is a link. Tasks and query rows gain `link` and `note`.
  - A `date` filter formats dates written as text (`{{ t.due | date("D MMM") }}`), and `today` and `now` are always the real date and time, while `date()` is the note's date.
  - The Kanban board's "new note from card" now shows the template's error instead of saying it was not found.
- **Measured:** on a copy of a real vault of a few thousand notes (release build), a whole-vault `query()` takes 173 ms, the same as the query block; `tasks()` and `files()` add nothing measurable. A daily note from a Jinja template with all three is ready in 0.2 s, against 0.05 s for the plain template.
- **Agents** (2026-12-17, OX-175): `list_templates`, and `new_note_from_template`, which renders a template as the editor does. A template's questions cannot be asked in rounds through MCP, so the first call makes nothing and returns them, each with its key, default and options; the agent calls again with `answers`, or `defaults: true`. The note is made through the save path's create, never over a note that exists.

## 1.1 Today

The core expands Obsidian-style placeholders with regular expressions (`crates/ox-core/src/template.rs`): `{{title}}`, `{{date}}` and `{{time}}` with Moment.js formats and date arithmetic (`{{date+1d:YYYY-MM-DD}}`), `{{yesterday}}`, `{{tomorrow}}`, `{{folder}}`, `{{path}}` and `{{filename}}`. The Templates plugin (`ui/src/plugins/templates/`) fills in the interactive ones, `{{prompt:Question|default}}`, `{{selection}}`, `{{clipboard}}` and `{{cursor}}`, and applies folder templates. Unknown placeholders are left as they are, which matters: a literature-note template for Obsidian's Citations plugin uses `{{authorString}}`, `{{year}}`, `{{DOI}}` and `{{zoteroSelectURI}}`, which that plugin fills, not core templates.

There are no conditions, loops, includes or lookups into the vault.

## 1.2 Proposal

Add [MiniJinja](https://github.com/mitsuhiko/minijinja) (Jinja2 syntax, Rust) to the core, as an opt-in engine for templates that need more than placeholders.

- **Syntax:** `{% if %}`, `{% for %}`, filters (`| upper`, `| default("…")`), `{% include "Header" %}` to reuse a template, macros. Templates still render to plain Markdown.
- **Sandbox:** MiniJinja can reach nothing outside what Ox passes in. Templates load only from the templates folder and `.ox/templates/`, through a custom loader.
- **In the core:** daily notes created by the core, the command line and agents render templates the same way the editor does.
- **Opting in:** a template turns the engine on with a frontmatter key, `ox-template: jinja`, which is removed from the output. Templates without it keep today's behaviour, so templates written for other plugins (the Citations plugin's literature notes) are untouched. Rejected alternative: always running MiniJinja, because it turns unknown `{{placeholders}}` into errors or empty text.
- **Compatibility inside Jinja templates:** Obsidian placeholders that are not valid Jinja (`{{date:YYYY}}`, `{{date+1d}}`) are translated before rendering (`{{ date("YYYY") }}`, `{{ date(offset="+1d") }}`), so a template can be upgraded by adding the key and nothing else.

Ox functions and values to offer (first cut):

| Name | Gives |
| --- | --- |
| `title`, `path`, `folder`, `filename` | As today |
| `date(format, offset)`, `time(format)`, `today`, `now` | Dates with Moment.js formats and offsets such as `"+1w"` |
| `prompt("Question", default)` | An answer from the user (see below) |
| `choose(["Europe", "Asia"], default)` | One of a list, picked by the user in the palette (Templater's `tp.system.suggester`) |
| `this.headings`, `this.text` | The note the template is inserted into (for a table of contents) |
| `selection`, `clipboard` | As today |
| `tasks("not done\ndue today")` | Tasks from a Tasks query, as a list of objects (description, due, path…) |
| `query("LIST FROM #project")` | Rows from the Dataview-like query language |
| `note("Projects/Alpha").frontmatter.status` | Another note's frontmatter, headings or text |
| `files(folder="Literature", tag="paper")` | Notes in a folder or with a tag |
| `cursor()` | Where the cursor goes |

**Prompts** need the editor: the core renders in two passes. The first collects the `prompt()` calls (rendering with placeholder answers), the editor asks them, and the second pass renders with the answers. Daily notes made by the core take the defaults, as now.

Example:

```jinja
---
ox-template: jinja
tags: [daily]
date: {{ date("YYYY-MM-DD") }}
---
# {{ title }}

{% set due = tasks("not done\ndue before tomorrow") %}
{% if due %}
## Due today
{% for t in due %}- [[{{ t.path }}|{{ t.description }}]]
{% endfor %}
{% endif %}
## Notes
{{ cursor() }}
```

## 1.3 Steps

1. `minijinja` in `ox-core`; `template::render` picks the engine by the frontmatter key.
2. The pre-translation of Obsidian placeholders, with tests on every placeholder `template.rs` knows.
3. The functions above, backed by `rpc::dispatch` (`tasks.query`, `query.run`, `note.read`) so they match what blocks show.
4. Two-pass prompts: `template.render` returns the questions when there are any; `ui/src/plugins/templates/` asks them and calls again.
5. Guide: a "Templates with logic" section in `docs/src/daily.md`.

## 1.4 Decisions

- The opt-in: the frontmatter key (recommended), a file extension such as `.jinja.md`, or a plugin setting naming template folders.
- Whether `tasks()` and `query()` read the index as it is when the template runs (simple), or wait for pending saves.
- Templater (`<%* … %>` JavaScript): not run by Ox, which would mean a JavaScript engine and code with access to the vault. What Templater templates commonly do:
  - **Pick from a list:** `choose()` covers it.
  - **List the note's headings as links:** a loop over `this.headings` covers it.
  - **Reshape nested frontmatter objects in JavaScript:** no equivalent.

  Decide whether the last one matters enough to keep JavaScript templates (for example, by running them in the sandboxed frame that `query` view scripts already use).

## 1.5 Risks

- Error messages: a mistake in a Jinja template should name the template and line in a notice, not produce a half-written note. Render fully before creating the file.
- Vault lookups in a template that runs on every new daily note must stay fast; the index makes them cheap, but `query()` over the whole vault should be measured.
