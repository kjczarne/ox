// Picking a person for a task (`task:assign`, `a` in task views), and changing a task's
// assignees and estimate from anywhere: the task at the cursor in a note, or a task a view drew.

import { api } from "../../api";
import { currentPath, currentView } from "../../actions";
import { Picker } from "../../components/modals";
import { isMarkdownPath } from "../../notekind";
import { closeModal, notify, openModal } from "../../state";
import { setTaskFields, type TaskRef } from "../../taskedit";
import type { TaskFields } from "../../types";
import { personChoices, splitNames, type Choice } from "./model";

/** A pick: the name ("" for nobody), and whether to add it beside those already assigned. */
export interface Pick {
  name: string;
  add: boolean;
}

/** Ask who a task is for. `free` gives each person's free hours in the task's week, where known. */
export async function pickPerson(title: string, opts: { current?: string[]; free?: Map<string, number> } = {}): Promise<Pick | null> {
  const list = await api.peopleList().catch(() => null);
  const people = list?.people ?? [];
  const me = list?.me ?? "";
  return new Promise((resolve) => {
    let done = false;
    const finish = (p: Pick | null) => {
      if (done) return;
      done = true;
      resolve(p);
    };
    openModal(
      () => (
        <Picker<Choice>
          placeholder={title}
          source={(q) => personChoices(people, me, q, opts.free, opts.current)}
          row={(c) => ({ label: c.label, detail: c.detail, hint: c.hint, icon: c.name ? "●" : "∅" })}
          footer={<span>Enter assigns · Ctrl+Enter adds beside the others · a name not listed is written as typed</span>}
          onPick={(c, how) => {
            finish(c ? { name: c.name, add: how === "tab" && !!c.name } : null);
            closeModal();
          }}
        />
      ),
      () => finish(null),
    );
  });
}

/** The assignees after a pick. */
export function afterPick(current: string[], p: Pick): string[] {
  if (!p.name) return [];
  if (!p.add) return [p.name];
  return current.some((c) => c.toLowerCase() === p.name.toLowerCase()) ? current : [...current, p.name];
}

const TASK_LINE = /^\s*(?:>\s*)*(?:[-*+]|\d+[.)])\s+\[.\]/;

/** Change the task line at the cursor in the active note, through the editor (so its own Undo
 * takes it back). Returns false when the cursor is not on a task. */
export async function editCursorTask(fields: (raw: string) => Promise<TaskFields | null>): Promise<boolean> {
  const view = currentView();
  const path = currentPath();
  if (!view || !path || !isMarkdownPath(path)) return false;
  const line = view.state.doc.lineAt(view.state.selection.main.head);
  const text = line.text;
  if (!TASK_LINE.test(text)) return false;
  const f = await fields(text);
  if (!f) return true;
  let lines: string[];
  try {
    lines = (await api.tasksPreviewFields(text, f)).lines;
  } catch (e) {
    notify(`Task not changed: ${(e as Error).message}`, "error");
    return true;
  }
  const now = view.state.doc;
  const at = line.number <= now.lines && now.line(line.number).text === text ? now.line(line.number) : null;
  if (!at) {
    notify("The line changed: try again", "warn");
    return true;
  }
  view.dispatch({ changes: { from: at.from, to: at.to, insert: lines.join("\n") } });
  return true;
}

/** The assignees written on a task line (`[assignee:: …]` or `[assignees:: …]`). */
export function lineAssignees(raw: string): string[] {
  const m = /[[(]assignees?::\s*((?:\[\[[^\]]*\]\]|[^\])[])*?)\s*[\])]/i.exec(raw);
  return m ? splitNames(m[1]) : [];
}

/** A task a view drew, as the plugin gets it from `task:assign`'s argument. */
export type ViewTask = TaskRef & { assignees?: string[]; estimate?: string | null };

/** Assign a task: the one given (from a view), else the one at the cursor. */
export async function assignTask(t?: ViewTask, free?: Map<string, number>) {
  if (t && (t.path || t.source)) {
    const current = t.assignees ?? lineAssignees(t.raw ?? "");
    const p = await pickPerson("Who is this task for?", { current, free });
    if (!p) return;
    const names = afterPick(current, p);
    await setTaskFields(t, { assignees: names }, names.length ? `Assigned to ${names.join(", ")}` : "Unassigned");
    return;
  }
  const ok = await editCursorTask(async (raw) => {
    const current = lineAssignees(raw);
    const p = await pickPerson("Who is this task for?", { current, free });
    return p ? { assignees: afterPick(current, p) } : null;
  });
  if (!ok) notify("Put the cursor on a task (- [ ] …) first", "warn");
}
