// One CodeMirror view per tab. The view outlives the pane component that shows it, so
// splitting or rearranging panes never loses editor state.

import { EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { acquireDoc, releaseDoc, remoteChange, setViewRebuild, type Doc } from "../docs";
import { config } from "../state";
import { forgetScroll } from "../viewscroll";
import { findSubpath } from "./outline";
import { buildExtensions, docKind, loadLanguageFor, markdownLike, previewExtension, previewSlot, type EditorEnv, type EditorMode } from "./setup";

export interface Target {
  /** Zero-based line. */
  line?: number;
  /** `#Heading` or `#^block`. */
  subpath?: string;
}

const positions = new Map<string, { anchor: number; head: number; top: number }>();
const byView = new WeakMap<EditorView, TabEditor>();

type Snapshot = ReturnType<EditorView["scrollSnapshot"]>;
let env: EditorEnv;

export function configureEditors(e: EditorEnv) {
  env = e;
}

export class TabEditor {
  view: EditorView;
  doc: Doc | null = null;
  path: string | null = null;
  private seq = 0;
  private loading: { path: string; promise: Promise<void> } | null = null;
  mode: EditorMode = "live";
  /** Where the view was scrolled to when its tab was hidden. An element taken out of the page
   * forgets its scroll position (WebKitGTK does not get it back), so it is put back when the
   * tab shows again: as a place in the text, kept in step with edits made meanwhile. */
  private parked: { snapshot: Snapshot; top: number } | null = null;

  constructor(public readonly tabId: string) {
    this.view = this.makeView(EditorState.create({ doc: "" }));
  }

  private makeView(state: EditorState): EditorView {
    const view = new EditorView({
      state,
      dispatchTransactions: (trs, v) => {
        v.update(trs);
        for (const tr of trs) {
          if (tr.docChanged && !tr.annotation(remoteChange) && this.doc) this.doc.localChange(v, tr);
          if (tr.docChanged && this.parked && v === this.view) {
            const snapshot = this.parked.snapshot.map(tr.changes);
            this.parked = snapshot ? { ...this.parked, snapshot } : null;
          }
        }
      },
    });
    byView.set(view, this);
    return view;
  }

  /** Each document gets a fresh view: Vim keeps global position markers (its jump list) tied
   * to a view, which would point into the wrong text if the view's state were swapped. */
  private replaceView(state: EditorState) {
    const old = this.view;
    const hadFocus = old.hasFocus;
    const next = this.makeView(state);
    old.dom.parentNode?.replaceChild(next.dom, old.dom);
    old.destroy();
    this.view = next;
    if (hadFocus) next.focus();
  }

  static of(view: EditorView): TabEditor | undefined {
    return byView.get(view);
  }

  get kind() {
    return this.path ? docKind(this.path) : "text";
  }

  private remember() {
    if (!this.path) return;
    const sel = this.view.state.selection.main;
    const top = this.view.dom.isConnected ? this.view.scrollDOM.scrollTop : (this.parked?.top ?? 0);
    positions.set(this.path, { anchor: sel.anchor, head: sel.head, top });
  }

  /** Show the view in `host` (its tab is showing), scrolled to where it was when hidden. */
  attach(host: HTMLElement) {
    // Moved from another pane: take where it is first, as moving it loses that too.
    if (this.view.dom.isConnected && this.view.dom.parentNode !== host) this.park();
    host.appendChild(this.view.dom);
    this.view.requestMeasure();
    const parked = this.parked;
    this.parked = null;
    if (parked) this.view.dispatch({ effects: parked.snapshot });
  }

  /** Take the view out of `host` (its tab is hidden), remembering where it is scrolled to. */
  detach(host: HTMLElement) {
    if (this.view.dom.parentNode !== host) return;
    if (this.view.dom.isConnected) this.park();
    host.removeChild(this.view.dom);
  }

  private park() {
    this.parked = { snapshot: this.view.scrollSnapshot(), top: this.view.scrollDOM.scrollTop };
  }

  /** Show `path` (loading it if needed) and move to `target`. Throws on unreadable files. */
  async open(path: string, target?: Target): Promise<void> {
    if (path === this.path && this.doc) {
      if (target) this.jump(target);
      return;
    }
    if (this.loading?.path === path) {
      await this.loading.promise;
      if (target && this.path === path) this.jump(target);
      return;
    }
    const promise = this.load(path, target);
    this.loading = { path, promise };
    try {
      await promise;
    } finally {
      if (this.loading?.promise === promise) this.loading = null;
    }
  }

  private async load(path: string, target?: Target): Promise<void> {
    const seq = ++this.seq;
    const doc = await acquireDoc(path, this);
    if (seq !== this.seq) {
      releaseDoc(doc, this);
      return;
    }
    this.remember();
    this.parked = null;
    if (this.doc) {
      this.doc.views.delete(this.view);
      releaseDoc(this.doc, this);
    }
    this.doc = doc;
    this.path = path;
    const cfg = config()!;
    const state = EditorState.create({ doc: doc.editorText(), extensions: buildExtensions(path, cfg, env, this.mode, this.tabId) });
    this.replaceView(state);
    doc.views.add(this.view);
    loadLanguageFor(this.view, path);
    if (target && (target.line != null || target.subpath)) {
      this.jump(target);
    } else {
      const pos = positions.get(path);
      if (pos) {
        const len = state.doc.length;
        this.view.dispatch({ selection: { anchor: Math.min(pos.anchor, len), head: Math.min(pos.head, len) } });
        requestAnimationFrame(() => (this.view.scrollDOM.scrollTop = pos.top));
      }
    }
  }

  /** Re-create the state (after a config change), keeping text, selection and scroll. */
  rebuild() {
    if (!this.path || !this.doc) return;
    const sel = this.view.state.selection;
    const top = this.view.scrollDOM.scrollTop;
    const state = EditorState.create({ doc: this.view.state.doc, selection: sel, extensions: buildExtensions(this.path, config()!, env, this.mode, this.tabId) });
    this.doc.views.delete(this.view);
    this.replaceView(state);
    this.doc.views.add(this.view);
    loadLanguageFor(this.view, this.path);
    requestAnimationFrame(() => (this.view.scrollDOM.scrollTop = top));
  }

  /** Switch between live preview, source and reading view. */
  setMode(mode: EditorMode) {
    if (mode === this.mode) return;
    this.mode = mode;
    if (this.path && markdownLike(docKind(this.path))) {
      this.view.dispatch({ effects: previewSlot.reconfigure(previewExtension(this.path, mode)) });
    }
  }

  jump(target: Target) {
    const state = this.view.state;
    let line = target.line ?? null;
    if (target.subpath) line = findSubpath(state, target.subpath, this.kind) ?? line;
    if (line == null) return;
    // Asked for a place: not the one it had when its tab was hidden.
    this.parked = null;
    const l = state.doc.line(Math.max(1, Math.min(line + 1, state.doc.lines)));
    this.view.dispatch({ selection: { anchor: l.from }, effects: EditorView.scrollIntoView(l.from, { y: "start", yMargin: 60 }) });
  }

  destroy() {
    this.seq++;
    this.remember();
    if (this.doc) {
      this.doc.views.delete(this.view);
      releaseDoc(this.doc, this);
    }
    this.doc = null;
    this.view.destroy();
  }
}

const editors = new Map<string, TabEditor>();

export function editorFor(tabId: string): TabEditor {
  let ed = editors.get(tabId);
  if (!ed) {
    ed = new TabEditor(tabId);
    editors.set(tabId, ed);
  }
  return ed;
}

export function existingEditor(tabId: string): TabEditor | undefined {
  return editors.get(tabId);
}

/** A tab is closed: its editor goes, and where its plugin views were scrolled to. */
export function destroyEditor(tabId: string) {
  editors.get(tabId)?.destroy();
  editors.delete(tabId);
  forgetScroll(tabId);
}

export function allEditors(): TabEditor[] {
  return [...editors.values()];
}

setViewRebuild((v) => TabEditor.of(v)?.rebuild());
