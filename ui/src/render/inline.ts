// A small inline Markdown renderer for text shown outside the editor: task descriptions, query
// results and table cells. Output is escaped HTML; links carry data attributes that
// `wireLinks` turns into navigation.

import { renderMath } from "./math";

const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

/** Render inline Markdown to HTML. */
export function inlineHtml(src: string): string {
  const out: string[] = [];
  let i = 0;
  const s = src;
  let text = "";
  const flush = () => {
    if (text) out.push(emph(esc(text)));
    text = "";
  };
  while (i < s.length) {
    const c = s[i];
    if (c === "\\" && i + 1 < s.length) {
      text += s[i + 1];
      i += 2;
      continue;
    }
    if (c === "`") {
      const end = s.indexOf("`", i + 1);
      if (end > i) {
        flush();
        out.push(`<code>${esc(s.slice(i + 1, end))}</code>`);
        i = end + 1;
        continue;
      }
    }
    if (c === "$" && s[i + 1] !== " ") {
      const end = s.indexOf("$", i + 1);
      if (end > i + 1 && s[end - 1] !== " ") {
        flush();
        out.push(renderMath(s.slice(i + 1, end), false));
        i = end + 1;
        continue;
      }
    }
    if (c === "<") {
      // A line break, as table cells write one.
      const m = /^<br\s*\/?>/i.exec(s.slice(i, i + 6));
      if (m) {
        flush();
        out.push("<br>");
        i += m[0].length;
        continue;
      }
    }
    if (s.startsWith("[[", i) || s.startsWith("![[", i)) {
      const open = s.startsWith("![[", i) ? i + 3 : i + 2;
      const end = s.indexOf("]]", open);
      if (end > 0) {
        flush();
        const inner = s.slice(open, end);
        const pipe = inner.search(/\\?\|/);
        const target = (pipe >= 0 ? inner.slice(0, pipe) : inner).trim();
        const alias = pipe >= 0 ? inner.slice(pipe + (inner[pipe] === "\\" ? 2 : 1)) : null;
        const shown = alias ?? target.replace(/#\^?/, " › ").replace(/\.md$/, "");
        out.push(`<a class="ox-link" data-link="${esc(target)}">${esc(shown)}</a>`);
        i = end + 2;
        continue;
      }
    }
    if (c === "[") {
      const m = /^\[([^\]]*)\]\(([^)\s]+)(?:\s+"[^"]*")?\)/.exec(s.slice(i));
      if (m) {
        flush();
        const href = m[2];
        const ext = /^[a-z][a-z0-9+.-]*:/i.test(href);
        out.push(ext ? `<a class="ox-link external" href="${esc(href)}" target="_blank" rel="noopener">${esc(m[1])}</a>` : `<a class="ox-link" data-md-link="${esc(href)}">${esc(m[1])}</a>`);
        i += m[0].length;
        continue;
      }
    }
    if (c === "#" && (i === 0 || /\s/.test(s[i - 1]))) {
      const m = /^#([\p{L}\p{N}_\-/]+)/u.exec(s.slice(i));
      if (m && !/^[\d/_-]+$/.test(m[1])) {
        flush();
        out.push(`<a class="ox-tag" data-tag="${esc(m[1])}">#${esc(m[1])}</a>`);
        i += m[0].length;
        continue;
      }
    }
    const url = /^https?:\/\/[^\s<>()]+[^\s<>().,;:!?]/.exec(s.slice(i));
    if (url && (i === 0 || /[\s(]/.test(s[i - 1]))) {
      flush();
      out.push(`<a class="ox-link external" href="${esc(url[0])}" target="_blank" rel="noopener">${esc(url[0])}</a>`);
      i += url[0].length;
      continue;
    }
    text += c;
    i++;
  }
  flush();
  return out.join("");
}

/** Bold, italic, strikethrough and highlight on already-escaped text. */
function emph(s: string): string {
  return s
    .replace(/\*\*(?=\S)(.+?)(?<=\S)\*\*/g, "<strong>$1</strong>")
    .replace(/__(?=\S)(.+?)(?<=\S)__/g, "<strong>$1</strong>")
    .replace(/(^|[^*\w])\*(?=\S)(.+?)(?<=\S)\*(?!\*)/g, "$1<em>$2</em>")
    .replace(/(^|[^_\w])_(?=\S)(.+?)(?<=\S)_(?![_\w])/g, "$1<em>$2</em>")
    .replace(/~~(?=\S)(.+?)(?<=\S)~~/g, "<del>$1</del>")
    .replace(/==(?=\S)(.+?)(?<=\S)==/g, "<mark class=\"ox-hl\">$1</mark>");
}

export { esc as escapeHtml };
