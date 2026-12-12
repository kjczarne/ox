import assert from "node:assert/strict";
import { test } from "node:test";
import { copiedFilesHidden, embedText, imageExt, imageMime, imagesToSave, seenIn, skippedNotice, toBase64 } from "../../src/editor/attach.ts";

test("pasted images are saved under their type's extension", () => {
  assert.equal(imageExt("image/png"), "png");
  assert.equal(imageExt("image/JPEG"), "jpg");
  assert.equal(imageExt("image/svg+xml"), "svg");
  assert.equal(imageExt("image/tiff"), null, "not one Ox shows");
  assert.equal(imageExt("application/pdf"), null);
  assert.equal(imageExt(""), null);
});

test("only an image on its own is saved; text with it wins", () => {
  const shot = { type: "image/png", name: "image.png" };
  const doc = { type: "application/pdf", name: "a.pdf" };
  assert.deepEqual(imagesToSave([shot], false), [{ file: shot, ext: "png" }]);
  assert.deepEqual(imagesToSave([doc, shot], false), [{ file: shot, ext: "png" }]);
  // A spreadsheet's cells come with a picture of them: the text is what was meant.
  assert.deepEqual(imagesToSave([shot], true), []);
  assert.deepEqual(imagesToSave([], false), []);
});

test("each saved image is embedded on a line of its own", () => {
  assert.equal(embedText(["Pasted image 20261203101500.png"]), "![[Pasted image 20261203101500.png]]");
  assert.equal(embedText(["a.png", "Images/b.png"]), "![[a.png]]\n![[Images/b.png]]");
  assert.equal(embedText([]), "");
});

test("bytes become base64, however many", () => {
  assert.equal(toBase64(new Uint8Array([0x89, 0x50, 0x4e, 0x47])), "iVBORw==");
  assert.equal(toBase64(new Uint8Array()), "");
  const big = new Uint8Array(200_000).map((_, i) => i % 251);
  assert.equal(toBase64(big), Buffer.from(big).toString("base64"));
});

test("a file manager's copy, which WebKitGTK keeps from the page, is told from an empty paste", () => {
  // As WebKitGTK shows a file copied in GNOME Files: the type, with nothing in it.
  assert.equal(copiedFilesHidden({ types: ["text/uri-list"], files: 0, text: "", uris: "" }), true);
  // Chrome shows the file, or its path: the page has it.
  assert.equal(copiedFilesHidden({ types: ["Files", "text/uri-list"], files: 1, text: "", uris: "" }), false);
  assert.equal(copiedFilesHidden({ types: ["text/plain", "text/uri-list"], files: 0, text: "/home/me/cat.png", uris: "" }), false);
  assert.equal(copiedFilesHidden({ types: ["text/uri-list"], files: 0, text: "", uris: "https://example.org/" }), false);
  // A screenshot, an empty clipboard.
  assert.equal(copiedFilesHidden({ types: ["Files"], files: 1, text: "", uris: "" }), false);
  assert.equal(copiedFilesHidden({ types: [], files: 0, text: "", uris: "" }), false);
});

test("copied files that are not images are named in a notice", () => {
  assert.equal(skippedNotice([]), null);
  assert.equal(skippedNotice(["notes.pdf"]), "Only images are pasted from copied files; left out: notes.pdf");
  assert.equal(skippedNotice(["a.pdf", "b.txt", "Pictures", "c.zip", "d.doc"]), "Only images are pasted from copied files; left out: a.pdf, b.txt, Pictures and 2 more");
});

test("what a paste shows is read off its clipboard data, and an image's type off its extension", () => {
  const data = { types: ["text/uri-list"], files: { length: 0 }, getData: () => "" };
  assert.deepEqual(seenIn(data), { types: ["text/uri-list"], files: 0, text: "", uris: "" });
  assert.equal(copiedFilesHidden(seenIn(data)), true);
  assert.equal(imageMime("png"), "image/png");
  assert.equal(imageMime("JPEG"), "image/jpeg");
  assert.equal(imageMime("svg"), "image/svg+xml");
  assert.equal(imageMime("pdf"), null);
});
