// The Team plugin (proposal 14): who tasks are for, how long they take, and each person's
// hours. `[assignee:: …]` and `[estimate:: …]` are read by the core whether the plugin is on or
// not; the plugin adds the commands, and the settings for capacity.

import { openView } from "../../actions";
import { api } from "../../api";
import type { PluginSpec } from "../../plugins";
import { notify } from "../../state";
import { assignTask, editCursorTask, type ViewTask } from "./people";
import { promptModal } from "../../components/modals";
import { setTaskFields } from "../../taskedit";
import { parseHours } from "./model";
import { mountTeam } from "./view";

/** Each person's free hours this week, for the assign picker (none when it cannot tell). */
async function freeHours(): Promise<Map<string, number> | undefined> {
  try {
    return new Map(Object.entries((await api.teamFree()).free));
  } catch {
    return undefined;
  }
}

const ESTIMATE_HINT = "4h, 90m, 1.5d, 1d 2h; empty removes it";

/** Ask for an estimate; null when cancelled, "" to remove it. */
async function askEstimate(current: string, dayHours: number): Promise<string | null> {
  const v = await promptModal({ title: `Estimate (${ESTIMATE_HINT})`, value: current, placeholder: "4h" });
  if (v === null) return null;
  if (v.trim() && parseHours(v, dayHours) == null) {
    notify(`Not an estimate: ${v} (try ${ESTIMATE_HINT})`, "warn");
    return null;
  }
  return v.trim();
}

export const teamPlugin: PluginSpec = {
  id: "team",
  name: "Team",
  description: "Who tasks are for ([assignee:: …]), how long they take ([estimate:: 4h]), and each person's hours a week: a Team tab with everyone's load, a forecast and triage.",
  defaultEnabled: true,
  views: [{ id: "team", title: "Team" }],
  settings: [
    { key: "capacity", type: "text", name: "Hours a week", desc: "For someone whose entry under People gives none, such as 30h.", default: "30h", placeholder: "30h" },
    { key: "day_hours", type: "number", name: "Hours in a day", desc: "For estimates in days (1.5d).", default: 8, min: 1, max: 24, unit: "h" },
    { key: "work_days", type: "text", name: "Work days", desc: "The days people work: mon tue wed thu fri, or a range, mon-fri.", default: "mon tue wed thu fri" },
    { key: "default_estimate", type: "text", name: "Estimate for tasks without one", desc: "What a task without an estimate counts in a person's load. Such tasks are listed in Triage, and every load says how many there are.", default: "2h" },
    { key: "my_work", type: "text", multiline: true, name: "My work", desc: "A Tasks query whose tasks count as mine as well as those assigned to me (a work board, say).", default: "", placeholder: "path includes Work\nnot done" },
    { key: "team", type: "text", name: "Team shown first", desc: "The team the Team tab opens on (a team named in People); empty: everyone.", default: "" },
    { key: "delegated", type: "text", name: "Delegated list", desc: "Moving a Kanban card into a list of this name asks who it is for.", default: "Delegated" },
  ],
  activate(ctx) {
    ctx.registerView({ id: "team", title: "Team", mount: (el, vctx) => mountTeam(el, vctx, ctx) });
    ctx.registerCommand(
      { id: "team:open", title: "Open the Team tab", run: () => openView("team") },
      { id: "task:assign", title: "Assign this task to someone", run: async (t?: ViewTask) => void assignTask(t, await freeHours()) },
      {
        id: "task:estimate",
        title: "Set this task's estimate",
        run: async (t?: ViewTask) => {
          const dayHours = ctx.settings().day_hours ?? 8;
          if (t && (t.path || t.source)) {
            const v = await askEstimate(t.estimate ?? "", dayHours);
            if (v !== null) await setTaskFields(t, { estimate: v || null }, v ? `Estimate ${v}` : "Estimate removed");
            return;
          }
          const ok = await editCursorTask(async (raw) => {
            const cur = /[[(]estimate::\s*([^\])]*?)\s*[\])]/i.exec(raw)?.[1] ?? "";
            const v = await askEstimate(cur, dayHours);
            return v === null ? null : { estimate: v || null };
          });
          if (!ok) notify("Put the cursor on a task (- [ ] …) first", "warn");
        },
      },
    );
  },
};
