import { test } from "node:test";
import assert from "node:assert/strict";
import { bannerTarget, dragged, formatPosition, objectPosition, overflowOf, readBanner, setKey } from "../../src/plugins/banners/model.ts";

const note = '---\nbanner: "![[Wojciech_Kossak_-_Bitwa_pod_Zielencami_1891.jpg]]"\nbanner_y: 0.5\ntags: [art]\n---\n# Battle\n';

test("banners: read from the frontmatter as Obsidian's Banners plugin writes it", () => {
  assert.deepEqual(readBanner(note), { src: "![[Wojciech_Kossak_-_Bitwa_pod_Zielencami_1891.jpg]]", x: 0.5, y: 0.5, icon: "", lock: false });
  assert.deepEqual(readBanner("---\nbanner: 'a.png'\nbanner_x: 0.2\nbanner_y: 1.7\nbanner_icon: \"🎨\"\nbanner_lock: true\n---\n"), { src: "a.png", x: 0.2, y: 1, icon: "🎨", lock: true });
  assert.equal(readBanner("---\nbanner_y: 0.5\n---\n"), null, "no image, no banner");
  assert.equal(readBanner("# No frontmatter\nbanner: x.png\n"), null);
  assert.equal(readBanner("---\nbanner: x.png\n"), null, "an unclosed frontmatter is not one");
  assert.equal(readBanner("---\nbanner: x.png # the cover\nbanner_y: nope\n---\n")?.y, 0.5, "a bad position is the middle");
  assert.equal(readBanner("---\nbanner: x.png # the cover\n---\n")?.src, "x.png", "comments are not part of it");
  // The plugin's field setting names the keys.
  assert.deepEqual(readBanner("---\ncover: x.png\ncover_y: 0.1\nbanner: other.png\n---\n", "cover"), { src: "x.png", x: 0.5, y: 0.1, icon: "", lock: false });
  // CRLF notes.
  assert.equal(readBanner(note.replace(/\n/g, "\r\n"))?.y, 0.5);
});

test("banners: the image is a vault link, a path or a URL", () => {
  assert.deepEqual(bannerTarget("![[Bitwa.jpg]]"), { kind: "link", value: "Bitwa.jpg" });
  assert.deepEqual(bannerTarget("[[Images/Bitwa.jpg|Battle]]"), { kind: "link", value: "Images/Bitwa.jpg" });
  assert.deepEqual(bannerTarget("Images/Bitwa.jpg"), { kind: "path", value: "Images/Bitwa.jpg" });
  assert.deepEqual(bannerTarget("https://example.org/a.png"), { kind: "url", value: "https://example.org/a.png" });
  assert.deepEqual(bannerTarget("![](https://example.org/a%20b.png)"), { kind: "url", value: "https://example.org/a b.png" });
  assert.deepEqual(bannerTarget("![](Images/a%20b.png)"), { kind: "path", value: "Images/a b.png" });
});

test("banners: the crop's position, and dragging it", () => {
  assert.equal(objectPosition(0.5, 0.68338), "50% 68.338%");
  // A 1000×1000 image covering a 1000×350 frame overflows by 650 down, none across.
  assert.deepEqual(overflowOf(1000, 1000, 1000, 350), { x: 0, y: 650 });
  assert.deepEqual(overflowOf(2000, 500, 1000, 350), { x: 400, y: 0 });
  assert.deepEqual(overflowOf(0, 0, 1000, 350), { x: 0, y: 0 });
  // Dragging down 65 px shows more of the top: a tenth of the overflow.
  assert.equal(dragged(0.5, 65, 650), 0.4);
  assert.equal(dragged(0.5, -1000, 650), 1);
  assert.equal(dragged(0.3, 50, 0), 0.3, "nothing to move");
  assert.equal(formatPosition(0.400000001), "0.4");
  assert.equal(formatPosition(0.683384), "0.68338");
});

test("banners: a key written into the frontmatter, only its own line", () => {
  const apply = (t: string, c: { from: number; to: number; insert: string } | null) => (c ? t.slice(0, c.from) + c.insert + t.slice(c.to) : t);
  // Changed in place.
  assert.equal(apply(note, setKey(note, "banner_y", "0.25")), note.replace("banner_y: 0.5", "banner_y: 0.25"));
  assert.equal(setKey(note, "banner_y", "0.5"), null, "no change, nothing to do");
  // Added after another key, or at the end.
  assert.equal(apply(note, setKey(note, "banner_x", "0.1", "banner")), note.replace('1891.jpg]]"\n', '1891.jpg]]"\nbanner_x: 0.1\n'));
  assert.equal(apply(note, setKey(note, "banner_lock", "true")), note.replace("tags: [art]\n", "tags: [art]\nbanner_lock: true\n"));
  // Removed.
  assert.equal(apply(note, setKey(note, "banner_y", null)), note.replace("banner_y: 0.5\n", ""));
  assert.equal(setKey(note, "banner_icon", null), null);
  // A note without frontmatter gets one.
  assert.equal(apply("# Plain\n", setKey("# Plain\n", "banner", '"![[a.png]]"')), '---\nbanner: "![[a.png]]"\n---\n# Plain\n');
  // CRLF kept.
  const crlf = note.replace(/\n/g, "\r\n");
  assert.equal(apply(crlf, setKey(crlf, "banner_y", "0.25")), crlf.replace("banner_y: 0.5", "banner_y: 0.25"));
  assert.equal(apply(crlf, setKey(crlf, "banner_lock", "true")), crlf.replace("tags: [art]\r\n", "tags: [art]\r\nbanner_lock: true\r\n"));
});
