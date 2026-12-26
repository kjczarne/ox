// The Team plugin (P14): who tasks are for, how long they take, and each person's
// hours. `[assignee:: …]` and `[estimate:: …]` are read by the core whether the plugin is on or
// not; the plugin adds the commands, and the settings for capacity.

import { openView } from "../../actions";
import { api } from "../../api";
import { definePlugin } from "../../plugins";
import manifest from "./plugin.json";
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

export const teamPlugin = definePlugin(manifest, {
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
});
