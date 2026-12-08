// Drawing blocks for HTML and PDF exports. The core leaves a placeholder for each `tasks`,
// `query` and `timeline` block (with a plain list inside, for exports made without the
// editor); here each one is drawn off-screen by its real renderer, as it looks in the note,
// and copied into the export with the stylesheet rules it uses, in the light theme. Code blocks
// in a language a plugin renders are drawn the same way, and so are shortcodes a plugin draws
// (`{{< var site.name >}}`, left by the core as `.ox-shortcode`), and code cells' outputs with
// Plotly charts (`.ox-outputs[data-draw]`). Copies are static: what is clickable in Ox
// (checkboxes, dragging bars) is a picture of it in the file.

import { snapshotFrame } from "../../render/frames";
import { renderOutputs } from "../../render/outputs";
import { setFrameTheme } from "../../render/query";
import { getRenderer, getShortcode } from "../../render/renderers";
import type { NbOutput } from "../../types";

/** The width of the exported page's text column (46rem less padding). */
const STAGE_WIDTH = 688;
/** Languages drawn some other way in exports (or as code). */
const OWN_WAY = new Set(["mermaid", "math", "latex", "tasks", "query", "timeline"]);

function decode(b64: string): string {
  return new TextDecoder().decode(Uint8Array.from(atob(b64), (c) => c.charCodeAt(0)));
}

/** The light theme's variables, as the stylesheets define them on `:root`. */
function lightVars(): Record<string, string> {
  const out: Record<string, string> = {};
  for (const sheet of Array.from(document.styleSheets)) {
    let rules: CSSRuleList;
    try {
      rules = sheet.cssRules;
    } catch {
      continue;
    }
    for (const r of Array.from(rules)) {
      if (!(r instanceof CSSStyleRule) || r.selectorText.trim() !== ":root") continue;
      for (const name of Array.from(r.style)) if (name.startsWith("--")) out[name] = r.style.getPropertyValue(name).trim();
    }
  }
  return out;
}

/** Resolves once `el` has stopped changing for a moment (or after `max`). */
function settled(el: HTMLElement, quiet = 350, first = 1500, max = 8000): Promise<void> {
  return new Promise((resolve) => {
    let timer = 0;
    const done = () => {
      mo.disconnect();
      clearTimeout(timer);
      clearTimeout(cap);
      resolve();
    };
    const mo = new MutationObserver(() => {
      clearTimeout(timer);
      timer = window.setTimeout(done, quiet);
    });
    mo.observe(el, { childList: true, subtree: true, attributes: true, characterData: true });
    timer = window.setTimeout(done, first);
    const cap = window.setTimeout(done, max);
  });
}

/** Take out what only works inside Ox: buttons, focus stops, editing. */
function makeStatic(root: HTMLElement) {
  for (const e of root.querySelectorAll("button, .ox-task-tools")) e.remove();
  for (const e of root.querySelectorAll("[tabindex]")) e.removeAttribute("tabindex");
  for (const e of root.querySelectorAll("[contenteditable]")) e.removeAttribute("contenteditable");
  for (const e of root.querySelectorAll("input, select, textarea")) e.setAttribute("disabled", "");
}

/** A view frame as a frame of its own that runs nothing: what the script drew, not the script. */
async function freezeFrames(root: HTMLElement) {
  for (const f of Array.from(root.querySelectorAll("iframe"))) {
    const html = await snapshotFrame(f);
    if (!html) continue;
    const doc = new DOMParser().parseFromString(html, "text/html");
    for (const s of doc.querySelectorAll("script")) s.remove();
    // Print colours as they are (bars are backgrounds), and never show scrollbars.
    const style = doc.createElement("style");
    style.textContent = "html{-webkit-print-color-adjust:exact;print-color-adjust:exact}html,body{overflow:hidden}";
    doc.head.append(style);
    const still = document.createElement("iframe");
    still.className = "ox-view-snapshot";
    still.setAttribute("sandbox", "");
    still.setAttribute("scrolling", "no");
    still.setAttribute("srcdoc", `<!doctype html>\n${doc.documentElement.outerHTML}`);
    still.style.cssText = `width:100%;height:${Math.ceil(f.getBoundingClientRect().height) || 200}px;border:0`;
    f.replaceWith(still);
  }
}

/** The stylesheet rules that apply to anything under `root`, light theme only. */
function cssFor(root: HTMLElement): string {
  const out: string[] = [];
  const seen = new Set<string>();
  const applies = (selector: string) =>
    selector.split(",").some((part) => {
      if (/data-theme\s*=\s*["']?dark/.test(part)) return false;
      const base = part.replace(/::?[\w-]+(\([^)]*\))?/g, "").trim();
      if (!base) return false;
      try {
        return !!root.querySelector(base);
      } catch {
        return false;
      }
    });
  const walk = (rules: CSSRuleList, into: string[]) => {
    for (const rule of Array.from(rules)) {
      if (rule instanceof CSSStyleRule) {
        if (rule.selectorText.trim() === ":root" || applies(rule.selectorText)) into.push(rule.cssText);
      } else if (rule instanceof CSSMediaRule) {
        if (/prefers-color-scheme\s*:\s*dark/.test(rule.conditionText)) continue;
        const inner: string[] = [];
        walk(rule.cssRules, inner);
        if (inner.length) into.push(`@media ${rule.conditionText} {\n${inner.join("\n")}\n}`);
      }
    }
  };
  for (const sheet of Array.from(document.styleSheets)) {
    let rules: CSSRuleList;
    try {
      rules = sheet.cssRules;
    } catch {
      continue;
    }
    const found: string[] = [];
    walk(rules, found);
    for (const t of found)
      if (!seen.has(t)) {
        seen.add(t);
        out.push(t);
      }
  }
  return out.join("\n");
}

/**
 * Draw the blocks of an exported page (`doc`, parsed from the core's HTML) in place.
 * Returns the CSS the drawings need ("" when there was nothing to draw).
 */
export async function drawBlocks(doc: Document): Promise<string> {
  const jobs: { target: Element; lang: string; source: string; path: string }[] = [];
  for (const el of Array.from(doc.querySelectorAll<HTMLElement>(".ox-block"))) {
    const lang = el.dataset.lang ?? "";
    if (!getRenderer(lang)) continue;
    jobs.push({ target: el, lang, source: decode(el.dataset.source ?? ""), path: el.dataset.path ?? "" });
  }
  for (const code of Array.from(doc.querySelectorAll<HTMLElement>("pre > code[class*='language-']"))) {
    const lang = /language-([\w-]+)/.exec(code.className)?.[1]?.toLowerCase() ?? "";
    if (OWN_WAY.has(lang) || !getRenderer(lang)) continue;
    jobs.push({ target: code.parentElement!, lang, source: code.textContent ?? "", path: "" });
  }
  // Shortcodes: drawn inline, by the plugin that registered the name.
  const inline: { target: Element; name: string; args: { args: string[]; kv: [string, string][] }; path: string }[] = [];
  for (const el of Array.from(doc.querySelectorAll<HTMLElement>("span.ox-shortcode"))) {
    const name = el.dataset.name ?? "";
    if (!getShortcode(name)) continue;
    let args = { args: [] as string[], kv: [] as [string, string][] };
    try {
      args = JSON.parse(decode(el.dataset.args ?? ""));
    } catch {
      /* drawn without arguments */
    }
    inline.push({ target: el, name, args, path: el.dataset.path ?? "" });
  }
  // Code cells' outputs with Plotly charts (the core left a picture or a line): drawn as in
  // the notebook.
  const outputs: { target: Element; outputs: NbOutput[] }[] = [];
  for (const el of Array.from(doc.querySelectorAll<HTMLElement>(".ox-outputs[data-draw]"))) {
    try {
      outputs.push({ target: el, outputs: JSON.parse(decode(el.dataset.draw ?? "")) as NbOutput[] });
    } catch {
      /* the core's copy stays */
    }
  }
  if (!jobs.length && !inline.length && !outputs.length) return "";

  const stage = document.createElement("div");
  stage.className = "ox-export-stage";
  stage.setAttribute("aria-hidden", "true");
  stage.style.cssText = `position:fixed;left:-20000px;top:0;width:${STAGE_WIDTH}px;pointer-events:none`;
  document.body.append(stage);
  setFrameTheme(lightVars());
  const drawn: { target: Element; host: HTMLElement; dispose?: void | (() => void) }[] = [];
  try {
    for (const job of jobs) {
      const host = document.createElement("div");
      host.className = `ox-render ox-render-${job.lang}`;
      stage.append(host);
      const dispose = getRenderer(job.lang)!(host, job.source, { path: job.path });
      await settled(host);
      await freezeFrames(host);
      makeStatic(host);
      drawn.push({ target: job.target, host, dispose });
    }
    for (const job of inline) {
      const host = document.createElement("span");
      host.className = `ox-shortcode ox-shortcode-${job.name}`;
      stage.append(host);
      const sc = { name: job.name, args: job.args.args ?? [], kv: job.args.kv ?? [], from: 0, to: 0, argFrom: 0, argTo: 0 };
      const dispose = getShortcode(job.name)!(host, sc, { path: job.path });
      await settled(host, 150, 400, 3000);
      makeStatic(host);
      drawn.push({ target: job.target, host, dispose });
    }
    for (const job of outputs) {
      const host = document.createElement("div");
      host.className = "nb-outputs";
      stage.append(host);
      const dispose = renderOutputs(host, job.outputs, { maxLines: Number.MAX_SAFE_INTEGER });
      await settled(host);
      await freezeFrames(host);
      makeStatic(host);
      drawn.push({ target: job.target, host, dispose });
    }
    const css = cssFor(stage);
    for (const d of drawn) {
      const html = d.host.outerHTML;
      try {
        if (typeof d.dispose === "function") d.dispose();
      } catch {
        /* the copy is taken */
      }
      if (d.target.classList.contains("ox-block")) {
        d.target.innerHTML = html;
        d.target.removeAttribute("data-source");
      } else if (d.target.classList.contains("ox-outputs")) {
        d.target.innerHTML = html;
        d.target.removeAttribute("data-draw");
      } else d.target.outerHTML = html;
    }
    return css;
  } finally {
    setFrameTheme(null);
    stage.remove();
  }
}
