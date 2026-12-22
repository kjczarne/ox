// The deadline timeline plugin: a `timeline` code block for daily notes and a Deadlines view, and
// (P20) the task graph, with help for writing what tasks wait for.

import { currentView, openView } from "../../actions";
import { notify } from "../../state";
import type { PluginSpec } from "../../plugins";
import { renderTimelineBlock } from "./block";
import { block, depCompletions, depHover, showGraph, waitFor } from "./deps";
import { mountDeadlinesView } from "./view";

const BLOCK = "```timeline\nnot done\nwindow 3 days before, 3 weeks after\n```\n";

export const timelinePlugin: PluginSpec = {
  id: "timeline",
  name: "Deadline timeline",
  description: "Open tasks as bars from their start or scheduled date to their due date: a timeline block for notes and a Deadlines view, with a calendar and a graph of what each task waits for.",
  defaultEnabled: true,
  views: [{ id: "timeline", title: "Deadlines" }],
  settings: [
    { key: "days_before", type: "number", name: "Days before", desc: "Days a timeline block shows before the note's date (or today). A block's own window line wins.", default: 3, min: 0, max: 365 },
    { key: "days_after", type: "number", name: "Days after", desc: "Days shown after it. Tasks due later appear as chips under the block.", default: 21, min: 1, max: 730 },
    { key: "soon_days", type: "number", name: "Soon", desc: "Due within this many days: shown as soon.", default: 3, min: 1, max: 60, unit: "days" },
    { key: "week_days", type: "number", name: "This week", desc: "Due within this many days: shown as this week.", default: 7, min: 1, max: 120, unit: "days" },
    { key: "later_chips", type: "number", name: "Further-out chips", desc: "How many tasks due after a block's window to list under it.", default: 8, min: 0, max: 50 },
    {
      key: "bar_from",
      type: "select",
      name: "Bars start at",
      desc: "The date a bar starts from; tasks with neither date show as a point on their due date.",
      default: "earliest",
      options: [
        { value: "earliest", label: "Earlier of start and scheduled" },
        { value: "start", label: "Start date" },
        { value: "scheduled", label: "Scheduled date" },
      ],
    },
    {
      key: "query",
      type: "text",
      multiline: true,
      name: "Lines for every timeline",
      desc: "Tasks query lines added to every timeline and the Deadlines view, e.g. path does not include Archive.",
      default: "",
      placeholder: "path does not include Projects/Chores.md",
    },
    { key: "drag", type: "toggle", name: "Drag to reschedule", desc: "Drag a bar's ends to change its start or due date, or its middle to move both. Changes are written at once, with Undo.", default: true },
    { key: "arrows", type: "toggle", name: "Dependency arrows", desc: "Arrows from a task (id) to the tasks waiting for it (dependsOn). Red when one starts before the other is due.", default: true },
    { key: "dim_blocked", type: "toggle", name: "Dim blocked tasks", desc: "Fade tasks that wait for an unfinished task.", default: true },
    {
      key: "default_zoom",
      type: "select",
      name: "Deadlines view zoom",
      desc: "The zoom a new Deadlines tab starts with.",
      default: "week",
      options: [
        { value: "day", label: "Days" },
        { value: "week", label: "Weeks" },
        { value: "month", label: "Months" },
      ],
    },
  ],
  activate(ctx) {
    ctx.registerRenderer("timeline", (el, src, rctx) => renderTimelineBlock(el, src, rctx.path, ctx));
    ctx.registerView({ id: "timeline", title: "Deadlines", mount: (el, vctx) => mountDeadlinesView(el, vctx, ctx) });
    ctx.registerCompletionSource(depCompletions);
    ctx.registerEditorExtension(({ path }) => (/\.md$/i.test(path) ? depHover(path) : []));
    ctx.registerCommand(
      { id: "timeline:open", title: "Open deadlines view", run: () => openView("timeline") },
      { id: "tasks:wait-for", title: "Tasks: make this task wait for another", run: () => void waitFor() },
      { id: "tasks:block", title: "Tasks: make another task wait for this one", run: () => void block() },
      { id: "tasks:graph", title: "Tasks: show this task's graph", run: () => showGraph() },
      {
        id: "timeline:insert-block",
        title: "Insert deadline timeline block",
        run: () => {
          const v = currentView();
          if (!v) {
            notify("Open a note first", "warn");
            return;
          }
          const { from } = v.state.selection.main;
          const line = v.state.doc.lineAt(from);
          const at = line.length ? line.to : line.from;
          const insert = (line.length ? "\n\n" : "") + BLOCK;
          v.dispatch({ changes: { from: at, insert }, selection: { anchor: at + insert.length } });
          v.focus();
        },
      },
    );
  },
};
