// The deadline timeline plugin: a `timeline` code block for daily notes and a Deadlines view, and
// (P20) the task graph, with help for writing what tasks wait for.

import { currentView, openView } from "../../actions";
import { notify } from "../../state";
import { definePlugin } from "../../plugins";
import manifest from "./plugin.json";
import { renderTimelineBlock } from "./block";
import { block, depCompletions, depHover, showGraph, waitFor } from "./deps";
import { mountDeadlinesView } from "./view";

const BLOCK = "```timeline\nnot done\nwindow 3 days before, 3 weeks after\n```\n";

export const timelinePlugin = definePlugin(manifest, {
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
});
