// The editor side of citations: in live preview and reading view a citation shows as the
// style renders it ("(Smith & Jones, 2020)"), except on the lines being edited; a key that is
// not in the library is underlined; hovering shows the reference. The core renders
// (cite.render), so numbered styles count in the note's order.

import { Prec, RangeSetBuilder, StateEffect, StateField, type EditorState, type Extension } from "@codemirror/state";
import { Decoration, type DecorationSet, EditorView, hoverTooltip, ViewPlugin, type ViewUpdate, WidgetType } from "@codemirror/view";
import { api, type CiteReference } from "../../api";
import { previewOn, revealsSelection } from "../../editor/livepreview";
import { groupAtPos, scanCitations, type CiteGroup } from "./scan";

export interface Rendered {
  text: string;
  html: string;
}

interface CiteData {
  /** By the text the core rendered (`[see @a, p. 3]`). */
  rendered: Map<string, Rendered | null>;
  unknown: Set<string>;
  /** Whether there is a library (without one, nothing is marked unknown). */
  library: boolean;
}

/** What the plugin does when a citation is used. */
export interface CiteHandlers {
  /** The literature note's name pattern (`@{{citekey}}`). */
  pattern(): string;
  /** Open what a citation cites: its literature note (made if need be). */
  open(view: EditorView, g: CiteGroup, mode: "current" | "tab" | "split-right"): void;
  /** Open a reference's note, or show it in Zotero, from the hover card. */
  openNote(key: string): void;
  zotero(key: string): void;
}

const setData = StateEffect.define<CiteData>();

const dataField = StateField.define<CiteData>({
  create: () => ({ rendered: new Map(), unknown: new Set(), library: false }),
  update(v, tr) {
    for (const e of tr.effects) if (e.is(setData)) return e.value;
    return v;
  },
});

class CiteWidget extends WidgetType {
  constructor(
    readonly label: string,
    readonly keys: string,
  ) {
    super();
  }
  eq(o: CiteWidget) {
    return o.label === this.label && o.keys === this.keys;
  }
  toDOM(view: EditorView) {
    const el = document.createElement("span");
    el.className = "cm-ox-cite";
    el.textContent = this.label;
    el.dataset.cites = this.keys;
    const go = (e: MouseEvent) => {
      if (e.button !== 0 && e.button !== 1) return;
      e.preventDefault();
      const g = groupAtPos(view.state.field(groupsField), view.posAtDOM(el));
      if (!g) return;
      const mode = e.button === 1 || e.ctrlKey || e.metaKey ? "tab" : e.altKey ? "split-right" : "current";
      handlers.open(view, g, mode);
    };
    el.addEventListener("mousedown", go);
    el.addEventListener("auxclick", (e) => e.preventDefault());
    return el;
  }
  ignoreEvent() {
    return true;
  }
}

/** What the plugin set up (one plugin, so one set of handlers for every editor). */
let handlers: CiteHandlers = {
  pattern: () => "@{{citekey}}",
  open: () => {},
  openNote: () => {},
  zotero: () => {},
};

export function setCiteHandlers(h: CiteHandlers) {
  handlers = h;
}

const groupsField = StateField.define<CiteGroup[]>({
  create: (s) => scanCitations(s.doc.toString(), handlers.pattern()),
  update: (v, tr) => (tr.docChanged ? scanCitations(tr.state.doc.toString(), handlers.pattern()) : v),
});

const unknownMark = Decoration.mark({ class: "cm-ox-cite-unknown", attributes: { title: "Not in the reference library" } });

/** Lines the selection touches, which show their source in live preview. */
function editedLines(state: EditorState): [number, number][] {
  if (!revealsSelection(state)) return [];
  return state.selection.ranges.map((r) => [state.doc.lineAt(r.from).from, state.doc.lineAt(r.to).to]);
}

function decorations(state: EditorState): DecorationSet {
  const groups = state.field(groupsField);
  const data = state.field(dataField);
  const preview = previewOn(state) !== null;
  const edited = editedLines(state);
  const b = new RangeSetBuilder<Decoration>();
  for (const g of groups) {
    const r = data.rendered.get(g.text);
    const onEdited = edited.some(([a, z]) => g.from <= z && g.to >= a);
    if (preview && r && !onEdited) {
      const label = g.alias ? `${g.alias} ${r.text}` : r.text;
      b.add(g.from, g.to, Decoration.replace({ widget: new CiteWidget(label, g.keys.map((k) => k.key).join(" ")) }));
      continue;
    }
    if (data.library && g.kind === "pandoc") for (const k of g.keys) if (data.unknown.has(k.key)) b.add(k.from, k.to, unknownMark);
  }
  return b.finish();
}

/** Editors showing citations, so a new library or style redraws them all. */
const renderers = new Set<CiteRenderer>();

export function refreshCitations() {
  for (const r of renderers) r.schedule(0, true);
}

class CiteRenderer {
  timer: number | undefined;
  seq = 0;
  constructor(readonly view: EditorView) {
    renderers.add(this);
    this.schedule(0);
  }
  update(u: ViewUpdate) {
    if (u.docChanged) this.schedule(300);
  }
  schedule(ms: number, all = false) {
    clearTimeout(this.timer);
    this.timer = window.setTimeout(() => void this.run(all), ms);
  }
  async run(all: boolean) {
    const groups = this.view.state.field(groupsField);
    const texts = groups.map((g) => g.text);
    const data = this.view.state.field(dataField);
    // Only ask again when something new is cited (or everything is to be redrawn).
    if (!all && texts.every((t) => data.rendered.has(t))) return;
    const my = ++this.seq;
    const r = await api.citeRender(texts).catch(() => null);
    if (!r || my !== this.seq || !renderers.has(this)) return;
    const rendered = new Map<string, Rendered | null>();
    texts.forEach((t, i) => rendered.set(t, r.citations[i] ?? null));
    this.view.dispatch({ effects: setData.of({ rendered, unknown: new Set(r.unknown), library: r.library }) });
  }
  destroy() {
    clearTimeout(this.timer);
    renderers.delete(this);
  }
}

function esc(s: string): string {
  return s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
}

/** The hover card for a citation: each reference, its abstract, and what to do with it. */
function card(refs: CiteReference[]): HTMLElement {
  const dom = document.createElement("div");
  dom.className = "ox-cite-card";
  for (const r of refs) {
    const item = document.createElement("div");
    item.className = "ox-cite-item";
    if (r.missing) {
      item.innerHTML = `<div class="ox-cite-missing">@${esc(r.key)} is not in the reference library</div>`;
      dom.append(item);
      continue;
    }
    const entry = document.createElement("div");
    entry.className = "ox-cite-entry";
    // The core escapes the reference's text; its only markup is emphasis and web links.
    if (r.entry) entry.innerHTML = r.entry;
    else entry.textContent = `${r.author_string ?? ""} (${r.year ?? "n.d."}). ${r.title ?? ""}`;
    item.append(entry);
    if (r.abstract) {
      const a = document.createElement("div");
      a.className = "ox-cite-abstract";
      a.textContent = r.abstract.length > 600 ? `${r.abstract.slice(0, 600).trimEnd()}…` : r.abstract;
      item.append(a);
    }
    const actions = document.createElement("div");
    actions.className = "ox-cite-actions";
    const button = (label: string, run: () => void) => {
      const b = document.createElement("button");
      b.className = "btn small";
      b.textContent = label;
      b.addEventListener("mousedown", (e) => {
        e.preventDefault();
        run();
      });
      actions.append(b);
    };
    button(r.note ? "Open note" : "Make note", () => handlers.openNote(r.key));
    if (r.zotero) button("Zotero", () => handlers.zotero(r.key));
    const key = document.createElement("span");
    key.className = "ox-cite-key";
    key.textContent = `@${r.key}${r.generated_key ? " (key made by Ox)" : ""}`;
    actions.append(key);
    item.append(actions);
    dom.append(item);
  }
  // Links open in the browser, not in Ox's window.
  dom.addEventListener("click", (e) => {
    const a = (e.target as HTMLElement).closest("a");
    if (!a) return;
    e.preventDefault();
    window.open(a.href, "_blank", "noopener");
  });
  return dom;
}

const decoField = StateField.define<DecorationSet>({
  create: (s) => decorations(s),
  update: (_, tr) => decorations(tr.state),
  provide: (f) => EditorView.decorations.from(f),
});

const hover = hoverTooltip(
  async (view, pos) => {
    const g = groupAtPos(view.state.field(groupsField), pos);
    if (!g) return null;
    const refs = await api.citeGet(g.keys.map((k) => k.key)).catch(() => null);
    // A link whose key is not in the library is just a link.
    if (!refs || (g.kind === "link" && refs.every((r) => r.missing))) return null;
    return { pos: g.from, end: g.to, above: true, create: () => ({ dom: card(refs) }) };
  },
  { hoverTime: 350 },
);

/** Citations in an editor. */
export function citationsExtension(): Extension {
  return [groupsField, dataField, Prec.high(decoField), ViewPlugin.define((v) => new CiteRenderer(v)), hover];
}

/** The citations in an editor's note (null when the extension is not in it). */
export function citationGroups(state: EditorState): CiteGroup[] | null {
  return state.field(groupsField, false) ?? null;
}
