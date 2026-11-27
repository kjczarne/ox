// KaTeX, with a cache so unchanged formulas are not re-rendered.

import katex from "katex";

const cache = new Map<string, string>();

export function renderMath(tex: string, display: boolean): string {
  const key = (display ? "D" : "I") + tex;
  let html = cache.get(key);
  if (html === undefined) {
    html = katex.renderToString(tex, { displayMode: display, throwOnError: false, strict: "ignore", trust: false, output: "html" });
    if (cache.size > 2000) cache.clear();
    cache.set(key, html);
  }
  return html;
}
