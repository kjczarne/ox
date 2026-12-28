// Obsidian syntax for the Lezer Markdown parser: [[wikilinks]], ![[embeds]], #tags,
// ==highlights==, %%comments%% and $math$, so they highlight (and are not mis-parsed as links).
// And Pandoc's and Quarto's (editor/pandoc.ts): fenced divs' fences, `{{< shortcodes >}}`,
// `{#id .class}` attribute blocks and `@fig-growth` cross-references.

import { yamlLanguage } from "@codemirror/lang-yaml";
import { parseMixed } from "@lezer/common";
import { Tag, tags as t } from "@lezer/highlight";
import type { BlockContext, DelimiterType, InlineContext, LeafBlock, Line, MarkdownConfig } from "@lezer/markdown";
import { crossrefKind, definitionAt, definitionFollows, divFence, parseAttrs, spanAt } from "./pandoc";

export const oxTags = {
  wikilink: Tag.define(),
  embed: Tag.define(),
  tag: Tag.define(),
  highlight: Tag.define(),
  math: Tag.define(),
  mark: Tag.define(t.processingInstruction),
  pandoc: Tag.define(t.processingInstruction),
  crossref: Tag.define(),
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

const BRACE = 123; // {
const AT = 64; // @

/** `{{< name args >}}`, not escaped as `{{{<`. */
function shortcode(cx: InlineContext, next: number, pos: number): number {
  if (next !== BRACE || cx.char(pos + 1) !== BRACE || cx.char(pos + 2) !== 60 /* < */) return -1;
  if (pos > cx.offset && cx.char(pos - 1) === BRACE) return -1;
  const rest = cx.slice(pos, cx.end);
  const m = /^\{\{<\s*[A-Za-z][\w-]*(?:[^>\n]|>[^}\n])*?\s*>\}\}/.exec(rest);
  return m ? cx.addElement(cx.elt("Shortcode", pos, pos + m[0].length)) : -1;
}

/** `{#id .class key=value}`: braces that hold only attributes (so not `{d2}`, a depth tag). */
function attrBlock(cx: InlineContext, next: number, pos: number): number {
  if (next !== BRACE || cx.char(pos + 1) === BRACE) return -1;
  const rest = cx.slice(pos + 1, cx.end);
  const close = rest.search(/[}\n]/);
  if (close < 0 || rest[close] !== "}" || !parseAttrs(rest.slice(0, close))) return -1;
  return cx.addElement(cx.elt("AttrBlock", pos, pos + close + 2));
}

/** `[text]{.class}`: a span, its text parsed as any other. */
function span(cx: InlineContext, next: number, pos: number): number {
  if (next !== BRACKET) return -1;
  const s = spanAt(cx.slice(pos, cx.end), 0);
  if (!s) return -1;
  const inner = cx.parser.parseInline(cx.slice(pos + 1, pos + s.textEnd), pos + 1);
  return cx.addElement(cx.elt("Span", pos, pos + s.end, [cx.elt("SpanMark", pos, pos + 1), ...inner, cx.elt("SpanMark", pos + s.textEnd, pos + s.end)]));
}

/** The lines right above the one being parsed, as far as a definition needs them. */
function linesAbove(cx: BlockContext): string[] {
  const from = Math.max(0, cx.lineStart - 1000);
  const read = (cx as unknown as { input: { read(from: number, to: number): string } }).input.read(from, cx.lineStart);
  const lines = read.split("\n");
  lines.pop();
  if (from > 0) lines.shift();
  return lines;
}

/** A definition list's definition, `:   text`, under its term (Pandoc's syntax). It holds
 * blocks, as a list item does; the term above is an ordinary paragraph of one line. */
function definition(cx: BlockContext, line: Line): boolean | null {
  if (line.next !== 58 && line.next !== 126 /* ~ */) return false;
  const width = definitionAt(line.text.slice(line.pos));
  if (width < 0 || divFence(line.text.slice(line.pos)) || !definitionFollows(linesAbove(cx))) return false;
  const base = line.baseIndent;
  cx.startComposite("Definition", line.basePos, 4);
  cx.addElement(cx.elt("DefinitionMark", cx.lineStart + line.pos, cx.lineStart + line.pos + 1));
  line.moveBaseColumn(base + (line.pos - line.basePos) + width);
  return null;
}

/** A definition right under its term ends the term's paragraph; under another definition, that
 * one's. */
function definitionEnds(cx: BlockContext, line: Line): boolean {
  return (line.next === 58 || line.next === 126) && definitionAt(line.text.slice(line.pos)) >= 0 && !divFence(line.text.slice(line.pos)) && definitionFollows(linesAbove(cx));
}

/** `@fig-growth`, `-@fig-growth`: a cross-reference, by Quarto's label prefixes. */
function crossRef(cx: InlineContext, next: number, pos: number): number {
  const at = next === 45 /* - */ && cx.char(pos + 1) === AT ? pos + 1 : next === AT ? pos : -1;
  if (at < 0) return -1;
  if (pos > cx.offset && /[\w@.\\]/.test(cx.slice(pos - 1, pos))) return -1;
  const m = /^[A-Za-z]+-[\w:.-]*\w/.exec(cx.slice(at + 1, cx.end));
  if (!m || !crossrefKind(m[0])) return -1;
  return cx.addElement(cx.elt("CrossRef", pos, at + 1 + m[0].length));
}

/** A fenced div's fence line, `::: {.callout-note}` or `:::`. What is between the fences is
 * ordinary Markdown; live preview pairs the fences up. */
function divFenceBlock(cx: BlockContext, line: Line): boolean {
  const text = line.text.slice(line.pos);
  if (line.next !== 58 /* : */ || !divFence(text)) return false;
  const from = cx.lineStart + line.pos;
  cx.addElement(cx.elt("DivFence", from, from + text.trimEnd().length));
  cx.nextLine();
  return true;
}

function divFenceEnds(_cx: BlockContext, line: Line, _leaf: LeafBlock): boolean {
  return line.next === 58 && !!divFence(line.text.slice(line.pos));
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
    { name: "DivFence", block: true, style: oxTags.pandoc },
    { name: "Span" },
    { name: "SpanMark", style: oxTags.pandoc },
    {
      // Its next blocks are indented by two spaces or more.
      name: "Definition",
      block: true,
      composite: (_cx, line, value) => {
        if (line.next < 0) return true;
        if (line.indent < line.baseIndent + 2) return false;
        line.moveBaseColumn(Math.min(line.indent, line.baseIndent + value));
        return true;
      },
    },
    { name: "DefinitionMark", style: oxTags.pandoc },
    { name: "Shortcode", style: oxTags.pandoc },
    { name: "AttrBlock", style: oxTags.pandoc },
    { name: "CrossRef", style: oxTags.crossref },
  ],
  parseBlock: [
    { name: "Frontmatter", parse: frontmatter, before: "HorizontalRule" },
    { name: "DivFence", parse: divFenceBlock, endLeaf: divFenceEnds, before: "HorizontalRule" },
    { name: "Definition", parse: definition, endLeaf: definitionEnds, before: "HorizontalRule" },
  ],
  wrap: parseMixed((node) => (node.name === "FrontmatterContent" ? { parser: yamlLanguage.parser } : null)),
  parseInline: [
    { name: "OxComment", parse: comment, before: "Emphasis" },
    { name: "Shortcode", parse: shortcode, before: "Emphasis" },
    { name: "AttrBlock", parse: attrBlock, before: "Emphasis" },
    { name: "CrossRef", parse: crossRef, before: "Emphasis" },
    { name: "InlineMath", parse: math, before: "Emphasis" },
    { name: "WikiLink", parse: wikilink, before: "Link" },
    { name: "Span", parse: span, before: "Link" },
    { name: "Hashtag", parse: hashtag, before: "Emphasis" },
    { name: "Highlight", parse: highlight, after: "Emphasis" },
  ],
};
