// Pane layout: a tree of splits whose leaves are panes holding tabs. A pinned pane is never
// the target of navigation; notes opened from it go to another pane. A zoomed pane fills the
// workspace, as tmux zooms one, while the others keep their places, hidden. A tab can also hold
// a sidebar panel (the path `ox:panel:<id>`): such a tab does not close, nor does its pane, and
// no note is opened over it.

import { createSignal } from "solid-js";
import { createStore, produce } from "solid-js/store";
import { narrow } from "./screen";

export interface Tab {
  id: string;
  path: string | null;
  back: string[];
  fwd: string[];
  /** Markdown: live preview (default), source or reading. HTML: rendered (default) or source. */
  mode?: "rendered" | "source" | "live" | "reading";
  /** A plugin view's own state (zoom, filters…), saved with the workspace. */
  view?: Record<string, unknown>;
  /** 3DMD: the depth a note is shown at in this tab (absent, or for another note: all of it). */
  depth?: { path: string; depth: number } | null;
}

export interface Leaf {
  type: "leaf";
  id: string;
  tabs: Tab[];
  active: number;
  pinned: boolean;
}

export interface Split {
  type: "split";
  id: string;
  dir: "row" | "column";
  children: LayoutNode[];
  sizes: number[];
}

export type LayoutNode = Leaf | Split;

let counter = 0;
export const uid = (prefix: string) => `${prefix}${Date.now().toString(36)}${(counter++).toString(36)}`;

export function newTab(path: string | null = null): Tab {
  return { id: uid("t"), path, back: [], fwd: [] };
}

export function newLeaf(tabs: Tab[] = [], pinned = false): Leaf {
  return { type: "leaf", id: uid("l"), tabs, active: Math.max(0, tabs.length - 1), pinned };
}

/** The path of a tab that holds sidebar panel `id`. */
export const PANEL_PREFIX = "ox:panel:";

export function panelPath(id: string): string {
  return PANEL_PREFIX + id;
}

/** The panel a tab's path holds, or null for any other tab. */
export function panelOf(path: string | null | undefined): string | null {
  return path?.startsWith(PANEL_PREFIX) ? path.slice(PANEL_PREFIX.length) : null;
}

export const [layout, setLayout] = createStore<{ root: LayoutNode }>({ root: newLeaf() });
export const [activeLeafId, setActiveLeafId] = createSignal<string>("");
let lastUnpinned = "";
const [zoomId, setZoomId] = createSignal<string | null>(null);

export function leaves(node: LayoutNode = layout.root): Leaf[] {
  return node.type === "leaf" ? [node] : node.children.flatMap((c) => leaves(c));
}

export function findLeaf(id: string, node: LayoutNode = layout.root): Leaf | undefined {
  return leaves(node).find((l) => l.id === id);
}

export function leafOfTab(tabId: string): Leaf | undefined {
  return leaves().find((l) => l.tabs.some((t) => t.id === tabId));
}

/** The tab that holds panel `id`, and its pane. */
export function panelTab(id: string): { leaf: Leaf; tab: Tab } | null {
  const path = panelPath(id);
  for (const leaf of leaves()) {
    const tab = leaf.tabs.find((t) => t.path === path);
    if (tab) return { leaf, tab };
  }
  return null;
}

/** The panels a pane holds in its tabs. */
export function panelsIn(leaf: Leaf): string[] {
  return leaf.tabs.map((t) => panelOf(t.path)).filter((id): id is string => !!id);
}

function findIn(node: LayoutNode, id: string): LayoutNode | undefined {
  if (node.id === id) return node;
  if (node.type === "split") for (const c of node.children) {
    const f = findIn(c, id);
    if (f) return f;
  }
  return undefined;
}

function parentOf(node: LayoutNode, id: string): { parent: Split; index: number } | null {
  if (node.type !== "split") return null;
  const index = node.children.findIndex((c) => c.id === id);
  if (index >= 0) return { parent: node, index };
  for (const c of node.children) {
    const r = parentOf(c, id);
    if (r) return r;
  }
  return null;
}

export function activeLeaf(): Leaf | undefined {
  return findLeaf(activeLeafId()) ?? leaves()[0];
}

export function activeTab(leaf = activeLeaf()): Tab | undefined {
  return leaf?.tabs[leaf.active];
}

export function markActive(leafId: string) {
  // Another pane coming forward ends a zoom, as moving to another pane does in tmux.
  if (zoomId() && zoomId() !== leafId) setZoomId(null);
  setActiveLeafId(leafId);
  const l = findLeaf(leafId);
  if (l && !l.pinned) lastUnpinned = leafId;
  noteSeen();
}

// The tab last active that is not a panel's: "the note" for panels while a panel tab is active.
let lastNoteTab: string | null = null;

function noteSeen() {
  const t = activeTab();
  if (t && !panelOf(t.path)) lastNoteTab = t.id;
}

/**
 * The tab panels show things about: the active tab, or, while a panel's own tab is active, the
 * tab that was active before it (if it is still open), else one another pane shows. So an
 * outline in a tab beside a note keeps showing that note.
 */
export function noteTab(): Tab | undefined {
  const cur = activeTab();
  if (!panelOf(cur?.path)) return cur;
  const last = lastNoteTab ? leafOfTab(lastNoteTab)?.tabs.find((t) => t.id === lastNoteTab) : undefined;
  if (last) return last;
  for (const l of leaves()) {
    const t = l.tabs[l.active];
    if (t && !panelOf(t.path)) return t;
  }
  return undefined;
}

/** The zoomed pane: it fills the workspace and the other panes are hidden. Only ever the
 * active pane, and only while there is another pane to hide. */
export function zoomedLeafId(): string | null {
  const id = zoomId();
  return id && leaves().length > 1 && findLeaf(id) ? id : null;
}

/** Zoom pane `leafId` (making it the active pane), or show the whole layout again (null). */
export function setZoom(leafId: string | null) {
  if (leafId) markActive(leafId);
  setZoomId(leafId);
}

/** Zoom a pane, or unzoom it if it is zoomed. Returns whether it is zoomed now; a lone pane
 * has nothing to hide, so it isn't. */
export function toggleZoom(leafId: string): boolean {
  if (zoomedLeafId() === leafId) {
    setZoom(null);
    return false;
  }
  if (leaves().length < 2 || !findLeaf(leafId)) return false;
  setZoom(leafId);
  return true;
}

/** The pane that navigation should open notes in. A pinned pane keeps its note, but an empty
 * tab in it (a new tab) takes the next note. */
export function navTarget(): { leafId: string; created: boolean } {
  const act = activeLeaf();
  // A phone has one pane: notes open in it, pinned or not, and never in a new split.
  if (narrow() && act) return { leafId: act.id, created: false };
  // A pane showing a panel keeps it, as a pinned pane keeps its note.
  const onPanel = (l: Leaf) => !!panelOf(activeTab(l)?.path);
  if (act && !onPanel(act) && (!act.pinned || !activeTab(act)?.path)) return { leafId: act.id, created: false };
  const other = (l: Leaf | undefined): l is Leaf => !!l && l.id !== act?.id && !l.pinned;
  const last = findLeaf(lastUnpinned);
  if (other(last) && !onPanel(last)) return { leafId: last.id, created: false };
  const any = leaves().find((l) => other(l) && !onPanel(l)) ?? (other(last) ? last : leaves().find(other));
  if (any) return { leafId: any.id, created: false };
  // The active pane shows a panel and no other pane takes notes: a new tab beside the panel.
  if (act && !act.pinned) return { leafId: act.id, created: false };
  const leaf = splitLeaf(act!.id, "row", null);
  return { leafId: leaf.id, created: true };
}

function mutate(fn: (root: { root: LayoutNode }) => void) {
  setLayout(produce(fn));
  noteSeen();
}

export function setTab(leafId: string, tabId: string, patch: Partial<Tab>) {
  mutate((s) => {
    const leaf = findIn(s.root, leafId) as Leaf | undefined;
    const tab = leaf?.tabs.find((t) => t.id === tabId);
    if (tab) Object.assign(tab, patch);
  });
}

/** Point a tab at a new path, recording history. */
export function navigateTab(leafId: string, tabId: string, path: string, record = true) {
  mutate((s) => {
    const leaf = findIn(s.root, leafId) as Leaf | undefined;
    const tab = leaf?.tabs.find((t) => t.id === tabId);
    if (!tab || tab.path === path) return;
    if (record && tab.path) {
      tab.back.push(tab.path);
      if (tab.back.length > 100) tab.back.shift();
      tab.fwd = [];
    }
    tab.path = path;
    tab.mode = undefined;
    tab.view = undefined;
  });
}

export function historyStep(leafId: string, tabId: string, dir: -1 | 1): string | null {
  let target: string | null = null;
  mutate((s) => {
    const leaf = findIn(s.root, leafId) as Leaf | undefined;
    const tab = leaf?.tabs.find((t) => t.id === tabId);
    if (!tab) return;
    const from = dir < 0 ? tab.back : tab.fwd;
    const to = dir < 0 ? tab.fwd : tab.back;
    const next = from.pop();
    if (!next) return;
    if (tab.path) to.push(tab.path);
    tab.path = next;
    tab.mode = undefined;
    target = next;
  });
  return target;
}

export function addTab(leafId: string, path: string | null, index?: number, view?: Record<string, unknown>): Tab {
  const tab = newTab(path);
  if (view) tab.view = view;
  mutate((s) => {
    const leaf = findIn(s.root, leafId) as Leaf | undefined;
    if (!leaf) return;
    const at = index ?? leaf.active + 1;
    leaf.tabs.splice(Math.min(at, leaf.tabs.length), 0, tab);
    leaf.active = leaf.tabs.findIndex((t) => t.id === tab.id);
  });
  return tab;
}

export function selectTab(leafId: string, index: number) {
  mutate((s) => {
    const leaf = findIn(s.root, leafId) as Leaf | undefined;
    if (leaf && leaf.tabs.length) leaf.active = ((index % leaf.tabs.length) + leaf.tabs.length) % leaf.tabs.length;
  });
}

/** A closed tab, kept so `tab:reopen` can bring it back: what it showed, and where it was. */
export interface ClosedTab {
  tab: Omit<Tab, "id">;
  leafId: string;
  index: number;
}

/** Closed tabs, the last closed last. */
const closedTabs: ClosedTab[] = [];
const CLOSED_KEPT = 30;

function rememberClosed(leaf: Leaf, tabIds: readonly string[]) {
  // Several tabs are kept as if closed one by one from the left: each one's place is among the
  // tabs still open then, so reopening them, last first, puts them back in their order.
  let gone = 0;
  leaf.tabs.forEach((t, index) => {
    if (!tabIds.includes(t.id)) return;
    gone++;
    // An empty tab has nothing to bring back.
    if (!t.path) return;
    const { id: _, ...tab } = JSON.parse(JSON.stringify(t)) as Tab;
    closedTabs.push({ tab, leafId: leaf.id, index: index - gone + 1 });
  });
  closedTabs.splice(0, Math.max(0, closedTabs.length - CLOSED_KEPT));
}

/** Bring back the last closed tab that `ok` accepts (any it refuses on the way are dropped): in
 * its pane at its place if the pane is still there, else in `elsewhere`. It is shown, with its
 * history, mode and view as they were. null if there is none. */
export function reopenClosedTab(ok: (path: string) => boolean, elsewhere: () => string): { leafId: string; tab: Tab } | null {
  for (let c = closedTabs.pop(); c; c = closedTabs.pop()) {
    if (!c.tab.path || !ok(c.tab.path)) continue;
    const home = findLeaf(c.leafId);
    const leafId = home ? home.id : elsewhere();
    const tab: Tab = { ...c.tab, id: uid("t") };
    mutate((s) => {
      const leaf = findIn(s.root, leafId) as Leaf | undefined;
      if (!leaf) return;
      const at = home ? Math.min(c!.index, leaf.tabs.length) : leaf.active + 1;
      leaf.tabs.splice(Math.min(at, leaf.tabs.length), 0, tab);
      leaf.active = leaf.tabs.findIndex((t) => t.id === tab.id);
    });
    const placed = findLeaf(leafId)?.tabs.find((t) => t.id === tab.id);
    if (placed) return { leafId, tab: placed };
  }
  return null;
}

/** Remove a tab; an emptied pane closes unless it is the last one. Returns removed tab IDs. A
 * panel's tab does not close: nothing is removed. */
export function closeTab(leafId: string, tabId: string): string[] {
  const leaf = findLeaf(leafId);
  if (!leaf) return [];
  if (panelOf(leaf.tabs.find((t) => t.id === tabId)?.path)) return [];
  if (leaf.tabs.length <= 1 && leaves().length > 1) {
    return closeLeaf(leafId);
  }
  rememberClosed(leaf, [tabId]);
  mutate((s) => {
    const l = findIn(s.root, leafId) as Leaf;
    const i = l.tabs.findIndex((t) => t.id === tabId);
    if (i < 0) return;
    l.tabs.splice(i, 1);
    if (l.active >= l.tabs.length) l.active = Math.max(0, l.tabs.length - 1);
    else if (i < l.active) l.active--;
  });
  return [tabId];
}

/** Close every tab of a pane but the active one and panels' tabs. Returns removed tab IDs. */
export function closeOtherTabs(leafId: string): string[] {
  const leaf = findLeaf(leafId);
  if (!leaf) return [];
  const keep = leaf.tabs[leaf.active]?.id;
  const removed = leaf.tabs.filter((t) => t.id !== keep && !panelOf(t.path)).map((t) => t.id);
  rememberClosed(leaf, removed);
  mutate((s) => {
    const l = findIn(s.root, leafId) as Leaf;
    l.tabs = l.tabs.filter((t) => !removed.includes(t.id));
    l.active = Math.max(0, l.tabs.findIndex((t) => t.id === keep));
  });
  return removed;
}

/** Split a pane, putting a new pane (with `path`, if given) after it. */
export function splitLeaf(leafId: string, dir: "row" | "column", path: string | null): Leaf {
  // A new pane must be seen: a split ends a zoom, as in tmux.
  setZoomId(null);
  const fresh = newLeaf(path ? [newTab(path)] : []);
  mutate((s) => {
    const target = findIn(s.root, leafId);
    if (!target) return;
    const p = parentOf(s.root, leafId);
    if (p && p.parent.dir === dir) {
      const share = p.parent.sizes[p.index] / 2;
      p.parent.sizes[p.index] = share;
      p.parent.children.splice(p.index + 1, 0, fresh);
      p.parent.sizes.splice(p.index + 1, 0, share);
      return;
    }
    const split: Split = { type: "split", id: uid("s"), dir, children: [target, fresh], sizes: [1, 1] };
    if (!p) s.root = split;
    else p.parent.children[p.index] = split;
  });
  return findLeaf(fresh.id)!;
}

/** Close a pane and every tab in it. Returns the removed tab IDs. A pane that holds a panel's
 * tab stays as it is (see `panelsIn`). */
export function closeLeaf(leafId: string): string[] {
  const leaf = findLeaf(leafId);
  if (!leaf || panelsIn(leaf).length) return [];
  if (zoomId() === leafId) setZoomId(null);
  const removed = leaf.tabs.map((t) => t.id);
  rememberClosed(leaf, removed);
  if (leaves().length <= 1) {
    mutate((s) => {
      const l = s.root as Leaf;
      l.tabs = [];
      l.active = 0;
      l.pinned = false;
    });
    return removed;
  }
  mutate((s) => {
    const p = parentOf(s.root, leafId);
    if (!p) return;
    p.parent.children.splice(p.index, 1);
    p.parent.sizes.splice(p.index, 1);
    if (p.parent.children.length === 1) {
      const only = p.parent.children[0];
      const gp = parentOf(s.root, p.parent.id);
      if (!gp) s.root = only;
      else gp.parent.children[gp.index] = only;
    }
  });
  if (activeLeafId() === leafId) markActive(leaves()[0].id);
  return removed;
}

/** Take panel `id`'s tab out of the layout: the panel went back to a sidebar, or its plugin was
 * turned off. A pane left empty closes, unless it is the last. Returns whether there was one. */
export function removePanelTab(id: string): boolean {
  const at = panelTab(id);
  if (!at) return false;
  mutate((s) => {
    const l = findIn(s.root, at.leaf.id) as Leaf;
    const i = l.tabs.findIndex((t) => t.id === at.tab.id);
    if (i < 0) return;
    l.tabs.splice(i, 1);
    if (l.active >= l.tabs.length) l.active = Math.max(0, l.tabs.length - 1);
    else if (i < l.active) l.active--;
  });
  if (!findLeaf(at.leaf.id)?.tabs.length && leaves().length > 1) closeLeaf(at.leaf.id);
  return true;
}

/**
 * Move a tab (keeping its editor, history and view state) to position `index` of pane
 * `toLeafId`. A pane left empty closes. Returns false if nothing moved.
 */
export function moveTab(tabId: string, toLeafId: string, index: number): boolean {
  const from = leafOfTab(tabId);
  const to = findLeaf(toLeafId);
  if (!from || !to) return false;
  const old = from.tabs.findIndex((t) => t.id === tabId);
  let at = Math.max(0, Math.min(index, to.tabs.length));
  if (from.id === to.id) {
    if (at > old) at--;
    if (at === old) return false;
  }
  mutate((s) => {
    const src = findIn(s.root, from.id) as Leaf;
    const dst = findIn(s.root, to.id) as Leaf;
    const i = src.tabs.findIndex((t) => t.id === tabId);
    const [tab] = src.tabs.splice(i, 1);
    if (src !== dst) {
      if (src.active >= src.tabs.length) src.active = Math.max(0, src.tabs.length - 1);
      else if (i < src.active) src.active--;
    }
    dst.tabs.splice(at, 0, tab);
    dst.active = at;
  });
  if (from.id !== to.id && !findLeaf(from.id)?.tabs.length) closeLeaf(from.id);
  markActive(to.id);
  return true;
}

/**
 * Move a tab into a new pane on one side of pane `targetId`, splitting it in half. Returns the
 * new pane, or null when there is nothing to split (the tab is the target's only tab).
 */
export function moveTabToSplit(tabId: string, targetId: string, side: "left" | "right" | "top" | "bottom"): Leaf | null {
  const from = leafOfTab(tabId);
  const target = findLeaf(targetId);
  if (!from || !target) return null;
  if (from.id === target.id && from.tabs.length <= 1) return null;
  setZoomId(null);
  const dir = side === "left" || side === "right" ? "row" : "column";
  const before = side === "left" || side === "top";
  const fresh = newLeaf([]);
  mutate((s) => {
    const src = findIn(s.root, from.id) as Leaf;
    const i = src.tabs.findIndex((t) => t.id === tabId);
    const [tab] = src.tabs.splice(i, 1);
    if (src.active >= src.tabs.length) src.active = Math.max(0, src.tabs.length - 1);
    else if (i < src.active) src.active--;
    fresh.tabs.push(tab);
    const node = findIn(s.root, targetId)!;
    const p = parentOf(s.root, targetId);
    if (p && p.parent.dir === dir) {
      // Halve the target's share between the two.
      const share = p.parent.sizes[p.index] / 2;
      p.parent.sizes[p.index] = share;
      const at = before ? p.index : p.index + 1;
      p.parent.children.splice(at, 0, fresh);
      p.parent.sizes.splice(at, 0, share);
      return;
    }
    const split: Split = { type: "split", id: uid("s"), dir, children: before ? [fresh, node] : [node, fresh], sizes: [1, 1] };
    if (!p) s.root = split;
    else p.parent.children[p.index] = split;
  });
  if (from.id !== target.id && !findLeaf(from.id)?.tabs.length) closeLeaf(from.id);
  markActive(fresh.id);
  return findLeaf(fresh.id) ?? null;
}

export function togglePin(leafId: string) {
  mutate((s) => {
    const l = findIn(s.root, leafId) as Leaf | undefined;
    if (l) l.pinned = !l.pinned;
  });
  const l = findLeaf(leafId);
  if (l && !l.pinned) lastUnpinned = l.id;
}

export function setSizes(splitId: string, sizes: number[]) {
  mutate((s) => {
    const sp = findIn(s.root, splitId) as Split | undefined;
    if (sp) sp.sizes = sizes;
  });
}

export function replaceLayout(root: LayoutNode) {
  setZoomId(null);
  setLayout({ root });
  markActive(leaves()[0].id);
}

/** Rewrite tab paths after files moved. */
export function applyMoves(moves: [string, string][]) {
  const map = new Map(moves);
  mutate((s) => {
    for (const leaf of leaves(s.root)) {
      for (const tab of leaf.tabs) {
        if (tab.path && map.has(tab.path)) tab.path = map.get(tab.path)!;
        tab.back = tab.back.map((p) => map.get(p) ?? p);
        tab.fwd = tab.fwd.map((p) => map.get(p) ?? p);
      }
    }
  });
  // Closed tabs follow their notes too, to be reopened where the notes are now.
  for (const { tab } of closedTabs) {
    if (tab.path && map.has(tab.path)) tab.path = map.get(tab.path)!;
    tab.back = tab.back.map((p) => map.get(p) ?? p);
    tab.fwd = tab.fwd.map((p) => map.get(p) ?? p);
  }
}

/** Geometric neighbour of the active pane in a direction, using on-screen positions. */
export function neighbour(dir: "left" | "right" | "up" | "down"): string | null {
  const cur = document.querySelector(`[data-leaf="${activeLeafId()}"]`)?.getBoundingClientRect();
  if (!cur) return null;
  let best: { id: string; d: number } | null = null;
  for (const el of document.querySelectorAll<HTMLElement>("[data-leaf]")) {
    const id = el.dataset.leaf!;
    if (id === activeLeafId()) continue;
    const r = el.getBoundingClientRect();
    const overlapV = Math.min(r.bottom, cur.bottom) - Math.max(r.top, cur.top);
    const overlapH = Math.min(r.right, cur.right) - Math.max(r.left, cur.left);
    let d: number | null = null;
    if (dir === "left" && r.right <= cur.left + 2 && overlapV > 0) d = cur.left - r.right;
    if (dir === "right" && r.left >= cur.right - 2 && overlapV > 0) d = r.left - cur.right;
    if (dir === "up" && r.bottom <= cur.top + 2 && overlapH > 0) d = cur.top - r.bottom;
    if (dir === "down" && r.top >= cur.bottom - 2 && overlapH > 0) d = r.top - cur.bottom;
    if (d !== null && (!best || d < best.d)) best = { id, d };
  }
  return best?.id ?? null;
}
