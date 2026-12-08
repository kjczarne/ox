// The export plugin: the open note as GitHub-flavored Markdown, CommonMark, HTML or PDF, saved
// to a folder outside the vault (Downloads by default). The core converts the note
// (crates/ox-core/src/export.rs); this side typesets maths with KaTeX and draws Mermaid
// diagrams before HTML and PDF are saved, so the files need nothing from the network.

import { isMarkdownPath, noteStem } from "../../notekind";
import { activeDepth } from "../threedmd";
import { depthChoices } from "../threedmd/scan";
import katex from "katex";
import { createResource, createSignal, For, onMount, Show } from "solid-js";
import { api, RpcError } from "../../api";
import { currentPath } from "../../actions";
import type { PluginContext, PluginSpec } from "../../plugins";
import { mermaidToSvg } from "../../render/mermaid";
import { drawBlocks } from "./snapshot";
import { closeModal, features, notify, openModal } from "../../state";

export type ExportFormat = "gfm" | "commonmark" | "html" | "pdf";

export const FORMATS: { id: ExportFormat; name: string; desc: string }[] = [
  { id: "gfm", name: "GitHub-Flavored Markdown", desc: "For GitHub, GitLab and most Markdown tools: tables, task lists, alerts and maths." },
  { id: "commonmark", name: "CommonMark", desc: "Strict, portable Markdown. Callouts become quotes; tables and task lists stay as text." },
  { id: "html", name: "HTML", desc: "One self-contained web page, with images, maths, diagrams and drawn task, query and timeline blocks inside it." },
  { id: "pdf", name: "PDF", desc: "The HTML page printed by Chrome or Chromium." },
];

export interface ExportOptions {
  frontmatter: boolean;
  embeds: boolean;
  queries: boolean;
  title: boolean;
  /** Citations formatted with a bibliography (HTML, PDF), or Pandoc citations and a CSL JSON file (Markdown). */
  citations: boolean;
  /** Keep comments (`[^c1]` footnotes and their highlights); left out by default. */
  comments: boolean;
  /** 3DMD: the depth to export at (null: all of it, tags removed). */
  depth?: number | null;
}

/** Draw blocks, typeset maths (as MathML, which needs no fonts) and draw Mermaid diagrams in an exported page. */
export async function typeset(html: string): Promise<string> {
  const doc = new DOMParser().parseFromString(html, "text/html");
  // Task, query and timeline blocks (and plugins' blocks) as they look in the note.
  const css = await drawBlocks(doc);
  if (css) {
    const style = doc.createElement("style");
    style.id = "ox-drawn";
    style.textContent = css;
    doc.head.prepend(style);
  }
  for (const el of doc.querySelectorAll<HTMLElement>("span.math")) {
    const display = el.classList.contains("math-display");
    el.innerHTML = katex.renderToString(el.textContent ?? "", { displayMode: display, throwOnError: false, strict: "ignore", output: "mathml" });
  }
  for (const code of doc.querySelectorAll<HTMLElement>("pre > code.language-mermaid")) {
    const pre = code.parentElement!;
    try {
      const fig = doc.createElement("figure");
      fig.className = "mermaid";
      fig.innerHTML = await mermaidToSvg(code.textContent ?? "");
      pre.replaceWith(fig);
    } catch {
      /* keep the diagram's source */
    }
  }
  return `<!doctype html>\n${doc.documentElement.outerHTML}`;
}

/** Print through the system dialog (Save as PDF) when there is no browser to print with. */
function printDialog(html: string) {
  const frame = document.createElement("iframe");
  frame.style.cssText = "position:fixed;width:0;height:0;border:0;right:0;bottom:0";
  frame.srcdoc = html;
  frame.onload = () => {
    frame.contentWindow?.focus();
    frame.contentWindow?.print();
    setTimeout(() => frame.remove(), 60_000);
  };
  document.body.appendChild(frame);
}

export async function exportNote(path: string, format: ExportFormat, options: ExportOptions, folder: string) {
  const r = await api.exportRender(path, format, options, folder);
  let content = r.text;
  if ((format === "html" || format === "pdf") && r.needs_render) content = await typeset(content);
  try {
    const saved = await api.exportSave(path, format, folder, content);
    notify(`Exported ${r.title} to ${saved.path}`, "info", 9000, { label: "Open", run: () => void api.exportOpen(saved.path).catch((e) => notify(String(e.message ?? e), "warn")) });
    return saved.path;
  } catch (e) {
    if (e instanceof RpcError && e.code === "no_browser") {
      notify("No Chrome or Chromium was found to print the PDF. Choose “Save as PDF” in the print dialog.", "warn", 12000);
      printDialog(content);
      return null;
    }
    throw e;
  }
}

function optionsOf(s: Record<string, any>): ExportOptions {
  return { frontmatter: !!s.frontmatter, embeds: !!s.embeds, queries: !!s.queries, title: !!s.title, citations: s.citations !== false, comments: !!s.comments };
}

function ExportDialog(props: { path: string; ctx: PluginContext; initial: ExportFormat }) {
  const s = props.ctx.settings();
  const [format, setFormat] = createSignal<ExportFormat>(props.initial);
  const [opts, setOpts] = createSignal<ExportOptions>({ ...optionsOf(s), depth: activeDepth(props.path) });
  // A note with depth tags (3DMD) can be exported at a level of detail.
  const [levels] = createResource(() => props.path, (path) => api.depthRender({ path }).then((r) => depthChoices(r.levels), () => [] as number[]));
  const [folder, setFolder] = createSignal<string>(s.folder ?? "");
  const [busy, setBusy] = createSignal(false);
  const [err, setErr] = createSignal("");
  const [target] = createResource(
    () => ({ f: format(), d: folder() }),
    ({ f, d }) => api.exportTarget(props.path, f, d).catch((e) => ({ target: "", exists: false, browser: null, error: String(e.message ?? e) }) as any),
  );
  const md = () => format() === "gfm" || format() === "commonmark";
  const go = async () => {
    setBusy(true);
    setErr("");
    try {
      await exportNote(props.path, format(), opts(), folder());
      closeModal();
    } catch (e) {
      setErr(String((e as Error)?.message ?? e));
    }
    setBusy(false);
  };
  const box = (key: "frontmatter" | "embeds" | "queries" | "title" | "citations" | "comments", label: string, hint: string, show = true) => (
    <Show when={show}>
      <label class="export-option">
        <input type="checkbox" checked={opts()[key]} onChange={(e) => setOpts((o) => ({ ...o, [key]: e.currentTarget.checked }))} />
        <span>
          {label}
          <small>{hint}</small>
        </span>
      </label>
    </Show>
  );
  let first!: HTMLInputElement;
  onMount(() => first?.focus());
  return (
    <div
      class="export-dialog"
      role="dialog"
      aria-label="Export note"
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === "Escape") closeModal();
        if (e.key === "Enter" && (e.ctrlKey || e.metaKey) && !busy()) void go();
      }}
    >
      <h2>Export {noteStem(props.path)}</h2>
      <div class="export-formats" role="radiogroup" aria-label="Format">
        <For each={FORMATS.filter((f) => f.id !== "pdf" || features().pdf)}>
          {(f, i) => (
            <label class="export-format" classList={{ on: format() === f.id }}>
              <input ref={i() === 0 ? first : undefined} type="radio" name="export-format" value={f.id} checked={format() === f.id} onChange={() => setFormat(f.id)} />
              <span>
                <strong>{f.name}</strong>
                <small>{f.desc}</small>
              </span>
            </label>
          )}
        </For>
      </div>
      <div class="export-options">
        {box("embeds", "Copy embedded notes in", "![[Note]] on its own line becomes that note's text.")}
        {box("queries", "Query results instead of queries", md() ? "tasks, query and timeline blocks become lists and tables as of now." : "tasks, query and timeline blocks drawn as they look in the note now.")}
        {box("frontmatter", "Keep the frontmatter", "The YAML block at the top.", md())}
        {box("title", "Note name as the title", "A heading with the note's name at the top.", !md())}
        {box(
          "citations",
          "Format citations",
          md() ? "[@key] and [[@key]] become Pandoc citations, with the references in a CSL JSON file beside the export." : "Citations in the citation style, with the references at the end (or at a [bibliography] line).",
        )}
        {box("comments", "Keep comments", "As footnotes, with who wrote them.")}
        <Show when={levels()?.length}>
          <label class="export-option export-depth">
            <span>
              Depth
              <small>The level of detail: what is tagged deeper is left out, and the tags go.</small>
            </span>
            <select
              aria-label="Depth"
              value={String(opts().depth ?? "")}
              onChange={(e) => setOpts((o) => ({ ...o, depth: e.currentTarget.value ? Number(e.currentTarget.value) : null }))}
            >
              <option value="">All of it</option>
              <For each={levels()}>{(d) => <option value={String(d)}>{d}</option>}</For>
            </select>
          </label>
        </Show>
      </div>
      <label class="export-folder">
        <span>Folder</span>
        <input value={folder()} placeholder="~/Downloads" spellcheck={false} onChange={(e) => setFolder(e.currentTarget.value)} />
      </label>
      <div class="export-target">
        <Show when={target()} fallback={<span>…</span>}>
          {(t) => (
            <>
              <code>{t().target || (t() as any).error}</code>
              <Show when={t().exists}>
                <span class="export-warn">This file exists and will be replaced.</span>
              </Show>
              <Show when={format() === "pdf" && !t().browser}>
                <span class="export-warn">No Chrome or Chromium found: the print dialog opens instead.</span>
              </Show>
            </>
          )}
        </Show>
      </div>
      <Show when={err()}>
        <pre class="settings-output error">{err()}</pre>
      </Show>
      <div class="dialog-buttons">
        <button type="button" class="btn" onClick={() => closeModal()}>
          Cancel
        </button>
        <button type="button" class="btn primary" disabled={busy()} onClick={() => void go()}>
          {busy() ? "Exporting…" : "Export"}
        </button>
      </div>
    </div>
  );
}

export const exportPlugin: PluginSpec = {
  id: "export",
  name: "Export",
  description: "Export the open note as GitHub-flavored Markdown, CommonMark, HTML or PDF.",
  defaultEnabled: true,
  settings: [
    { key: "folder", type: "text", name: "Export folder", desc: "Where exported files go. Empty: your Downloads folder.", default: "", placeholder: "~/Downloads" },
    {
      key: "format",
      type: "select",
      name: "Format chosen first",
      default: "pdf",
      options: FORMATS.map((f) => ({ value: f.id, label: f.name })),
    },
    { key: "embeds", type: "toggle", name: "Copy embedded notes in", desc: "![[Note]] on its own line becomes that note's text (three levels deep at most).", default: true },
    { key: "queries", type: "toggle", name: "Query results instead of queries", desc: "tasks, query and timeline blocks become their results: drawn as in the note in HTML and PDF, lists and tables in Markdown.", default: true },
    { key: "frontmatter", type: "toggle", name: "Keep the frontmatter", desc: "In Markdown exports.", default: false },
    { key: "title", type: "toggle", name: "Note name as the title", desc: "In HTML and PDF exports.", default: true },
    { key: "comments", type: "toggle", name: "Keep comments", desc: "Comments stay in exports, as footnotes with who wrote them. Off: they are left out, with the highlights they added.", default: false },
    { key: "citations", type: "toggle", name: "Format citations", desc: "HTML and PDF: citations in the citation style, with the references at the end. Markdown: Pandoc citations, with a CSL JSON file of the references beside the export.", default: true },
  ],
  activate(ctx) {
    // Notes, and notebooks (with their outputs).
    const exportable = (p: string) => isMarkdownPath(p) || /\.ipynb$/i.test(p);
    const open = (initial?: ExportFormat) => {
      const path = currentPath();
      if (!path || !exportable(path)) return notify("Open a Markdown note or a notebook to export", "warn");
      openModal(() => <ExportDialog path={path} ctx={ctx} initial={initial ?? (ctx.settings().format as ExportFormat)} />);
    };
    const quick = (format: ExportFormat) => async () => {
      const path = currentPath();
      if (!path || !exportable(path)) return notify("Open a Markdown note or a notebook to export", "warn");
      const s = ctx.settings();
      notify(`Exporting ${format === "pdf" ? "PDF" : format === "html" ? "HTML" : "Markdown"}…`);
      // As the tab shows it: a note with depth tags at the tab's depth.
      await exportNote(path, format, { ...optionsOf(s), depth: activeDepth(path) }, s.folder ?? "");
    };
    ctx.registerCommand(
      { id: "export:note", title: "Export note…", run: () => open() },
      { id: "export:gfm", title: "Export note as GitHub-Flavored Markdown", run: quick("gfm") },
      { id: "export:commonmark", title: "Export note as CommonMark", run: quick("commonmark") },
      { id: "export:html", title: "Export note as HTML", run: quick("html") },
      { id: "export:pdf", title: "Export note as PDF", run: quick("pdf") },
    );
  },
};
