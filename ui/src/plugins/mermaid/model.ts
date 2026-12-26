// Mermaid's configuration from the plugin's settings (no DOM).

export interface MermaidSettings {
  theme?: string;
  look?: string;
  layout?: string;
}

/** What `mermaid.initialize` gets. `dark`: Ox's own theme now, which "auto" follows. */
export function mermaidConfig(s: MermaidSettings, dark: boolean) {
  const theme = !s.theme || s.theme === "auto" ? (dark ? "dark" : "default") : s.theme;
  return { startOnLoad: false, securityLevel: "strict", theme, look: s.look || "classic", layout: s.layout || "dagre", fontFamily: "inherit" } as const;
}

/** For exports, which are on white paper: the chosen theme, but never a dark one. */
export function exportConfig(s: MermaidSettings) {
  return mermaidConfig({ ...s, theme: s.theme === "dark" ? "default" : s.theme }, false);
}
