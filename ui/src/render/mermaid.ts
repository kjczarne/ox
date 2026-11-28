// Mermaid diagrams, loaded on first use.

import { theme } from "../state";
import { escapeHtml } from "./inline";

let mod: Promise<any> | null = null;
let configured = "";
const cache = new Map<string, string>();
let n = 0;

async function mermaid() {
  mod ??= import("mermaid").then((m) => m.default);
  const m = await mod;
  const t = theme();
  if (configured !== t) {
    m.initialize({ startOnLoad: false, securityLevel: "strict", theme: t === "dark" ? "dark" : "default", fontFamily: "inherit" });
    configured = t;
  }
  return m;
}

export function renderMermaid(el: HTMLElement, src: string) {
  el.classList.add("ox-mermaid");
  const key = theme() + "\n" + src;
  const hit = cache.get(key);
  if (hit) {
    el.innerHTML = hit;
    return;
  }
  el.textContent = "Rendering diagram…";
  void mermaid().then(async (m) => {
    const id = `ox-mermaid-${n++}`;
    try {
      const { svg } = await m.render(id, src);
      cache.set(key, svg);
      el.innerHTML = svg;
    } catch (e) {
      document.getElementById(id)?.remove();
      document.getElementById(`d${id}`)?.remove();
      el.innerHTML = `<div class="ox-query-error"><strong>Mermaid error</strong><div>${escapeHtml(String((e as Error)?.message ?? e))}</div></div>`;
    }
  });
}

/** A diagram as SVG in the light theme, for exports. */
export async function mermaidToSvg(src: string): Promise<string> {
  mod ??= import("mermaid").then((m) => m.default);
  const m = await mod;
  m.initialize({ startOnLoad: false, securityLevel: "strict", theme: "default", fontFamily: "inherit" });
  configured = "";
  const id = `ox-mermaid-export-${n++}`;
  try {
    return (await m.render(id, src)).svg;
  } finally {
    document.getElementById(id)?.remove();
    document.getElementById(`d${id}`)?.remove();
  }
}
