---
aliases:
  - Ox plugin standard
  - Ox outside plugins
tags:
  - ox
  - proposals
  - plugins
  - agents
created: 2026-12-26
updated: 2026-12-26
status: implemented
---

# P22. An Open Standard for Plugins, and a Skill for Writing Them

[P22](P22-plugin-standard.md). Proposed on 2026-12-26, from the user's request: an open standard for plugins, and a skill for AI agents that makes new plugins easy to implement.

Agreed on 2026-12-26 with the answers in [Decisions](#4-decisions). The first draft ran outside plugins in a sandbox; the user chose full access, at the user's own responsibility, and sections 2.1, 2.2 and 5 were rewritten for it. Built the same day, after P23, on the branch `proposal-22-plugin-standard`, as OX-207 to OX-211 in the design doc. Section 6 says what turned out differently.

It covers OX-7 of the [design doc](../DESIGN_DOC.md) (an extension API, loaded from `.ox/extensions/`), whose loading half was never built. [P23](P23-build-selection.md), choosing the plugins a build holds, shares the manifest and is best built first (see [Steps](#3-steps)).

## 1. Today

### In Ox

- **The API exists, for built-in plugins only.** `ui/src/plugins.ts` gives a plugin a `PluginContext`: renderers for code blocks, divs and shortcodes; commands, views, panels, file views, status items; editor extensions, completions, link and URL handlers; settings. All 24 plugins use it, and switching one off takes away everything it registered.
- **Nothing loads a plugin from outside.** `main.tsx` imports each plugin and registers it. `.ox/extensions/` is named in the design doc and read by nothing.
- **The API is not enough by itself.** Every built-in plugin also imports Ox's internals: 23 of the 24 use `actions.ts`, and nearly all use `api.ts` and `state.ts`. Reading a note, saving one, showing a notice or asking the user for a choice has no stable, documented form.
- **What a plugin is can be learnt only by running it.** Its name, settings and views are in its code, so nothing can list or check a plugin without loading it.
- **Untrusted code already runs safely in one place.** An anywidget widget's code comes from a notebook's kernel and runs in a sandboxed frame, talking to Ox by messages (`ui/src/render/widgets/anywidget.ts`).
- **Nothing tells an agent how to write a plugin.** AGENTS.md says where plugins are and what "done" means, and the API's documentation is its comments.

### Elsewhere

- **Obsidian:** a plugin is a folder with `manifest.json`, `main.js` and an optional `styles.css`. It runs in the app's page with full access to the vault, the network and, on a computer, Node. Trust is all or nothing.
- **Agent Skills** ([agentskills.io](https://agentskills.io/specification.md)) is an open format for instructions to agents: a folder with a `SKILL.md`, whose frontmatter has a `name` and a `description`, and optional `scripts/`, `references/` and `assets/`. Claude Code and other agents read it.

## 2. Proposal

Four parts: a written standard, a loader that runs the plugins the user allows, commands for authors, and the skill.

### 2.1 The standard

A page of the guide, `docs/src/plugin-standard.md`, with a JSON Schema for the manifest and TypeScript types for the API. It has a version of its own (`1`), apart from Ox's. Within version 1, things are only added.

A plugin is a folder, `.ox/extensions/<id>/`:

| File | What it is |
| --- | --- |
| `plugin.json` | The manifest (required) |
| `main.js` | One ES module (required). It may be written by hand or built from TypeScript; Ox runs no build |
| `styles.css` | Its styles, added to Ox's page while the plugin is on |
| `README.md` | What it does, shown in Settings |

The manifest says everything Ox needs before running any code:

```json
{
  "standard": 1,
  "id": "word-goal",
  "name": "Word goal",
  "version": "0.1.0",
  "description": "A progress bar for a note's word count.",
  "author": "A. Writer",
  "license": "MIT",
  "uses": ["notes", "network"],
  "contributes": {
    "renderers": ["word-goal"],
    "commands": [{ "id": "word-goal:insert", "title": "Insert a word goal", "help": "Adds a word-goal block at the cursor." }],
    "settings": [{ "key": "goal", "name": "Words", "type": "number", "default": 500 }]
  }
}
```

- **`uses`** says what the plugin touches (`notes`, `network`, `programs`), for the user to read before allowing it. It is the author's statement: Ox does not enforce it.
- **Settings** use today's `SettingSpec`, which is already plain data. They are kept in `[plugins.<id>]`, as for built-in plugins.
- **Commands carry their help text,** so the rule that every command has help holds for outside plugins too.
- **Names cannot clash.** Command and view IDs begin with the plugin's ID. An ID or block language that Ox or a built-in plugin uses is refused, with the reason in Settings.

The module exports one function, with the same names as today's API:

```js
export default function activate(ox) {
  ox.registerRenderer("word-goal", async (el, source, ctx) => {
    const note = await ox.notes.read(ctx.path);
    el.textContent = `${note.text.split(/\s+/).length} / ${ox.settings().goal} words`;
  });
}
```

Version 1 has two halves:

| Half | In version 1 | Not part of the standard |
| --- | --- | --- |
| Registering | Code-block, div and shortcode renderers, commands, views, panels, file views, status items, link and URL handlers, completions, and editor extensions, for which `ox.codemirror` hands over Ox's own CodeMirror modules (a second copy would not work) | Ox's internal modules |
| Doing | `ox.notes` (list, read, write, on change), `ox.query`, `ox.tasks`, `ox.editor` (path, selection, insert), `ox.ui` (notice, pick, ask, open), `ox.storage`, `ox.fetch` | The core's other methods: reachable through `ox.rpc`, marked experimental, and free to change |

`ox.notes.write` goes through the core's save path with the hash of the version it read, so a plugin cannot overwrite a change silently, nor write to a sealed note.

### 2.2 The loader, and allowing a plugin

- **An allowed plugin runs in Ox's page with full access,** as in Obsidian: every note, the network, and whatever the core can do, running programs included. The user allows it at their own responsibility.
- **Nothing runs before the user allows it on this device.** A vault syncs, and agents can write files in it, so a plugin's folder arriving must not run anything. Settings lists it as *New*, with its author, what it says it uses, and a plain warning that it gets full access. Allowing it records a hash of its files outside the vault. When a file changes, the plugin stops until it is allowed again.
- **It gets today's `PluginContext`** plus the doing half, so switching it off, its tabs and its settings work as for built-in plugins.
- **A plugin that fails to load or start** shows its error in Settings, and Ox starts without it. `ox --no-extensions` and the same switch on `ox-desktop` start Ox with none, for one that breaks the page.

### 2.3 For authors

| Command | Does |
| --- | --- |
| `ox plugin new <id>` | Makes a folder with a manifest, a module, the types and a README |
| `ox plugin check <folder>` | Checks the manifest against the schema, the files, IDs, help texts, and that the module parses. Prints problems as `file:line`, and exits with an error for scripts and agents |
| `ox plugin dev <folder>` | Allows this folder on this device while the command runs, and reloads the plugin at each change |

Installing is copying a folder. There is no marketplace or automatic updating in this proposal.

Two example plugins live in the repository, `examples/plugins/`, and the end-to-end tests load them: a renderer that reads notes, and a view with a command and settings.

### 2.4 The skill

`skills/ox-plugin/`, in the Agent Skills format, so it is not tied to one agent:

- **`SKILL.md`,** short: when to use it; first decide whether the feature is an outside plugin or a built-in one; then the loop of `ox plugin new`, write, `ox plugin check`, try it in a scratch vault, and report what was checked.
- **`references/`:** the standard and the API's types, copied from their one source by a build step, with a test that fails when they differ; a recipe for each kind of contribution; and the pitfalls (WebKitGTK, phone width, themes, untrusted HTML in the page).
- **A branch for built-in plugins:** those need the core, or Ox's internals. It points to AGENTS.md: a proposal first when the feature is larger than a fix, then the module, its model tests, help, the guide and the parity table.

`ox plugin skill <folder>` writes the skill out from the binary, so its version matches the Ox that will run the plugin. Which folder an agent reads skills from is the agent's own convention, so the command asks for it instead of guessing.

The skill is tested by use: a fresh agent with only the skill gets three tasks (a renderer, a view with settings, a command that edits a note), and what it gets wrong is fixed in the skill or in `ox plugin check`.

## 3. Steps

Effort is an agent's working time, test runs included, and is a rough estimate; it leaves out the user's reviews.

| # | Step | Effort |
| --- | --- | --- |
| 1 | The standard, the manifest's schema and the types | 10 min |
| 2 | The core: finding plugins, checking manifests, allowing by hash on this device | 15 min |
| 3 | The loader: the module and its styles, the registering half, CodeMirror's modules, starting without plugins | 15 min |
| 4 | The doing half: notes, query, tasks, editor, interface, storage, fetch | 20 min |
| 5 | Settings: new, allowed, changed and failed plugins, with the warning | 10 min |
| 6 | `ox plugin new`, `check`, `dev`, `skill`, and the two examples | 15 min |
| 7 | The skill, and its three trials | 15 min |
| 8 | End-to-end tests, WebKitGTK and the Android emulator, the guide | 30 min |

A little over two hours. Steps 1 to 5 make outside plugins work; 6 and 7 can follow on their own.

**P23 first.** It gives each built-in plugin a manifest and unties the plugins from each other, which shows whether the manifest is right before it is published as a standard.

## 4. Decisions

Taken by the user on 2026-12-26.

| # | Question | Decision |
| --- | --- | --- |
| 1 | A sandbox, or Ox's page with full access? | **Full access, at the user's own responsibility.** The recommendation was the sandbox. Allowing each plugin on each device stays, as the point where the user takes that responsibility |
| 2 | Editor extensions? | **Yes,** as decision 1 makes them possible |
| 3 | The licence? | **MIT** for the standard, types, examples and skill; Ox stays AGPL-3.0. **A plugin may have any licence its author chooses,** and the standard says so |
| 4 | Do built-in plugins move to the standard? | **Only their manifests** (P23); the recommendation, not discussed |
| 5 | JavaScript or TypeScript? | **Ox loads JavaScript,** with types for checking; the recommendation, not discussed |
| 6 | Obsidian's plugins? | **Not supported;** the recommendation, not discussed |
| 7 | Android? | **Yes,** each plugin allowed on the phone itself; the recommendation, not discussed |
| 8 | P22 or P23 first? | **P23** |

## 5. Risks

- **An allowed plugin can do anything the user can in Ox:** read and send away every note, or run a program. Only the user's judgement stands in the way, so the warning must be plain, and a changed plugin must ask again.
- **Allowing by habit.** An agent that writes a plugin will ask for it to be allowed. The skill tells it to say what the plugin touches, and never to edit the record of allowed plugins itself.
- **A plugin can break the page.** Starting without plugins is the way back.
- **A published API is a promise.** Version 1 is kept small, and `ox.rpc` is marked experimental. With full access, plugins can also reach into the page in ways the standard does not cover; those may break at any release.
- **Any licence, beside an AGPL program.** Plugins run inside Ox, so the copyright holder's permission is written into the standard. Whether it needs a formal exception beside `LICENSE` is checked before it is published.
- **The skill goes stale.** Its references are generated and tested against the source.

## 6. As built

- **`ox plugin dev` runs an Ox of its own,** on a scratch vault unless one is given, instead of allowing the folder in an Ox already running. Nothing is recorded, and it ends with the command.
- **Plugins wait after a start that did not finish.** A phone has no command line for `--no-extensions`, so this is its way back.
- **All code is in `main.js`.** Imports of files or addresses are refused, as their code would not be part of what the user allowed. Code fetched and run cannot be detected; the standard forbids it.
- **Commands take their title and help from the manifest,** and only what the manifest names can be registered.
- **`ox plugin check` finds syntax errors with Node,** and says so when Node is not there: Ox has no JavaScript parser of its own.
- **The skill's three trials** (a habit block, a tab of old notes, a command that moves lines to another note) all ended with plugins that worked. They led to:
  - `ox.notes.edit`, as writing a note that was being typed in could leave the editor in conflict without the plugin's text. `ox.notes.write` goes through the open editor too;
  - `ox.render`, `ox.notes.blob` and `ox.ui.openUrl`, as plain HTML from Markdown has no working note links or pictures, and a click on a web link took Ox's page away. Such links now open outside;
  - fixes to the template and the skill: colours, done dates on ticked tasks, drawings that finish late, notes to test with.
- **A bug in Ox came to light and was fixed:** two saves close together could be announced as a change on disk, though nothing had come in.
- **The licence:** the standard's page says that Ox's copyright holders allow plugins to be combined with Ox under their own licences. Whether `LICENSE` needs a formal exception for it is still to be checked by the user before the standard is published.
