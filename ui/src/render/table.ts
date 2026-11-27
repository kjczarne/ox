// GFM tables to HTML (cells rendered as inline Markdown).

import { escapeHtml, inlineHtml } from "./inline";

function cells(line: string): string[] {
  let t = line.trim();
  if (t.startsWith("|")) t = t.slice(1);
  if (t.endsWith("|") && !t.endsWith("\\|")) t = t.slice(0, -1);
  const out: string[] = [];
  let cur = "";
  let code = false;
  let link = 0;
  for (let i = 0; i < t.length; i++) {
    const c = t[i];
    if (c === "\\" && t[i + 1] === "|") {
      cur += "|";
      i++;
      continue;
    }
    if (c === "`") code = !code;
    if (t.startsWith("[[", i)) link++;
    if (t.startsWith("]]", i) && link > 0) link--;
    if (c === "|" && !code && link === 0) {
      out.push(cur.trim());
      cur = "";
      continue;
    }
    cur += c;
  }
  out.push(cur.trim());
  return out;
}

export function tableHtml(src: string): string {
  const lines = src.split("\n").filter((l) => l.trim());
  if (lines.length < 2) return `<pre>${escapeHtml(src)}</pre>`;
  const head = cells(lines[0]);
  const align = cells(lines[1]).map((c) => (c.startsWith(":") && c.endsWith(":") ? "center" : c.endsWith(":") ? "right" : c.startsWith(":") ? "left" : ""));
  const th = head.map((h, i) => `<th${align[i] ? ` style="text-align:${align[i]}"` : ""}>${inlineHtml(h)}</th>`).join("");
  const rows = lines
    .slice(2)
    .map((l) => `<tr>${cells(l).map((c, i) => `<td${align[i] ? ` style="text-align:${align[i]}"` : ""}>${inlineHtml(c)}</td>`).join("")}</tr>`)
    .join("");
  return `<table class="ox-table"><thead><tr>${th}</tr></thead><tbody>${rows}</tbody></table>`;
}
