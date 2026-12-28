// Code-block renderers: a fenced block whose language has a renderer shows the renderer's
// output instead of code (OX-6). Built in: tasks, query, math, meta; the rest come from plugins (Mermaid too).

import type { Attrs, Shortcode } from "../editor/pandoc";
import { metaSummary } from "../editor/metablock";
import { inlineHtml } from "./inline";
import { renderMath } from "./math";
import { renderQueryBlock } from "./query";
import { renderTasksBlock, wireLinks } from "./tasks";

export interface RenderContext {
  /** The note the block is in. */
  path: string;
  /** For an embedded file shown by a renderer (`![[Data.base#Cards]]`): the part named after #. */
  view?: string;
  /** For an embedded file: the file itself (else the block is written in the note). */
  file?: string;
}

/** Render into `el`; may return a disposer. */
export type Renderer = (el: HTMLElement, source: string, ctx: RenderContext) => void | (() => void);

const renderers = new Map<string, Renderer>([
  ["tasks", (el, src, ctx) => renderTasksBlock(el, src, ctx.path)],
  ["query", (el, src, ctx) => renderQueryBlock(el, src, ctx.path)],
  [
    // A section's metadata (P26), as one quiet line. Live preview asks for it only right under
    // a heading.
    "meta",
    (el, src, ctx) => {
      el.classList.add("ox-meta-line");
      el.innerHTML = metaSummary(src).map(inlineHtml).join(" · ") || "no metadata";
      wireLinks(el, () => ctx.path);
    },
  ],
  [
    "math",
    (el, src) => {
      el.classList.add("ox-math-block");
      el.innerHTML = renderMath(src, true);
    },
  ],
]);
renderers.set("latex", renderers.get("math")!);

export function getRenderer(lang: string): Renderer | undefined {
  return renderers.get(lang.toLowerCase());
}

/** For plugins: register a renderer for a code-block language. */
export function registerRenderer(lang: string, r: Renderer) {
  renderers.set(lang.toLowerCase(), r);
}

export function unregisterRenderer(lang: string, r?: Renderer) {
  if (!r || renderers.get(lang.toLowerCase()) === r) renderers.delete(lang.toLowerCase());
}

// Fenced divs and shortcodes (Pandoc's and Quarto's syntax, editor/pandoc.ts) that plugins draw:
// `::: {.panel-tabset}` … `:::` by the div's class, `{{< var name >}}` by the shortcode's name.

/** Draw a div from its contents (the Markdown between the fences). */
export type DivRenderer = (el: HTMLElement, source: string, ctx: RenderContext & { attrs: Attrs }) => void | (() => void);
/** Draw a shortcode, inline. */
export type ShortcodeRenderer = (el: HTMLElement, sc: Shortcode, ctx: RenderContext) => void | (() => void);

const divRenderers = new Map<string, DivRenderer>();
const shortcodeRenderers = new Map<string, ShortcodeRenderer>();

/** The renderer for a div: its first class that has one. */
export function getDivRenderer(attrs: Attrs): { cls: string; render: DivRenderer } | undefined {
  for (const cls of attrs.classes) {
    const r = divRenderers.get(cls);
    if (r) return { cls, render: r };
  }
  return undefined;
}

export function registerDivRenderer(cls: string, r: DivRenderer) {
  divRenderers.set(cls, r);
}

export function unregisterDivRenderer(cls: string, r?: DivRenderer) {
  if (!r || divRenderers.get(cls) === r) divRenderers.delete(cls);
}

export function getShortcode(name: string): ShortcodeRenderer | undefined {
  return shortcodeRenderers.get(name);
}

export function registerShortcode(name: string, r: ShortcodeRenderer) {
  shortcodeRenderers.set(name, r);
}

export function unregisterShortcode(name: string, r?: ShortcodeRenderer) {
  if (!r || shortcodeRenderers.get(name) === r) shortcodeRenderers.delete(name);
}
