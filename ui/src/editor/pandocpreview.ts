// Live preview of Pandoc's and Quarto's syntax (P13, editor/pandoc.ts), for
// livepreview.ts: fenced divs paired up, the note's labels, and the widgets for
// cross-references and shortcodes.

import { syntaxTree } from "@codemirror/language";
import type { EditorState, Text } from "@codemirror/state";
import { WidgetType } from "@codemirror/view";
import type { Tree } from "@lezer/common";
import { getShortcode } from "../render/renderers";
import { divFence, frontmatterValue, labelsOf, referenceText, type Attrs, type Label, type Shortcode } from "./pandoc";

export interface Div {
  /** The opening fence (its text, not the line's indentation or quote marks). */
  open: number;
  openTo: number;
  /** The closing fence, or null when the div runs to the end (of what is parsed). */
  close: number | null;
  closeTo: number | null;
  attrs: Attrs;
}

const CONTAINERS = new Set(["Definition", "Document", "Blockquote", "BulletList", "OrderedList", "ListItem"]);
const divCache = new WeakMap<Tree, Div[]>();

/** The note's fenced divs, outermost first, with their fences paired. */
export function divsOf(state: EditorState): Div[] {
  const tree = syntaxTree(state);
  let out = divCache.get(tree);
  if (out) return out;
  const found: Div[] = [];
  const stack: Div[] = [];
  tree.iterate({
    enter: (n) => {
      if (n.name === "DivFence") {
        const d = divFence(state.doc.sliceString(n.from, n.to));
        if (d?.attrs) {
          const div: Div = { open: n.from, openTo: n.to, close: null, closeTo: null, attrs: d.attrs };
          stack.push(div);
          found.push(div);
        } else if (d) {
          const div = stack.pop();
          if (div) {
            div.close = n.from;
            div.closeTo = n.to;
          }
        }
        return false;
      }
      return CONTAINERS.has(n.name);
    },
  });
  divCache.set(tree, found);
  return (out = found);
}

const labelCache = new WeakMap<Text, Label[]>();

/** The note's cross-reference labels, numbered. */
export function labelsFor(doc: Text): Label[] {
  let l = labelCache.get(doc);
  if (!l) labelCache.set(doc, (l = labelsOf(doc.toString())));
  return l;
}

/** `[@fig-a]`, `[-@fig-a; @tbl-b]`: the references in a bracket that holds only references. */
export function crossrefGroup(raw: string): { id: string; bare: boolean }[] | null {
  const m = /^\[([^\]]*)\]$/.exec(raw);
  if (!m) return null;
  const out: { id: string; bare: boolean }[] = [];
  for (const part of m[1].split(";")) {
    const r = /^\s*(-?)@([A-Za-z]+-[\w:.-]*\w)\s*$/.exec(part);
    if (!r || !/^(fig|tbl|sec|eq|lst|thm|lem|cor|prp|cnj|def|exm|exr|sol|rem|alg)-/.test(r[2])) return null;
    out.push({ id: r[2], bare: r[1] === "-" });
  }
  return out.length ? out : null;
}

/** "Figure 2" (or "2" for `-@fig-a`), linked to its label's line; `?@fig-a` when there is none. */
export class CrossRefWidget extends WidgetType {
  constructor(
    readonly refs: { id: string; bare: boolean }[],
    readonly labels: Label[],
  ) {
    super();
  }
  private parts() {
    return this.refs.map((r) => {
      const l = this.labels.find((x) => x.id === r.id);
      return { l, text: l ? (r.bare ? String(l.number) : referenceText(l)) : `?@${r.id}` };
    });
  }
  eq(o: CrossRefWidget) {
    return JSON.stringify(o.parts().map((p) => [p.text, p.l?.line, p.l?.caption])) === JSON.stringify(this.parts().map((p) => [p.text, p.l?.line, p.l?.caption]));
  }
  toDOM() {
    const s = document.createElement("span");
    const parts = this.parts();
    const first = parts.find((p) => p.l)?.l;
    s.className = first ? "cm-ox-crossref" : "cm-ox-crossref cm-ox-unresolved";
    s.textContent = parts.map((p) => p.text).join(", ");
    s.title = parts.map((p) => (p.l ? `${referenceText(p.l)}${p.l.caption && p.l.kind !== "sec" ? `: ${p.l.caption}` : ""}` : `No label ${p.text.slice(2)} in this note`)).join("\n");
    if (first) s.dataset.line = String(first.line);
    return s;
  }
  ignoreEvent() {
    return false;
  }
}

/** A shortcode drawn inline: the ones Ox knows, or a plugin's. Null when it stays as text. */
export function shortcodeWidget(sc: Shortcode, raw: string, path: string, doc: Text): WidgetType | null {
  const arg = sc.args[0] ?? "";
  switch (sc.name) {
    case "kbd":
      return new SimpleWidget("kbd", "cm-ox-kbd", sc.args.join(" ") || arg);
    case "meta": {
      const v = frontmatterValue(doc.sliceString(0, Math.min(doc.length, 20000)), arg);
      return v === null ? null : new SimpleWidget("span", "cm-ox-meta", v, `{{< meta ${arg} >}}`);
    }
    case "video":
      return arg ? new SimpleWidget("span", "cm-ox-link cm-ox-external cm-ox-video", `▶ ${arg}`, arg, arg) : null;
    case "pagebreak":
      return new SimpleWidget("span", "cm-ox-pagebreak", "page break");
  }
  return getShortcode(sc.name) ? new PluginShortcodeWidget(sc, raw, path) : null;
}

class SimpleWidget extends WidgetType {
  constructor(
    readonly tag: string,
    readonly cls: string,
    readonly text: string,
    readonly title = "",
    readonly href = "",
  ) {
    super();
  }
  eq(o: SimpleWidget) {
    return o.tag === this.tag && o.cls === this.cls && o.text === this.text && o.title === this.title && o.href === this.href;
  }
  toDOM() {
    const el = document.createElement(this.tag);
    el.className = this.cls;
    el.textContent = this.text;
    if (this.title) el.title = this.title;
    if (this.href) el.dataset.href = this.href;
    return el;
  }
}

class PluginShortcodeWidget extends WidgetType {
  constructor(
    readonly sc: Shortcode,
    readonly raw: string,
    readonly path: string,
  ) {
    super();
  }
  eq(o: PluginShortcodeWidget) {
    return o.raw === this.raw && o.path === this.path;
  }
  toDOM() {
    const el = document.createElement("span");
    el.className = `cm-ox-shortcode cm-ox-shortcode-${this.sc.name}`;
    el.title = this.raw;
    try {
      const dispose = getShortcode(this.sc.name)?.(el, this.sc, { path: this.path });
      if (typeof dispose === "function") (el as any).__dispose = dispose;
    } catch (e) {
      el.textContent = this.raw;
      console.error(`shortcode ${this.sc.name}`, e);
    }
    return el;
  }
  destroy(dom: HTMLElement) {
    (dom as any).__dispose?.();
  }
}
