// The deadline timeline plugin: a `timeline` code block for daily notes and a Deadlines view, and
// (P20) the task graph, with help for writing what tasks wait for; (P25) the calendar, with
// commands for events.

import { currentView, openView } from "../../actions";
import { notify } from "../../state";
import { definePlugin } from "../../plugins";
import manifest from "./plugin.json";
import { renderTimelineBlock } from "./block";
import { block, depCompletions, depHover, showGraph, waitFor } from "./deps";
import { SPANS } from "./calendar-model";
import { addSections, eventFromHeading, eventToNote, meetingCompletions, takeNotes } from "./eventcmds";
import { addCalendar, editCalendar, exportIcs, fromSubscription, importIcs, keepFetching, refreshCalendars } from "./calendars";
import { mountDeadlinesView, showCalendar } from "./view";

const BLOCK = "```timeline\nnot done\nwindow 3 days before, 3 weeks after\n```\n";

export const timelinePlugin = definePlugin(manifest, {
  activate(ctx) {
    ctx.registerRenderer("timeline", (el, src, rctx) => renderTimelineBlock(el, src, rctx.path, ctx));
    ctx.registerView({ id: "timeline", title: "Deadlines", mount: (el, vctx) => mountDeadlinesView(el, vctx, ctx) });
    keepFetching(ctx);
    ctx.registerCompletionSource(depCompletions);
    ctx.registerCompletionSource(meetingCompletions);
    ctx.registerEditorExtension(({ path }) => (/\.md$/i.test(path) ? depHover(path) : []));
    ctx.registerCommand(
      { id: "timeline:open", title: "Open deadlines view", run: () => openView("timeline") },
      { id: "timeline:calendar", title: "Open calendar", run: () => showCalendar() },
      ...SPANS.map(([span, label]) => ({ id: `timeline:calendar-${span}`, title: `Open calendar: ${label.toLowerCase()}`, run: () => showCalendar(span) })),
      { id: "events:to-note", title: "Events: make this event a note", run: () => eventToNote() },
      { id: "events:from-heading", title: "Events: make this section an event", run: () => eventFromHeading() },
      { id: "events:take-notes", title: "Events: take notes on a meeting", run: () => takeNotes() },
      { id: "events:add-sections", title: "Events: add headings for the day's meetings", run: () => addSections() },
      { id: "events:from-subscription", title: "Events: make a note from a subscribed meeting", run: () => fromSubscription() },
      { id: "events:import-ics", title: "Events: import an .ics file…", run: () => importIcs() },
      { id: "events:export-ics", title: "Events: export to an .ics file", run: () => exportIcs() },
      { id: "calendars:add", title: "Calendars: add one from Outlook, Google or another address…", run: () => addCalendar() },
      { id: "calendars:edit", title: "Calendars: change or take out a subscribed one…", run: () => editCalendar() },
      { id: "calendars:refresh", title: "Calendars: fetch the subscribed ones now", run: () => refreshCalendars() },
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
