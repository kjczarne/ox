// Who wrote each line (`git:blame`): a narrow gutter beside the note, coloured by person, with
// their initials where the author changes, and the commit on hover. Lines changed since the last
// commit are yours. It stays on in its tab, for each note opened there, until switched off.
// Clicking a line shows what its commit changed (or the note's changes not committed yet).

import { RangeSet, RangeSetBuilder, StateEffect, StateField, type Extension, type Text } from "@codemirror/state";
import { EditorView, gutter, GutterMarker, ViewPlugin, type ViewUpdate } from "@codemirror/view";
import { api } from "../../api";
import { existingEditor } from "../../editor/tabeditor";
import { activeTab } from "../../layout";
import { colorOf, initials } from "../../people";
import { config, notify } from "../../state";
import { authorOf, blameNow, lineTitle, NOBODY, YOURS } from "./blame";
import { showVersion } from "./history";
import type { BlameData } from "./model";
import { message, nameOf, openChange, refresh } from "./ops";

interface Shown {
  path: string;
  data: BlameData;
}

interface Blame {
  shown: Shown | null;
  marks: RangeSet<GutterMarker>;
  /** Each line's author: an index into the commits, YOURS or NOBODY. */
  who: number[];
}

const setBlame = StateEffect.define<Shown | null>();
const setMarks = StateEffect.define<{ marks: RangeSet<GutterMarker>; who: number[] }>();

class Mark extends GutterMarker {
  constructor(
    readonly color: string,
    readonly label: string,
    readonly title: string,
  ) {
    super();
  }
  eq(o: Mark) {
    return o.color === this.color && o.label === this.label && o.title === this.title;
  }
  toDOM() {
    const d = document.createElement("div");
    d.className = "git-blame-mark";
    d.style.setProperty("--who", this.color);
    d.textContent = this.label;
    d.title = this.title;
    return d;
  }
}

function build(doc: Text, s: Shown): { marks: RangeSet<GutterMarker>; who: number[] } {
  const who = blameNow(s.data, doc.toString());
  const people = config()?.people;
  const b = new RangeSetBuilder<GutterMarker>();
  let before = "";
  for (let i = 0; i < who.length && i < doc.lines; i++) {
    const w = who[i];
    if (w === NOBODY) {
      before = "";
      continue;
    }
    const author = authorOf(s.data, w);
    const c = w === YOURS ? null : (s.data.commits[w] ?? null);
    const from = doc.line(i + 1).from;
    b.add(from, from, new Mark(colorOf(author, people), author !== before ? initials(author) : "", lineTitle(c, s.data.me)));
    before = author;
  }
  return { marks: b.finish(), who };
}

const empty: Blame = { shown: null, marks: RangeSet.empty, who: [] };

function fieldFor(initial: Shown | null) {
  return StateField.define<Blame>({
    create: (state) => (initial ? { shown: initial, ...build(state.doc, initial) } : empty),
    update(v, tr) {
      for (const e of tr.effects) {
        if (e.is(setBlame)) return e.value ? { shown: e.value, ...build(tr.state.doc, e.value) } : empty;
        if (e.is(setMarks) && v.shown) v = { ...v, ...e.value };
      }
      // Until the lines are matched again, the marks move with the text.
      if (tr.docChanged && v.shown) v = { ...v, marks: v.marks.map(tr.changes) };
      return v;
    },
  });
}

/** Match the lines again a moment after the text changes. */
function rematch(field: StateField<Blame>) {
  return ViewPlugin.fromClass(
    class {
      timer: number | undefined;
      constructor(readonly view: EditorView) {}
      update(u: ViewUpdate) {
        if (!u.docChanged || !u.state.field(field).shown) return;
        clearTimeout(this.timer);
        this.timer = window.setTimeout(() => {
          const b = this.view.state.field(field, false);
          if (b?.shown) this.view.dispatch({ effects: setMarks.of(build(this.view.state.doc, b.shown)) });
        }, 300);
      }
      destroy() {
        clearTimeout(this.timer);
      }
    },
  );
}

// The fields of editors by their view, to read who wrote a line.
const fields = new WeakMap<EditorView, StateField<Blame>>();

/** The tabs with the gutter on, and the blame each has for its note. */
const on = new Set<string>();
const cache = new Map<string, Shown>();

/** The gutter's extension for an editor in a tab: always there (empty and narrow while off). */
export function blameExtension(tabId: string | null, path: string): Extension {
  const cached = tabId ? cache.get(tabId) : undefined;
  const field = fieldFor(cached && cached.path === path ? cached : null);
  if (tabId && on.has(tabId) && !(cached && cached.path === path)) void showIn(tabId, path);
  return [
    field,
    rematch(field),
    ViewPlugin.define((view) => {
      fields.set(view, field);
      return {};
    }),
    gutter({
      class: "cm-git-blame",
      markers: (view) => view.state.field(field).marks,
      domEventHandlers: {
        click(view, line) {
          const b = view.state.field(field);
          if (!b.shown) return false;
          void openLine(b, view.state.doc.lineAt(line.from).number - 1);
          return true;
        },
      },
    }),
  ];
}

async function load(path: string): Promise<Shown | null> {
  try {
    const data = await api.gitBlame(path);
    if (data.binary) {
      notify(`${nameOf(path)} is not text`, "warn");
      return null;
    }
    return { path, data };
  } catch (e) {
    notify(`Git: ${message(e)}`, "error");
    return null;
  }
}

/** Ask the core who wrote each line of the note in the tab, and show it. */
async function showIn(tabId: string, path: string): Promise<boolean> {
  const s = await load(path);
  if (!s) return false;
  const ed = existingEditor(tabId);
  if (!on.has(tabId) || !ed || ed.path !== path) return false;
  cache.set(tabId, s);
  ed.view.dispatch({ effects: setBlame.of(s) });
  return true;
}

function active(): { tabId: string; path: string; view: EditorView } | null {
  const tab = activeTab();
  const ed = tab ? existingEditor(tab.id) : undefined;
  if (!tab?.path || !ed || ed.path !== tab.path) return null;
  return { tabId: tab.id, path: tab.path, view: ed.view };
}

/** `git:blame`: the gutter on or off in the active tab. */
export async function toggleBlame() {
  const a = active();
  if (!a) return notify("Open a note first", "warn");
  if (on.has(a.tabId)) {
    on.delete(a.tabId);
    cache.delete(a.tabId);
    a.view.dispatch({ effects: setBlame.of(null) });
    return;
  }
  on.add(a.tabId);
  if (!(await showIn(a.tabId, a.path))) on.delete(a.tabId);
}

/** After a commit, a pull or a sync: the last commit moved, so ask again. */
export function refreshBlame() {
  for (const tabId of on) {
    const ed = existingEditor(tabId);
    if (ed?.path) void showIn(tabId, ed.path);
    else on.delete(tabId);
  }
}

/** Switched off with the plugin. */
export function clearBlame() {
  for (const tabId of on) existingEditor(tabId)?.view.dispatch({ effects: setBlame.of(null) });
  on.clear();
  cache.clear();
}

/** What changed a line: its commit's change, or the note's changes not committed yet. */
async function openLine(b: Blame, line: number) {
  if (!b.shown) return;
  const w = b.who[line] ?? NOBODY;
  const path = b.shown.path;
  if (w >= 0) return showVersion(path, b.shown.data.commits[w]);
  const o = await refresh();
  const change = o?.repos.flatMap((r) => r.changes ?? []).find((c) => c.path === path);
  if (change) return openChange(change);
  notify(`${nameOf(path)}: this line is not committed yet`);
}

/** `git:line-history`: what last changed the line at the cursor (the blame is asked for if the
 * gutter is off). */
export async function lineHistory() {
  const a = active();
  if (!a) return notify("Open a note first", "warn");
  const line = a.view.state.doc.lineAt(a.view.state.selection.main.head).number - 1;
  const field = fields.get(a.view);
  const b = field ? a.view.state.field(field, false) : undefined;
  if (b?.shown) return openLine(b, line);
  const s = await load(a.path);
  if (!s) return;
  const who = blameNow(s.data, a.view.state.doc.toString());
  return openLine({ shown: s, marks: RangeSet.empty, who }, line);
}
