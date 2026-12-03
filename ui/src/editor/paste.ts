// An image pasted into a note is saved in the vault, where Obsidian would put it, and embedded
// where the cursor is. (`attach.ts` decides which clipboard files count.)

import { EditorView } from "@codemirror/view";
import { api } from "../api";
import { host } from "../render/host";
import { embedText, imagesToSave, toBase64 } from "./attach";

/** Whether the note can be typed into: not read-only, and not in reading view (which turns
 * edits away with a change filter). */
function takesText(view: EditorView): boolean {
  const { from, to } = view.state.selection.main;
  return !view.state.readOnly && view.state.update({ changes: { from, to, insert: "x" } }).docChanged;
}

export function pasteImages(pathOf: (view: EditorView) => string | null) {
  return EditorView.domEventHandlers({
    paste(e, view) {
      const data = e.clipboardData;
      const note = pathOf(view);
      if (!data || !note || !takesText(view)) return false;
      const images = imagesToSave([...data.files], !!data.getData("text/plain"));
      if (!images.length) return false;
      e.preventDefault();
      const { from, to } = view.state.selection.main;
      const doc = view.state.doc;
      // The files are read now, while the paste lasts.
      const saving = images.map(async ({ file, ext }) => api.attach(note, ext, toBase64(new Uint8Array(await file.arrayBuffer()))));
      void Promise.all(saving)
        .then((saved) => {
          if (pathOf(view) !== note) {
            host.notify(`Saved ${saved.map((s) => s.path).join(", ")}; the note was closed before it could be embedded`, "warn");
            return;
          }
          const text = embedText(saved.map((s) => s.link));
          // Where the cursor was, unless the note changed meanwhile: then where it is now.
          const head = view.state.selection.main.head;
          const at = view.state.doc === doc ? { from, to } : { from: head, to: head };
          view.dispatch({ changes: { ...at, insert: text }, selection: { anchor: at.from + text.length }, scrollIntoView: true, userEvent: "input.paste" });
        })
        .catch((err) => host.notify(`The pasted image was not saved: ${err?.message ?? err}`, "error"));
      return true;
    },
  });
}
