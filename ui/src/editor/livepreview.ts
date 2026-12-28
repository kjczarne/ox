// Live preview (OX-3) and reading view. Markdown renders in place: markup is hidden, links,
// tags, checkboxes, math, callouts, images, HTML blocks, tables, embeds and code-block
// renderers show their result; so do Pandoc's and Quarto's fenced divs, cross-references and
// shortcodes (editor/pandoc.ts). In live mode the lines (and blocks) the selection touches show
// their source, but only while the editor has focus; reading mode never shows source.
//
// Inline elements come from a view plugin over the visible ranges; whole-block widgets come
// from a state field (CodeMirror requires that for block decorations). Widgets compare by
// content, so unchanged blocks keep their DOM while you type elsewhere.

import { isMarkdownPath } from "../notekind";
import { syntaxHighlighting, syntaxTree } from "@codemirror/language";
import { EditorState, Facet, type Extension, type Range, StateEffect, StateField, type Text } from "@codemirror/state";
import { Decoration, type DecorationSet, EditorView, ViewPlugin, type ViewUpdate, WidgetType } from "@codemirror/view";
import type { SyntaxNodeRef } from "@lezer/common";
import { api } from "../api";
import { onFileChange } from "../bus";
import { commentKind, footnoteDefs, parseComments, threadSummary, type ParsedComments } from "../comments";
import { remoteChange } from "../docs";
import { colorOf, initials } from "../people";
import { cachedHeight, createFrame, hash, lazyFrame, optsIntoScripts, rememberHeight } from "../render/frames";
import { host } from "../render/host";
import { wireImage } from "../render/imagemenu";
import { AUDIO_EXT, IMAGE_EXT, imageUrl } from "../render/images";
import { escapeHtml } from "../render/inline";
import { renderMath } from "../render/math";
import { renderOutputs } from "../render/outputs";
import { getDivRenderer, getRenderer } from "../render/renderers";
import { checkbox, wireLinks } from "../render/tasks";
import { config, fileMap } from "../state";
import { codeBlocks } from "./codeblocks";
import { markdownSupport } from "./lang";
import { META_LANG } from "./metablock";
import { findSubpath } from "./outline";
import { attrGet, calloutKind, definitionAt, fenceBraced, fenceLang, includePath, isCellOption, parseAttrs, projectRoot, referenceText, shortcodes, type Attrs } from "./pandoc";
import { CrossRefWidget, crossrefGroup, divsOf, labelsFor, shortcodeWidget, type Div } from "./pandocpreview";
import { setTableEditing, TableGrid, tableEditing, tableTabOpener } from "./tablegrid";
import { urlHandlerFor } from "./pluginext";
import { oxHighlight, oxTheme } from "./theme";

export type PreviewMode = "live" | "reading";

/** The note an editor shows (for resolving links and running queries). */
export const notePath = Facet.define<string, string>({ combine: (v) => v[0] ?? "" });
/** How deeply this editor is nested inside embeds. */
export const embedDepth = Facet.define<number, number>({ combine: (v) => v[0] ?? 0 });
const previewMode = Facet.define<PreviewMode, PreviewMode>({ combine: (v) => v[0] ?? "live" });

const focusEffect = StateEffect.define<boolean>();

/** What a rendered table shows of its text, for plugins that hide part of a note (3DMD's depth
 * view): the text to draw, "" to draw nothing (and leave the lines to the plugin), or null for
 * the table as written. A table drawn other than as written is not edited in place: a click
 * puts the cursor in its text, as the `</>` button does. Dispatch `refreshBlocks` when the
 * answer changes without an edit. */
export const tableText = Facet.define<(state: EditorState, from: number, to: number) => string | null>();

/** Put the cursor at the start of a rendered block's source. */
function editSource(view: EditorView, wrap: HTMLElement) {
  const pos = view.posAtDOM(wrap);
  view.focus();
  view.dispatch({ selection: { anchor: pos }, effects: [focusEffect.of(true), EditorView.scrollIntoView(pos, { y: "nearest" })] });
}
const focused = StateField.define<boolean>({
  create: () => false,
  update(v, tr) {
    for (const e of tr.effects) if (e.is(focusEffect)) v = e.value;
    return v;
  },
});
const trackFocus = EditorView.focusChangeEffect.of((_s, f) => focusEffect.of(f));

function revealing(state: EditorState): boolean {
  return state.facet(previewMode) === "live" && state.field(focused, false) === true;
}

/** For extensions that hide markup as live preview does: "live" or "reading" when the editor
 * renders, null in source view. */
export function previewOn(state: EditorState): PreviewMode | null {
  return state.field(focused, false) === undefined ? null : state.facet(previewMode);
}

/** Whether the lines the selection touches show their source (live preview, editor focused). */
export function revealsSelection(state: EditorState): boolean {
  return revealing(state);
}

function statusType(symbol: string): string {
  const s = config()?.tasks?.statuses.find((x) => x.symbol === symbol);
  if (s) return s.type;
  return symbol === "x" || symbol === "X" ? "DONE" : symbol === "-" ? "CANCELLED" : symbol === "/" ? "IN_PROGRESS" : "TODO";
}

function linkName(target: string): string {
  return target.split("#")[0].split("/").pop()!.replace(/\.md$/i, "").toLowerCase();
}

// ---------------------------------------------------------------------------------------------
// Inline widgets

class CheckboxWidget extends WidgetType {
  constructor(readonly status: string) {
    super();
  }
  eq(o: CheckboxWidget) {
    return o.status === this.status;
  }
  toDOM(view: EditorView) {
    const el = checkbox(this.status, statusType(this.status), () => {
      if (view.state.readOnly) return;
      const line = view.state.doc.lineAt(view.posAtDOM(el));
      void api.tasksToggleText(line.text).then((r) => {
        // The line may have moved while the request ran.
        const cur = view.state.doc.lineAt(Math.min(line.from, view.state.doc.length));
        if (cur.text !== line.text) return;
        view.dispatch({ changes: { from: cur.from, to: cur.to, insert: r.lines.join("\n") } });
      });
    });
    el.classList.add("cm-ox-checkbox");
    return el;
  }
  ignoreEvent() {
    return true;
  }
}

class TextWidget extends WidgetType {
  constructor(
    readonly text: string,
    readonly cls: string,
  ) {
    super();
  }
  eq(o: TextWidget) {
    return o.text === this.text && o.cls === this.cls;
  }
  toDOM() {
    const s = document.createElement("span");
    s.className = this.cls;
    s.textContent = this.text;
    return s;
  }
}

/** A link by ID without its own text: the note's title, the ID on hover. */
class IdLinkWidget extends WidgetType {
  constructor(
    readonly label: string,
    readonly target: string,
  ) {
    super();
  }
  eq(o: IdLinkWidget) {
    return o.label === this.label && o.target === this.target;
  }
  toDOM() {
    const s = document.createElement("span");
    s.className = "cm-ox-link cm-ox-id-link";
    s.textContent = this.label;
    s.title = this.target;
    s.dataset.link = this.target;
    return s;
  }
  ignoreEvent() {
    return false;
  }
}

/** A note's name: its file name without the folder, and without `.md`. */
function stemOf(path: string): string {
  return path.replace(/^.*\//, "").replace(/\.md$/i, "");
}

/** An ordinary footnote's reference (`[^1]`, `^[inline]`): a superscript, its text on hover. */
class FootnoteWidget extends WidgetType {
  constructor(
    readonly label: string,
    readonly text: string,
  ) {
    super();
  }
  eq(o: FootnoteWidget) {
    return o.label === this.label && o.text === this.text;
  }
  toDOM() {
    const s = document.createElement("sup");
    s.className = "cm-footnote-ref";
    s.textContent = this.label;
    s.title = this.text || "A footnote with no text";
    return s;
  }
}

/** Whether the Comments plugin is on: its panel shows the threads, so their definitions fold
 * away, and hovering a reference shows its thread. Dispatch `refreshBlocks` after setting it. */
let commentPanel = false;
export function setCommentPanel(on: boolean) {
  commentPanel = on;
}

/** A comment's reference (`[^c1]`): its author's initials in their colour; the thread on
 * hover (the Comments plugin shows more). */
class CommentRefWidget extends WidgetType {
  constructor(
    readonly id: string,
    readonly who: string,
    readonly color: string,
    readonly summary: string,
    readonly panel = commentPanel,
  ) {
    super();
  }
  eq(o: CommentRefWidget) {
    return o.id === this.id && o.who === this.who && o.color === this.color && o.summary === this.summary && o.panel === this.panel;
  }
  toDOM() {
    const s = document.createElement("span");
    s.className = "cm-comment-ref";
    s.dataset.comment = this.id;
    s.style.setProperty("--who", this.color);
    s.textContent = this.who ? initials(this.who) : "💬";
    // The Comments plugin shows the thread on hover, and in its panel on a click (a tap on a
    // phone, which has no hover); without it, a tooltip says it in a line.
    if (this.panel) {
      s.setAttribute("aria-label", this.summary);
      s.onmousedown = (e) => {
        if (e.button !== 0) return;
        e.preventDefault();
        host.command("comment:panel", this.id);
      };
    } else s.title = this.summary;
    return s;
  }
}

/** Comments' definitions at the foot of a note, folded: they are read in the Comments panel. */
class CommentDefsWidget extends WidgetType {
  constructor(
    readonly count: number,
    readonly at: number,
  ) {
    super();
  }
  eq(o: CommentDefsWidget) {
    return o.count === this.count && o.at === this.at;
  }
  toDOM(view: EditorView) {
    const d = document.createElement("div");
    d.className = "cm-comment-defs";
    const show = document.createElement("button");
    show.className = "link";
    show.textContent = `💬 ${this.count === 1 ? "A comment" : `${this.count} comments`}`;
    show.title = "Show them in the Comments panel (comment:panel)";
    show.onmousedown = (e) => e.preventDefault();
    show.onclick = () => host.command("comment:panel");
    const source = document.createElement("button");
    source.className = "link cm-comment-defs-source";
    source.textContent = "as written";
    source.title = "Show their footnotes as text";
    source.onmousedown = (e) => e.preventDefault();
    source.onclick = () => {
      view.focus();
      view.dispatch({ selection: { anchor: this.at } });
    };
    d.append(show, source);
    return d;
  }
  ignoreEvent() {
    return true;
  }
}

/** A text's comments and ordinary footnotes, read once per version of the document. */
const commentCache = new WeakMap<Text, { comments: ParsedComments; notes: Map<string, string> }>();
function commentsOf(doc: Text) {
  let c = commentCache.get(doc);
  if (!c) {
    const text = doc.toString();
    c = { comments: parseComments(text, "md"), notes: footnoteDefs(text) };
    commentCache.set(doc, c);
  }
  return c;
}

const CALLOUT_ICON: Record<string, string> = {
  note: "✎",
  abstract: "☰",
  summary: "☰",
  tldr: "☰",
  info: "ℹ",
  todo: "☑",
  tip: "✦",
  hint: "✦",
  important: "✦",
  success: "✓",
  check: "✓",
  done: "✓",
  question: "?",
  help: "?",
  faq: "?",
  warning: "⚠",
  caution: "⚠",
  attention: "⚠",
  failure: "✗",
  fail: "✗",
  missing: "✗",
  danger: "⚡",
  error: "⚡",
  bug: "🐞",
  example: "≡",
  quote: "❝",
  cite: "❝",
};

class CalloutWidget extends WidgetType {
  constructor(
    readonly type: string,
    readonly showName: boolean,
  ) {
    super();
  }
  eq(o: CalloutWidget) {
    return o.type === this.type && o.showName === this.showName;
  }
  toDOM() {
    const s = document.createElement("span");
    s.className = "cm-ox-callout-icon";
    s.textContent = (CALLOUT_ICON[this.type] ?? "✎") + (this.showName ? ` ${this.type[0].toUpperCase()}${this.type.slice(1)}` : "");
    return s;
  }
}

/** A callout div's opening fence: the type's icon and the div's title. */
class DivCalloutWidget extends WidgetType {
  constructor(
    readonly type: string,
    readonly title: string,
  ) {
    super();
  }
  eq(o: DivCalloutWidget) {
    return o.type === this.type && o.title === this.title;
  }
  toDOM() {
    const s = document.createElement("span");
    s.className = "cm-ox-callout-icon";
    s.textContent = `${CALLOUT_ICON[this.type] ?? "✎"} ${this.title}`;
    return s;
  }
}

/** What a div's opening fence shows: its classes and id. */
function divLabel(a: Attrs): string {
  return [...a.classes.map((c) => `.${c}`), ...(a.id ? [`#${a.id}`] : [])].join(" ") || "div";
}

class MathWidget extends WidgetType {
  constructor(
    readonly tex: string,
    readonly display: boolean,
  ) {
    super();
  }
  eq(o: MathWidget) {
    return o.tex === this.tex && o.display === this.display;
  }
  toDOM() {
    const el = document.createElement(this.display ? "div" : "span");
    el.className = this.display ? "cm-ox-math-display" : "cm-ox-math";
    el.innerHTML = renderMath(this.tex, this.display);
    return el;
  }
  get estimatedHeight() {
    return this.display ? (cachedHeight(`m:${this.tex}`) ?? 48) : -1;
  }
}

function parseSize(alias: string | null): { w?: number; h?: number } {
  const m = alias ? /^(\d+)(?:x(\d+))?$/.exec(alias.trim()) : null;
  return m ? { w: +m[1], h: m[2] ? +m[2] : undefined } : {};
}

class ImageWidget extends WidgetType {
  constructor(
    readonly src: string,
    readonly from: string,
    readonly alt: string,
    readonly block: boolean,
    readonly markdown: boolean,
    /** `{width=50%}` and the like, and a figure's caption ("Figure 1: Growth"). */
    readonly attrs: Attrs | null = null,
    readonly caption = "",
  ) {
    super();
  }
  eq(o: ImageWidget) {
    return o.src === this.src && o.from === this.from && o.alt === this.alt && o.block === this.block && JSON.stringify(o.attrs) === JSON.stringify(this.attrs) && o.caption === this.caption;
  }
  toDOM() {
    const wrap = document.createElement(this.block ? "div" : "span");
    wrap.className = this.block ? "cm-ox-image-block" : "cm-ox-image";
    const img = document.createElement("img");
    img.alt = this.alt;
    const size = parseSize(this.alt);
    if (size.w) img.width = size.w;
    if (size.h) img.height = size.h;
    for (const k of ["width", "height"] as const) {
      const v = this.attrs ? attrGet(this.attrs, k) : undefined;
      if (v) img.style[k] = /^[\d.]+$/.test(v) ? `${v}px` : v;
    }
    wrap.append(img);
    if (this.caption) {
      const cap = document.createElement("div");
      cap.className = "cm-ox-figcaption";
      cap.textContent = this.caption;
      wrap.append(cap);
    }
    if (/^(https?:|data:)/i.test(this.src)) img.src = this.src;
    else {
      const target = this.markdown ? decodeURIComponent(this.src) : this.src;
      void api
        .resolve(target, this.from, this.markdown)
        .then((r) => {
          if (!r.path) throw new Error("missing");
          wireImage(img, r.path);
          return imageUrl(r.path);
        })
        .then((u) => (img.src = u))
        .catch(() => {
          wrap.classList.add("cm-ox-missing");
          wrap.textContent = `⚠ ${this.src}`;
        });
    }
    return wrap;
  }
  get estimatedHeight() {
    return this.block ? (cachedHeight(`img:${this.src}`) ?? 200) : -1;
  }
}

/** A sound in the vault (`![[word.mp3]]`): the system's player, small. */
class AudioWidget extends WidgetType {
  constructor(
    readonly src: string,
    readonly from: string,
    readonly markdown: boolean,
  ) {
    super();
  }
  eq(o: AudioWidget) {
    return o.src === this.src && o.from === this.from && o.markdown === this.markdown;
  }
  toDOM() {
    const wrap = document.createElement("span");
    wrap.className = "cm-ox-audio";
    const audio = document.createElement("audio");
    audio.controls = true;
    audio.preload = "metadata";
    audio.title = this.src;
    wrap.append(audio);
    if (/^https?:/i.test(this.src)) audio.src = this.src;
    else {
      void api
        .resolve(this.markdown ? decodeURIComponent(this.src) : this.src, this.from, this.markdown)
        .then((r) => {
          if (!r.path) throw new Error("missing");
          return imageUrl(r.path);
        })
        .then((u) => (audio.src = u))
        .catch(() => {
          wrap.classList.add("cm-ox-missing");
          wrap.textContent = `⚠ ${this.src}`;
        });
    }
    return wrap;
  }
  ignoreEvent() {
    return true;
  }
}

// ---------------------------------------------------------------------------------------------
// Block widgets

abstract class BlockWidget extends WidgetType {
  constructor(readonly key: string) {
    super();
  }
  eq(o: BlockWidget) {
    return o.constructor === this.constructor && o.key === this.key;
  }
  ignoreEvent() {
    return true;
  }
  get estimatedHeight() {
    return cachedHeight(this.key) ?? 80;
  }
  abstract render(el: HTMLElement, view: EditorView): void | (() => void);
  toDOM(view: EditorView) {
    const wrap = document.createElement("div");
    wrap.className = "cm-ox-block";
    const body = document.createElement("div");
    body.className = "cm-ox-block-body";
    wrap.append(body);
    if (!view.state.readOnly) {
      const edit = document.createElement("button");
      edit.className = "cm-ox-edit-block";
      edit.title = "Edit source";
      edit.textContent = "</>";
      edit.addEventListener("mousedown", (e) => {
        e.preventDefault();
        e.stopPropagation();
        editSource(view, wrap);
      });
      wrap.append(edit);
    }
    const dispose = this.render(body, view);
    const ro = new ResizeObserver(() => {
      const h = wrap.getBoundingClientRect().height;
      if (h > 0) {
        rememberHeight(this.key, h);
        view.requestMeasure();
      }
    });
    ro.observe(wrap);
    (wrap as any).__dispose = () => {
      ro.disconnect();
      if (typeof dispose === "function") dispose();
    };
    return wrap;
  }
  destroy(dom: HTMLElement) {
    (dom as any).__dispose?.();
  }
}

class RendererWidget extends BlockWidget {
  constructor(
    readonly lang: string,
    readonly code: string,
    readonly path: string,
  ) {
    super(hash(`${lang}\n${path}\n${code}`));
  }
  render(el: HTMLElement) {
    el.classList.add(`cm-ox-render-${this.lang}`);
    return getRenderer(this.lang)?.(el, this.code, { path: this.path });
  }
}

/** A fenced div a plugin draws (`registerDivRenderer`), from the Markdown between its fences. */
class DivRendererWidget extends BlockWidget {
  constructor(
    readonly cls: string,
    readonly source: string,
    readonly attrs: Attrs,
    readonly path: string,
  ) {
    super(hash(`div:${cls}\n${path}\n${JSON.stringify(attrs)}\n${source}`));
  }
  render(el: HTMLElement) {
    el.classList.add(`cm-ox-div-${this.cls}`);
    return getDivRenderer(this.attrs)?.render(el, this.source, { path: this.path, attrs: this.attrs });
  }
}

class HtmlWidget extends BlockWidget {
  constructor(
    readonly html: string,
    readonly scripts: boolean,
  ) {
    super(hash(html) + (scripts ? "s" : ""));
  }
  render(el: HTMLElement) {
    el.classList.add("cm-ox-html");
    return lazyFrame(el, () => createFrame(this.html, { scripts: this.scripts, autoHeight: true }), hash(this.html));
  }
}

/** A table, its cells edited in place in live preview (editor/tablegrid.ts). */
class TableWidget extends BlockWidget {
  constructor(
    readonly src: string,
    readonly path: string,
    /** Its cells can be edited: live preview, in an editor that takes edits. (Not `editable`,
     * which tells CodeMirror the widget's own DOM is part of the editable text.) */
    readonly cellsEditable: boolean,
    /** Drawn other than as written (see `tableText`): a click goes to its text. */
    readonly toSource: boolean,
  ) {
    super(hash(src) + (cellsEditable ? "e" : "") + (toSource ? "s" : "") + (tableTabOpener() ? "t" : ""));
  }
  render(el: HTMLElement, view: EditorView) {
    el.classList.add("cm-ox-table");
    const grid = new TableGrid(el, view, this.src, this.path, this.cellsEditable);
    // Beside "Edit source": the table in a tab of its own, every row and tag as written.
    const opener = tableTabOpener();
    if (opener && (this.cellsEditable || this.toSource)) {
      const open = document.createElement("button");
      open.className = "cm-ox-table-tab";
      open.title = "Edit the table in a tab of its own (table:tab)";
      open.setAttribute("aria-label", open.title);
      open.textContent = "▦";
      open.addEventListener("mousedown", (e) => {
        e.preventDefault();
        e.stopPropagation();
        if (e.button > 1) return;
        const wrap = el.closest<HTMLElement>(".cm-ox-block");
        if (!wrap) return;
        try {
          opener(view, view.posAtDOM(wrap), this.path);
        } catch {
          // The table was drawn anew meanwhile.
        }
      });
      el.parentElement?.append(open);
    }
    if (this.toSource) {
      el.classList.add("ox-table-to-source");
      el.addEventListener("mousedown", (e) => {
        // Links in its cells still open.
        if (e.button !== 0 || (e.target as HTMLElement).closest("a, [data-open-path]")) return;
        e.preventDefault();
        const wrap = el.closest<HTMLElement>(".cm-ox-block");
        if (wrap) editSource(view, wrap);
      });
    }
    return () => grid.dispose();
  }
  /** The same table with other text (a cell typed into, say) keeps its element, and the cell
   * being edited keeps the focus. */
  updateDOM(dom: HTMLElement) {
    const el = dom.querySelector<HTMLElement>(".cm-ox-table");
    const grid = (el as any)?.__grid as TableGrid | undefined;
    if (!grid || grid.editable !== this.cellsEditable || el!.classList.contains("ox-table-to-source") !== this.toSource) return false;
    grid.update(this.src);
    return true;
  }
}

class DisplayMathWidget extends BlockWidget {
  constructor(readonly tex: string) {
    super(`m:${tex}`);
  }
  render(el: HTMLElement) {
    el.className += " cm-ox-math-display";
    el.innerHTML = renderMath(this.tex, true);
  }
}

class BlockImageWidget extends BlockWidget {
  constructor(readonly img: ImageWidget) {
    super(`img:${img.src}`);
  }
  render(el: HTMLElement, _view: EditorView) {
    el.append(this.img.toDOM());
  }
}

/** Section of a note for `![[note#heading]]` or `![[note#^block]]`. */
function section(text: string, subpath: string | undefined): string {
  if (!subpath) return text;
  const state = EditorState.create({ doc: text, extensions: [markdownSupport()] });
  const line = findSubpath(state, subpath);
  if (line == null) return `*Section ${subpath} not found.*`;
  const lines = text.split("\n");
  if (subpath.replace(/^#/, "").startsWith("^")) return lines[line].replace(/\s\^[\w-]+\s*$/, "");
  const level = /^(#+)\s/.exec(lines[line])?.[1].length ?? 6;
  let end = line + 1;
  while (end < lines.length && !(/^(#+)\s/.exec(lines[end]) && /^(#+)\s/.exec(lines[end])![1].length <= level)) end++;
  return lines.slice(line, end).join("\n");
}

class EmbedWidget extends BlockWidget {
  constructor(
    readonly inner: string,
    readonly path: string,
    readonly depth: number,
    /** For a cell embedded by label: show its code too (`{{< embed … echo=true >}}`). */
    readonly echo = false,
  ) {
    super(hash(`embed:${inner}:${path}:${echo}`));
  }
  render(el: HTMLElement) {
    el.classList.add("cm-ox-embed");
    const pipe = this.inner.search(/\\?\|/);
    const left = pipe >= 0 ? this.inner.slice(0, pipe) : this.inner;
    const alias = pipe >= 0 ? this.inner.slice(pipe + (this.inner[pipe] === "\\" ? 2 : 1)) : null;
    const hashAt = left.indexOf("#");
    const target = (hashAt >= 0 ? left.slice(0, hashAt) : left).trim();
    const subpath = hashAt >= 0 ? left.slice(hashAt) : undefined;
    let disposed = false;
    let cleanup: (() => void)[] = [];
    const draw = async () => {
      for (const c of cleanup) c();
      cleanup = [];
      const r = await api.resolve(target, this.path).catch(() => ({ path: null }));
      if (disposed) return;
      el.replaceChildren();
      if (!r.path) {
        el.innerHTML = `<div class="cm-ox-missing">⚠ ${escapeHtml(target)} does not exist</div>`;
        return;
      }
      const path = r.path;
      cleanup.push(onFileChange(path, () => void draw()));
      const head = document.createElement("div");
      head.className = "cm-ox-embed-head";
      head.innerHTML = `<a class="ox-link" data-open-path="${escapeHtml(path)}" data-line="0">${escapeHtml(path.replace(/\.md$/, ""))}${subpath ? escapeHtml(subpath) : ""}</a>`;
      wireLinks(head, () => this.path);
      // `![[Analysis.ipynb#^fig-load]]`: the outputs of the cell with that label, in a notebook
      // or in a note's outputs notebook.
      const label = subpath?.startsWith("#^") ? subpath.slice(2) : null;
      if (label && (/\.ipynb$/i.test(path) || isMarkdownPath(path))) {
        const cell = await api.notebookCell(path, label).catch(() => null);
        if (disposed) return;
        if (cell) {
          if (cell.notebook !== path) cleanup.push(onFileChange(cell.notebook, () => void draw()));
          el.append(head);
          if (this.echo) {
            const pre = document.createElement("pre");
            pre.className = "cm-ox-embed-code";
            pre.textContent = cell.source.replace(/^(?:\s*(?:#|\/\/|--|%%)\|.*\n)+/, "");
            el.append(pre);
          }
          const box = document.createElement("div");
          box.className = "nb-outputs cm-ox-embed-outputs";
          el.append(box);
          if (cell.outputs.length) cleanup.push(renderOutputs(box, cell.outputs, { maxLines: 40 }));
          else box.textContent = "No outputs yet: run the cell";
          return;
        }
        if (/\.ipynb$/i.test(path)) {
          el.append(head);
          el.insertAdjacentHTML("beforeend", `<div class="cm-ox-missing">⚠ No cell is labelled ${escapeHtml(label)} (#| label: ${escapeHtml(label)})</div>`);
          return;
        }
      }
      if (IMAGE_EXT.test(path)) {
        el.append(new ImageWidget(path, this.path, alias ?? "", false, false).toDOM());
        return;
      }
      if (AUDIO_EXT.test(path)) {
        el.classList.add("cm-ox-embed-audio");
        el.append(new AudioWidget(path, this.path, false).toDOM());
        return;
      }
      el.append(head);
      if (/\.html?$/i.test(path)) {
        const html = (await api.read(path)).content;
        if (disposed) return;
        const box = document.createElement("div");
        el.append(box);
        cleanup.push(lazyFrame(box, () => createFrame(html, { scripts: optsIntoScripts(html), autoHeight: true }), hash(html)));
      } else if (/\.base$/i.test(path) && getRenderer("base")) {
        // A database: its first view, or the one named after # (`![[Data.base#Cards]]`).
        const text = (await api.read(path)).content;
        if (disposed) return;
        const box = document.createElement("div");
        el.append(box);
        const d = getRenderer("base")!(box, text, { path: this.path, view: subpath?.replace(/^#/, "") || undefined, file: path });
        if (typeof d === "function") cleanup.push(d);
      } else if (isMarkdownPath(path)) {
        if (this.depth >= 3 || path === this.path) {
          head.append(" (not embedded again)");
          return;
        }
        const text = section((await api.read(path)).content, subpath);
        if (disposed) return;
        const view = readingView(text.replace(/\r\n/g, "\n"), path, this.depth + 1);
        el.append(view.dom);
        cleanup.push(() => view.destroy());
      } else {
        head.append(" — open with the default app");
      }
    };
    void draw();
    return () => {
      disposed = true;
      for (const c of cleanup) c();
    };
  }
}

/** A read-only, fully rendered editor for embedded notes. */
export function readingView(text: string, path: string, depth: number): EditorView {
  return new EditorView({
    state: EditorState.create({
      doc: text,
      extensions: [
        markdownSupport(),
        syntaxHighlighting(oxHighlight),
        oxTheme,
        EditorView.lineWrapping,
        EditorState.readOnly.of(true),
        EditorView.editable.of(false),
        codeBlocks,
        livePreview("reading", path, depth),
      ],
    }),
  });
}

// ---------------------------------------------------------------------------------------------
// Inline decorations (visible ranges)

const hidden = Decoration.replace({});

function buildInline(view: EditorView): { deco: DecorationSet; atomic: DecorationSet } {
  const state = view.state;
  const doc = state.doc;
  const reveal = revealing(state);
  const revealed = new Set<number>();
  if (reveal) {
    for (const r of state.selection.ranges) {
      const a = doc.lineAt(r.from).number;
      const b = doc.lineAt(r.to).number;
      for (let i = a; i <= b; i++) revealed.add(i);
    }
  }
  const rev = (pos: number) => revealed.has(doc.lineAt(pos).number);
  const from = state.facet(notePath);
  const decos: Range<Decoration>[] = [];
  const atomic: Range<Decoration>[] = [];
  const lineClasses = new Map<number, Set<string>>();
  const lineClass = (pos: number, cls: string) => {
    const l = doc.lineAt(pos).from;
    let s = lineClasses.get(l);
    if (!s) lineClasses.set(l, (s = new Set()));
    for (const c of cls.split(" ")) s.add(c);
  };
  const hide = (a: number, b: number) => {
    if (a < b) {
      decos.push(hidden.range(a, b));
      atomic.push(hidden.range(a, b));
    }
  };
  const replace = (a: number, b: number, w: WidgetType) => {
    if (a < b) {
      const d = Decoration.replace({ widget: w });
      decos.push(d.range(a, b));
      atomic.push(d.range(a, b));
    }
  };
  const mark = (a: number, b: number, cls: string, attrs?: Record<string, string>) => {
    if (a < b) decos.push(Decoration.mark({ class: cls, attributes: attrs }).range(a, b));
  };
  const slice = (a: number, b: number) => doc.sliceString(a, b);
  const aloneOnLine = (n: SyntaxNodeRef) => {
    const p = n.node.parent;
    if (!p || p.name !== "Paragraph") return false;
    const l = doc.lineAt(p.from);
    const last = doc.lineAt(p.to);
    return l.from === p.from && last.to === p.to && slice(p.from, p.to).trim() === slice(n.from, n.to);
  };

  // Fenced divs: a callout div's lines look like a callout; other divs' fences are bars.
  const divAt = new Map<number, Div>();
  for (const div of divsOf(state)) {
    divAt.set(div.open, div);
    if (div.close !== null) divAt.set(div.close, div);
    const kind = calloutKind(div.attrs);
    const first = doc.lineAt(div.open).number;
    const last = doc.lineAt(div.closeTo ?? doc.length).number;
    for (const { from: vf, to: vt } of view.visibleRanges) {
      const a = Math.max(first, doc.lineAt(vf).number);
      const b = Math.min(last, doc.lineAt(vt).number);
      for (let i = a; i <= b; i++) {
        const l = doc.line(i);
        if (kind) lineClass(l.from, `cm-ox-callout cm-ox-callout-${kind}${i === first ? " cm-ox-callout-title" : ""}`);
        if (i === first || (i === last && div.close !== null)) lineClass(l.from, "cm-ox-div-fence");
      }
    }
  }
  for (const { from: vf, to: vt } of view.visibleRanges) {
    syntaxTree(state).iterate({
      from: vf,
      to: vt,
      enter: (n) => {
        switch (n.name) {
          case "Frontmatter": {
            for (let p = n.from; p <= n.to && p <= vt; ) {
              const l = doc.lineAt(p);
              lineClass(l.from, "cm-ox-fm");
              p = l.to + 1;
            }
            return false;
          }
          case "FencedCode": {
            // Reading view hides the fences (the language shows as a label).
            if (state.facet(previewMode) === "reading") {
              for (const m of n.node.getChildren("CodeMark")) hide(m.from, m.to);
              const info = n.node.getChild("CodeInfo");
              if (info) replace(info.from, info.to, new TextWidget(fenceLang(doc.sliceString(info.from, info.to)), "cm-ox-code-lang"));
            }
            return false;
          }
          case "CodeBlock":
          case "HTMLBlock":
          case "Table":
          case "CommentBlock":
            return false;
          case "HeaderMark": {
            if (rev(n.from) || !n.node.parent?.name.startsWith("ATXHeading")) return;
            const line = doc.lineAt(n.from);
            if (n.from === line.from || /^\s*$/.test(slice(line.from, n.from))) {
              hide(n.from, Math.min(n.to + (slice(n.to, n.to + 1) === " " ? 1 : 0), line.to));
            } else {
              hide(n.from - (slice(n.from - 1, n.from) === " " ? 1 : 0), n.to);
            }
            return;
          }
          case "EmphasisMark":
          case "StrikethroughMark":
          case "HighlightMark":
            if (!rev(n.from)) hide(n.from, n.to);
            return;
          case "CodeMark":
            if (n.node.parent?.name === "InlineCode" && !rev(n.from)) hide(n.from, n.to);
            return;
          case "Escape":
            if (!rev(n.from)) hide(n.from, n.from + 1);
            return;
          case "Link": {
            if (rev(n.from) || doc.lineAt(n.from).number !== doc.lineAt(n.to).number) return false;
            const marks = n.node.getChildren("LinkMark");
            const url = n.node.getChild("URL");
            if (marks.length >= 2 && url) {
              const href = slice(url.from, url.to).replace(/^<|>$/g, "");
              hide(marks[0].from, marks[0].to);
              hide(marks[1].from, n.to);
              const external = /^[a-z][a-z0-9+.-]*:/i.test(href);
              mark(marks[0].to, marks[1].from, external ? "cm-ox-link cm-ox-external" : "cm-ox-link", external ? { "data-href": href } : { "data-md-link": href });
            } else if (!url && crossrefGroup(slice(n.from, n.to))) {
              // `[@fig-a]`, `[-@fig-a; @tbl-b]`: cross-references.
              replace(n.from, n.to, new CrossRefWidget(crossrefGroup(slice(n.from, n.to))!, labelsFor(doc)));
            } else if (!url) {
              // Footnotes: `[^1]`, a comment's `[^c1]`, and inline `^[text]`.
              const raw = slice(n.from, n.to);
              const fn = /^\[\^([^\]\s]+)\]$/.exec(raw);
              // A footnote's definition (`[^1]: text` at the start of a line) stays as written.
              const definition = !!fn && doc.lineAt(n.from).from === n.from && slice(n.to, n.to + 1) === ":";
              if (fn && !definition) {
                const { comments, notes } = commentsOf(doc);
                const t = /^c\d+$/.test(fn[1]) ? comments.threads.find((x) => x.at === n.from) : undefined;
                if (t) {
                  const color = colorOf(t.comment.author || "?", config()?.people);
                  replace(n.from, n.to, new CommentRefWidget(t.id, t.comment.author, color, threadSummary(t)));
                  const r = comments.refs.find((x) => x.from === n.from);
                  if (r?.mark) mark(r.mark.textFrom, r.mark.textTo, "cm-comment-anchor", { style: `--who: ${color}`, "data-comment": t.id });
                } else if (notes.has(fn[1])) {
                  replace(n.from, n.to, new FootnoteWidget(fn[1], notes.get(fn[1])!));
                }
              } else if (!fn && n.from > 0 && slice(n.from - 1, n.from) === "^" && raw.length > 2) {
                replace(n.from - 1, n.to, new FootnoteWidget("*", raw.slice(1, -1)));
              }
            }
            return false;
          }
          case "Image": {
            if (rev(n.from) || aloneOnLine(n)) return false;
            const m = /^!\[([^\]]*)\]\(\s*<?([^)\s>]+)>?/.exec(slice(n.from, n.to));
            if (m) replace(n.from, n.to, AUDIO_EXT.test(m[2]) ? new AudioWidget(m[2], from, true) : new ImageWidget(m[2], from, m[1], false, true));
            return false;
          }
          case "Span": {
            // `[text]{.class}`: its text, marked with its classes.
            const [open, close] = n.node.getChildren("SpanMark");
            const attrs = open && close ? parseAttrs(slice(close.from + 2, close.to - 1)) : null;
            if (!attrs) return;
            if (!rev(open.from)) hide(open.from, open.to);
            if (!rev(close.from)) hide(close.from, close.to);
            const hint = attrs.classes.includes("cloze") ? attrGet(attrs, "hint") : undefined;
            mark(open.to, close.from, ["cm-ox-span", ...attrs.classes.map((c) => `cm-ox-span-${c}`)].join(" "), hint ? { title: hint } : undefined);
            return;
          }
          case "Definition": {
            const first = doc.lineAt(n.from);
            const term = n.node.prevSibling;
            if (term?.name === "Paragraph") lineClass(term.from, "cm-ox-term");
            for (let p = Math.max(n.from, vf); p <= Math.min(n.to, vt); ) {
              const l = doc.lineAt(p);
              lineClass(l.from, "cm-ox-definition");
              const lead = l.from === first.from ? definitionAt(l.text) : /^ {0,4}/.exec(l.text)![0].length;
              if (!rev(l.from) && lead > 0) hide(l.from, l.from + lead);
              p = l.to + 1;
            }
            return;
          }
          case "URL":
            if (n.node.parent?.name !== "Link" && n.node.parent?.name !== "Image" && !rev(n.from)) {
              mark(n.from, n.to, "cm-ox-link cm-ox-external", { "data-href": slice(n.from, n.to).replace(/^<|>$/g, "") });
            }
            return;
          case "WikiLink": {
            if (rev(n.from)) return false;
            const inner = slice(n.from + 2, n.to - 2);
            const pipe = inner.search(/\\?\|/);
            const target = (pipe >= 0 ? inner.slice(0, pipe) : inner).trim();
            // A link by ID (`[links] id_key`) finds its note wherever it is.
            const byId = target ? host.byId(target.split("#")[0]) : undefined;
            const ok = !target || !!byId || host.exists(linkName(target));
            const cls = ok ? "cm-ox-link" : "cm-ox-link cm-ox-unresolved";
            const attrs = { "data-link": target, title: target };
            if (byId && pipe < 0) {
              // Without its own text, it shows the note's title, and the ID on hover.
              replace(n.from, n.to, new IdLinkWidget(byId.title || stemOf(byId.path), target));
              return false;
            }
            if (pipe >= 0) {
              const sep = pipe + (inner[pipe] === "\\" ? 2 : 1);
              hide(n.from, n.from + 2 + sep);
              mark(n.from + 2 + sep, n.to - 2, cls, attrs);
            } else {
              hide(n.from, n.from + 2);
              mark(n.from + 2, n.to - 2, cls, attrs);
            }
            hide(n.to - 2, n.to);
            return false;
          }
          case "Embed": {
            if (rev(n.from) || aloneOnLine(n)) return false;
            const inner = slice(n.from + 3, n.to - 2);
            const pipe = inner.search(/\\?\|/);
            const target = (pipe >= 0 ? inner.slice(0, pipe) : inner).trim();
            const alias = pipe >= 0 ? inner.slice(pipe + 1) : "";
            if (IMAGE_EXT.test(target.split("#")[0])) replace(n.from, n.to, new ImageWidget(target, from, alias, false, false));
            else if (AUDIO_EXT.test(target)) replace(n.from, n.to, new AudioWidget(target, from, false));
            else {
              hide(n.from, n.from + 3);
              mark(n.from + 3, n.to - 2, "cm-ox-link cm-ox-embed-link", { "data-link": target });
              hide(n.to - 2, n.to);
            }
            return false;
          }
          case "HTMLTag": {
            // `H<sub>2</sub>O`: the tags hidden, the text set lower or higher.
            const m = /^<(sub|sup)>$/i.exec(slice(n.from, n.to));
            if (!m) return;
            let end = n.node.nextSibling;
            while (end && !(end.name === "HTMLTag" && slice(end.from, end.to).toLowerCase() === `</${m[1].toLowerCase()}>`)) end = end.nextSibling;
            if (!end || rev(n.from) || rev(end.from)) return;
            hide(n.from, n.to);
            hide(end.from, end.to);
            mark(n.to, end.from, `cm-ox-${m[1].toLowerCase()}`);
            return;
          }
          case "Hashtag":
            mark(n.from, n.to, "cm-ox-tag", { "data-tag": slice(n.from + 1, n.to) });
            return;
          case "InlineMath": {
            if (rev(n.from)) return false;
            const text = slice(n.from, n.to);
            if (text.includes("\n")) return false;
            const display = text.startsWith("$$");
            const tex = display ? text.slice(2, -2) : text.slice(1, -1);
            replace(n.from, n.to, new MathWidget(tex, display));
            return false;
          }
          case "OxComment":
            if (!rev(n.from) && doc.lineAt(n.from).number === doc.lineAt(n.to).number) hide(n.from, n.to);
            return false;
          case "ListMark": {
            const line = doc.lineAt(n.from);
            const after = slice(n.to, Math.min(n.to + 6, line.to));
            const m = /^\s+\[(.)\](?=\s|$)/.exec(after);
            if (m) {
              const type = statusType(m[1]);
              lineClass(line.from, `cm-ox-task cm-ox-task-${type.toLowerCase()}`);
              if (!rev(n.from)) replace(n.from, n.to + m[0].length, new CheckboxWidget(m[1]));
            } else if (/^[-*+]$/.test(slice(n.from, n.to)) && !rev(n.from)) {
              replace(n.from, n.to, new TextWidget("•", "cm-ox-bullet"));
            }
            return;
          }
          case "QuoteMark":
            if (!rev(n.from)) hide(n.from, Math.min(n.to + (slice(n.to, n.to + 1) === " " ? 1 : 0), doc.lineAt(n.from).to));
            return;
          case "Blockquote": {
            const first = doc.lineAt(n.from);
            const m = /^(\s*>\s*)\[!([\w-]+)\]([+-]?)\s*(.*)$/.exec(first.text);
            const type = m ? m[2].toLowerCase() : "";
            for (let p = Math.max(n.from, vf); p <= Math.min(n.to, vt); ) {
              const l = doc.lineAt(p);
              lineClass(l.from, m ? `cm-ox-callout cm-ox-callout-${type}` : "cm-ox-quote");
              if (l.from === first.from && m) lineClass(l.from, "cm-ox-callout-title");
              p = l.to + 1;
            }
            if (m && !rev(first.from)) {
              const s = first.from + m[1].length;
              const e = s + 2 + m[2].length + 1 + m[3].length;
              replace(s, Math.min(e + (slice(e, e + 1) === " " ? 1 : 0), first.to), new CalloutWidget(type, !m[4]));
            }
            return true;
          }
          case "DivFence": {
            const div = divAt.get(n.from);
            if (!div || rev(n.from)) return false;
            const kind = calloutKind(div.attrs);
            if (div.open === n.from) {
              const end = doc.lineAt(n.from).to;
              if (kind) replace(n.from, end, new DivCalloutWidget(kind, attrGet(div.attrs, "title") ?? kind[0].toUpperCase() + kind.slice(1)));
              else replace(n.from, end, new TextWidget(divLabel(div.attrs), "cm-ox-div-bar"));
            } else replace(n.from, n.to, new TextWidget("", "cm-ox-div-end"));
            return false;
          }
          case "AttrBlock":
            if (!rev(n.from)) mark(n.from, n.to, "cm-ox-attrs");
            return false;
          case "CrossRef": {
            if (rev(n.from)) return false;
            const raw = slice(n.from, n.to);
            replace(n.from, n.to, new CrossRefWidget([{ id: raw.replace(/^-?@/, ""), bare: raw.startsWith("-") }], labelsFor(doc)));
            return false;
          }
          case "Shortcode": {
            if (rev(n.from)) return false;
            const raw = slice(n.from, n.to);
            const sc = shortcodes(raw)[0];
            // `include` and `embed` alone on a line are drawn as blocks.
            if (!sc || ((sc.name === "include" || sc.name === "embed") && aloneOnLine(n))) return false;
            const w = shortcodeWidget(sc, raw, from, doc);
            if (w) replace(n.from, n.to, w);
            else mark(n.from, n.to, "cm-ox-shortcode-src");
            return false;
          }
          case "HorizontalRule":
            if (!rev(n.from)) {
              lineClass(n.from, "cm-ox-hr-line");
              replace(n.from, n.to, new TextWidget("", "cm-ox-hr"));
            }
            return;
        }
      },
    });
  }
  // Block IDs (^id) and Dataview fields ([key:: value]) on visible lines.
  for (const { from: vf, to: vt } of view.visibleRanges) {
    for (let p = vf; p <= vt; ) {
      const l = doc.lineAt(p);
      if (l.text.includes("^") && !rev(l.from)) {
        const m = /\s(\^[A-Za-z0-9-]+)\s*$/.exec(l.text);
        if (m && !syntaxTree(state).resolveInner(l.from + m.index + 1, 1).name.includes("Code")) hide(l.from + m.index, l.to);
      }
      if (l.text.includes("::")) {
        for (const m of l.text.matchAll(/[[(][A-Za-z][\w-]*::[^\])]*[\])]/g)) mark(l.from + m.index!, l.from + m.index! + m[0].length, "cm-ox-field");
      }
      p = l.to + 1;
    }
  }
  for (const [pos, classes] of lineClasses) decos.push(Decoration.line({ class: [...classes].join(" ") }).range(pos));
  return { deco: Decoration.set(decos, true), atomic: Decoration.set(atomic, true) };
}

const inlinePlugin = ViewPlugin.fromClass(
  class {
    deco: DecorationSet;
    atomic: DecorationSet;
    constructor(view: EditorView) {
      ({ deco: this.deco, atomic: this.atomic } = buildInline(view));
    }
    update(u: ViewUpdate) {
      if (
        u.docChanged ||
        u.viewportChanged ||
        u.selectionSet ||
        u.focusChanged ||
        syntaxTree(u.state) !== syntaxTree(u.startState) ||
        u.startState.field(focused, false) !== u.state.field(focused, false) ||
        u.startState.facet(previewMode) !== u.state.facet(previewMode) ||
        u.transactions.some((t) => t.effects.some((e) => e.is(refreshBlocks)))
      ) {
        ({ deco: this.deco, atomic: this.atomic } = buildInline(u.view));
      }
    }
  },
  {
    decorations: (v) => v.deco,
    provide: (p) => EditorView.atomicRanges.of((view) => view.plugin(p)?.atomic ?? Decoration.none),
  },
);

// ---------------------------------------------------------------------------------------------
// Block decorations (whole document)

function buildBlocks(state: EditorState): DecorationSet {
  const doc = state.doc;
  const reveal = revealing(state);
  const touched = (a: number, b: number) => reveal && state.selection.ranges.some((r) => r.from <= b && r.to >= a);
  const path = state.facet(notePath);
  const depth = state.facet(embedDepth);
  const head = doc.sliceString(0, Math.min(doc.length, 3000));
  const noteScripts = /^---[\s\S]*?^(ox_scripts|scripts)\s*:\s*true\s*$[\s\S]*?^---/m.test(head);
  const editable = state.facet(EditorView.editable) && !state.readOnly && state.facet(previewMode) === "live";
  const decos: Range<Decoration>[] = [];
  const block = (a: number, b: number, w: WidgetType) => decos.push(Decoration.replace({ widget: w, block: true }).range(a, b));
  // Divs a plugin draws (`registerDivRenderer`): the whole div, fences included.
  const drawn: [number, number][] = [];
  for (const div of divsOf(state)) {
    const r = div.close !== null ? getDivRenderer(div.attrs) : undefined;
    if (!r || drawn.some(([a, b]) => div.open >= a && div.open <= b)) continue;
    const a = doc.lineAt(div.open);
    const b = doc.lineAt(div.closeTo!);
    if (touched(a.from, b.to)) continue;
    const source = a.number + 1 <= b.number - 1 ? doc.sliceString(doc.line(a.number + 1).from, doc.line(b.number - 1).to) : "";
    block(a.from, b.to, new DivRendererWidget(r.cls, source, div.attrs, path));
    drawn.push([a.from, b.to]);
  }
  const inDrawn = (pos: number) => drawn.some(([a, b]) => pos >= a && pos <= b);
  syntaxTree(state).iterate({
    enter: (n) => {
      if (drawn.length && n.name !== "Document" && inDrawn(n.from)) return false;
      switch (n.name) {
        case "Document":
        case "BulletList":
        case "OrderedList":
        case "ListItem":
        case "Definition":
        case "Blockquote":
          return true;
        case "FencedCode": {
          const info = n.node.getChild("CodeInfo");
          const infoText = info ? doc.sliceString(info.from, info.to) : "";
          // ```{mermaid} is Quarto's way of writing ```mermaid.
          const lang = fenceLang(infoText).toLowerCase();
          if (!getRenderer(lang)) return false;
          // `meta` is a section's metadata only right under the heading.
          if (lang === META_LANG && !/^(ATX|Setext)Heading/.test(n.node.prevSibling?.name ?? "")) return false;
          const a = doc.lineAt(n.from);
          const b = doc.lineAt(n.to);
          if (a.number === b.number || touched(a.from, b.to)) return false;
          const close = /^\s*(`{3,}|~{3,})\s*$/.test(b.text);
          const codeTo = close ? b.from - 1 : b.to;
          let code = codeTo > a.to ? doc.sliceString(a.to + 1, codeTo) : "";
          // A Quarto cell's `#| options` are not part of what it draws.
          if (fenceBraced(infoText)) {
            const lines = code.split("\n");
            let k = 0;
            while (k < lines.length && isCellOption(lines[k])) k++;
            code = lines.slice(k).join("\n");
          }
          block(a.from, b.to, new RendererWidget(lang, code, path));
          return false;
        }
        case "HTMLBlock": {
          const a = doc.lineAt(n.from);
          const b = doc.lineAt(n.to);
          if (touched(a.from, b.to)) return false;
          const html = doc.sliceString(a.from, b.to);
          if (/^\s*<!--[\s\S]*-->\s*$/.test(html) && !/<!--\s*ox:/.test(html)) return false;
          block(a.from, b.to, new HtmlWidget(html, noteScripts || optsIntoScripts(html)));
          return false;
        }
        case "Table": {
          const a = doc.lineAt(n.from);
          const b = doc.lineAt(n.to);
          // A table whose cells are being edited stays rendered with the selection in it.
          if ((touched(a.from, b.to) && state.field(tableEditing, false) !== a.from) || a.from !== n.from) return false;
          // A plugin may show less of it (3DMD at a depth): then it is not edited in place.
          const shown = state.facet(tableText).reduce<string | null>((s, f) => s ?? f(state, a.from, b.to), null);
          if (shown === "") return false;
          block(a.from, b.to, new TableWidget(shown ?? doc.sliceString(a.from, b.to), path, editable && shown === null, editable && shown !== null));
          return false;
        }
        case "Paragraph": {
          const a = doc.lineAt(n.from);
          const b = doc.lineAt(n.to);
          if (a.from !== n.from || b.to !== n.to || touched(a.from, b.to)) return false;
          const text = doc.sliceString(n.from, n.to).trim();
          let m: RegExpExecArray | null;
          if ((m = /^!\[\[([^\]]+)\]\]$/.exec(text))) {
            const target = m[1].split("|")[0].split("#")[0].trim();
            if (IMAGE_EXT.test(target)) {
              const alias = m[1].includes("|") ? m[1].slice(m[1].indexOf("|") + 1) : "";
              block(a.from, b.to, new BlockImageWidget(new ImageWidget(target, path, alias, true, false)));
            } else block(a.from, b.to, new EmbedWidget(m[1], path, depth));
          } else if ((m = /^!\[([^\]]*)\]\(\s*<?([^)\s>]+)>?(?:\s+"[^"]*")?\s*\)(?:\{([^}]*)\})?$/.exec(text))) {
            // A figure: `![Growth](g.png){#fig-growth width=50%}` shows "Figure 1: Growth" under it.
            const attrs = m[3] !== undefined ? parseAttrs(m[3]) : null;
            if (m[3] !== undefined && !attrs) return false;
            if (AUDIO_EXT.test(m[2])) {
              decos.push(Decoration.replace({ widget: new AudioWidget(m[2], path, true) }).range(a.from, b.to));
              return false;
            }
            const label = attrs?.id ? labelsFor(doc).find((l) => l.id === attrs.id) : undefined;
            const caption = label ? `${referenceText(label)}${m[1] ? `: ${m[1]}` : ""}` : "";
            block(a.from, b.to, new BlockImageWidget(new ImageWidget(m[2], path, m[1], true, true, attrs, caption)));
          } else if ((m = /^\{\{<\s*(include|embed)\s[^\n]*>\}\}$/.exec(text))) {
            // `{{< include _intro.qmd >}}`: the file, embedded (relative to the note, or with
            // `/` to the Quarto project).
            const sc = shortcodes(text)[0];
            const arg = sc?.args[0];
            if (!sc || !arg) return false;
            const hashAt = arg.indexOf("#");
            const target = hashAt >= 0 ? arg.slice(0, hashAt) : arg;
            const files = fileMap();
            const root = target.startsWith("/") ? projectRoot(path, (p) => files.has(p)) : null;
            const resolved = includePath(target, path, root) ?? target;
            // `embed` names a cell by its label: `{{< embed Analysis.ipynb#fig-load >}}`.
            const sub = hashAt >= 0 ? arg.slice(hashAt + 1) : "";
            const inner = resolved + (sub ? (sc.name === "embed" ? `#^${sub.replace(/^\^/, "")}` : `#${sub}`) : "");
            const echo = sc.name === "embed" && sc.kv.some(([k, v]) => k === "echo" && v.toLowerCase() === "true");
            block(a.from, b.to, new EmbedWidget(inner, path, depth, echo));
          } else if (/^\$\$[\s\S]+\$\$$/.test(text) && text.includes("\n")) {
            block(a.from, b.to, new DisplayMathWidget(text.slice(2, -2).trim()));
          }
          return false;
        }
        default:
          return false;
      }
    },
  });
  // Comments' definitions fold away (consecutive ones together), unless the selection is in them.
  if (commentPanel && commentKind(path) === "md") {
    const { comments } = commentsOf(doc);
    let group: { from: number; to: number; n: number } | null = null;
    const flush = () => {
      if (group && !touched(group.from, group.to)) block(group.from, group.to, new CommentDefsWidget(group.n, group.from));
      group = null;
    };
    for (const d of comments.defs) {
      if (group && doc.lineAt(d.from).number > doc.lineAt(group.to).number + 1) flush();
      if (group) {
        group.to = d.to;
        group.n++;
      } else group = { from: d.from, to: d.to, n: 1 };
    }
    flush();
  }
  return Decoration.set(decos, true);
}

/** Rebuild rendered blocks, e.g. after a plugin adds or removes a code-block renderer. */
export const refreshBlocks = StateEffect.define<null>();

const blockField = StateField.define<DecorationSet>({
  create: buildBlocks,
  update(deco, tr) {
    if (
      tr.docChanged ||
      tr.selection ||
      tr.reconfigured ||
      tr.effects.some((e) => e.is(focusEffect) || e.is(refreshBlocks) || e.is(setTableEditing)) ||
      syntaxTree(tr.state) !== syntaxTree(tr.startState)
    ) {
      return buildBlocks(tr.state);
    }
    return deco.map(tr.changes);
  },
  provide: (f) => EditorView.decorations.from(f),
});

/** Clicks on rendered links and tags (not on revealed source). The middle button, or Ctrl/Cmd,
 * opens a new tab; Alt opens to the right. */
const clicks = EditorView.domEventHandlers({
  auxclick(e) {
    if (e.button !== 1 || !(e.target as HTMLElement).closest(".cm-ox-link, .cm-ox-tag")) return false;
    e.preventDefault();
    return true;
  },
  mousedown(e, view) {
    if (e.button !== 0 && e.button !== 1) return false;
    // A cross-reference goes to its label's line.
    const ref = (e.target as HTMLElement).closest<HTMLElement>(".cm-ox-crossref");
    if (ref?.dataset.line && e.button === 0) {
      e.preventDefault();
      const line = view.state.doc.line(Math.min(+ref.dataset.line + 1, view.state.doc.lines));
      view.focus();
      view.dispatch({ selection: { anchor: line.from }, effects: EditorView.scrollIntoView(line.from, { y: "center" }) });
      return true;
    }
    const el = (e.target as HTMLElement).closest<HTMLElement>(".cm-ox-link, .cm-ox-tag");
    if (!el) return false;
    const from = view.state.facet(notePath);
    const mode = e.button === 1 || e.ctrlKey || e.metaKey ? "tab" : e.altKey ? "split-right" : "current";
    if (el.classList.contains("cm-ox-tag")) {
      e.preventDefault();
      host.search(`tag:#${el.dataset.tag}`);
      return true;
    }
    if (el.dataset.href) {
      e.preventDefault();
      // A scheme a plugin opens (the Logbook's `sha256:`), else the browser.
      const handler = urlHandlerFor(el.dataset.href);
      if (handler) void handler(el.dataset.href, from);
      else window.open(el.dataset.href, "_blank", "noopener");
      return true;
    }
    if (el.dataset.link !== undefined) {
      e.preventDefault();
      const t = el.dataset.link;
      const hashAt = t.indexOf("#");
      host.follow(hashAt >= 0 ? t.slice(0, hashAt) : t, from, { mode, subpath: hashAt >= 0 ? t.slice(hashAt) : undefined });
      return true;
    }
    if (el.dataset.mdLink) {
      e.preventDefault();
      host.follow(el.dataset.mdLink, from, { mode, markdown: true });
      return true;
    }
    return false;
  },
});

/** Live preview ("live") or reading view ("reading") for a note. */
export function livePreview(mode: PreviewMode, path: string, depth = 0): Extension {
  const ext: Extension[] = [
    previewMode.of(mode),
    notePath.of(path),
    embedDepth.of(depth),
    focused,
    trackFocus,
    tableEditing,
    inlinePlugin,
    blockField,
    clicks,
    EditorView.editorAttributes.of({ class: mode === "reading" ? "ox-preview ox-reading" : "ox-preview ox-live" }),
  ];
  if (mode === "reading") {
    // Only changes from disk or other views get through.
    ext.push(EditorState.changeFilter.of((tr) => !!tr.annotation(remoteChange)));
  }
  return ext;
}
