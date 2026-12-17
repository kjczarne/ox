// What the Comments plugin does to a note: the core works out the edit to the footnotes
// (`comments.edit`, on the editor's text, unsaved changes and all), and the editor makes it, so
// it undoes with u and is saved as any typing is. Threads on code are kept in the cells'
// metadata instead: the note is saved, the core changes the notebook (`comments.cell`), and the
// editor reads it again. Also the comment box, and going to a thread.

import { EditorView } from "@codemirror/view";
import { createSignal, onMount, Show } from "solid-js";
import { api, type CellCommentOp, type CommentOp } from "../../api";
import { currentPath, openPath, tabView, type OpenMode } from "../../actions";
import { commentKind, parseDoc, threadAt, type Thread } from "../../comments";
import { getDoc } from "../../docs";
import { cellsField, setupFacet } from "../../editor/cells";
import { existingEditor, type TabEditor } from "../../editor/tabeditor";
import { activeTab, type Tab } from "../../layout";
import { closeModal, notify, openModal } from "../../state";
import { codeThreads } from "./code";
import { codePlace, mergeThreads, notebookPlace, type CodePlace } from "./model";

/** The editor a tab (the active one by default) shows. Not one it keeps out of sight while it
 * shows something else, such as an HTML note rendered (that editor may still hold the note shown
 * before). */
export function shownEditor(t: Tab | undefined = activeTab()): TabEditor | undefined {
  const ed = t ? existingEditor(t.id) : undefined;
  return ed?.path && t?.path === ed.path && tabView(t.path, t.mode) === "editor" ? ed : undefined;
}

/** The editor showing a note that takes comments, or why there is none. */
export function commentable(): { view: EditorView; path: string } | null {
  const ed = shownEditor();
  const path = currentPath();
  if (!path) {
    notify("Open a note first", "warn");
    return null;
  }
  const kind = commentKind(path);
  if (!kind) {
    notify("Comments go in Markdown and HTML notes and in notebooks", "warn");
    return null;
  }
  if (!ed?.path) {
    notify(kind === "html" ? "Comment on an HTML note in its source: Ctrl+E shows it" : "Open the note in an editor to comment on it", "warn");
    return null;
  }
  return { view: ed.view, path: ed.path };
}

/** The note's footnote threads as the editor has it now. */
export function threadsIn(view: EditorView, path: string) {
  return parseDoc(view.state.doc, commentKind(path) ?? "md");
}

/** Every thread in the note as the editor has it now, in its order: the footnotes' and the
 * code's. */
export function allThreadsIn(view: EditorView, path: string): Thread[] {
  return mergeThreads(
    threadsIn(view, path).threads,
    codeThreads(view.state).map((p) => p.thread),
  );
}

/** The thread a command acts on: the one named, else the one at the cursor. */
export function threadFor(view: EditorView, path: string, id?: unknown): Thread | null {
  const p = threadsIn(view, path);
  const code = codeThreads(view.state);
  if (typeof id === "string" && id) return p.threads.find((t) => t.id === id) ?? code.find((c) => c.thread.id === id)?.thread ?? null;
  const pos = view.state.selection.main.head;
  const onText = threadAt(p, view.state.doc.toString(), pos);
  if (onText) return onText;
  const line = view.state.doc.lineAt(pos);
  return (code.find((c) => pos >= c.from && pos <= c.to) ?? code.find((c) => c.from >= line.from && c.from <= line.to))?.thread ?? null;
}

const verbs: Record<CommentOp["op"], string> = { add: "Not commented", reply: "Not replied", edit: "Not changed", resolve: "Not resolved" };

/** Save the note, so the core reads what the editor shows. */
async function saved(path: string): Promise<boolean> {
  const doc = getDoc(path);
  if (doc && !(await doc.save())) {
    notify("Not done: the note could not be saved first", "warn");
    return false;
  }
  return true;
}

/** Read the notebook again after the core changed it: a paired note's outputs notebook, or the
 * notebook itself. */
async function reread(path: string) {
  const doc = getDoc(path);
  if (!doc?.notebook) return;
  if (doc.notebook.paired) await doc.refreshPaired();
  else await doc.refresh().catch(() => false);
}

/** An edit to a thread on code: the note saved first, the notebook changed by the core, and the
 * editor's copy read again. */
async function applyCellOp(path: string, at: { key?: string; block?: number }, op: CellCommentOp): Promise<string | null> {
  if (!(await saved(path))) return null;
  try {
    const r = await api.commentsCell(path, at, op);
    await reread(path);
    return r.id;
  } catch (e) {
    notify(`${verbs[op.op]}: ${(e as Error).message}`, "error");
    return null;
  }
}

/** A new thread on code, at a place `codePlace` found. A notebook's new cell gets its key when
 * it is saved, so the place is found again after saving. */
export async function addOnCode(view: EditorView, path: string, from: number, to: number, text: string): Promise<string | null> {
  if (!(await saved(path))) return null;
  const paired = !!view.state.facet(setupFacet)?.model.paired;
  const place = codePlace(view.state.doc, view.state.field(cellsField, false) ?? [], from, to, paired);
  if (!place || "refuse" in place || (!paired && !place.key)) {
    notify(`Not commented: ${place && "refuse" in place ? place.refuse : "the cell is not saved yet"}`, "warn");
    return null;
  }
  const at = paired ? { block: place.block } : { key: place.key! };
  return applyCellOp(path, at, { op: "add", line: place.line, anchor: place.anchor || undefined, text });
}

/** Make a comment edit in the editor. Returns the thread's label, or null when it was not made
 * (and says why). */
export async function applyOp(view: EditorView, path: string, op: CommentOp): Promise<string | null> {
  if (op.op !== "add" && codeThreads(view.state).some((c) => c.thread.id === op.id)) return applyCellOp(path, {}, op);
  // A thread named by its label can be asked about again if the text changes meanwhile; a new
  // one's place cannot.
  for (let tries = 0; tries < 3; tries++) {
    const doc = view.state.doc;
    let r: Awaited<ReturnType<typeof api.commentsEdit>>;
    try {
      r = await api.commentsEdit(path, doc.toString(), op);
    } catch (e) {
      notify(`${verbs[op.op]}: ${(e as Error).message}`, "error");
      return null;
    }
    if (view.state.doc === doc) {
      view.dispatch({ changes: r.changes, userEvent: `input.comment.${op.op}` });
      return r.id;
    }
    if (op.op === "add") break;
  }
  notify(`${verbs[op.op]}: the note changed meanwhile. Try again.`, "warn");
  return null;
}

/** Where a new comment goes: on code (kept in the cell's metadata), or a footnote (for
 * `comments.edit`; in a notebook, at the end of its cell). */
export function placeFor(view: EditorView, path: string, from: number, to: number): { defs_at?: number } | { code: CodePlace } | null {
  const model = view.state.facet(setupFacet)?.model;
  const cells = view.state.field(cellsField, false) ?? [];
  if (model) {
    const code = codePlace(view.state.doc, cells, from, to, !!model.paired);
    if (code && "refuse" in code) {
      notify(code.refuse, "warn");
      return null;
    }
    if (code) return { code };
  }
  if (!/\.ipynb$/i.test(path)) return {};
  const place = notebookPlace(view.state.doc, cells, from, to);
  if ("refuse" in place) {
    notify(place.refuse, "warn");
    return null;
  }
  return place;
}

/** Put the cursor on a thread: on its highlighted text, else at its reference (on code: on its
 * words, or at its line). */
export function goToThread(view: EditorView, path: string, id: string, focus = true) {
  const r = threadsIn(view, path).refs.find((x) => x.id === id);
  const c = r ? null : codeThreads(view.state).find((x) => x.thread.id === id);
  if (!r && !c) return false;
  const anchor = r ? (r.mark ? r.mark.textFrom : r.from) : c!.from;
  const head = r ? (r.mark ? r.mark.textTo : r.from) : c!.thread.anchor ? c!.to : c!.from;
  view.dispatch({ selection: { anchor, head }, effects: EditorView.scrollIntoView(anchor, { y: "center" }) });
  if (focus) view.focus();
  return true;
}

/** Open a note (if it is not the one shown) and go to one of its threads. */
export async function openThread(path: string, id: string, line: number | null, mode: OpenMode = "current", focus = true) {
  const ed = shownEditor();
  if (ed?.path !== path || mode !== "current") await openPath(path, { mode, target: line != null ? { line } : undefined, focus });
  const now = shownEditor();
  if (now?.path === path) goToThread(now.view, path, id, focus);
}

/** The comment box: a few lines of words. Enter sends, Shift+Enter starts a new line. */
export function commentBox(opts: { title: string; quote?: string; context?: string; value?: string; send?: string }): Promise<string | null> {
  return new Promise((resolve) => {
    let settled = false;
    const done = (v: string | null) => {
      if (settled) return;
      settled = true;
      resolve(v);
      closeModal();
    };
    openModal(
      () => <CommentBox {...opts} done={done} />,
      () => {
        if (!settled) {
          settled = true;
          resolve(null);
        }
      },
      { cls: "comment-modal" },
    );
  });
}

function CommentBox(props: { title: string; quote?: string; context?: string; value?: string; send?: string; done: (v: string | null) => void }) {
  let area!: HTMLTextAreaElement;
  const [empty, setEmpty] = createSignal(!props.value?.trim());
  onMount(() => {
    area.focus();
    area.setSelectionRange(area.value.length, area.value.length);
  });
  const send = () => {
    if (area.value.trim()) props.done(area.value);
  };
  return (
    <div class="prompt comment-box">
      <div class="prompt-title">{props.title}</div>
      <Show when={props.quote}>
        <blockquote class="comment-quote">{props.quote}</blockquote>
      </Show>
      <Show when={props.context}>
        <div class="comment-context">{props.context}</div>
      </Show>
      <textarea
        ref={area}
        class="comment-text-input"
        rows={3}
        value={props.value ?? ""}
        placeholder="Your comment"
        onInput={(e) => setEmpty(!e.currentTarget.value.trim())}
        onKeyDown={(e) => {
          e.stopPropagation();
          if (e.key === "Enter" && !e.shiftKey && !e.isComposing) {
            e.preventDefault();
            send();
          } else if (e.key === "Escape") {
            e.preventDefault();
            props.done(null);
          }
        }}
      />
      <div class="picker-footer">
        <button class="link" disabled={empty()} onMouseDown={(e) => e.preventDefault()} onClick={send}>
          ↵ {props.send ?? "send"}
        </button>
        <span>Shift+↵ new line</span>
        <span>Esc cancel</span>
      </div>
    </div>
  );
}
