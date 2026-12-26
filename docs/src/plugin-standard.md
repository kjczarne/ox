# The plugin standard

This page says what a plugin for Ox is, so that anyone, a person or a coding agent, can write one. It is version **1** of the standard, which is numbered apart from Ox. Within version 1, things are only added: a plugin written for it keeps working.

To use a plugin someone else wrote, see [Plugins of your own](plugins.md).

## A plugin's folder

A plugin is a folder, `.ox/extensions/<id>/` in a vault:

| File | What it is |
| --- | --- |
| `plugin.json` | The manifest (required) |
| `main.js` | One ES module with all the plugin's code (required) |
| `styles.css` | Styles, added to Ox's page while the plugin runs |
| `README.md` | What it does, shown in Settings |
| `data.json` | What the plugin keeps, made by `ox.storage` |

Ox runs no build. Write `main.js` by hand, or build it from TypeScript or several files with a tool of your choice. It must hold everything that runs: static imports of other files, packages or addresses are refused, and a plugin must not fetch code and run it, because what the user allows is what is in these files.

`ox plugin new word-goal` makes such a folder with a plugin that works; see [the commands](cli.md#plugins).

## The manifest

```json
{
  "standard": 1,
  "id": "word-goal",
  "name": "Word goal",
  "version": "0.1.0",
  "description": "Shows how many words a note has, and how many are left to a goal.",
  "author": "A. Writer",
  "license": "MIT",
  "uses": ["notes"],
  "contributes": {
    "renderers": ["word-goal"],
    "commands": [
      { "id": "word-goal:insert", "title": "Insert a word goal", "help": "Adds a word-goal block at the cursor." }
    ],
    "settings": [
      { "key": "goal", "name": "Goal", "type": "number", "default": 500 }
    ]
  }
}
```

| Key | What it is |
| --- | --- |
| `standard` | `1` |
| `id` | Small letters, digits and single dashes. The folder has the same name |
| `name`, `description`, `author` | Shown in Settings |
| `version` | The plugin's own version, such as `0.1.0` |
| `license` | Any licence: an SPDX expression such as `MIT`, or words |
| `homepage` | Where to read more (optional) |
| `ox` | The earliest version of Ox it works with, such as `1.13.0` (optional) |
| `uses` | What it touches: any of `notes`, `network` and `programs`, or an empty list. The user reads it before allowing the plugin. It is the author's word: Ox does not enforce it |
| `contributes` | Everything with a name that the plugin adds. What is not listed here cannot be registered |

`contributes` can have:

| Key | Each entry | Registered with |
| --- | --- | --- |
| `renderers` | A code block's language | `ox.registerRenderer` |
| `divs` | A fenced div's class (`::: {.name}`) | `ox.registerDiv` |
| `shortcodes` | A shortcode's name (`{{< name >}}`) | `ox.registerShortcode` |
| `commands` | `id`, `title`, and `help` in a sentence or two | `ox.registerCommand` |
| `views` | `id`, `title` | `ox.registerView` |
| `panels` | `id`, `title`, and `side`: `left` or `right` | `ox.registerPanel` |
| `fileViews` | `extensions` without the dot, `title` | `ox.registerFileView` |
| `urlSchemes` | A link's scheme, such as `isbn` | `ox.registerUrlHandler` |
| `settings` | `key`, `name`, `type`, `default`, and `desc` | `ox.settings()` reads them |

- **Names.** A command's ID begins with the plugin's ID and a colon. A view's or panel's does too, or is the plugin's ID. Names that Ox or a built-in plugin uses are refused: block languages such as `mermaid`, schemes such as `https`, and files such as `.md`.
- **Settings** have a `type`: `toggle`, `number` (with `min`, `max`, `unit`), `text` (with `placeholder`, `multiline`, `secret`) or `select` (with `options`, each a `value` and a `label`). They are kept in the vault, in `[plugins.<id>]` of `.ox/config.toml`, as the built-in plugins' are. `secret` only hides the text on the screen, so tell your users that a key kept there goes wherever the vault goes.

The whole format is a [JSON Schema](https://json-schema.org/), `standard/plugin/plugin.schema.json` in the repository. `ox plugin check` applies it, and `ox plugin skill` writes it out.

## The module

`main.js` exports one function, which gets `ox`:

```js
/** @param {import("./ox-plugin").Ox} ox */
export default function activate(ox) {
  ox.registerRenderer("word-goal", async (el, source, ctx) => {
    const note = await ox.notes.read(ctx.path);
    const words = note.text.split(/\s+/).filter(Boolean).length;
    el.textContent = `${words} of ${ox.settings().goal} words`;
  });
}
```

It runs each time the plugin starts: with Ox, when it is switched on, and after it changes. It may be `async`. The types are in `ox-plugin.d.ts`, which `ox plugin new` puts in the folder; an editor that knows TypeScript checks and completes from the comment above, with no build.

### Registering

| Method | Adds |
| --- | --- |
| `registerRenderer(lang, draw)` | Draws a code block: `draw(el, source, { path })` |
| `registerDiv(cls, draw)` | Draws a fenced div from its Markdown; `ctx.attrs` has its attributes |
| `registerShortcode(name, draw)` | Draws a shortcode in its line: `draw(el, { args, named }, { path })` |
| `registerCommand(id, run)` | What a command does. It is in the palette, and can have a [hotkey](keys.md) |
| `registerView(id, mount)` | A tab that is not a file: `mount(el, ctx)`, where `ctx.state` and `ctx.setState` keep things with the tab |
| `registerPanel(id, mount)` | A panel in a sidebar |
| `registerFileView(extension, mount)` | Shows files with that extension; `ctx.path` is the file |
| `registerStatusItem(name, { render, onClick })` | An item in the status bar |
| `registerUrlHandler(scheme, open)` | Opens links with that scheme |
| `registerCompletionSource(source)` | Completions in Markdown, as a CodeMirror completion source |
| `registerEditorExtension(make)` | A CodeMirror extension for each editor |

- **Cleaning up.** Whatever is registered goes when the plugin stops. For the rest (timers, listeners on `document`), use `ox.onDisable(fn)`. A function that draws or mounts can return a function that cleans up after it.
- **Errors** in drawing code show in place of the drawing. An error while starting shows in Settings, and Ox goes on without the plugin.
- **Drawing again.** A block stays as drawn until its text or the plugin's settings change. Call `ox.redraw()` when something else it shows has changed.
- **CodeMirror.** Use Ox's own modules, in `ox.codemirror` (`state`, `view`, `language`, `commands`, `autocomplete`, `search`, `lezerHighlight`). A plugin that brings a second copy of them does not work.

### Doing

| Part | Has |
| --- | --- |
| `ox.notes` | `list()`, `read(path)`, `edit(path, change)`, `write(path, text, hash)`, `create(path, text)`, `blob(path)`, `onChange(fn)` |
| `ox.query(text, path)` | Runs a [query](queries.md) |
| `ox.tasks` | `query(text)` in the language of [`tasks` blocks](tasks.md), `toggle(task)`, `setDate(task, field, date)` |
| `ox.editor` | The note in front: `path()`, `text()`, `selection()`, `insert(text)`, `replace(from, to, text)` |
| `ox.ui` | `notice`, `pick`, `ask`, `confirm`, `open(path)`, `openUrl(url)`, `openView(id)`, `theme()` |
| `ox.storage` | `get(key)`, `set(key, value)`: JSON, in the plugin's `data.json` |
| `ox.fetch(url, init)` | Like `fetch`, without the browser's limits on which sites answer |
| `ox.settings()`, `ox.onSettingsChange(fn)` | The plugin's settings, with defaults |
| `ox.render(el, text, path)` | Draws Markdown as Ox shows a note, with its links, embeds, images and maths |
| `ox.markdown(text)`, `ox.escape(text)` | Markdown as plain, safe HTML; text escaped for HTML |
| `ox.rpc(method, params)` | A method of Ox's core. **Experimental:** not part of the standard, and free to change in any release |

- **Changing a note** is safest with `edit(path, change)`: `change` gets the text as it is at that moment, with what the user has typed and not saved, and returns the new text. Ox puts it in the open editor too, and saves it.
- **Writing a note** with `write` takes the `hash` that `read` gave. If the file changed in between, `write` fails with the code `conflict` and changes nothing: read it again and make the change again. Rules that hold for you hold for a plugin: a sealed logbook entry, for one, cannot be written.
- **Lines and positions** count from 0.
- **Text from notes and the network is not HTML.** Put it in the page with `textContent`, `ox.render`, `ox.markdown` or `ox.escape`. With `innerHTML`, a note could run code with the plugin's access.
- **Colours** come from Ox's variables, such as `var(--text)`, `var(--muted)`, `var(--accent)`, `var(--border)` and `var(--bg-alt)`, so that a plugin fits the light and dark themes. A button with the class `btn` looks like Ox's own; give links a colour (`var(--link)`), or they get the browser's.

A plugin runs in Ox's page, so it can also reach what this page does not describe. Such things can change in any release.

## Where plugins run

A plugin runs in the browser window, the desktop app and Android alike. On a phone the window is narrow, there may be no keyboard, and there are no programs to run.

## Licences

The standard, its schema and types, the example plugins and the skill for agents are under the MIT licence. Ox itself is under the AGPL, version 3 or later.

A plugin may have any licence its author chooses, open or not. Ox's copyright holders allow plugins that use only what this page describes to be combined with Ox and passed on under their own licences.
