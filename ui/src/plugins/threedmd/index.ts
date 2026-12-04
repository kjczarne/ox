// 3DMD: depth-tagged Markdown (github.com/kjczarne/3dmd). A tab shows a note at a depth: the
// content tagged deeper is hidden (view.ts). The depth is chosen per tab (saved with the
// workspace), from the depths the note uses; exports and agents read notes at a depth through
// the core (crates/ox-core/src/depth.rs).

import type { EditorView } from "@codemirror/view";
import { createAndOpen, currentView } from "../../actions";
import { api } from "../../api";
import { pickFrom } from "../../components/modals";
import { existingEditor } from "../../editor/tabeditor";
import { activeLeaf, activeTab, leafOfTab, setTab } from "../../layout";
import { pluginEnabled, type PluginSpec } from "../../plugins";
import { editorTick, fileMap, notify, setEditorTick } from "../../state";
import { draftAgentMessage } from "../agent";
import { depthChoices, depthLevels } from "./scan";
import { depthExtension, depthField, infoField, setDepth } from "./view";

const isNote = (p: string) => /\.(md|markdown|3dmd)$/i.test(p);

/** The depth a tab shows `path` at (null: all of it). */
function tabDepth(tabId: string | null, path: string): number | null {
  if (!tabId) return null;
  const t = leafOfTab(tabId)?.tabs.find((x) => x.id === tabId);
  return t?.depth?.path === path ? t.depth.depth : null;
}

/** The active tab's note and editor. */
function active(): { leafId: string; tabId: string; path: string; view: EditorView } | null {
  const leaf = activeLeaf();
  const tab = activeTab(leaf);
  const ed = tab ? existingEditor(tab.id) : undefined;
  if (!leaf || !tab?.path || !ed || !isNote(tab.path) || ed.path !== tab.path) return null;
  return { leafId: leaf.id, tabId: tab.id, path: tab.path, view: ed.view };
}

/** The depths the note's tags use. */
const usedOf = (v: EditorView): number[] => {
  const infos = v.state.field(infoField, false);
  return infos ? depthLevels(infos) : [];
};
/** The depths to offer: depth 1 (the untagged text) and those the tags use. */
const levelsOf = (v: EditorView): number[] => depthChoices(usedOf(v));

/** Show the active note at `depth` (null: all of it). */
function show(depth: number | null) {
  const a = active();
  if (!a) return notify("Open a note first", "warn");
  setTab(a.leafId, a.tabId, { depth: depth === null ? null : { path: a.path, depth } });
  a.view.dispatch({ effects: setDepth.of(depth) });
  // The status bar reads the depth from the editor: tell it.
  setEditorTick((n) => n + 1);
}

/** The active note's depths, or a notice that it has none. */
function noteLevels(): { a: NonNullable<ReturnType<typeof active>>; levels: number[]; cur: number | null } | null {
  const a = active();
  if (!a) {
    notify("Open a note first", "warn");
    return null;
  }
  const levels = levelsOf(a.view);
  if (!levels.length) {
    notify("This note has no depth tags: {d1} or {depth=1} on a line before a block, or after text", "warn");
    return null;
  }
  return { a, levels, cur: a.view.state.field(depthField, false) ?? null };
}

async function pick() {
  const n = noteLevels();
  if (!n) return;
  const untaggedOnly = !usedOf(n.a.view).includes(1);
  const labels = [
    "All of it",
    ...n.levels.map((d) => `Depth ${d}${d === n.levels[n.levels.length - 1] ? " (the most detail)" : d === 1 && untaggedOnly ? " (the untagged text only)" : ""}`),
  ];
  const choice = await pickFrom(n.cur === null ? "Show the note at a depth (now: all)" : `Show the note at a depth (now: ${n.cur})`, labels);
  if (!choice) return;
  const i = labels.indexOf(choice);
  show(i <= 0 ? null : n.levels[i - 1]);
}

function deeper() {
  const n = noteLevels();
  if (!n) return;
  if (n.cur === null) return notify("Showing all of the note already");
  const next = n.levels.find((d) => d > n.cur!);
  show(next === undefined || next === n.levels[n.levels.length - 1] ? null : next);
}

function shallower() {
  const n = noteLevels();
  if (!n) return;
  const below = n.levels.filter((d) => d < (n.cur ?? Infinity));
  // From all of it, the first step hides the deepest level.
  const target = n.cur === null ? n.levels[n.levels.length - 2] ?? n.levels[0] : below[below.length - 1];
  if (target === undefined) return notify(`Depth ${n.cur} is the shallowest this note has`);
  show(target);
}

/** Render the note at the tab's depth into a new note, and draft a request to the agent chat to
 * smooth the transitions there (spec section 5). The note itself is not changed. */
async function repair() {
  const n = noteLevels();
  if (!n) return;
  if (n.cur === null) return notify("Choose a depth first (depth:set): the repair works on the note as it reads at that depth", "warn");
  const r = await api.depthRender({ path: n.a.path, depth: n.cur });
  const stem = n.a.path.replace(/\.(md|markdown|3dmd)$/i, "");
  let target = `${stem} (depth ${n.cur}).md`;
  for (let k = 2; fileMap().has(target); k++) target = `${stem} (depth ${n.cur}, ${k}).md`;
  await createAndOpen(target, { mode: "split-right" }, `${r.text ?? ""}\n`);
  const name = target.split("/").pop()!.replace(/\.md$/i, "");
  const source = n.a.path.split("/").pop()!.replace(/\.(md|markdown|3dmd)$/i, "");
  const prompt =
    `[[${name}]] is [[${source}]] rendered at depth ${n.cur}: the deeper detail was dropped, so some transitions may now be abrupt. ` +
    "Smooth them by lightly rewriting or adding short bridging sentences. Do not add information, keep it as terse and technical as it is, and keep its Markdown. Write the result back to that note.";
  if (pluginEnabled("agent")) draftAgentMessage(prompt);
  else notify(`Made ${name}. Switch on the Agent chat plugin to have it smoothed, or edit it yourself.`);
}

export const threedmdPlugin: PluginSpec = {
  id: "threedmd",
  name: "3DMD (depth)",
  description: "Depth-tagged Markdown (3DMarkdown): show a note at a level of detail, hiding what is tagged deeper ({d2}, {sd3}…{e}); export it and let agents read it at a depth.",
  defaultEnabled: true,
  settings: [],
  activate(ctx) {
    ctx.registerEditorExtension(({ path, tabId }) => (isNote(path) ? depthExtension(tabDepth(tabId, path)) : []));
    ctx.registerCommand(
      { id: "depth:set", title: "Depth: show the note at a depth…", run: () => void pick() },
      { id: "depth:deeper", title: "Depth: show more detail", run: deeper },
      { id: "depth:shallower", title: "Depth: show less detail", run: shallower },
      { id: "depth:all", title: "Depth: show all of the note", run: () => show(null) },
      { id: "depth:repair", title: "Depth: render at this depth into a new note and smooth it with the agent", run: () => void repair().catch((e) => notify(String(e?.message ?? e), "error")) },
    );
    ctx.registerStatusItem({
      id: "threedmd",
      render() {
        editorTick();
        const a = active();
        if (!a) return null;
        const levels = levelsOf(a.view);
        if (!levels.length) return null;
        const d = a.view.state.field(depthField, false) ?? null;
        return {
          text: d === null ? "Depth: all" : `Depth: ${d} of ${levels[levels.length - 1]}`,
          title: "The level of detail shown (depth:set). Content tagged deeper is hidden.",
        };
      },
      onClick: () => void pick(),
    });
  },
};

/** The depth the active tab shows its note at (for the export dialog). */
export function activeDepth(path: string): number | null {
  const v = currentView();
  const a = active();
  return v && a?.path === path ? (v.state.field(depthField, false) ?? null) : null;
}
