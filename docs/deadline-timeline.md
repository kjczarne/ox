# Deadline timeline for the daily note

**Ox now has this built in:** the deadline timeline plugin's `timeline` block does the same in four lines, with editing, dragging and dependency arrows (see "Deadline timeline" in the README):

````markdown
```timeline
not done
path does not include Projects/Chores.md
window 3 days before, 3 weeks after
```
````

The rest of this page is kept as an example of a `query` block with a `VIEW` script.

An Ox `query` block that replaces a `dataviewjs` deadline timeline in a daily template. Paste it where that timeline was (you can keep the `dataviewjs` block during the switch-over: Obsidian shows `query` as code, and Ox shows `dataviewjs` as code).

It is centred on the note's own date (`this.date`, the daily note's date), so the template needs no `{{date}}` in it. Click a row to edit the task; Ctrl/Cmd-click opens the note at the task.

````markdown
```query
TASK WHERE !checked AND due AND !contains(file.path, "Projects/Chores.md") SORT due
VIEW
const DAYS_BACK = 3;   // days shown before the note's date
const DAYS_AHEAD = 21; // days shown after it
const MAX_LATER = 8;   // chips shown for tasks beyond the window

const today = ox.date(ox.this?.date ?? ox.today);
const N = DAYS_BACK + DAYS_AHEAD + 1;
const first = ox.addDays(today, -DAYS_BACK);
const last = ox.addDays(first, N - 1);
const col = (d) => ox.days(first, d);
const fmt = (d, o) => d.toLocaleDateString(undefined, o);

const items = ox.tasks
  .map((t) => {
    const due = ox.date(t.due);
    const starts = [t.start, t.scheduled].filter(Boolean).map(ox.date);
    let from = starts.length ? new Date(Math.min(...starts)) : due;
    if (from > due) from = due;
    return { t, due, from, left: ox.days(today, due), text: ox.clean(t.description) || "(untitled task)" };
  })
  .sort((a, b) => a.due - b.due);

const level = (n) => (n < 0 ? "over" : n === 0 ? "today" : n <= 3 ? "soon" : n <= 7 ? "week" : "later");
const badge = (n) => (n < 0 ? `${-n}d late` : n === 0 ? "today" : `${n}d`);
const act = (it, ev) => (ev.ctrlKey || ev.metaKey ? ox.open(it.t.path, it.t.line) : ox.edit(it.t));

ox.css(`
  .dl { font-size: var(--font-ui-smaller); margin: 0.25em 0 1em; }
  .dl-scroll { overflow-x: auto; }
  .dl-row { display: grid; min-width: 540px; }
  .dl-row > * { grid-row: 1; }
  .dl-label { grid-column: 1; display: flex; align-items: center; gap: 0.5em; min-width: 0; padding-right: 0.6em; }
  .dl-text { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .dl-badge { flex: none; color: var(--text-muted); font-variant-numeric: tabular-nums; }
  .dl-cell { border-left: 1px solid var(--background-modifier-border); min-height: 1.9em; }
  .dl-cell.is-weekend { background: var(--background-secondary); }
  .dl-cell.is-month { border-left: 2px solid var(--text-faint); }
  .dl-cell.is-today { background: color-mix(in srgb, var(--interactive-accent) 20%, transparent); }
  .dl-head .dl-label { color: var(--text-muted); font-weight: 600; }
  .dl-head .dl-cell { text-align: center; line-height: 1.15; padding: 2px 0; color: var(--text-faint); font-size: 0.85em; }
  .dl-head .dl-cell.is-today { color: var(--text-normal); font-weight: 700; }
  .dl-task { cursor: pointer; border-top: 1px solid var(--background-modifier-border); }
  .dl-task:hover .dl-text { color: var(--text-accent); }
  .dl-bar { align-self: center; height: 0.7em; margin: 0 2px; border-radius: 99px; background: var(--dl-c); position: relative; z-index: 1; }
  .dl-bar.is-point { width: 0.7em; justify-self: center; margin: 0; }
  .dl-bar.is-clipped { width: auto; justify-self: stretch; margin-left: 0; border-radius: 0 99px 99px 0; }
  .lv-over  { --dl-c: var(--color-red); }
  .lv-today { --dl-c: var(--color-orange); }
  .lv-soon  { --dl-c: var(--color-yellow); }
  .lv-week  { --dl-c: var(--color-blue); }
  .lv-later { --dl-c: var(--text-faint); }
  .lv-over .dl-badge, .lv-today .dl-badge { color: var(--dl-c); font-weight: 600; }
  .dl-further { display: flex; flex-wrap: wrap; align-items: center; gap: 0.3em 0.5em; margin-top: 0.6em; color: var(--text-muted); }
  .dl-chip { cursor: pointer; padding: 0 0.55em; border-radius: 99px; background: var(--background-secondary); }
  .dl-chip:hover { color: var(--text-accent); }
  .dl-empty { color: var(--text-muted); }
`);

const root = ox.el("div", { class: "dl" });
if (!items.length) {
  root.append(ox.el("div", { class: "dl-empty" }, "No open tasks have a due date."));
} else {
  const COLS = `minmax(130px, 32%) repeat(${N}, minmax(16px, 1fr))`;
  const wrap = ox.el("div", { class: "dl-scroll" });
  const row = (cls) => {
    const r = ox.el("div", { class: "dl-row " + cls });
    r.style.gridTemplateColumns = COLS;
    wrap.append(r);
    return r;
  };
  const cells = (r, head) => {
    for (let i = 0; i < N; i++) {
      const d = ox.addDays(first, i);
      let cls = "dl-cell";
      if (d.getDay() === 0 || d.getDay() === 6) cls += " is-weekend";
      if (d.getDate() === 1 && i > 0) cls += " is-month";
      if (i === DAYS_BACK) cls += " is-today";
      const c = ox.el("div", { class: cls });
      c.style.gridColumn = String(i + 2);
      if (head) {
        c.append(ox.el("div", {}, fmt(d, { weekday: "narrow" })), ox.el("div", {}, String(d.getDate())));
        c.title = fmt(d, { weekday: "long", day: "numeric", month: "long" });
      }
      r.append(c);
    }
  };
  const head = row("dl-head");
  head.append(
    ox.el("div", { class: "dl-label" },
      first.getMonth() === last.getMonth()
        ? fmt(first, { month: "long", year: "numeric" })
        : `${fmt(first, { month: "short" })} – ${fmt(last, { month: "short", year: "numeric" })}`),
  );
  cells(head, true);
  for (const it of items.filter((i) => i.due <= last)) {
    const r = row("dl-task lv-" + level(it.left));
    r.append(ox.el("div", { class: "dl-label" }, ox.el("span", { class: "dl-text" }, it.text), ox.el("span", { class: "dl-badge" }, badge(it.left))));
    r.title = `${it.text}\nDue ${fmt(it.due, { weekday: "long", day: "numeric", month: "long" })}\n${it.t.path}\n\nClick to edit, Ctrl/Cmd-click to open the note`;
    cells(r, false);
    const a = Math.max(0, col(it.from));
    const b = Math.max(0, col(it.due));
    let cls = "dl-bar";
    if (a === b) cls += " is-point";
    if (it.from < first) cls += " is-clipped";
    const bar = ox.el("div", { class: cls });
    bar.style.gridColumn = `${a + 2} / ${b + 3}`;
    r.append(bar);
    r.onclick = (ev) => act(it, ev);
  }
  root.append(wrap);
  const later = items.filter((i) => i.due > last);
  if (later.length) {
    const f = ox.el("div", { class: "dl-further" }, `Later (${later.length}):`);
    for (const it of later.slice(0, MAX_LATER)) {
      const chip = ox.el("span", { class: "dl-chip", title: it.t.path }, `${it.text} · ${fmt(it.due, { day: "numeric", month: "short" })}`);
      chip.onclick = (ev) => act(it, ev);
      f.append(chip);
    }
    if (later.length > MAX_LATER) f.append(ox.el("span", {}, `+${later.length - MAX_LATER} more`));
    root.append(f);
  }
}
return root;
```
````

The view script runs in a sandboxed frame with no access to the vault or the app. It gets:

| Name | What it is |
| --- | --- |
| `ox.result`, `ox.rows`, `ox.tasks` | The query result, its rows, and the task objects (`path`, `line`, `raw`, `status`, `description`, `due`, `scheduled`, `start`, `priority`, `tags`, …) |
| `ox.this`, `ox.today` | The note the query is in (with `date`), and today's date |
| `ox.open(path, line)`, `ox.edit(task)`, `ox.toggle(task)`, `ox.search(q)` | Ask Ox to open a note, edit or complete a task, or search |
| `ox.date`, `ox.days`, `ox.addDays`, `ox.iso` | Date helpers (`YYYY-MM-DD` strings or `{ $date }` values to local `Date`s) |
| `ox.el`, `ox.css`, `ox.clean`, `ox.root` | DOM helpers, a way to add CSS, task-text cleaning, and the element to render into |

Return an element or an HTML string, or append to `ox.root`. CSS can use Ox's colours and Obsidian's variable names (`--text-muted`, `--background-secondary`, `--color-red`, …).
