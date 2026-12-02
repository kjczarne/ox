// Comparing two versions of a note: a note's unsaved edits with the version on disk (OX-39), or
// a note with Syncthing's conflict copy of it. Both side by side, the left one editable, with
// buttons that take a change from the right into it. At phone width, one column instead, each
// change with buttons to keep it or take the other side's.

import { getChunks, MergeView, unifiedMergeView } from "@codemirror/merge";
import { syntaxHighlighting } from "@codemirror/language";
import { EditorState } from "@codemirror/state";
import { EditorView, lineNumbers } from "@codemirror/view";
import { createSignal, onCleanup, onMount } from "solid-js";
import { api } from "../api";
import { getDoc, type Doc } from "../docs";
import { markdownSupport } from "../editor/lang";
import { oxHighlight, oxTheme } from "../editor/theme";
import { narrow } from "../screen";
import { closeModal, notify, openModal } from "../state";

export interface CompareSpec {
  /** The file compared (for its language). */
  path: string;
  title: string;
  /** What the sides are, under the title. */
  sub: string;
  left: { label: string; short: string; text: string };
  right: { label: string; short: string; text: string };
  /** Keep the left side, as edited in the dialog (Ctrl+Enter). */
  keep: { label: string; run: (text: string) => unknown };
  /** Take the right side as it is. */
  take: { label: string; run: () => unknown };
  /** Close without deciding. */
  later?: string;
}

function ComparePanel(props: { spec: CompareSpec }) {
  const s = props.spec;
  let host!: HTMLDivElement;
  let mv: MergeView | undefined;
  let one: EditorView | undefined;
  const [changes, setChanges] = createSignal(0);
  const unified = narrow();
  const text = () => (one ? one.state.doc.toString() : mv!.a.state.doc.toString());
  onMount(() => {
    const ext = [lineNumbers(), EditorView.lineWrapping, syntaxHighlighting(oxHighlight), oxTheme, ...(s.path.endsWith(".md") ? [markdownSupport()] : [])];
    const right = s.right.text.replace(/\r\n/g, "\n");
    if (unified) {
      const control = (type: "accept" | "reject", action: (e: MouseEvent) => void) => {
        const b = document.createElement("button");
        b.type = "button";
        b.className = `btn small merge-${type}`;
        b.textContent = type === "accept" ? `Keep ${s.left.short}` : `Use ${s.right.short}`;
        b.onmousedown = action;
        return b;
      };
      one = new EditorView({
        parent: host,
        doc: s.left.text,
        extensions: [
          ...ext,
          unifiedMergeView({ original: right, mergeControls: control, highlightChanges: true, gutter: true, collapseUnchanged: { margin: 3, minSize: 6 } }),
          EditorView.updateListener.of((u) => setChanges(getChunks(u.state)?.chunks.length ?? 0)),
        ],
      });
      setChanges(getChunks(one.state)?.chunks.length ?? 0);
      return;
    }
    mv = new MergeView({
      parent: host,
      a: {
        doc: s.left.text,
        extensions: [...ext, EditorView.updateListener.of(() => setChanges(mv?.chunks.length ?? 0))],
      },
      b: { doc: right, extensions: [...ext, EditorState.readOnly.of(true), EditorView.editable.of(false)] },
      revertControls: "b-to-a",
      highlightChanges: true,
      gutter: true,
      collapseUnchanged: { margin: 3, minSize: 6 },
    });
    setChanges(mv.chunks.length);
    mv.a.focus();
  });
  onCleanup(() => {
    mv?.destroy();
    one?.destroy();
  });
  const keep = async () => {
    const t = text();
    closeModal(false);
    await s.keep.run(t);
  };
  const take = async () => {
    closeModal(false);
    await s.take.run();
  };
  return (
    <div
      class="merge-dialog"
      classList={{ unified }}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
          e.preventDefault();
          void keep();
        }
      }}
    >
      <div class="merge-head">
        <div>
          <div class="prompt-title">{s.title}</div>
          <div class="merge-sub">
            {unified ? `Each change has buttons to keep ${s.left.short} or use ${s.right.short}.` : s.sub} {changes()} difference{changes() === 1 ? "" : "s"}.
          </div>
        </div>
      </div>
      <div class="merge-labels">
        {unified ? (
          <span>
            {s.left.label} · in red: {s.right.label}
          </span>
        ) : (
          <>
            <span>{s.left.label}</span>
            <span>{s.right.label}</span>
          </>
        )}
      </div>
      <div class="merge-host" ref={host} />
      <div class="prompt-buttons">
        <span class="hint">Ctrl+Enter keeps the left side</span>
        <button class="btn" onClick={() => closeModal()}>
          {s.later ?? "Decide later"}
        </button>
        <button class="btn" onClick={() => void take()}>
          {s.take.label}
        </button>
        <button class="btn primary" onClick={() => void keep()}>
          {unified ? "Keep as shown" : s.keep.label}
        </button>
      </div>
    </div>
  );
}

/** Line endings as the file has them. */
const crlfOf = (text: string) => /\r\n/.test(text) && !/(^|[^\r])\n/.test(text);

/** A note to compare: its text as its editors have it (with unsaved edits), else as on disk,
 * and the version on disk that saving it is based on. */
export async function noteForCompare(path: string): Promise<{ text: string; base: { content: string; hash: string } }> {
  const doc = getDoc(path);
  if (doc) return { text: doc.editorText(), base: { content: doc.saved, hash: doc.hash } };
  const r = await api.read(path);
  return { text: r.content.replace(/\r\n/g, "\n"), base: { content: r.content, hash: r.hash } };
}

/** Save a note as the comparison left it, based on the version compared (`base`): through its
 * open document, so its editors follow, else to disk with the note's line endings (`raw`: the
 * text as it is). A note changed meanwhile is not overwritten. */
export async function saveCompared(path: string, text: string, base: { content: string; hash: string }, raw = false) {
  const doc = getDoc(path);
  if (doc) {
    await doc.resolveWith(text.replace(/\r\n/g, "\n"), base.content, base.hash);
    if (doc.conflict()) throw new Error(`${path} changed while you compared; compare again`);
    return;
  }
  const out = raw || !crlfOf(base.content) ? text : text.replace(/\n/g, "\r\n");
  if (out !== base.content) await api.write(path, out, base.hash);
}

/** Compare two versions of a file, and keep one of them or a merge of both. */
export function openCompareDialog(spec: CompareSpec) {
  openModal(() => <ComparePanel spec={spec} />, undefined, { cls: "wide" });
}

/** Open the compare dialog for a note whose file changed under unsaved edits. */
export async function openMergeDialog(doc: Doc) {
  const r = await api.read(doc.path);
  openCompareDialog({
    path: doc.path,
    title: `${doc.path} changed on disk while you were editing it`,
    sub: "Left: your version, which you can edit; the arrows take a change from disk into it. Right: the file on disk.",
    left: { label: "Your version", short: "mine", text: doc.editorText() },
    right: { label: "On disk", short: "disk's", text: r.content },
    keep: {
      label: "Keep the left side",
      run: async (text) => {
        await doc.resolveWith(text, r.content, r.hash);
        notify(`Saved the merged ${doc.path}`);
      },
    },
    take: {
      label: "Use the disk version",
      run: () => {
        doc.applyDisk(r.content, r.hash);
        notify(`${doc.path}: took the version on disk`);
      },
    },
  });
}
