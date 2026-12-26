// Mermaid diagrams (`mermaid` code blocks), drawn by the mermaid library, loaded on first use.
// The Export plugin draws them through `shared`.

import { createEffect, createMemo, createRoot, onCleanup } from "solid-js";
import { definePlugin, pluginSettings } from "../../plugins";
import { escapeHtml } from "../../render/inline";
import { theme } from "../../state";
import { exportConfig, mermaidConfig } from "./model";
import manifest from "./plugin.json";

let mod: Promise<any> | null = null;
let configured = "";
const cache = new Map<string, string>();
let n = 0;

/** One at a time: mermaid has one configuration, which an export changes. */
let queue: Promise<unknown> = Promise.resolve();
function draw(src: string, cfg: object, name: string): Promise<string> {
  const p = queue.then(() => drawNow(src, cfg, name));
  queue = p.catch(() => {});
  return p;
}

async function drawNow(src: string, cfg: object, name: string): Promise<string> {
  mod ??= import("mermaid").then((m) => m.default);
  const m = await mod;
  const key = JSON.stringify(cfg);
  if (configured !== key) {
    m.initialize(cfg);
    configured = key;
  }
  const id = `ox-mermaid-${name}${n++}`;
  try {
    return (await m.render(id, src)).svg;
  } finally {
    // What it leaves behind when a diagram has an error.
    document.getElementById(id)?.remove();
    document.getElementById(`d${id}`)?.remove();
  }
}

/** Draw a block, and draw it again when the settings or Ox's theme change (the editor keeps a
 * block it has drawn while its text stays the same). */
function render(el: HTMLElement, src: string): () => void {
  el.classList.add("ox-mermaid");
  return createRoot((dispose) => {
    let gone = false;
    let latest = "";
    const cfg = createMemo(() => JSON.stringify(mermaidConfig(pluginSettings("mermaid"), theme() === "dark")));
    createEffect(() => {
      const key = `${cfg()}\n${src}`;
      latest = key;
      const show = (html: string) => {
        if (!gone && latest === key) el.innerHTML = html;
      };
      const hit = cache.get(key);
      if (hit) return show(hit);
      if (!el.firstElementChild) el.textContent = "Rendering diagram…";
      draw(src, JSON.parse(cfg()), "").then(
        (svg) => {
          cache.set(key, svg);
          show(svg);
        },
        (e) => show(`<div class="ox-query-error"><strong>Mermaid error</strong><div>${escapeHtml(String((e as Error)?.message ?? e))}</div></div>`),
      );
    });
    onCleanup(() => (gone = true));
    return dispose;
  });
}

export const shared = {
  /** A diagram as SVG in a light theme, for exports. */
  toSvg: (src: string) => draw(src, exportConfig(pluginSettings("mermaid")), "export-"),
};

export const mermaidPlugin = definePlugin(manifest, {
  shared,
  activate(ctx) {
    ctx.registerRenderer("mermaid", (el, src) => render(el, src));
  },
});
