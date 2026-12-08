// Which files are Markdown notes, and the names they go by. No DOM: unit tested.
//
// The core keeps the same lists (crates/ox-core/src/index.rs: MARKDOWN_EXTS, BARE_LINK_EXTS).

/** Extensions of Markdown notes: `.3dmd` is Markdown with depth tags, `.qmd` is Quarto's. */
export const MARKDOWN_EXTS = ["md", "markdown", "3dmd", "qmd"] as const;

/** What a bare `[[name]]` may also name when there is no `name.md`, in this order. */
export const BARE_LINK_EXTS = ["3dmd", "qmd", "html", "ipynb"] as const;

const MARKDOWN_EXT = /\.(md|markdown|3dmd|qmd)$/i;

/** Whether a path is a Markdown note, by its extension. */
export const isMarkdownPath = (path: string): boolean => MARKDOWN_EXT.test(path);

/** A path without its Markdown extension: `Talks/Report.qmd` → `Talks/Report`. */
export const stripNoteExt = (path: string): string => {
  const out = path.replace(MARKDOWN_EXT, "");
  return out && !out.endsWith("/") ? out : path;
};

/** A note's file name without its Markdown extension: `Talks/Report.qmd` → `Report`. */
export const noteStem = (path: string): string => stripNoteExt(path.slice(path.lastIndexOf("/") + 1));

/** The extension a Markdown note shows beside its name: none for `.md`, else `qmd`, `3dmd`… */
export const noteBadge = (path: string): string | null => {
  const m = MARKDOWN_EXT.exec(path);
  return m && m[1].toLowerCase() !== "md" ? m[1].toLowerCase() : null;
};

/** The name a wikilink uses for a file, lowercased: its basename, without `.md` (other
 * extensions stay: `report.qmd`), as the core's `link_name`. */
export const linkNameOf = (path: string): string => path.slice(path.lastIndexOf("/") + 1).replace(/\.md$/i, "").toLowerCase();

/** Whether a link name (lowercase, no folder, no `.md`) finds a file among `names` (from
 * `linkNameOf`): by itself, or, when it has no extension, as `name.qmd`, `name.html`… */
export function linkNameResolves(name: string, names: Set<string>): boolean {
  if (names.has(name)) return true;
  if (name.includes(".")) return false;
  return BARE_LINK_EXTS.some((ext) => names.has(`${name}.${ext}`));
}
