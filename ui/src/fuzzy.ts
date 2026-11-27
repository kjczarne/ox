// Small fuzzy matcher for client-side lists (commands, outline, templates). Note search runs in
// the core (nucleo) instead.

export interface FuzzyResult {
  score: number;
  indices: number[];
}

const isWordStart = (s: string, i: number) => i === 0 || /[\s\-_/.:([]/.test(s[i - 1]) || (s[i - 1] === s[i - 1].toLowerCase() && s[i] !== s[i].toLowerCase());

/** Subsequence match with bonuses for word starts and consecutive runs. Null when no match. */
export function fuzzy(query: string, text: string): FuzzyResult | null {
  const q = query.trim().toLowerCase();
  if (!q) return { score: 0, indices: [] };
  const terms = q.split(/\s+/);
  let total = 0;
  const all: number[] = [];
  for (const term of terms) {
    const r = matchTerm(term, text);
    if (!r) return null;
    total += r.score;
    all.push(...r.indices);
  }
  return { score: total, indices: [...new Set(all)].sort((a, b) => a - b) };
}

function matchTerm(q: string, text: string): FuzzyResult | null {
  const t = text.toLowerCase();
  // Prefer a contiguous substring match when there is one.
  const sub = t.indexOf(q);
  if (sub >= 0) {
    const indices = Array.from({ length: q.length }, (_, i) => sub + i);
    return { score: 100 + q.length * 10 + (isWordStart(text, sub) ? 50 : 0) - sub, indices };
  }
  const indices: number[] = [];
  let score = 0;
  let ti = 0;
  let prev = -2;
  for (const ch of q) {
    let found = -1;
    // Look ahead for a word-start occurrence first.
    for (let j = ti; j < t.length; j++) {
      if (t[j] === ch && isWordStart(text, j)) {
        found = j;
        break;
      }
    }
    const next = t.indexOf(ch, ti);
    if (next < 0) return null;
    if (found < 0 || (next === prev + 1 && next < found)) found = next;
    score += 10;
    if (isWordStart(text, found)) score += 15;
    if (found === prev + 1) score += 12;
    score -= Math.min(found - ti, 10);
    indices.push(found);
    prev = found;
    ti = found + 1;
  }
  return { score, indices };
}

export function rank<T>(items: T[], query: string, text: (t: T) => string, boost?: (t: T) => number): { item: T; indices: number[] }[] {
  const out: { item: T; score: number; indices: number[] }[] = [];
  for (const item of items) {
    const r = fuzzy(query, text(item));
    if (r) out.push({ item, score: r.score + (boost?.(item) ?? 0), indices: r.indices });
  }
  if (query.trim()) out.sort((a, b) => b.score - a.score);
  else out.sort((a, b) => b.score - a.score);
  return out;
}
