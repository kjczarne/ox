---
name: ox-plugin
description: Write, change, check and try plugins for Ox, the keyboard-first editor for a folder of Markdown notes. Use when the user wants Ox to do something new (draw a kind of code block, add a command, a tab, a sidebar panel, a status bar item, a viewer for a kind of file, an editor extension), names a folder in .ox/extensions/, or has a plugin.json with "standard" in it.
license: MIT
---

# Writing plugins for Ox

A plugin is a folder with `plugin.json` (what it is and adds), `main.js` (one ES module) and perhaps `styles.css` and `README.md`. It runs in Ox's page with full access to the user's notes and computer, after the user has allowed it.

## Which kind of plugin

- **An outside plugin** (this skill): a folder in a vault's `.ox/extensions/`. Choose this unless the user is working on Ox's own source code.
- **A built-in plugin**: part of Ox's repository, needed only when the feature must change Ox's core. Read `references/built-in.md`.

First check that Ox does not do it already: it has queries, tasks, Kanban boards, databases, templates, Mermaid and more. If a query block or a setting is enough, say so.

## Steps

1. **Make it.** `ox plugin new <id>` in a working folder, not in the user's vault. The ID is small letters, digits and dashes. The folder it makes is a plugin that works; replace what it does.
2. **Write `plugin.json` first.** List everything the plugin adds under `contributes`: what is not there cannot be registered. State in `uses` what it touches (`notes`, `network`, `programs`). Ask the user for the author's name and the licence, or say which you put.
3. **Write `main.js`.** Use only what `references/ox-plugin.d.ts` declares; do not guess at methods. `references/recipes.md` has a short, working pattern for each kind of contribution: read the ones you need.
4. **Check it.** `ox plugin check <folder>` until it reports no errors. It does not run the plugin.
5. **Try it.** `ox plugin dev <folder>` serves Ox on a scratch vault and prints an address. Open it in a browser you can drive, and do what the user will do. Each change to the files reloads the plugin. The scratch vault holds one new note; its folder is in the output, and you can put more notes there. For what depends on folders or age, make a vault of invented notes and give it with `--vault` (`touch -d` sets a file's date). Without a browser to drive, say that the plugin has been checked but not run, and give the user the command with `--open`.
6. **Hand it over.** Copy the folder to `<vault>/.ox/extensions/<id>/` only if the user asked for it to be installed. Then tell them:
   - what it does, and what it reads, changes or sends;
   - that they allow it themselves in **Settings → Plugins**, where it gets full access;
   - what you tried, and what you could not.

## Rules

- **Never allow a plugin yourself.** Do not edit Ox's `extensions.json`, call `extensions.allow`, or click the button for the user. Allowing is their decision.
- **Try plugins on the scratch vault,** or a copy. Never run a new plugin on the user's vault with `--vault` unless they asked.
- **Text is not HTML.** Put text from notes, settings, file names and the network in the page with `textContent`, `ox.render()` or `ox.escape()`, never straight into `innerHTML`: it would run with full access.
- **All code is in `main.js`.** No imports, no scripts loaded from an address, no `eval` of fetched text. If a library is needed, bundle it into the file and tell the user.
- **Change notes with `ox.notes.edit`,** which is safe while the user types in the note. With `write`, use the hash from `read`, and on an error with `code === "conflict"` start again. When moving text, take it away from one place only after the other is saved. Change only the part that needs changing, and keep the rest byte for byte.
- **Clean up.** Give every timer, listener and observer to `ox.onDisable`, or stop it in the function a view returns.
- **Do not use `ox.rpc`** when anything else will do. It is experimental: say so if the plugin depends on it.

## Mistakes to look for

- **A block that does not update.** Ox keeps a drawn block until its text or the plugin's settings change. Call `ox.redraw()` from `ox.notes.onChange`, a moment after the last change.
- **A drawing that finishes late.** After an `await`, a view may have closed or been drawn again: check before touching the page.
- **`@codemirror/…` bundled in.** A second copy does not work. Use `ox.codemirror.view`, `.state` and the others.
- **Colours that vanish in the dark theme.** Use `var(--text)`, `var(--muted)`, `var(--accent)`, `var(--border)`, `var(--bg-alt)`, `var(--link)`, `var(--warn)`.
- **Too wide on a phone.** Views and blocks can be 360 pixels wide. Let rows wrap. Do not rely on hovering or a keyboard.
- **Keys taken from the editor.** Every action should be a command, so that the user can choose its hotkey. Do not listen for keys on `document`.
- **Working only in Chrome.** The desktop app on Linux uses WebKitGTK: avoid features that only Chrome has.
- **A ticked task is not just `- [x] text`.** Ox can add the date when a task is completed (`- [x] text ✅ 2026-12-26`), and lines can hold other fields. Compare `description` from `ox.tasks.query`, which leaves them out, not the line.
- **Notes shown with `ox.markdown`.** It leaves links to notes, embeds, images and maths as text. To show a note or a part of one, use `ox.render(el, text, path)`.
- **Unstyled buttons and links.** Give buttons the class `btn`, and links `color: var(--link)`.
- **Age from `mtime`.** Syncing or copying a vault can reset it. Prefer a date in the note or its name, and say so when there is none.
- **Wrong line.** Lines count from 0, in tasks and in `ox.ui.open`.

## References

- `references/standard.md`: the standard in full: files, manifest, names, licences.
- `references/ox-plugin.d.ts`: every method, with its types.
- `references/plugin.schema.json`: the manifest's schema.
- `references/recipes.md`: patterns to copy.
- `references/built-in.md`: plugins inside Ox's repository.
