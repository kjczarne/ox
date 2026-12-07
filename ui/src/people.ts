// People's colours and initials (proposal 9), for their lines in the blame gutter and their
// comments. Who someone is comes from Git: the core's `people.me`, commits, and `.mailmap`. This
// module only shows them. DOM-free, for the unit tests.

/** How many colours there are: `--person-1` … `--person-8` in styles.css, each stepped for the
 * light and the dark theme. */
export const PEOPLE_COLORS = 8;

/** Which of the eight colours is someone's: picked from their name, so it is the same in every
 * note and on every device. */
export function slotOf(name: string): number {
  // FNV-1a over the name's code points, lowercased.
  let h = 0x811c9dc5;
  for (const ch of name.trim().toLowerCase()) {
    h ^= ch.codePointAt(0)!;
    h = Math.imul(h, 0x01000193) >>> 0;
  }
  return h % PEOPLE_COLORS;
}

/** Someone's colour, as CSS: their own (`[people."Name"] color` in `.ox/config.toml`), else one
 * of the eight. */
export function colorOf(name: string, people?: Record<string, { color: string }> | null): string {
  const own = people?.[name]?.color;
  if (own) return own;
  return `var(--person-${slotOf(name) + 1})`;
}

/** Up to two letters for someone: the first letters of their first and last words ("Jane
 * Doe" → "JD"), else the first two of their one word ("claude-code" → "CC", "Jane" → "Ja"). */
export function initials(name: string): string {
  const words = name
    .trim()
    .split(/[\s\-_.]+/)
    .filter((w) => /\p{L}|\p{N}/u.test(w));
  if (!words.length) return "?";
  const first = (w: string) => [...w].find((c) => /\p{L}|\p{N}/u.test(c)) ?? "";
  if (words.length === 1) {
    const letters = [...words[0]].filter((c) => /\p{L}|\p{N}/u.test(c));
    return (letters[0]?.toUpperCase() ?? "") + (letters[1] ?? "");
  }
  return (first(words[0]) + first(words[words.length - 1])).toUpperCase();
}

/** The name in `Name <email>`. */
export function nameOnly(who: string): string {
  const i = who.lastIndexOf("<");
  return (i > 0 ? who.slice(0, i) : who).trim();
}
