// Code-block renderers: a fenced block whose language has a renderer shows the renderer's
// output instead of code (OX-6). Built in: tasks, query, mermaid, math.

import { renderMath } from "./math";
import { renderMermaid } from "./mermaid";
import { renderQueryBlock } from "./query";
import { renderTasksBlock } from "./tasks";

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
  ["mermaid", (el, src) => renderMermaid(el, src)],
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
