// Find the link under the cursor.

import type { EditorState } from "@codemirror/state";

export interface LinkAt {
  kind: "wiki" | "markdown" | "url";
  target: string;
  subpath?: string;
  embed: boolean;
}

/** How a click on a link opens it: a new tab for the middle button, or Ctrl/Cmd; a split with
 * Alt as well as Ctrl. */
export function linkClickMode(e: Pick<MouseEvent, "button" | "altKey">): "tab" | "split-right" {
  return e.button === 0 && e.altKey ? "split-right" : "tab";
}

/** The link as a note would write it, for the clipboard. */
export function linkText(l: LinkAt): string {
  if (l.kind === "url") return l.target;
  const to = l.target + (l.subpath ?? "");
  return l.kind === "wiki" ? `[[${to}]]` : to;
}

const WIKI = /(!?)\[\[([^[\]\n]+?)\]\]/g;
const MD = /(!?)\[[^\]\n]*\]\(\s*(<[^>\n]*>|[^\s)]+)(?:\s+"[^"]*")?\s*\)/g;
const URL_RE = /\b(?:https?|file|mailto):[^\s<>()[\]"']+[^\s<>()[\]"'.,;:!?]/g;

function decode(s: string): string {
  try {
    return decodeURIComponent(s);
  } catch {
    return s;
  }
}

export function parseWikiInner(inner: string): { target: string; subpath?: string } {
  const pipe = inner.search(/\\?\|/);
  const left = pipe >= 0 ? inner.slice(0, pipe) : inner;
  const hash = left.indexOf("#");
  if (hash < 0) return { target: left.trim() };
  return { target: left.slice(0, hash).trim(), subpath: left.slice(hash) };
}

export function linkAt(state: EditorState, pos: number): LinkAt | null {
  const line = state.doc.lineAt(pos);
  const col = pos - line.from;
  const text = line.text;
  for (const m of text.matchAll(WIKI)) {
    if (m.index! <= col && col <= m.index! + m[0].length) {
      const { target, subpath } = parseWikiInner(m[2]);
      return { kind: "wiki", target, subpath, embed: m[1] === "!" };
    }
  }
  for (const m of text.matchAll(MD)) {
    if (m.index! <= col && col <= m.index! + m[0].length) {
      let dest = m[2];
      if (dest.startsWith("<")) dest = dest.slice(1, -1);
      if (/^[a-z][a-z0-9+.-]+:/i.test(dest)) return { kind: "url", target: dest, embed: false };
      const hash = dest.indexOf("#");
      const path = hash >= 0 ? dest.slice(0, hash) : dest;
      return { kind: "markdown", target: decode(path), subpath: hash >= 0 ? decode(dest.slice(hash)) : undefined, embed: m[1] === "!" };
    }
  }
  for (const m of text.matchAll(URL_RE)) {
    if (m.index! <= col && col <= m.index! + m[0].length) return { kind: "url", target: m[0], embed: false };
  }
  return null;
}
