// Open documents. One Doc per path, shared by every editor view showing it: edits in one view
// are mirrored to the others, saves go through the core with the hash the doc was loaded at,
// and changes on disk reload clean docs or flag a conflict on dirty ones.

import { isMarkdownPath } from "./notekind";
import { Annotation, Transaction } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import { createSignal, type Accessor, type Setter } from "solid-js";
import { api, RpcError } from "./api";
import { emitSaved } from "./bus";
import { cellsAtLines, cellsField, cellsFromSpans, NotebookModel, refreshOutputs, setCells, spansFromCells } from "./editor/notebook";
import { merge3 } from "./merge3";
import { config, notify } from "./state";
import { disposeWidgets, widgetEvent, widgetKernelState, type CommEvent, type WidgetSource } from "./render/widgethost";
import type { CellSpan, CellThread, NotebookPayload, OxEvent } from "./types";

/** Marks transactions that mirror another view or the disk, so they are not echoed back. */
export const remoteChange = Annotation.define<boolean>();

/** Whether a note's frontmatter has `jupyter:` (a note that runs as a notebook). */
export function isPairedText(text: string): boolean {
  const m = /^---\r?\n([\s\S]*?)\r?\n(?:---|\.\.\.)\s*(?:\r?\n|$)/.exec(text);
  return !!m && /^jupyter\s*:/m.test(m[1]);
}

// Set by the editor (tabeditor.ts): build a view's extensions again, when a note starts or stops
// being a notebook.
let rebuildView: ((v: EditorView) => void) | null = null;
export function setViewRebuild(f: (v: EditorView) => void) {
  rebuildView = f;
}

// Set by the Notebooks plugin: a note stopped being a notebook and had outputs beside it.
let unpairedHook: ((note: string, sidecar: string) => void) | null = null;
export function setUnpairedHook(f: ((note: string, sidecar: string) => void) | null) {
  unpairedHook = f;
}

export class Doc {
  /** Content and hash of the version on disk that this doc is based on. */
  saved: string;
  hash: string;
  crlf: boolean;
  views = new Set<EditorView>();
  /** Acquisitions per owner (an owner may acquire more than once while loads overlap). */
  owners = new Map<object, number>();
  inflight: Promise<void> | null = null;
  private timer: number | undefined;
  readonly dirty: Accessor<boolean>;
  private setDirty: Setter<boolean>;
  readonly conflict: Accessor<string | null>;
  readonly setConflict: Setter<string | null>;
  readonly deleted: Accessor<boolean>;
  readonly setDeleted: Setter<boolean>;
  readonly version: Accessor<number>;
  private setVersion: Setter<number>;
  /** For a notebook: its language and outputs; the text is its text view. */
  notebook: NotebookModel | null = null;
  /** For a notebook: whether its kernel already runs (asked once, when the doc opens). */
  kernelKnown: Promise<void> = Promise.resolve();
  /** For a notebook: where its widgets come from (render/widgethost.ts). */
  readonly widgetSource: WidgetSource = {
    path: () => this.path,
    saved: () => this.notebook?.widgets ?? null,
    live: () => ["idle", "busy"].includes(this.notebook?.kernelState.state ?? "off"),
    ready: () => this.kernelKnown,
  };

  constructor(
    public path: string,
    content: string,
    hash: string,
    nb?: NotebookPayload,
  ) {
    this.saved = content;
    this.hash = hash;
    if (nb) this.notebook = new NotebookModel(nb);
    // CodeMirror keeps "\n" internally; CRLF files get their line endings back on save.
    this.crlf = /\r\n/.test(content) && !/(^|[^\r])\n/.test(content);
    [this.dirty, this.setDirty] = createSignal(false);
    [this.conflict, this.setConflict] = createSignal<string | null>(null);
    [this.deleted, this.setDeleted] = createSignal(false);
    [this.version, this.setVersion] = createSignal(0);
  }

  /** Text changed without an editor (a board view), not saved yet. */
  private local: string | null = null;

  /** Current text with the file's own line endings. */
  text(): string {
    const v = this.views.values().next().value as EditorView | undefined;
    if (!v) return this.local ?? this.saved;
    return v.state.doc.sliceString(0, v.state.doc.length, this.crlf ? "\r\n" : "\n");
  }

  /** Text for a new editor view (always "\n" line endings). */
  editorText(): string {
    const v = this.views.values().next().value as EditorView | undefined;
    return v ? v.state.doc.toString() : (this.local ?? this.saved).replace(/\r\n/g, "\n");
  }

  /** A view stops showing the doc. The last one leaves its text behind, so edits not saved yet
   * (typed within the autosave delay before its tab closed, say) are what the save writes. */
  removeView(v: EditorView) {
    if (!this.views.delete(v) || this.views.size) return;
    this.local = v.state.doc.sliceString(0, v.state.doc.length, this.crlf ? "\r\n" : "\n");
  }

  /**
   * Replace the whole text from outside an editor (a view that edits the file, such as a Kanban
   * board) and save it at once. Open editors of the note follow.
   */
  setText(next: string) {
    const text = next.replace(/\r\n/g, "\n");
    for (const v of this.views) {
      const cur = v.state.doc.toString();
      if (cur === text) continue;
      // Only the part that differs, so cursors elsewhere stay where they are.
      let a = 0;
      const max = Math.min(cur.length, text.length);
      while (a < max && cur.charCodeAt(a) === text.charCodeAt(a)) a++;
      let b = 0;
      while (b < max - a && cur.charCodeAt(cur.length - 1 - b) === text.charCodeAt(text.length - 1 - b)) b++;
      v.dispatch({ changes: { from: a, to: cur.length - b, insert: text.slice(a, text.length - b) }, annotations: remoteChange.of(true) });
    }
    this.local = this.crlf ? text.replace(/\n/g, "\r\n") : text;
    this.edits++;
    this.setDirty(true);
    this.setVersion((n) => n + 1);
    void this.save();
  }

  localChange(from: EditorView, tr: Transaction) {
    // A notebook's cell map changes with its text: other views get both.
    const effects = tr.effects.filter((e) => e.is(setCells));
    for (const v of this.views) {
      if (v !== from) v.dispatch({ changes: tr.changes, effects, annotations: [remoteChange.of(true), Transaction.addToHistory.of(false)] });
    }
    this.edits++;
    this.setDirty(true);
    this.setVersion((n) => n + 1);
    clearTimeout(this.timer);
    const ms = config()?.editor.autosave_ms ?? 1000;
    if (ms > 0) this.timer = window.setTimeout(() => this.save(), ms);
  }

  /** A notebook's cell map for the current text (undefined for other notes). */
  cells(): CellSpan[] | undefined {
    if (!this.notebook) return undefined;
    const v = this.views.values().next().value as EditorView | undefined;
    const cells = v?.state.field(cellsField, false);
    return v && cells ? spansFromCells(v.state.doc, cells) : this.notebook.spans;
  }

  /** After a notebook was saved: new cells get the keys the core gave them, and if the save
   * changed the text view (frontmatter moved into its own cell, say), the editors show it. */
  private savedNotebook(sent: string, r: { cells: CellSpan[]; text?: string; comments?: Record<string, CellThread[]> }) {
    const nb = this.notebook!;
    nb.spans = r.cells;
    const unchanged = this.text() === sent;
    // Comments on code, moved with their lines by the save: taken when nothing was typed since.
    if (unchanged) nb.setComments(r.comments);
    if (r.text != null && unchanged) {
      this.saved = r.text;
      this.replaceText(r.text, r.cells);
      return;
    }
    for (const v of this.views) {
      const cur = v.state.field(cellsField, false);
      if (!cur || cur.length !== r.cells.length || cur.every((c) => c.key)) continue;
      v.dispatch({ effects: setCells.of(cur.map((c, i) => ({ ...c, key: c.key ?? r.cells[i].key }))), annotations: [remoteChange.of(true), Transaction.addToHistory.of(false)] });
    }
  }

  /** Put `next` in every view with the least change, and (for a notebook) its cell map. */
  private replaceText(next: string, cells?: CellSpan[]) {
    for (const v of this.views) {
      const cur = v.state.doc.toString();
      let changes: { from: number; to: number; insert: string } | undefined;
      if (cur !== next) {
        let a = 0;
        const max = Math.min(cur.length, next.length);
        while (a < max && cur.charCodeAt(a) === next.charCodeAt(a)) a++;
        let b = 0;
        while (b < max - a && cur.charCodeAt(cur.length - 1 - b) === next.charCodeAt(next.length - 1 - b)) b++;
        changes = { from: a, to: cur.length - b, insert: next.slice(a, next.length - b) };
      }
      const state = v.state.update({ changes }).state;
      const effects = cells && v.state.field(cellsField, false) ? [setCells.of(cellsFromSpans(state.doc, cells)), refreshOutputs.of(null)] : [];
      if (changes || effects.length) v.dispatch({ changes, effects, annotations: remoteChange.of(true) });
    }
  }

  /** `jupyter:` came or went in the note's frontmatter: it starts or stops running as a
   * notebook. */
  private async pairingChanged(content: string) {
    const was = this.notebook;
    if (isPairedText(content)) {
      const r = await api.read(this.path).catch(() => null);
      if (!r?.notebook) return;
      this.notebook = new NotebookModel(r.notebook);
    } else {
      this.notebook = null;
      if (was?.paired && was.sidecar === "ours") unpairedHook?.(this.path, was.paired);
    }
    for (const v of [...this.views]) rebuildView?.(v);
  }

  /** The outputs beside a paired note changed: show them. */
  async refreshPaired() {
    const r = await api.read(this.path).catch(() => null);
    if (!r?.notebook || !this.notebook) return;
    this.notebook.update(r.notebook);
    const same = r.content.replace(/\r\n/g, "\n") === this.editorText();
    for (const v of this.views) {
      const effects = same ? [setCells.of(cellsAtLines(v.state.doc, r.notebook.cells)), refreshOutputs.of(null)] : [refreshOutputs.of(null)];
      v.dispatch({ effects, annotations: [remoteChange.of(true), Transaction.addToHistory.of(false)] });
    }
  }

  /** Save if dirty. With `force`, overwrite a version that changed on disk. */
  async save(force = false): Promise<boolean> {
    clearTimeout(this.timer);
    while (this.inflight) await this.inflight;
    if (!this.dirty() && !force) return true;
    if (this.conflict() && !force) {
      notify(`${this.path} changed on disk. Run "Keep my version" or "Reload from disk".`, "warn");
      return false;
    }
    const content = this.text();
    const cells = this.cells();
    let ok = true;
    let tryMerge = false;
    this.inflight = (async () => {
      try {
        const r = await api.write(this.path, content, this.hash, force, this.notebook?.paired ? undefined : cells);
        if (r.content !== undefined && !this.notebook) {
          // A check on save wrote other text (a logbook's canonical form): take it as a change
          // on disk, unless there are newer edits, which the next save formats too.
          if (this.text() === content) this.applyDisk(r.content, r.hash);
          else {
            this.hash = r.hash;
            this.saved = r.content;
          }
          emitSaved(this.path);
          return;
        }
        this.hash = r.hash;
        this.saved = content;
        if (this.notebook && r.notebook) this.savedNotebook(content, r.notebook);
        if (isMarkdownPath(this.path) && isPairedText(content) !== !!this.notebook?.paired) void this.pairingChanged(content);
        if (this.text() === content) this.setDirty(false);
        this.setConflict(null);
        this.setDeleted(false);
        emitSaved(this.path);
      } catch (e) {
        ok = false;
        if (e instanceof RpcError && e.code === "conflict" && !force) {
          tryMerge = true;
        } else if (e instanceof RpcError && e.code === "conflict") {
          this.setConflict(e.data?.disk_hash ?? "?");
        } else {
          notify(`Could not save ${this.path}: ${(e as Error).message}`, "error");
        }
      }
    })();
    await this.inflight;
    this.inflight = null;
    if (tryMerge) {
      // Changed on disk since we loaded it: merge if the changes are apart, else ask.
      if (await this.mergeDisk()) return this.save();
      this.setConflict("?");
      notify(`${this.path} changed on disk where you were editing. Use Compare to merge, or keep one version.`, "warn", 0);
    }
    return ok;
  }

  /** Replace the content with what is on disk, keeping cursors where possible. */
  applyDisk(content: string, hash: string, nb?: NotebookPayload) {
    this.local = null;
    const next = content.replace(/\r\n/g, "\n");
    // A note that is now a notebook or no longer one, or a notebook now a note that runs
    // (converted, or `jupyter:` added on another device): a new model, and views built for it.
    const was = this.notebook;
    const changed = !!nb !== !!was || (!!nb && !!was && (nb.paired ?? null) !== was.paired);
    if (changed) this.notebook = nb ? new NotebookModel(nb) : null;
    else if (this.notebook && nb) this.notebook.update(nb);
    this.replaceText(next, this.notebook && nb ? nb.cells : undefined);
    if (changed) for (const v of [...this.views]) rebuildView?.(v);
    this.saved = content;
    this.hash = hash;
    this.crlf = /\r\n/.test(content) && !/(^|[^\r])\n/.test(content);
    this.setDirty(false);
    this.setConflict(null);
    this.setDeleted(false);
    this.setVersion((n) => n + 1);
  }

  async reload() {
    const r = await api.read(this.path);
    this.applyDisk(r.content, r.hash, r.notebook);
  }

  /** Edits made in an editor or a view, counted: a read that overlaps one is out of date. */
  private edits = 0;

  /** The note changed on disk and has no unsaved edits: show the new version. If it was edited
   * while that version was being read (a cell added as a run's outputs land, say), the edits
   * are kept and false is returned: merge them with `mergeDisk`. */
  async refresh(): Promise<boolean> {
    const edits = this.edits;
    if (this.dirty()) return false;
    const r = await api.read(this.path);
    if (this.dirty() || this.edits !== edits) return false;
    this.applyDisk(r.content, r.hash, r.notebook);
    return true;
  }

  /** The note changed on disk while it has unsaved edits: apply the disk change on top of the
   * edits when they touch different lines. Returns false for a conflict, and "same" when
   * the disk has the version the edits are based on: the event was for an earlier save of ours. */
  async mergeDisk(): Promise<"merged" | "same" | false> {
    const r = await api.read(this.path).catch(() => null);
    if (!r) return false;
    if (r.hash === this.hash) return "same";
    const first = this.views.values().next().value as EditorView | undefined;
    if (!first) return false;
    const base = this.saved.replace(/\r\n/g, "\n");
    const theirs = r.content.replace(/\r\n/g, "\n");
    const mine = first.state.doc.toString();
    const changes = merge3(base, mine, theirs);
    if (!changes) return false;
    // A notebook keeps its own cell map (moved through the merge) and takes the disk's outputs.
    if (this.notebook && r.notebook) {
      const spans = this.notebook.spans;
      this.notebook.update(r.notebook);
      this.notebook.spans = spans;
    }
    for (const v of this.views) v.dispatch({ changes, effects: this.notebook ? [refreshOutputs.of(null)] : [], annotations: [remoteChange.of(true), Transaction.addToHistory.of(false)] });
    this.saved = r.content;
    this.hash = r.hash;
    this.crlf = /\r\n/.test(r.content) && !/(^|[^\r])\n/.test(r.content);
    this.setConflict(null);
    this.setVersion((n) => n + 1);
    if (first.state.doc.toString() === theirs) this.setDirty(false);
    else {
      // Our edits are still unsaved, now on top of the new version.
      clearTimeout(this.timer);
      const ms = config()?.editor.autosave_ms ?? 1000;
      if (ms > 0) this.timer = window.setTimeout(() => this.save(), ms);
    }
    return "merged";
  }

  /** Take `text` (edited in the compare dialog) as the note, based on the disk version `hash`. */
  async resolveWith(text: string, disk: string, hash: string) {
    for (const v of this.views) {
      const cur = v.state.doc.toString();
      if (cur !== text) v.dispatch({ changes: { from: 0, to: cur.length, insert: text }, annotations: remoteChange.of(true) });
    }
    this.saved = disk;
    this.hash = hash;
    this.setConflict(null);
    this.setDirty(text !== disk.replace(/\r\n/g, "\n"));
    this.setVersion((n) => n + 1);
    if (this.dirty()) await this.save();
  }
}

const docs = new Map<string, Doc>();
const loading = new Map<string, Promise<Doc>>();

export function getDoc(path: string): Doc | undefined {
  return docs.get(path);
}

export function openDocs(): Doc[] {
  return [...docs.values()];
}

export async function acquireDoc(path: string, owner: object): Promise<Doc> {
  let doc = docs.get(path);
  if (!doc) {
    let p = loading.get(path);
    if (!p) {
      p = api.read(path).then((r) => {
        let d = docs.get(path);
        if (!d) {
          d = new Doc(path, r.content, r.hash, r.notebook);
          // A notebook whose kernel kept running (the page was reloaded, say).
          if (d.notebook) {
            const nd = d;
            nd.kernelKnown = api
              .kernelStatus(path)
              .then((s) => {
                if (s.state === "off" || !nd.notebook) return;
                nd.notebook.applyKernel({ kind: "status", state: s.state, kernel: s.kernel });
                for (const v of nd.views) v.dispatch({ effects: refreshOutputs.of(null) });
              })
              .catch(() => {});
          }
        }
        docs.set(path, d);
        return d;
      });
      loading.set(path, p);
      p.finally(() => loading.delete(path)).catch(() => {});
    }
    doc = await p;
  }
  doc.owners.set(owner, (doc.owners.get(owner) ?? 0) + 1);
  return doc;
}

export function releaseDoc(doc: Doc, owner: object) {
  const n = (doc.owners.get(owner) ?? 0) - 1;
  if (n > 0) doc.owners.set(owner, n);
  else doc.owners.delete(owner);
  if (doc.owners.size) return;
  const drop = () => {
    if (!doc.owners.size && docs.get(doc.path) === doc) {
      docs.delete(doc.path);
      // The notebook's last tab closed: its kernel stops (a paired note's outputs notebook is
      // brought up to date with the note first).
      if (doc.notebook?.paired) void api.notebookSync(doc.path).catch(() => {});
      if (doc.notebook) void api.kernelShutdown(doc.path).catch(() => {});
      disposeWidgets(doc.widgetSource);
    }
  };
  if (doc.dirty()) doc.save().then(drop);
  else drop();
}

export async function flushAll(): Promise<boolean> {
  const results = await Promise.all(openDocs().filter((d) => d.dirty()).map((d) => d.save()));
  return results.every(Boolean);
}

export function moveDocs(moves: [string, string][]) {
  for (const [from, to] of moves) {
    const d = docs.get(from);
    if (d && !docs.has(to)) {
      docs.delete(from);
      d.path = to;
      docs.set(to, d);
    }
  }
}

export async function handleFileEvent(e: OxEvent) {
  if (!e.path) return;
  // A paired note's outputs changed.
  for (const p of docs.values()) {
    if (p.notebook?.paired === e.path && e.change !== "removed") void p.refreshPaired();
  }
  const d = docs.get(e.path);
  if (!d) return;
  while (d.inflight) await d.inflight;
  if (e.change === "removed") {
    d.setDeleted(true);
    if (e.origin === "external") notify(`${e.path} was deleted on disk. Saving will recreate it.`, "warn");
    return;
  }
  if (e.hash && e.hash === d.hash) return;
  if (!d.dirty()) {
    try {
      // False when it was edited while the new version was read: merged below.
      if (await d.refresh()) return;
    } catch (err) {
      console.warn("reload failed", err);
      return;
    }
  }
  const merged = await d.mergeDisk();
  if (merged) {
    if (merged === "merged") notify(`${e.path} changed on disk; the change was merged with your unsaved edits.`);
    return;
  }
  d.setConflict(e.hash ?? "?");
  notify(`${e.path} changed on disk where you were editing. Use Compare to merge, or keep one version.`, "warn", 0);
}

/** A notebook's kernel reported progress: its open document shows it. */
export function handleKernelEvent(e: OxEvent) {
  const d = e.path ? docs.get(e.path) : undefined;
  if (!d?.notebook || !e.data) return;
  // Widgets' messages.
  if (e.data.kind === "comm" || e.data.kind === "comm_idle") {
    widgetEvent(d.widgetSource, e.data as unknown as CommEvent);
    return;
  }
  const before = d.notebook.kernelState.state;
  d.notebook.applyKernel(e.data);
  if (e.data.kind === "status") widgetKernelState(d.widgetSource, e.data.state);
  if (e.data.kind === "status" && e.data.state === "dead" && before !== "dead") {
    notify(`The kernel of ${e.path} stopped${e.data.message ? `: ${String(e.data.message).split("\n").slice(-3).join(" ")}` : ""}`, "error", 0);
  } else if (e.data.kind === "status" && e.data.message && e.data.state !== "dead") {
    notify(String(e.data.message), "warn");
  }
  for (const v of d.views) v.dispatch({ effects: refreshOutputs.of(null) });
}

