// The saved outputs of a notebook's code cells, drawn under the cell: printed text and errors
// (with their colours), images, Markdown, LaTeX, JSON, Plotly charts, pandas tables, and other
// HTML in a sandboxed frame.

import { api } from "../api";
import type { NbOutput } from "../types";
import { ansiToHtml, collapseReturns, escapeHtml } from "./ansi";
import { joinText, mergeStreams, pickMime, PLOTLY, WIDGET } from "./outputdata";
import { createFrame, releaseFrame } from "./frames";
import { renderMath } from "./math";
import { renderWidget, type WidgetSource } from "./widgethost";

export interface OutputOptions {
  /** Longer text folds after this many lines. */
  maxLines: number;
  /** The notebook the outputs belong to, to show its widgets; without it, widget outputs show
   * a note. */
  widgets?: WidgetSource;
}

/** Draw `outputs` into `el`. Returns a cleanup for frames and charts. */
export function renderOutputs(el: HTMLElement, outputs: NbOutput[], opts: OutputOptions): () => void {
  const cleanups: (() => void)[] = [];
  for (const o of mergeStreams(outputs)) {
    const box = document.createElement("div");
    box.className = `nb-output nb-${o.output_type}`;
    el.append(box);
    try {
      const c = renderOne(box, o, opts);
      if (c) cleanups.push(c);
    } catch (e) {
      box.textContent = `This output could not be shown: ${(e as Error)?.message ?? e}`;
    }
  }
  return () => cleanups.forEach((f) => f());
}

function textBlock(box: HTMLElement, text: string, opts: OutputOptions, cls = "") {
  const pre = document.createElement("pre");
  pre.className = `nb-text ${cls}`.trim();
  pre.innerHTML = ansiToHtml(text.replace(/\n$/, ""));
  box.append(pre);
  const lines = text.replace(/\n$/, "").split("\n").length;
  if (lines > opts.maxLines) {
    pre.classList.add("folded");
    pre.style.setProperty("--nb-lines", String(opts.maxLines));
    const more = document.createElement("button");
    more.type = "button";
    more.className = "btn small nb-more";
    more.textContent = `Show all ${lines} lines`;
    more.onclick = () => {
      const folded = pre.classList.toggle("folded");
      more.textContent = folded ? `Show all ${lines} lines` : "Show less";
    };
    box.append(more);
  }
}

function renderOne(box: HTMLElement, o: NbOutput, opts: OutputOptions): (() => void) | void {
  if (o.output_type === "stream") {
    textBlock(box, collapseReturns(joinText(o.text)), opts, o.name === "stderr" ? "nb-stderr" : "");
    return;
  }
  if (o.output_type === "error") {
    const tb = (o.traceback ?? []).join("\n");
    textBlock(box, tb || `${o.ename ?? "Error"}: ${o.evalue ?? ""}`, opts, "nb-error-text");
    return;
  }
  const data = o.data ?? {};
  const mime = pickMime(data);
  if (!mime) return;
  const value = data[mime];
  if (WIDGET in data && (mime === "text/plain" || mime === WIDGET)) {
    const id = (data[WIDGET] as { model_id?: string } | undefined)?.model_id;
    if (opts.widgets && id) return renderWidget(box, opts.widgets, id);
    const note = document.createElement("div");
    note.className = "nb-widget-note";
    note.textContent = "An interactive widget: it shows when the notebook runs.";
    box.append(note);
    return;
  }
  switch (mime) {
    case PLOTLY:
      return drawPlotly(box, value);
    case "text/html": {
      const html = joinText(value);
      const table = plainTable(html);
      if (table) {
        box.append(table);
        return;
      }
      const f = createFrame(html, { scripts: /<script\b/i.test(html), autoHeight: true, head: frameHead() });
      box.append(f);
      return () => releaseFrame(f);
    }
    case "image/svg+xml":
      box.append(image(`data:image/svg+xml;charset=utf-8,${encodeURIComponent(joinText(value))}`, o, mime));
      return;
    case "image/png":
    case "image/jpeg":
    case "image/gif":
      box.append(image(`data:${mime};base64,${joinText(value).replace(/\s/g, "")}`, o, mime));
      return;
    case "text/markdown": {
      const div = document.createElement("div");
      div.className = "nb-markdown";
      div.textContent = joinText(value);
      box.append(div);
      // The core's renderer, which makes model and notebook Markdown safe to show.
      void api.markdownHtml(joinText(value)).then((r) => (div.innerHTML = r.html), () => {});
      return;
    }
    case "text/latex": {
      const div = document.createElement("div");
      div.className = "nb-latex";
      const tex = joinText(value).trim().replace(/^\$\$?([\s\S]*?)\$\$?$/, "$1");
      div.innerHTML = renderMath(tex, true);
      box.append(div);
      return;
    }
    case "application/json":
      textBlock(box, JSON.stringify(value, null, 2), opts);
      return;
    default:
      textBlock(box, joinText(value), opts);
  }
}

function image(src: string, o: NbOutput, mime: string): HTMLImageElement {
  const img = document.createElement("img");
  img.className = "nb-image";
  img.src = src;
  img.alt = joinText(o.data?.["text/plain"]) || "Output image";
  const md = (o.metadata?.[mime] ?? {}) as { width?: number; height?: number };
  if (md.width) img.width = md.width;
  if (md.height) img.height = md.height;
  return img;
}

/** Styles for HTML outputs in a frame: the note's font and colours. */
function frameHead(): string {
  const css = getComputedStyle(document.documentElement);
  const v = (k: string, d: string) => css.getPropertyValue(k).trim() || d;
  return `<style>body{margin:0;font:14px/1.5 ${v("--font-text", "system-ui, sans-serif")};color:${v("--text", "#1f1f24")};background:transparent}table{border-collapse:collapse}th,td{padding:3px 8px;border-bottom:1px solid ${v("--border", "#ddd")}}</style>`;
}

const TABLE_TAGS = new Set(["TABLE", "THEAD", "TBODY", "TFOOT", "TR", "TH", "TD", "CAPTION", "COLGROUP", "COL"]);
const TEXT_TAGS = new Set(["DIV", "P", "SPAN", "B", "STRONG", "I", "EM", "BR", "SMALL", "SUP", "SUB", "CODE"]);

/** A table with nothing else in it (a pandas DataFrame), rebuilt from plain table elements so
 * it shows in the note, styled as Ox's tables. Null for any other HTML. */
function plainTable(html: string): HTMLElement | null {
  if (!/<table[\s>]/i.test(html)) return null;
  const parsed = new DOMParser().parseFromString(html, "text/html");
  let ok = true;
  let tables = 0;
  const clean = (n: Node): Node | null => {
    if (n.nodeType === Node.TEXT_NODE) return document.createTextNode(n.textContent ?? "");
    if (n.nodeType !== Node.ELEMENT_NODE) return null;
    const e = n as Element;
    // pandas' scoped style: Ox styles the table itself.
    if (e.tagName === "STYLE") return null;
    if (!TABLE_TAGS.has(e.tagName) && !TEXT_TAGS.has(e.tagName)) {
      ok = false;
      return null;
    }
    if (e.tagName === "TABLE") tables++;
    const c = document.createElement(e.tagName.toLowerCase());
    for (const a of ["colspan", "rowspan"]) {
      const v = e.getAttribute(a);
      if (v && /^\d+$/.test(v)) c.setAttribute(a, v);
    }
    for (const ch of Array.from(e.childNodes)) {
      const x = clean(ch);
      if (x) c.append(x);
    }
    return c;
  };
  const wrap = document.createElement("div");
  wrap.className = "nb-table";
  for (const ch of Array.from(parsed.body.childNodes)) {
    const x = clean(ch);
    if (x) wrap.append(x);
  }
  return ok && tables > 0 ? wrap : null;
}

/** A Plotly figure, drawn by plotly.js (loaded the first time one is shown). */
function drawPlotly(box: HTMLElement, fig: unknown): () => void {
  const f = (fig ?? {}) as { data?: unknown[]; layout?: Record<string, unknown>; config?: Record<string, unknown> };
  const el = document.createElement("div");
  el.className = "nb-plotly";
  if (!f.layout?.height) el.style.height = "450px";
  box.append(el);
  let gone = false;
  let plotly: { purge(el: HTMLElement): void } | null = null;
  void import("plotly.js-dist-min").then(
    async (mod) => {
      const Plotly = (mod as { default?: unknown }).default ?? mod;
      if (gone) return;
      plotly = Plotly as typeof plotly;
      await (Plotly as { newPlot: (...a: unknown[]) => Promise<unknown> }).newPlot(el, f.data ?? [], { ...(f.layout ?? {}), autosize: true }, { responsive: true, displaylogo: false, ...(f.config ?? {}) });
    },
    (e) => (el.innerHTML = `<pre class="nb-text">${escapeHtml(`Plotly could not load: ${e}`)}</pre>`),
  );
  return () => {
    gone = true;
    plotly?.purge(el);
  };
}
