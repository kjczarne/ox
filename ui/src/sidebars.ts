// The two sidebars. Each holds one or two sections stacked top and bottom, and each section
// holds panels as tabs (files, search, outline, the calendar…). Panels can be dragged between
// sections and sidebars; dropping one at the foot of a sidebar opens a section below. A panel
// can also go into a pane as a tab (`ox:panel:<id>`, see layout.ts), and back: it is in one
// place at a time. The arrangement is saved with the workspace.

import { createSignal, type JSX } from "solid-js";
import { createStore, produce } from "solid-js/store";
import { activeLeaf, addTab, findLeaf, markActive, moveTab, moveTabToSplit, panelOf, panelPath, panelTab, removePanelTab, selectTab, type Tab } from "./layout";
import { narrow } from "./screen";

export type Side = "left" | "right";

export interface Section {
  tabs: string[];
  active: string;
}

export interface SideState {
  open: boolean;
  width: number;
  sections: Section[];
  /** The top section's share of the height when there are two. */
  split: number;
}

export interface PanelSpec {
  id: string;
  title: string;
  render: () => JSX.Element;
  /** Where the panel goes the first time it appears. */
  home: { side: Side; section: "top" | "bottom" };
}

const DEFAULTS: Record<Side, Section[]> = {
  left: [{ tabs: ["files", "search"], active: "files" }],
  right: [{ tabs: ["outline", "backlinks", "graph", "tags"], active: "outline" }],
};

function freshSide(side: Side): SideState {
  // Without the panels that are in tabs.
  const sections = structuredClone(DEFAULTS[side])
    .map((sec) => {
      const tabs = sec.tabs.filter((t) => !panelTab(t));
      return { tabs, active: tabs.includes(sec.active) ? sec.active : (tabs[0] ?? "") };
    })
    .filter((sec) => sec.tabs.length);
  return { open: true, width: side === "left" ? 260 : 300, sections, split: 0.6 };
}

export const [sides, setSides] = createStore<Record<Side, SideState>>({ left: freshSide("left"), right: freshSide("right") });

const [panelMap, setPanelMap] = createSignal<Map<string, PanelSpec>>(new Map());
export const panels = panelMap;

export function getPanel(id: string): PanelSpec | undefined {
  return panelMap().get(id);
}

/** Where a panel is: its side and section index. */
export function locate(id: string): { side: Side; index: number } | null {
  for (const side of ["left", "right"] as Side[]) {
    const i = sides[side].sections.findIndex((s) => s.tabs.includes(id));
    if (i >= 0) return { side, index: i };
  }
  return null;
}

function place(p: PanelSpec) {
  if (locate(p.id) || panelTab(p.id)) return;
  setSides(
    produce((s) => {
      const st = s[p.home.side];
      if (p.home.section === "bottom" || !st.sections.length) {
        if (st.sections.length < 2) st.sections.push({ tabs: [p.id], active: p.id });
        else st.sections[st.sections.length - 1].tabs.push(p.id);
      } else st.sections[0].tabs.push(p.id);
    }),
  );
}

export function registerPanel(p: PanelSpec) {
  setPanelMap((m) => new Map(m).set(p.id, p));
  place(p);
}

/** A panel gone (its plugin was turned off): in a sidebar it keeps its place, hidden, for when it
 * comes back; a tab holding it closes, and it comes back in its sidebar. */
export function unregisterPanel(id: string) {
  setPanelMap((m) => {
    const n = new Map(m);
    n.delete(id);
    return n;
  });
  removePanelTab(id);
}

/** Tabs of a section that have a registered panel (a plugin's panel disappears while it is off). */
export function shownTabs(sec: Section): string[] {
  const m = panelMap();
  return sec.tabs.filter((t) => m.has(t));
}

/** The panel a section shows: its chosen tab, or the first one available. */
export function shownActive(sec: Section): string | undefined {
  const tabs = shownTabs(sec);
  return tabs.includes(sec.active) ? sec.active : tabs[0];
}

export function setOpen(side: Side, open: boolean | ((o: boolean) => boolean)) {
  setSides(side, "open", (o) => (typeof open === "function" ? open(o) : open));
}

export function setWidth(side: Side, w: number) {
  setSides(side, "width", Math.max(160, Math.min(640, w)));
}

export function setSplit(side: Side, f: number) {
  setSides(side, "split", Math.max(0.12, Math.min(0.88, f)));
}

export function selectPanel(side: Side, index: number, id: string) {
  setSides(side, "sections", index, "active", id);
}

/** Open a panel's sidebar and switch its section to it, or bring its tab forward if it is in a
 * tab. Returns where it is in the sidebars (null for a tab). */
export function showPanel(id: string): { side: Side; index: number } | null {
  const tab = panelTab(id);
  if (tab) {
    markActive(tab.leaf.id);
    selectTab(tab.leaf.id, tab.leaf.tabs.indexOf(tab.tab));
    // On a phone the drawers close to show it, as for a note.
    if (narrow()) for (const side of ["left", "right"] as Side[]) setOpen(side, false);
    return null;
  }
  const p = getPanel(id);
  if (p && !locate(id)) place(p);
  const at = locate(id);
  if (!at) return null;
  setOpen(at.side, true);
  selectPanel(at.side, at.index, id);
  return at;
}

/**
 * Move a panel. `to.index` is a section index, or the number of sections to open a new section
 * at the bottom; `to.at` is the position among that section's tabs.
 */
export function movePanel(id: string, to: { side: Side; index: number; at?: number }) {
  // Out of its tab, if it is in one.
  removePanelTab(id);
  setSides(
    produce((s) => {
      let fromSide: Side | null = null;
      let fromIndex = -1;
      for (const side of ["left", "right"] as Side[]) {
        const i = s[side].sections.findIndex((sec) => sec.tabs.includes(id));
        if (i >= 0) {
          fromSide = side;
          fromIndex = i;
        }
      }
      const target = s[to.side];
      // Dropping a section's only panel on a new section of the same sidebar: nothing to do.
      if (fromSide === to.side && to.index >= target.sections.length && target.sections[fromIndex]?.tabs.length === 1) return;
      let index = to.index;
      let at = to.at;
      if (fromSide) {
        const from = s[fromSide].sections[fromIndex];
        const old = from.tabs.indexOf(id);
        from.tabs.splice(old, 1);
        if (fromSide === to.side && fromIndex === index && at != null && old < at) at--;
        if (from.active === id) from.active = from.tabs[Math.max(0, old - 1)] ?? "";
        if (!from.tabs.length) {
          s[fromSide].sections.splice(fromIndex, 1);
          if (fromSide === to.side && fromIndex < index) index--;
        }
      }
      if (index >= target.sections.length) {
        target.sections.push({ tabs: [id], active: id });
      } else {
        const sec = target.sections[index];
        sec.tabs.splice(at == null ? sec.tabs.length : Math.max(0, Math.min(at, sec.tabs.length)), 0, id);
        sec.active = id;
      }
      // Two sections at most: a third merges into the bottom one.
      while (target.sections.length > 2) {
        const extra = target.sections.pop()!;
        const bottom = target.sections[1];
        bottom.tabs.push(...extra.tabs);
        bottom.active = id;
      }
      target.open = true;
    }),
  );
}

/** Take a panel out of the sidebars (its section closes if it was the last panel there). */
function takeFromSides(id: string) {
  setSides(
    produce((s) => {
      for (const side of ["left", "right"] as Side[]) {
        const i = s[side].sections.findIndex((sec) => sec.tabs.includes(id));
        if (i < 0) continue;
        const sec = s[side].sections[i];
        const old = sec.tabs.indexOf(id);
        sec.tabs.splice(old, 1);
        if (sec.active === id) sec.active = sec.tabs[Math.max(0, old - 1)] ?? "";
        if (!sec.tabs.length) s[side].sections.splice(i, 1);
      }
    }),
  );
}

/**
 * Move a panel into pane `leafId` as a tab, before tab `at` (default: after the active tab), and
 * show it. A panel already in a tab moves to there. Returns the tab, or null for an unknown
 * panel or pane.
 */
export function movePanelToTab(id: string, leafId: string, at?: number): Tab | null {
  const leaf = findLeaf(leafId);
  if (!getPanel(id) || !leaf) return null;
  const was = panelTab(id);
  if (was) {
    moveTab(was.tab.id, leafId, at ?? leaf.tabs.length);
    return panelTab(id)?.tab ?? null;
  }
  takeFromSides(id);
  const tab = addTab(leafId, panelPath(id), at);
  markActive(leafId);
  return panelTab(id)?.tab ?? tab;
}

/** Move a panel into a new pane on one side of pane `leafId` (into the pane itself if it is empty). */
export function movePanelToSplit(id: string, leafId: string, side: "left" | "right" | "top" | "bottom"): Tab | null {
  const leaf = findLeaf(leafId);
  if (!leaf) return null;
  const empty = !leaf.tabs.length;
  const tab = movePanelToTab(id, leafId, leaf.tabs.length);
  if (tab && !empty) moveTabToSplit(tab.id, leafId, side);
  return tab;
}

/** Send a panel in a tab back to a sidebar, where it first appears, and show it there. Returns
 * whether it was in a tab. */
export function movePanelToSidebar(id: string): boolean {
  if (!removePanelTab(id)) return false;
  const p = getPanel(id);
  if (p) {
    place(p);
    showPanel(id);
  }
  return true;
}

/** Panels the sidebars hold that could go into a tab (registered ones), in sidebar order. */
export function sidebarPanels(): PanelSpec[] {
  const m = panelMap();
  return (["left", "right"] as Side[]).flatMap((side) => sides[side].sections.flatMap((sec) => sec.tabs.map((t) => m.get(t)).filter((p): p is PanelSpec => !!p)));
}

/** The panel the active tab holds, if it holds one. */
export function activePanelTab(): string | null {
  const leaf = activeLeaf();
  return panelOf(leaf?.tabs[leaf.active]?.path);
}

// Dragging a panel tab (HTML drag and drop does not expose the payload during dragover).
export const [draggingPanel, setDraggingPanel] = createSignal<string | null>(null);

// Saving and restoring

export function sideSnapshot(side: Side) {
  const s = sides[side];
  return { open: s.open, width: s.width, split: s.split, sections: s.sections.map((sec) => ({ tabs: [...sec.tabs], active: sec.active })) };
}

const OLD_LEFT: Record<string, string> = { files: "files", search: "search" };
const OLD_RIGHT: Record<string, string> = { outline: "outline", backlinks: "backlinks", graph: "graph", tags: "tags" };

/** Restore a sidebar from a saved workspace (also the older form with one `tab`). */
export function restoreSide(side: Side, saved: any) {
  if (!saved || typeof saved !== "object") return;
  const st: SideState = freshSide(side);
  st.open = saved.open !== false;
  if (typeof saved.width === "number") st.width = Math.max(160, Math.min(640, saved.width));
  if (typeof saved.split === "number") st.split = Math.max(0.12, Math.min(0.88, saved.split));
  if (Array.isArray(saved.sections)) {
    const seen = new Set<string>();
    st.sections = saved.sections
      .slice(0, 2)
      .map((sec: any) => {
        // A panel the restored layout shows in a tab is not in a sidebar too.
        const tabs = (Array.isArray(sec?.tabs) ? sec.tabs : []).filter((t: unknown): t is string => typeof t === "string" && !seen.has(t) && !panelTab(t));
        tabs.forEach((t: string) => seen.add(t));
        return { tabs, active: typeof sec?.active === "string" ? sec.active : tabs[0] ?? "" };
      })
      .filter((sec: Section) => sec.tabs.length);
  } else if (typeof saved.tab === "string") {
    const known = side === "left" ? OLD_LEFT : OLD_RIGHT;
    if (known[saved.tab] && st.sections[0]?.tabs.includes(known[saved.tab])) st.sections[0].active = known[saved.tab];
  }
  setSides(side, st);
}

/** After both sidebars are restored: panels that were placed nowhere (in no sidebar and no tab)
 * go to their home. */
export function placeMissing() {
  for (const p of panelMap().values()) place(p);
}

/** Put both sidebars back to the default arrangement (panels keep their homes). Panels in tabs
 * stay there. */
export function resetSides() {
  setSides({ left: freshSide("left"), right: freshSide("right") });
  placeMissing();
}
