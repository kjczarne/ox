# Recipes

Each goes inside `export default function activate(ox) { … }`, with the names it registers in `plugin.json`.

## Draw a code block

`"contributes": { "renderers": ["countdown"] }`

```js
ox.registerRenderer("countdown", (el, source) => {
  const days = Math.ceil((new Date(source.trim()) - Date.now()) / 86_400_000);
  el.textContent = Number.isNaN(days) ? "Write a date, such as 2027-03-01" : `${days} days left`;
});
```

It may be `async`. An error it throws shows in place of the block. Return a function to clean up.

## Keep blocks current

```js
let timer;
ox.onDisable(ox.notes.onChange(() => {
  clearTimeout(timer);
  timer = setTimeout(ox.redraw, 300);
}));
ox.onDisable(() => clearTimeout(timer));
```

## A command that changes the note in front

`"commands": [{ "id": "my-plugin:sort", "title": "Sort the selected lines", "help": "Sorts the lines of the selection by letter." }]`

```js
ox.registerCommand("my-plugin:sort", () => {
  const s = ox.editor.selection();
  if (!s?.text) return ox.ui.notice("Select some lines first", "warn");
  // Whole lines, also when the selection begins or ends within one.
  const text = ox.editor.text();
  const from = text.lastIndexOf("\n", s.from - 1) + 1;
  const end = text.indexOf("\n", s.to);
  const to = end < 0 ? text.length : end;
  ox.editor.replace(from, to, text.slice(from, to).split("\n").sort((a, b) => a.localeCompare(b)).join("\n"));
});
```

A change made through `ox.editor` can be undone with the editor's undo. Prefer it to `ox.notes.write` for the note in front.

## Change another note

```js
await ox.notes.edit(path, (text) => `${text.replace(/\n*$/, "")}\n${line}\n`);
```

It works on the text as it is at that moment, also when the note is open and being typed in. The function gets the text and returns it changed; it must not be `async`, and may be called more than once. After the `await`, the change is on disk. If it throws, tell the user, and leave alone whatever you were going to remove elsewhere.

To make a file, use `ox.notes.create(path, text)`. It fails when there is one.

## Ask the user

```js
const folder = await ox.ui.pick("Which folder?", ["Projects", "Reading"]);
if (folder === null) return; // closed
const name = await ox.ui.ask("Name?", { placeholder: "A title" });
if (!name) return;
if (!(await ox.ui.confirm(`Make ${name}?`, "Make it"))) return;
```

## A view (a tab)

`"views": [{ "id": "my-plugin", "title": "My view" }]`, and a command to open it.

```js
ox.registerView("my-plugin", (el, ctx) => {
  let stopped = false;
  const filter = document.createElement("input");
  filter.value = ctx.state.filter ?? "";
  filter.addEventListener("input", () => (ctx.setState({ filter: filter.value }), void show()));
  const out = document.createElement("div");
  el.append(filter, out);
  async function show() {
    const r = await ox.query(`list from "Projects"`);
    if (stopped) return;
    const rows = r.groups.flatMap((g) => g.rows).filter((row) => row.path.includes(filter.value));
    out.textContent = r.errors.join("\n") || rows.map((row) => row.path).join("\n");
  }
  void show();
  const off = ox.notes.onChange(() => void show());
  return () => {
    stopped = true;
    off();
  };
});
ox.registerCommand("my-plugin:open", () => ox.ui.openView("my-plugin"));
```

`ctx.state` is kept with the tab. A view is mounted again each time its tab shows.

## A panel in the sidebar

`"panels": [{ "id": "my-plugin:words", "title": "Words", "side": "right" }]`

```js
ox.registerPanel("my-plugin:words", (el) => {
  const show = () => (el.textContent = `${(ox.editor.text() ?? "").split(/\s+/).filter(Boolean).length} words`);
  show();
  const timer = setInterval(show, 1000);
  return () => clearInterval(timer);
});
```

## The status bar

```js
ox.registerStatusItem("words", {
  render: () => {
    const text = ox.editor.text();
    return text === null ? null : { text: `${text.length} characters` };
  },
});
```

Ox asks again after each edit, after files and settings change, after `ox.storage.set` and after `ox.redraw()`. Keep it fast.

## Show a kind of file

`"fileViews": [{ "extensions": ["csv"], "title": "Table" }]`

```js
ox.registerFileView("csv", async (el, ctx) => {
  const file = await ox.notes.read(ctx.path);
  const table = document.createElement("table");
  for (const line of file.text.split("\n").filter(Boolean)) {
    const row = table.insertRow();
    for (const cell of line.split(",")) row.insertCell().textContent = cell;
  }
  el.replaceChildren(table);
});
```

Files must be UTF-8 text. Ctrl+E shows a file's text instead.

## Tasks

```js
const tasks = await ox.tasks.query("not done\ndue before in 3 days");
await ox.tasks.setDate(tasks[0], "due", "2027-03-01");
await ox.tasks.toggle(tasks[1]);
```

Read the tasks again after changing one: lines move.

## Show a note, or a part of one

```js
const note = await ox.notes.read(path);
const body = note.text.replace(/^---\n[\s\S]*?\n---\n/, "");
const stop = ox.render(el, body.split(/\n{2,}/).slice(0, 3).join("\n\n"), path);
```

Links, embeds, images, maths and blocks work, and links open as they do in the note. Call `stop()` before drawing again, and when the view closes. For a picture alone, use `URL.createObjectURL(await ox.notes.blob(path))`; for a web page, `ox.ui.openUrl(url)`.

## A block that waits for something

A block is drawn again in the same element, which Ox empties first. If the earlier drawing is still waiting, it must not write any more:

```js
ox.registerRenderer("my-plugin", (el, source, ctx) => {
  let stopped = false;
  void (async () => {
    const note = await ox.notes.read(ctx.path);
    if (stopped) return;
    el.textContent = `${note.text.length} characters`;
  })().catch((e) => { if (!stopped) el.textContent = String(e.message ?? e); });
  return () => (stopped = true);
});
```

With an `async` drawing function, build everything first and put it in `el` once, at the end.

## The network

`"uses": ["network"]`

```js
const res = await ox.fetch("https://api.example.org/items", { headers: { Accept: "application/json" } });
if (!res.ok) throw new Error(`The server answered ${res.status}`);
const items = await res.json();
```

Send only what the feature needs, and say in the description what is sent and where. A `text` setting with `"secret": true` can hold a key, but it is kept in the vault: tell the user.

## Keep something

```js
const seen = ox.storage.get("seen") ?? [];
await ox.storage.set("seen", [...seen, path]);
```

It is in the vault, in the plugin's `data.json`. What the user should read or edit belongs in a note or a setting.

## Mark something in the editor

```js
const { Decoration, MatchDecorator, ViewPlugin } = ox.codemirror.view;
const marks = new MatchDecorator({ regexp: /\bTBD\b/g, decoration: Decoration.mark({ class: "my-plugin-tbd" }) });
ox.registerEditorExtension(() =>
  ViewPlugin.fromClass(
    class {
      constructor(view) {
        this.deco = marks.createDeco(view);
      }
      update(u) {
        this.deco = marks.updateDeco(u, this.deco);
      }
    },
    { decorations: (v) => v.deco },
  ),
);
```

## Completions

```js
ox.registerCompletionSource((ctx) => {
  const word = ctx.matchBefore(/%%\w*/);
  if (!word) return null;
  return { from: word.from, options: [{ label: "%%draft" }, { label: "%%review" }] };
});
```
