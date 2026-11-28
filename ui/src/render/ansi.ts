// Terminal text as HTML: ANSI colour codes (tracebacks, coloured logs) become spans, and carriage
// returns rewrite their line as a terminal would (progress bars). Pure, for unit tests.

export function escapeHtml(s: string): string {
  return s.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]!);
}

/** What each line shows after carriage returns: the text after the last `\r` (a progress bar's
 * last state). `\r\n` is a plain line break. */
export function collapseReturns(text: string): string {
  return text
    .replace(/\r\n/g, "\n")
    .split("\n")
    .map((l) => {
      const parts = l.split("\r");
      for (let i = parts.length - 1; i >= 0; i--) if (parts[i]) return parts[i];
      return "";
    })
    .join("\n");
}

/** The 256-colour palette entry `n` (16–255) as CSS. */
function color256(n: number): string {
  if (n >= 232) {
    const v = 8 + (n - 232) * 10;
    return `rgb(${v},${v},${v})`;
  }
  const c = n - 16;
  const step = (x: number) => (x === 0 ? 0 : 55 + x * 40);
  return `rgb(${step(Math.floor(c / 36))},${step(Math.floor(c / 6) % 6)},${step(c % 6)})`;
}

interface Sgr {
  fg: number | string | null;
  bg: number | string | null;
  bold: boolean;
  italic: boolean;
  underline: boolean;
}

/** Text with ANSI SGR codes as escaped HTML. Colours 0–15 are classes (`ansi-fg-1`), so the theme
 * picks them; 256-colour and RGB codes are inline styles. Other escape codes are dropped. */
export function ansiToHtml(text: string): string {
  const st: Sgr = { fg: null, bg: null, bold: false, italic: false, underline: false };
  let out = "";
  const emit = (s: string) => {
    if (!s) return;
    const cls: string[] = [];
    const style: string[] = [];
    if (typeof st.fg === "number") cls.push(`ansi-fg-${st.fg}`);
    else if (st.fg) style.push(`color:${st.fg}`);
    if (typeof st.bg === "number") cls.push(`ansi-bg-${st.bg}`);
    else if (st.bg) style.push(`background:${st.bg}`);
    if (st.bold) cls.push("ansi-bold");
    if (st.italic) cls.push("ansi-italic");
    if (st.underline) cls.push("ansi-underline");
    const body = escapeHtml(s);
    if (!cls.length && !style.length) out += body;
    else out += `<span${cls.length ? ` class="${cls.join(" ")}"` : ""}${style.length ? ` style="${style.join(";")}"` : ""}>${body}</span>`;
  };
  const re = /\x1b\[([0-9;?]*)([A-Za-z])/g;
  let last = 0;
  for (const m of text.matchAll(re)) {
    emit(text.slice(last, m.index));
    last = m.index! + m[0].length;
    if (m[2] !== "m") continue;
    const codes = m[1] === "" ? [0] : m[1].split(";").map((x) => Number(x) || 0);
    for (let i = 0; i < codes.length; i++) {
      const c = codes[i];
      if (c === 0) Object.assign(st, { fg: null, bg: null, bold: false, italic: false, underline: false });
      else if (c === 1) st.bold = true;
      else if (c === 3) st.italic = true;
      else if (c === 4) st.underline = true;
      else if (c === 22) st.bold = false;
      else if (c === 23) st.italic = false;
      else if (c === 24) st.underline = false;
      else if (c >= 30 && c <= 37) st.fg = c - 30;
      else if (c >= 90 && c <= 97) st.fg = c - 90 + 8;
      else if (c === 39) st.fg = null;
      else if (c >= 40 && c <= 47) st.bg = c - 40;
      else if (c >= 100 && c <= 107) st.bg = c - 100 + 8;
      else if (c === 49) st.bg = null;
      else if (c === 38 || c === 48) {
        let v: number | string | null = null;
        if (codes[i + 1] === 5 && codes[i + 2] != null) {
          const n = codes[i + 2];
          v = n < 16 ? n : color256(n);
          i += 2;
        } else if (codes[i + 1] === 2 && codes[i + 4] != null) {
          v = `rgb(${codes[i + 2]},${codes[i + 3]},${codes[i + 4]})`;
          i += 4;
        }
        if (c === 38) st.fg = v;
        else st.bg = v;
      }
    }
  }
  emit(text.slice(last));
  // Other escape characters (a lone ESC) are dropped.
  return out.replace(/\x1b/g, "");
}
