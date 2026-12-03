// Pasting images into a note, as Obsidian does: the image is saved in the attachment folder and
// an embed of it goes in where the cursor is. Which clipboard files count, and the text inserted;
// no DOM here, so the unit tests can run it.

/** The image types Ox saves from the clipboard, with the extension each is saved under. */
const IMAGE_TYPES: Record<string, string> = {
  "image/png": "png",
  "image/jpeg": "jpg",
  "image/gif": "gif",
  "image/webp": "webp",
  "image/svg+xml": "svg",
  "image/bmp": "bmp",
  "image/avif": "avif",
};

/** The extension to save a clipboard file under, or null if it is not an image Ox shows. */
export function imageExt(type: string): string | null {
  return IMAGE_TYPES[type.toLowerCase()] ?? null;
}

/**
 * The clipboard's images to save, with their extensions. None when it holds text as well: a
 * spreadsheet or a word processor puts a picture of what was copied beside the text, and the
 * text is what was meant.
 */
export function imagesToSave<F extends { type: string }>(files: readonly F[], hasText: boolean): { file: F; ext: string }[] {
  if (hasText) return [];
  return files.flatMap((file) => {
    const ext = imageExt(file.type);
    return ext ? [{ file, ext }] : [];
  });
}

/** What goes into the note for the saved files: an embed of each, one to a line. */
export function embedText(links: readonly string[]): string {
  return links.map((l) => `![[${l}]]`).join("\n");
}

/** Bytes as base64, in chunks (a screenshot is too big for one `String.fromCharCode` call). */
export function toBase64(bytes: Uint8Array): string {
  let s = "";
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(s);
}
