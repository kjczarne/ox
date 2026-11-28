// What to show of a notebook output: the representation to pick, nbformat's multi-line strings,
// and consecutive stream outputs joined. Pure, for unit tests; render/outputs.ts draws them.

import type { NbOutput } from "../types";

export const WIDGET = "application/vnd.jupyter.widget-view+json";
export const PLOTLY = "application/vnd.plotly.v1+json";

/** Which representation of a rich output shows, best first. */
export const MIME_ORDER = [PLOTLY, "text/html", "image/svg+xml", "image/png", "image/jpeg", "image/gif", "text/markdown", "text/latex", "application/json", "text/plain"];

/** nbformat's multi-line strings: one string, or a list of lines. */
export function joinText(v: unknown): string {
  if (typeof v === "string") return v;
  if (Array.isArray(v)) return v.join("");
  return v == null ? "" : String(v);
}

/** The representation to show of a rich output's `data`. */
export function pickMime(data: Record<string, unknown>): string | null {
  for (const m of MIME_ORDER) if (m in data) return m;
  return Object.keys(data)[0] ?? null;
}

/** Consecutive outputs to the same stream, joined, as Jupyter shows them. */
export function mergeStreams(outputs: NbOutput[]): NbOutput[] {
  const out: NbOutput[] = [];
  for (const o of outputs) {
    const prev = out[out.length - 1];
    if (o.output_type === "stream" && prev?.output_type === "stream" && prev.name === o.name) {
      out[out.length - 1] = { ...prev, text: joinText(prev.text) + joinText(o.text) };
    } else out.push(o);
  }
  return out;
}

