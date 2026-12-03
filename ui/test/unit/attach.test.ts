import assert from "node:assert/strict";
import { test } from "node:test";
import { embedText, imageExt, imagesToSave, toBase64 } from "../../src/editor/attach.ts";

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
