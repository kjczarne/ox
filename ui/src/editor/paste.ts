// An image pasted into a note is saved in the vault, where Obsidian would put it, and embedded
// where the cursor is. (`attach.ts` decides which clipboard files count.)

import { EditorView } from "@codemirror/view";
import { api, inApp } from "../api";
import { host } from "../render/host";
import { copiedFilesHidden, embedText, imagesToSave, seenIn, skippedNotice, toBase64 } from "./attach";

/** Whether the note can be typed into: not read-only, and not in reading view (which turns
 * edits away with a change filter). */
function takesText(view: EditorView): boolean {
  const { from, to } = view.state.selection.main;
  return !view.state.readOnly && view.state.update({ changes: { from, to, insert: "x" } }).docChanged;
}

/** Embed what was saved where the cursor was when pasting, unless the note changed meanwhile:
 * then where the cursor is now. */
function embedSaved(view: EditorView, note: string, pathOf: (view: EditorView) => string | null, saving: Promise<{ path: string; link: string }[]>) {
  const { from, to } = view.state.selection.main;
  const doc = view.state.doc;
  void saving
    .then((saved) => {
      if (!saved.length) return;
      if (pathOf(view) !== note) {
        host.notify(`Saved ${saved.map((s) => s.path).join(", ")}; the note was closed before it could be embedded`, "warn");
        return;
      }
      const text = embedText(saved.map((s) => s.link));
      const head = view.state.selection.main.head;
      const at = view.state.doc === doc ? { from, to } : { from: head, to: head };
      view.dispatch({ changes: { ...at, insert: text }, selection: { anchor: at.from + text.length }, scrollIntoView: true, userEvent: "input.paste" });
    })
    .catch((err) => host.notify(`The pasted image was not saved: ${err?.message ?? err}`, "error"));
}

export function pasteImages(pathOf: (view: EditorView) => string | null) {
  return EditorView.domEventHandlers({
    paste(e, view) {
      const data = e.clipboardData;
      const note = pathOf(view);
      if (!data || !note || !takesText(view)) return false;
      const images = imagesToSave([...data.files], !!data.getData("text/plain"));
      if (images.length) {
        e.preventDefault();
        // The files are read now, while the paste lasts.
        embedSaved(view, note, pathOf, Promise.all(images.map(async ({ file, ext }) => api.attach(note, ext, toBase64(new Uint8Array(await file.arrayBuffer()))))));
        return true;
      }
      // Files copied in a file manager, which the desktop app's webview does not show the page.
      if (!inApp() || !copiedFilesHidden(seenIn(data))) return false;
      e.preventDefault();
      const saving = api.appPasteFiles(note).then(({ saved, skipped }) => {
        const notice = skippedNotice(skipped);
        if (notice) host.notify(notice, "warn");
        return saved;
      });
      embedSaved(view, note, pathOf, saving);
      return true;
    },
  });
}
