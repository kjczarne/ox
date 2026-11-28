// Toggle checkbox (Ctrl+L, as Obsidian's "Toggle checkbox status"): a line becomes a task, a
// list item gets a checkbox, and a task is completed or reopened the way clicking its checkbox
// does (by the core, with the done date and the next occurrence of a recurring task). Kept free
// of the editor and the API so it can be unit tested (test/unit/editor.test.ts).

// Indentation and blockquote markers in front of a line's content.
const LEAD = /^(?:[ \t]*>)*[ \t]*/;
const ITEM = /^((?:[ \t]*>)*[ \t]*)([-*+]|\d+[.)])([ \t]+)/;
const TASK = /^((?:[ \t]*>)*[ \t]*)([-*+]|\d+[.)])[ \t]+\[.\]/;

export type ChecklistAction = { kind: "toggle" } | { kind: "insert"; at: number; text: string };

/** What toggling the checkbox does to a line. */
export function checklistAction(line: string): ChecklistAction {
  if (TASK.test(line)) return { kind: "toggle" };
  const item = ITEM.exec(line);
  if (item) return { kind: "insert", at: item[0].length, text: "[ ] " };
  return { kind: "insert", at: LEAD.exec(line)![0].length, text: "- [ ] " };
}

export interface Change {
  from: number;
  to: number;
  insert: string;
}

/** Changes that turn line `a` (at `from`) into `b`, touching as little as they can: a common
 * prefix and suffix are kept, and a single changed character (a checkbox's status) is replaced
 * on its own when the texts agree again after it. A task's toggle changes its status and adds
 * or removes a done date, so a cursor in the task's text stays where it is. */
export function lineChanges(from: number, a: string, b: string): Change[] {
  let p = 0;
  while (p < a.length && p < b.length && a[p] === b[p]) p++;
  if (p === a.length && p === b.length) return [];
  if (p < a.length && p < b.length && a.length > p + 1 && b.length > p + 1 && a[p + 1] === b[p + 1]) {
    return [{ from: from + p, to: from + p + 1, insert: b[p] }, ...lineChanges(from + p + 1, a.slice(p + 1), b.slice(p + 1))];
  }
  let s = 0;
  while (s < a.length - p && s < b.length - p && a[a.length - 1 - s] === b[b.length - 1 - s]) s++;
  return [{ from: from + p, to: from + a.length - s, insert: b.slice(p, b.length - s) }];
}
