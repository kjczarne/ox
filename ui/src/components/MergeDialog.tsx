// Comparing a note's unsaved edits with the version on disk (OX-39): both side by side, the
// left one editable, with buttons that take a change from disk into it.

import { MergeView } from "@codemirror/merge";
import { syntaxHighlighting } from "@codemirror/language";
import { EditorState } from "@codemirror/state";
import { EditorView, lineNumbers } from "@codemirror/view";
import { createSignal, onCleanup, onMount } from "solid-js";
import { api } from "../api";
import type { Doc } from "../docs";
import { markdownSupport } from "../editor/lang";
import { oxHighlight, oxTheme } from "../editor/theme";
import { closeModal, notify, openModal } from "../state";

function MergePanel(props: { doc: Doc; disk: string; hash: string }) {
  let host!: HTMLDivElement;
  let mv: MergeView | undefined;
  const [changes, setChanges] = createSignal(0);
  onMount(() => {
    const ext = [lineNumbers(), EditorView.lineWrapping, syntaxHighlighting(oxHighlight), oxTheme, ...(props.doc.path.endsWith(".md") ? [markdownSupport()] : [])];
    mv = new MergeView({
      parent: host,
      a: {
        doc: props.doc.editorText(),
        extensions: [...ext, EditorView.updateListener.of(() => setChanges(mv?.chunks.length ?? 0))],
      },
      b: { doc: props.disk.replace(/\r\n/g, "\n"), extensions: [...ext, EditorState.readOnly.of(true), EditorView.editable.of(false)] },
      revertControls: "b-to-a",
      highlightChanges: true,
      gutter: true,
      collapseUnchanged: { margin: 3, minSize: 6 },
    });
    setChanges(mv.chunks.length);
    mv.a.focus();
  });
  onCleanup(() => mv?.destroy());
  const keepMerged = async () => {
    const text = mv!.a.state.doc.toString();
    closeModal(false);
    await props.doc.resolveWith(text, props.disk, props.hash);
    notify(`Saved the merged ${props.doc.path}`);
  };
  const takeDisk = () => {
    closeModal(false);
    props.doc.applyDisk(props.disk, props.hash);
    notify(`${props.doc.path}: took the version on disk`);
  };
  return (
    <div
      class="merge-dialog"
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
          e.preventDefault();
          void keepMerged();
        }
      }}
    >
      <div class="merge-head">
        <div>
          <div class="prompt-title">{props.doc.path} changed on disk while you were editing it</div>
          <div class="merge-sub">
            Left: your version, which you can edit; the arrows take a change from disk into it. Right: the file on disk. {changes()} difference{changes() === 1 ? "" : "s"}.
          </div>
        </div>
      </div>
      <div class="merge-labels">
        <span>Your version</span>
        <span>On disk</span>
      </div>
      <div class="merge-host" ref={host} />
      <div class="prompt-buttons">
        <span class="hint">Ctrl+Enter keeps the left side</span>
        <button class="btn" onClick={() => closeModal()}>
          Decide later
        </button>
        <button class="btn" onClick={takeDisk}>
          Use the disk version
        </button>
        <button class="btn primary" onClick={() => void keepMerged()}>
          Keep the left side
        </button>
      </div>
    </div>
  );
}

/** Open the compare dialog for a note whose file changed under unsaved edits. */
export async function openMergeDialog(doc: Doc) {
  const r = await api.read(doc.path);
  openModal(() => <MergePanel doc={doc} disk={r.content} hash={r.hash} />, undefined, { cls: "wide" });
}
