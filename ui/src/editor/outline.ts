// Headings of the document in an editor state, for the outline pane and `[[#` completion.

import { ensureSyntaxTree, syntaxTree } from "@codemirror/language";
import type { EditorState } from "@codemirror/state";
import { stripAttrs } from "./pandoc";

export interface OutlineHeading {
  level: number;
  text: string;
  /** Zero-based line. */
  line: number;
  from: number;
}

const HTML_HEADING = /<h([1-6])\b[^>]*>([\s\S]*?)<\/h\1\s*>/gi;

export function headingsOf(state: EditorState, kind: "markdown" | "html" | string = "markdown"): OutlineHeading[] {
  if (kind === "html") {
    const text = state.doc.toString();
    const out: OutlineHeading[] = [];
    for (const m of text.matchAll(HTML_HEADING)) {
      const inner = m[2].replace(/<[^>]*>/g, "").replace(/\s+/g, " ").trim();
      if (!inner) continue;
      const from = m.index!;
      out.push({ level: +m[1], text: inner, line: state.doc.lineAt(from).number - 1, from });
    }
    return out;
  }
  const tree = ensureSyntaxTree(state, state.doc.length, 50) ?? syntaxTree(state);
  const out: OutlineHeading[] = [];
  tree.iterate({
    enter(node) {
      const m = /^(ATX|Setext)Heading(\d)$/.exec(node.name);
      if (!m) return;
      const line = state.doc.lineAt(node.from);
      let text = m[1] === "ATX" ? state.sliceDoc(node.from, node.to).replace(/^\s*#{1,6}\s*/, "").replace(/\s+#+\s*$/, "") : line.text;
      // `# Results {#sec-results}` is the heading "Results" (Pandoc's attributes).
      text = stripAttrs(text).trim();
      out.push({ level: +m[2], text, line: line.number - 1, from: node.from });
      return false;
    },
  });
  return out;
}

/** Index of the heading whose section contains `pos`, or -1. */
export function currentHeading(headings: OutlineHeading[], pos: number): number {
  let idx = -1;
  for (let i = 0; i < headings.length; i++) {
    if (headings[i].from <= pos) idx = i;
    else break;
  }
  return idx;
}

/** A heading as a note's name: links by the text they show, no markup, and none of the
 * characters file names and links cannot have. */
export function noteNameFrom(heading: string): string {
  return heading
    .replace(/!?\[\[(?:[^\]|]*\|)?([^\]|]*)\]\]/g, "$1")
    .replace(/!?\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/[*`~=]/g, "")
    .replace(/[\\/:?"<>|#^[\]]/g, " ")
    .replace(/\s+/g, " ")
    .replace(/^[\s.]+|[\s.]+$/g, "");
}

/** Line (zero-based) a `#heading` or `#^block` subpath points at. */
export function findSubpath(state: EditorState, subpath: string, kind = "markdown"): number | null {
  const sub = subpath.replace(/^#/, "");
  if (sub.startsWith("^")) {
    const id = sub.slice(1);
    const re = new RegExp(`(^|\\s)\\^${id.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}\\s*$`);
    for (let i = 1; i <= state.doc.lines; i++) if (re.test(state.doc.line(i).text)) return i - 1;
    return null;
  }
  const norm = (s: string) => s.toLowerCase().replace(/[\s#|^:[\]]+/g, " ").trim();
  // Obsidian allows nested paths: #Parent#Child — match the last segment.
  const want = norm(sub.split("#").pop() ?? sub);
  const h = headingsOf(state, kind).find((h) => norm(h.text) === want);
  return h ? h.line : null;
}
