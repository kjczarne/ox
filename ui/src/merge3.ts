// Three-way merge by lines, for a note changed on disk while it has unsaved edits (OX-39).
// If the disk change and the edits touch different lines (with at least one line between them),
// the disk change is applied on top of the edits; otherwise it is a conflict for the user.

export interface Hunk {
  /** Base lines [aStart, aEnd) are replaced by `lines`. */
  aStart: number;
  aEnd: number;
  lines: string[];
}

/** Line diff (Myers): the hunks that turn `a` into `b`. */
export function diffLines(a: string[], b: string[]): Hunk[] {
  const n = a.length;
  const m = b.length;
  // Trim common prefix and suffix: most edits are local.
  let pre = 0;
  while (pre < n && pre < m && a[pre] === b[pre]) pre++;
  let suf = 0;
  while (suf < n - pre && suf < m - pre && a[n - 1 - suf] === b[m - 1 - suf]) suf++;
  const A = a.slice(pre, n - suf);
  const B = b.slice(pre, m - suf);
  if (!A.length && !B.length) return [];
  if (!A.length || !B.length) return [{ aStart: pre, aEnd: pre + A.length, lines: B }];
  const N = A.length;
  const M = B.length;
  const max = N + M;
  const off = max;
  let v: Int32Array = new Int32Array(2 * max + 2);
  const trace: Int32Array[] = [];
  outer: for (let d = 0; d <= max; d++) {
    trace.push(v.slice());
    for (let k = -d; k <= d; k += 2) {
      let x = k === -d || (k !== d && v[off + k - 1] < v[off + k + 1]) ? v[off + k + 1] : v[off + k - 1] + 1;
      let y = x - k;
      while (x < N && y < M && A[x] === B[y]) {
        x++;
        y++;
      }
      v[off + k] = x;
      if (x >= N && y >= M) {
        trace.push(v.slice());
        break outer;
      }
    }
  }
  // Walk back to collect edits as (x, y) steps.
  const ops: ("=" | "-" | "+")[] = [];
  let x = N;
  let y = M;
  for (let d = trace.length - 2; d >= 0 && (x > 0 || y > 0); d--) {
    v = trace[d];
    const k = x - y;
    const prevK = k === -d || (k !== d && v[off + k - 1] < v[off + k + 1]) ? k + 1 : k - 1;
    const prevX = v[off + prevK];
    const prevY = prevX - prevK;
    while (x > prevX && y > prevY) {
      ops.push("=");
      x--;
      y--;
    }
    if (d > 0) {
      if (x === prevX) {
        ops.push("+");
        y--;
      } else {
        ops.push("-");
        x--;
      }
    }
  }
  while (x > 0 && y > 0) {
    ops.push("=");
    x--;
    y--;
  }
  ops.reverse();
  const hunks: Hunk[] = [];
  let ai = 0;
  let bi = 0;
  let cur: Hunk | null = null;
  for (const op of ops) {
    if (op === "=") {
      if (cur) hunks.push(cur);
      cur = null;
      ai++;
      bi++;
    } else {
      cur ??= { aStart: pre + ai, aEnd: pre + ai, lines: [] };
      if (op === "-") {
        ai++;
        cur.aEnd = pre + ai;
      } else {
        cur.lines.push(B[bi]);
        bi++;
      }
    }
  }
  if (cur) hunks.push(cur);
  return hunks;
}

export interface TextChange {
  from: number;
  to: number;
  insert: string;
}

/** The changes that bring `theirs` (a version of `base`) into `mine` (another version of
 * `base`), as character offsets in `mine`; or null when the two touch the same or adjacent
 * lines. Texts use "\n" line endings. */
export function merge3(base: string, mine: string, theirs: string): TextChange[] | null {
  const bl = base.split("\n");
  const ml = mine.split("\n");
  const tl = theirs.split("\n");
  const T = diffLines(bl, tl);
  const M = diffLines(bl, ml);
  for (const t of T) {
    for (const m of M) {
      if (t.aStart <= m.aEnd && m.aStart <= t.aEnd) return null;
    }
  }
  // Line starts in `mine`.
  const n = ml.length;
  const starts: number[] = [0];
  for (let i = 0; i < n - 1; i++) starts.push(starts[i] + ml[i].length + 1);
  const changes: TextChange[] = [];
  for (const t of T) {
    // Where base line t.aStart is in `mine`: shift by the edits before it.
    let shift = 0;
    for (const m of M) if (m.aEnd <= t.aStart) shift += m.lines.length - (m.aEnd - m.aStart);
    const s0 = t.aStart + shift;
    const e0 = t.aEnd + shift;
    const L = t.lines;
    if (e0 < n) {
      // Lines [s0, e0) each end with "\n": replace them with L, each ending with "\n".
      changes.push({ from: starts[s0], to: starts[e0], insert: L.map((l) => l + "\n").join("") });
    } else if (s0 === 0) {
      // Everything (no newline after the last line).
      changes.push({ from: 0, to: mine.length, insert: L.join("\n") });
    } else if (s0 >= n) {
      // After the last line.
      changes.push({ from: mine.length, to: mine.length, insert: L.length ? "\n" + L.join("\n") : "" });
    } else {
      // Lines s0 to the end: take the newline before them too.
      changes.push({ from: starts[s0] - 1, to: mine.length, insert: L.length ? "\n" + L.join("\n") : "" });
    }
  }
  return changes;
}

/** Apply non-overlapping changes (in any order) to a text. */
export function applyChanges(text: string, changes: TextChange[]): string {
  let out = text;
  for (const c of [...changes].sort((a, b) => b.from - a.from)) out = out.slice(0, c.from) + c.insert + out.slice(c.to);
  return out;
}
