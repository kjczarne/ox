// Link types (OX-140): a link in a note's frontmatter has its key as its type (`related:
// "[[Note]]"`, or an ID under `[links] property_keys`); a link in the body has none, written "".
// DOM-free, for the unit tests.

import type { MentionFile } from "./types";

/** What a type is called in the panels. */
export function typeLabel(t: string): string {
  return t === "" ? "In the text" : t;
}

/** Types typed by hand, spaces or commas between them; `body` stands for links in the text.
 * Undefined, for every type, when there are none. */
export function parseTypes(s: string): string[] | undefined {
  const ts = s
    .split(/[\s,]+/)
    .filter(Boolean)
    .map((t) => (t === "body" ? "" : t));
  return ts.length ? [...new Set(ts)] : undefined;
}

/** Backlinks grouped by type: the text's links first, then each key by name. A note that links
 * in more than one way is under each. One group without a heading when no link is typed. */
export function groupByType(files: MentionFile[]): { type: string | null; files: MentionFile[] }[] {
  const typed = files.some((f) => (f.types ?? []).some((t) => t !== ""));
  if (!typed) return files.length ? [{ type: null, files }] : [];
  const types = [...new Set(files.flatMap((f) => (f.types?.length ? f.types : [""])))].sort((a, b) => (a === "" ? -1 : b === "" ? 1 : a.localeCompare(b)));
  return types.map((type) => ({ type, files: files.filter((f) => (f.types?.length ? f.types : [""]).includes(type)) }));
}
