// Small pieces of the widget manager with no DOM, so unit tests can import them: math in widget
// text, and binary buffers as base64 (as they travel through the core).

export type MathPart = { text: string } | { tex: string; display: boolean };

const MATH = /\$\$([\s\S]+?)\$\$|\\\[([\s\S]+?)\\\]|\\\(([\s\S]+?)\\\)|\$([^$\n]+?)\$/g;

/** Text split into plain runs and formulas: `$…$` and `\(…\)` inline, `$$…$$` and `\[…\]`
 * displayed, as Jupyter's widgets typeset them. */
export function splitMath(text: string): MathPart[] {
  const out: MathPart[] = [];
  let at = 0;
  for (const m of text.matchAll(MATH)) {
    if (m.index! > at) out.push({ text: text.slice(at, m.index) });
    out.push({ tex: m[1] ?? m[2] ?? m[3] ?? m[4], display: m[1] != null || m[2] != null });
    at = m.index! + m[0].length;
  }
  if (at < text.length) out.push({ text: text.slice(at) });
  return out;
}

export function toBase64(b: ArrayBuffer | ArrayBufferView): string {
  const bytes = b instanceof ArrayBuffer ? new Uint8Array(b) : new Uint8Array(b.buffer, b.byteOffset, b.byteLength);
  let s = "";
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(s);
}

export function fromBase64(s: string): DataView {
  const bin = atob(s);
  const bytes = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
  return new DataView(bytes.buffer);
}
