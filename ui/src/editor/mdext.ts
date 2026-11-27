// Obsidian syntax for the Lezer Markdown parser: [[wikilinks]], ![[embeds]], #tags,
// ==highlights==, %%comments%% and $math$, so they highlight (and are not mis-parsed as links).

import { yamlLanguage } from "@codemirror/lang-yaml";
import { parseMixed } from "@lezer/common";
import { Tag, tags as t } from "@lezer/highlight";
import type { BlockContext, DelimiterType, InlineContext, Line, MarkdownConfig } from "@lezer/markdown";

export const oxTags = {
  wikilink: Tag.define(),
  embed: Tag.define(),
  tag: Tag.define(),
  highlight: Tag.define(),
  math: Tag.define(),
  mark: Tag.define(t.processingInstruction),
};

const BRACKET = 91; // [
const BANG = 33; // !
const HASH = 35; // #
const EQ = 61; // =
const PCT = 37; // %
const DOLLAR = 36; // $

function wikilink(cx: InlineContext, next: number, pos: number): number {
  let open = pos;
  const embed = next === BANG;
  if (embed) open++;
  if (cx.char(open) !== BRACKET || cx.char(open + 1) !== BRACKET) return -1;
  const rest = cx.slice(open + 2, cx.end);
  const close = rest.indexOf("]]");
  if (close < 0) return -1;
  const inner = rest.slice(0, close);
  if (inner.includes("\n") || inner.includes("[[")) return -1;
  const end = open + 2 + close + 2;
  return cx.addElement(
    cx.elt(embed ? "Embed" : "WikiLink", pos, end, [cx.elt("WikiLinkMark", pos, open + 2), cx.elt("WikiLinkMark", end - 2, end)]),
  );
}

const TAG_CHAR = /[\p{L}\p{N}_\-/]/u;

function hashtag(cx: InlineContext, next: number, pos: number): number {
  if (next !== HASH) return -1;
  if (pos > cx.offset) {
    const before = cx.slice(pos - 1, pos);
    if (!/\s/.test(before)) return -1;
  }
  let end = pos + 1;
  while (end < cx.end) {
    const ch = cx.slice(end, end + 1);
    // Surrogate pairs (emoji) count as tag characters.
    if (TAG_CHAR.test(ch) || /[\ud800-\udfff]/.test(ch)) end++;
    else break;
  }
  const body = cx.slice(pos + 1, end);
  if (!body || /^[\d/_-]+$/.test(body)) return -1;
  return cx.addElement(cx.elt("Hashtag", pos, end));
}

const HighlightDelim: DelimiterType = { resolve: "Highlight", mark: "HighlightMark" };
const Punctuation = /[!"#$%&'()*+,\-./:;<=>?@[\\\]^_`{|}~¡‐-‧]/;

function highlight(cx: InlineContext, next: number, pos: number): number {
  if (next !== EQ || cx.char(pos + 1) !== EQ || cx.char(pos + 2) === EQ) return -1;
  const before = cx.slice(pos - 1, pos);
  const after = cx.slice(pos + 2, pos + 3);
  const sBefore = /\s|^$/.test(before);
  const sAfter = /\s|^$/.test(after);
  const pBefore = Punctuation.test(before);
  const pAfter = Punctuation.test(after);
  return cx.addDelimiter(HighlightDelim, pos, pos + 2, !sAfter && (!pAfter || sBefore || pBefore), !sBefore && (!pBefore || sAfter || pAfter));
}

function comment(cx: InlineContext, next: number, pos: number): number {
  if (next !== PCT || cx.char(pos + 1) !== PCT) return -1;
  const rest = cx.slice(pos + 2, cx.end);
  const close = rest.indexOf("%%");
  const end = close < 0 ? cx.end : pos + 2 + close + 2;
  return cx.addElement(cx.elt("OxComment", pos, end));
}

function math(cx: InlineContext, next: number, pos: number): number {
  if (next !== DOLLAR) return -1;
  const double = cx.char(pos + 1) === DOLLAR;
  const open = double ? 2 : 1;
  const first = cx.slice(pos + open, pos + open + 1);
  if (!first || (!double && /\s/.test(first))) return -1;
  const delim = double ? "$$" : "$";
  let from = pos + open;
  for (;;) {
    const rest = cx.slice(from, cx.end);
    const i = rest.indexOf(delim);
    if (i < 0) return -1;
    const at = from + i;
    const prev = cx.slice(at - 1, at);
    if (at > pos + open && prev !== "\\" && (double || !/\s/.test(prev))) {
      if (!double && /\d/.test(cx.slice(at + 1, at + 2))) {
        from = at + 1;
        continue;
      }
      return cx.addElement(cx.elt("InlineMath", pos, at + open, [cx.elt("MathMark", pos, pos + open), cx.elt("MathMark", at, at + open)]));
    }
    from = at + 1;
  }
}

const FENCE = /^(---|\.\.\.)\s*$/;

/** YAML frontmatter as a Markdown block at the start of the note. (A wrapper language around
 * Markdown would also work, but it makes every keystroke re-parse far more of the note.) */
function frontmatter(cx: BlockContext, line: Line): boolean {
  if (cx.lineStart !== 0 || !/^---\s*$/.test(line.text)) return false;
  const from = cx.lineStart;
  const children = [cx.elt("FrontmatterMark", from, from + 3)];
  let contentFrom = -1;
  let contentTo = -1;
  let end = from + line.text.length;
  while (cx.nextLine()) {
    if (FENCE.test(line.text)) {
      if (contentFrom >= 0) children.push(cx.elt("FrontmatterContent", contentFrom, contentTo));
      children.push(cx.elt("FrontmatterMark", cx.lineStart, cx.lineStart + 3));
      end = cx.lineStart + line.text.length;
      cx.nextLine();
      cx.addElement(cx.elt("Frontmatter", from, end, children));
      return true;
    }
    if (contentFrom < 0) contentFrom = cx.lineStart;
    contentTo = cx.lineStart + line.text.length;
  }
  // Unterminated: the rest of the note is frontmatter, as it would be for YAML tools.
  if (contentFrom >= 0) children.push(cx.elt("FrontmatterContent", contentFrom, contentTo));
  cx.addElement(cx.elt("Frontmatter", from, Math.max(end, contentTo), children));
  return true;
}

export const obsidianMarkdown: MarkdownConfig = {
  defineNodes: [
    { name: "Frontmatter", block: true },
    { name: "FrontmatterMark", style: oxTags.mark },
    { name: "FrontmatterContent" },
    { name: "WikiLink", style: oxTags.wikilink },
    { name: "Embed", style: oxTags.embed },
    { name: "WikiLinkMark", style: oxTags.mark },
    { name: "Hashtag", style: oxTags.tag },
    { name: "Highlight", style: oxTags.highlight },
    { name: "HighlightMark", style: oxTags.mark },
    { name: "OxComment", style: t.comment },
    { name: "InlineMath", style: oxTags.math },
    { name: "MathMark", style: oxTags.mark },
  ],
  parseBlock: [{ name: "Frontmatter", parse: frontmatter, before: "HorizontalRule" }],
  wrap: parseMixed((node) => (node.name === "FrontmatterContent" ? { parser: yamlLanguage.parser } : null)),
  parseInline: [
    { name: "OxComment", parse: comment, before: "Emphasis" },
    { name: "InlineMath", parse: math, before: "Emphasis" },
    { name: "WikiLink", parse: wikilink, before: "Link" },
    { name: "Hashtag", parse: hashtag, before: "Emphasis" },
    { name: "Highlight", parse: highlight, after: "Emphasis" },
  ],
};
