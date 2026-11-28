// Appearance settings ([appearance] in .ox/config.toml): fonts, text sizes and colours for the
// light and dark themes. They become CSS variables in one <style> element; colours that are
// not set keep the built-in theme's, and related shades (hover, borders, selection) are mixed
// from the ones that are.

import type { Config } from "./types";

export type ThemeColors = Config["appearance"]["light"];
export const COLOR_KEYS = ["background", "sidebar", "text", "accent", "h1", "h2", "h3", "h4", "h5", "h6"] as const;
export const HEADING_KEYS = ["h1", "h2", "h3", "h4", "h5", "h6"] as const;
/** The built-in heading sizes (styles.css), relative to the note text. */
export const HEADING_SIZES: Record<(typeof HEADING_KEYS)[number], string> = { h1: "1.6em", h2: "1.35em", h3: "1.18em", h4: "1.06em", h5: "1em", h6: "1em" };

/** A heading size as the settings take it: a number of em or px ("1.6em", "26px"). */
export function parseSize(v: string | undefined): { n: number; unit: "em" | "px" } | null {
  const m = /^(\d+\.?\d*|\.\d+)(em|px)$/.exec((v ?? "").trim());
  return m && Number(m[1]) > 0 ? { n: Number(m[1]), unit: m[2] as "em" | "px" } : null;
}

/** A font list is used as given, except a single family with spaces gets quotes. */
function fontList(v: string, fallback: string): string {
  const t = v.trim();
  if (!t) return "";
  const first = t.includes(",") || /^["']/.test(t) || !/\s/.test(t) ? t : `"${t}"`;
  return `${first}, ${fallback}`;
}

function themeVars(c: ThemeColors, dark: boolean): string[] {
  const out: string[] = [];
  const mixWith = dark ? "#ffffff" : "#000000";
  const set = (k: string, v: string) => out.push(`${k}: ${v};`);
  if (c.background) {
    set("--bg", c.background);
    set("--bg-alt", `color-mix(in srgb, ${c.background} ${dark ? 94 : 97}%, ${mixWith})`);
    set("--bg-elevated", dark ? `color-mix(in srgb, ${c.background} 92%, ${mixWith})` : c.background);
    set("--bg-hover", `color-mix(in srgb, ${c.background} ${dark ? 88 : 92}%, ${mixWith})`);
    set("--border", `color-mix(in srgb, ${c.background} ${dark ? 84 : 89}%, ${mixWith})`);
    set("--code-bg", `color-mix(in srgb, ${c.background} ${dark ? 92 : 95}%, ${mixWith})`);
    set("--active-line", `color-mix(in srgb, ${c.background} ${dark ? 97 : 98}%, ${mixWith})`);
    if (!c.sidebar) set("--bg-sidebar", `color-mix(in srgb, ${c.background} ${dark ? 96 : 96}%, ${mixWith})`);
  }
  if (c.sidebar) set("--bg-sidebar", c.sidebar);
  if (c.text) {
    set("--text", c.text);
    set("--muted", `color-mix(in srgb, ${c.text} 62%, var(--bg))`);
    set("--faint", `color-mix(in srgb, ${c.text} 40%, var(--bg))`);
  }
  if (c.accent) {
    set("--accent", c.accent);
    set("--accent-soft", `color-mix(in srgb, ${c.accent} ${dark ? 28 : 13}%, var(--bg))`);
    set("--link", c.accent);
    set("--tag", c.accent);
    set("--tag-bg", `color-mix(in srgb, ${c.accent} ${dark ? 24 : 12}%, var(--bg))`);
    set("--selection", `color-mix(in srgb, ${c.accent} ${dark ? 38 : 24}%, var(--bg))`);
  }
  for (let i = 1; i <= 6; i++) {
    const v = c[`h${i}` as keyof ThemeColors];
    if (v) set(`--h${i}`, v);
  }
  return out;
}

/** The stylesheet for the appearance settings ("" when nothing is set). */
export function appearanceCss(a: Config["appearance"] | undefined): string {
  if (!a) return "";
  const root: string[] = [];
  const ui = fontList(a.interface_font, 'system-ui, -apple-system, "Segoe UI", "Cantarell", "Noto Sans", sans-serif');
  const text = fontList(a.text_font, 'system-ui, -apple-system, "Segoe UI", "Cantarell", "Noto Sans", sans-serif');
  const mono = fontList(a.mono_font, "ui-monospace, monospace");
  if (ui) root.push(`--font-ui: ${ui};`);
  if (text) root.push(`--font-text: ${text};`);
  if (mono) root.push(`--font-mono: ${mono};`);
  if (a.text_size) root.push(`--editor-font-size: ${a.text_size}px;`);
  for (const k of HEADING_KEYS) {
    const s = parseSize(a.heading_size?.[k]);
    if (s) root.push(`--${k}-size: ${s.n}${s.unit};`);
  }
  const light = themeVars(a.light, false);
  const dark = themeVars(a.dark, true);
  const blocks: string[] = [];
  if (root.length || light.length) blocks.push(`:root {\n  ${[...root, ...light].join("\n  ")}\n}`);
  if (dark.length) blocks.push(`:root[data-theme="dark"] {\n  ${dark.join("\n  ")}\n}`);
  return blocks.join("\n");
}

export function applyAppearance(a: Config["appearance"] | undefined) {
  let el = document.getElementById("ox-appearance") as HTMLStyleElement | null;
  if (!el) {
    el = document.createElement("style");
    el.id = "ox-appearance";
    document.head.appendChild(el);
  }
  const css = appearanceCss(a);
  if (el.textContent !== css) el.textContent = css;
}
