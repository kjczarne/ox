// Open documents. One Doc per path, shared by every editor view showing it: edits in one view
// are mirrored to the others, saves go through the core with the hash the doc was loaded at,
// and changes on disk reload clean docs or flag a conflict on dirty ones.

import { Annotation, Transaction } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import { createSignal, type Accessor, type Setter } from "solid-js";
import { api, RpcError } from "./api";
import { merge3 } from "./merge3";
import { config, notify } from "./state";
import type { OxEvent } from "./types";

/** Marks transactions that mirror another view or the disk, so they are not echoed back. */
export const remoteChange = Annotation.define<boolean>();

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

  constructor(
    public path: string,
    content: string,
    hash: string,
  ) {
    this.saved = content;
    this.hash = hash;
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
    return v ? v.state.doc.toString() : this.saved.replace(/\r\n/g, "\n");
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
    this.setDirty(true);
    this.setVersion((n) => n + 1);
    void this.save();
  }

  localChange(from: EditorView, tr: Transaction) {
    for (const v of this.views) {
      if (v !== from) v.dispatch({ changes: tr.changes, annotations: [remoteChange.of(true), Transaction.addToHistory.of(false)] });
    }
    this.setDirty(true);
    this.setVersion((n) => n + 1);
    clearTimeout(this.timer);
    const ms = config()?.editor.autosave_ms ?? 1000;
    if (ms > 0) this.timer = window.setTimeout(() => this.save(), ms);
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
    let ok = true;
    let tryMerge = false;
    this.inflight = (async () => {
      try {
        const r = await api.write(this.path, content, this.hash, force);
        this.hash = r.hash;
        this.saved = content;
        if (this.text() === content) this.setDirty(false);
        this.setConflict(null);
        this.setDeleted(false);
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
  applyDisk(content: string, hash: string) {
    this.local = null;
    const next = content.replace(/\r\n/g, "\n");
    for (const v of this.views) {
      const cur = v.state.doc.toString();
      if (cur === next) continue;
      let a = 0;
      const max = Math.min(cur.length, next.length);
      while (a < max && cur.charCodeAt(a) === next.charCodeAt(a)) a++;
      let b = 0;
      while (b < max - a && cur.charCodeAt(cur.length - 1 - b) === next.charCodeAt(next.length - 1 - b)) b++;
      v.dispatch({ changes: { from: a, to: cur.length - b, insert: next.slice(a, next.length - b) }, annotations: remoteChange.of(true) });
    }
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
    this.applyDisk(r.content, r.hash);
  }

  /** The note changed on disk while it has unsaved edits: apply the disk change on top of the
   * edits when they touch different lines. Returns false for a conflict. */
  async mergeDisk(): Promise<boolean> {
    const r = await api.read(this.path).catch(() => null);
    if (!r) return false;
    if (r.hash === this.hash) return true;
    const first = this.views.values().next().value as EditorView | undefined;
    if (!first) return false;
    const base = this.saved.replace(/\r\n/g, "\n");
    const theirs = r.content.replace(/\r\n/g, "\n");
    const mine = first.state.doc.toString();
    const changes = merge3(base, mine, theirs);
    if (!changes) return false;
    for (const v of this.views) v.dispatch({ changes, annotations: [remoteChange.of(true), Transaction.addToHistory.of(false)] });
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
    return true;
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
        const d = docs.get(path) ?? new Doc(path, r.content, r.hash);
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
    if (!doc.owners.size && docs.get(doc.path) === doc) docs.delete(doc.path);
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
      await d.reload();
    } catch (err) {
      console.warn("reload failed", err);
    }
    return;
  }
  if (await d.mergeDisk()) {
    notify(`${e.path} changed on disk; the change was merged with your unsaved edits.`);
    return;
  }
  d.setConflict(e.hash ?? "?");
  notify(`${e.path} changed on disk where you were editing. Use Compare to merge, or keep one version.`, "warn", 0);
}
