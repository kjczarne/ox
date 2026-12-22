// The layout of a task dependency graph (P20): in layers, left to right (top to bottom at phone
// width), each task after the tasks it waits for. Tasks that are not connected form groups of
// their own, stacked by the earliest date among them. DOM-free, so it is tested in node.

export interface GNode {
  key: string;
  /** For the order: the day it is due (or starts), as YYYY-MM-DD. */
  date?: string | null;
}

/** `from` must finish before `to` starts. */
export interface GEdge {
  from: string;
  to: string;
}

export interface LayoutOptions {
  /** A task's box. */
  nodeW: number;
  nodeH: number;
  /** Between layers, and between tasks in a layer. */
  gap: number;
  spacing: number;
  /** Between groups. */
  groupGap: number;
  /** Layers top to bottom rather than left to right. */
  vertical?: boolean;
}

export interface Box {
  key: string;
  layer: number;
  group: number;
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface Route {
  from: string;
  to: string;
  /** From the edge of one box to the edge of the other, through the layers between. */
  points: [number, number][];
  /** Drawn against the flow: an edge of a loop. */
  back: boolean;
}

export interface Layout {
  boxes: Map<string, Box>;
  routes: Route[];
  width: number;
  height: number;
  vertical: boolean;
}

interface Slot {
  /** A task, or a point an edge passes through. */
  key: string | null;
  layer: number;
  pos: number;
  /** Across the layer, the slot's middle. */
  cross: number;
  size: number;
}

/** Lay the graph out. Edges to tasks not in `nodes`, and a task's edge to itself, are left out. */
export function layout(nodes: GNode[], edges: GEdge[], o: LayoutOptions): Layout {
  const vertical = !!o.vertical;
  const mainSize = vertical ? o.nodeH : o.nodeW;
  const crossSize = vertical ? o.nodeW : o.nodeH;
  const index = new Map<string, number>();
  nodes.forEach((n, i) => index.has(n.key) || index.set(n.key, i));
  const keys = [...index.keys()];
  const date = (k: string) => nodes[index.get(k)!].date || "9999-99-99";
  const byDate = (a: string, b: string) => date(a).localeCompare(date(b)) || (index.get(a)! - index.get(b)!);

  const seen = new Set<string>();
  const es: GEdge[] = [];
  for (const e of edges) {
    if (!index.has(e.from) || !index.has(e.to) || e.from === e.to) continue;
    const id = `${e.from}\u0000${e.to}`;
    if (seen.has(id)) continue;
    seen.add(id);
    es.push({ from: e.from, to: e.to });
  }
  const out = new Map<string, string[]>(keys.map((k) => [k, []]));
  const inn = new Map<string, string[]>(keys.map((k) => [k, []]));
  for (const e of es) {
    out.get(e.from)!.push(e.to);
    inn.get(e.to)!.push(e.from);
  }

  // Groups: the tasks joined by edges, either way.
  const groupOf = new Map<string, number>();
  const groups: string[][] = [];
  for (const k of [...keys].sort(byDate)) {
    if (groupOf.has(k)) continue;
    const g: string[] = [];
    const stack = [k];
    groupOf.set(k, groups.length);
    while (stack.length) {
      const x = stack.pop()!;
      g.push(x);
      for (const y of [...out.get(x)!, ...inn.get(x)!]) {
        if (!groupOf.has(y)) {
          groupOf.set(y, groups.length);
          stack.push(y);
        }
      }
    }
    groups.push(g.sort(byDate));
  }

  // Loops: the edges a depth-first walk finds going back are drawn against the flow.
  const back = new Set<string>();
  const state = new Map<string, 1 | 2>();
  for (const k of [...keys].sort(byDate)) {
    if (state.has(k)) continue;
    const stack: [string, number][] = [[k, 0]];
    state.set(k, 1);
    while (stack.length) {
      const top = stack[stack.length - 1];
      const next = [...out.get(top[0])!].sort(byDate);
      if (top[1] >= next.length) {
        state.set(top[0], 2);
        stack.pop();
        continue;
      }
      const y = next[top[1]++];
      const s = state.get(y);
      if (s === 1) back.add(`${top[0]}\u0000${y}`);
      else if (!s) {
        state.set(y, 1);
        stack.push([y, 0]);
      }
    }
  }
  const forward = es.map((e) => (back.has(`${e.from}\u0000${e.to}`) ? { from: e.to, to: e.from, back: true, edge: e } : { ...e, back: false, edge: e }));

  // Layers: as far right as the longest chain before the task.
  const layer = new Map<string, number>(keys.map((k) => [k, 0]));
  const fin = new Map<string, string[]>(keys.map((k) => [k, []]));
  const deg = new Map<string, number>(keys.map((k) => [k, 0]));
  for (const f of forward) {
    fin.get(f.to)!.push(f.from);
    deg.set(f.to, deg.get(f.to)! + 1);
  }
  const fout = new Map<string, string[]>(keys.map((k) => [k, []]));
  for (const f of forward) fout.get(f.from)!.push(f.to);
  const queue = keys.filter((k) => deg.get(k) === 0);
  while (queue.length) {
    const x = queue.shift()!;
    for (const y of fout.get(x)!) {
      layer.set(y, Math.max(layer.get(y)!, layer.get(x)! + 1));
      deg.set(y, deg.get(y)! - 1);
      if (deg.get(y) === 0) queue.push(y);
    }
  }

  const boxes = new Map<string, Box>();
  const routes: Route[] = [];
  let crossAt = 0;
  let mainMax = 0;
  groups.forEach((g, gi) => {
    const members = new Set(g);
    const depth = Math.max(...g.map((k) => layer.get(k)!)) + 1;
    const layers: Slot[][] = Array.from({ length: depth }, () => []);
    const slotOf = new Map<string, Slot>();
    for (const k of g) {
      const s: Slot = { key: k, layer: layer.get(k)!, pos: 0, cross: 0, size: crossSize };
      layers[s.layer].push(s);
      slotOf.set(k, s);
    }
    // Long edges pass through a slot in every layer between.
    const chains: { f: (typeof forward)[number]; slots: Slot[] }[] = [];
    const links: [Slot, Slot][] = [];
    for (const f of forward) {
      if (!members.has(f.from)) continue;
      const a = slotOf.get(f.from)!;
      const b = slotOf.get(f.to)!;
      const slots = [a];
      for (let l = a.layer + 1; l < b.layer; l++) {
        const d: Slot = { key: null, layer: l, pos: 0, cross: 0, size: Math.min(o.spacing, crossSize) };
        layers[l].push(d);
        slots.push(d);
      }
      slots.push(b);
      for (let i = 1; i < slots.length; i++) links.push([slots[i - 1], slots[i]]);
      chains.push({ f, slots });
    }
    const ups = new Map<Slot, Slot[]>();
    const downs = new Map<Slot, Slot[]>();
    for (const [a, b] of links) {
      (downs.get(a) ?? downs.set(a, []).get(a)!).push(b);
      (ups.get(b) ?? ups.set(b, []).get(b)!).push(a);
    }
    for (const l of layers) l.forEach((s, i) => (s.pos = i));
    order(layers, ups, downs);

    // Across: each layer stacked, centred on the group's widest layer.
    const extent = layers.map((l) => l.reduce((n, s) => n + s.size, 0) + Math.max(0, l.length - 1) * o.spacing);
    const span = Math.max(crossSize, ...extent);
    layers.forEach((l, li) => {
      let c = crossAt + (span - extent[li]) / 2;
      for (const s of l) {
        s.cross = c + s.size / 2;
        c += s.size + o.spacing;
      }
    });
    const main = (l: number) => l * (mainSize + o.gap);
    mainMax = Math.max(mainMax, main(depth - 1) + mainSize);
    for (const s of slotOf.values()) {
      const m = main(s.layer);
      const c = s.cross - crossSize / 2;
      boxes.set(s.key!, { key: s.key!, layer: s.layer, group: gi, x: vertical ? c : m, y: vertical ? m : c, w: o.nodeW, h: o.nodeH });
    }
    const pt = (m: number, c: number): [number, number] => (vertical ? [c, m] : [m, c]);
    for (const { f, slots } of chains) {
      // Out of the end of one box, into the start of the next.
      const pts: [number, number][] = slots.map((s, i) => {
        const m = main(s.layer);
        if (i === 0) return pt(m + mainSize, s.cross);
        if (i === slots.length - 1) return pt(m, s.cross);
        return pt(m + mainSize / 2, s.cross);
      });
      // A loop's edge runs from the prerequisite, which sits later in the flow, back to the task
      // waiting for it.
      if (f.back) pts.reverse();
      routes.push({ from: f.edge.from, to: f.edge.to, points: pts, back: f.back });
    }
    crossAt += span + o.groupGap;
  });
  const crossMax = Math.max(0, crossAt - o.groupGap);
  return { boxes, routes, width: vertical ? crossMax : mainMax, height: vertical ? mainMax : crossMax, vertical };
}

/** Order each layer to cross as few edges as it can: sweeps down and up, placing each slot at the
 * average place of its neighbours, keeping the best order found. */
function order(layers: Slot[][], ups: Map<Slot, Slot[]>, downs: Map<Slot, Slot[]>) {
  const snapshot = () => layers.map((l) => [...l]);
  let best = snapshot();
  let bestCount = crossings(layers, downs);
  const sortBy = (l: Slot[], near: Map<Slot, Slot[]>) => {
    const bary = new Map<Slot, number>();
    for (const s of l) {
      const ns = near.get(s);
      bary.set(s, ns?.length ? ns.reduce((n, x) => n + x.pos, 0) / ns.length : s.pos);
    }
    l.sort((a, b) => bary.get(a)! - bary.get(b)! || a.pos - b.pos);
    l.forEach((s, i) => (s.pos = i));
  };
  for (let round = 0; round < 6 && bestCount > 0; round++) {
    for (let i = 1; i < layers.length; i++) sortBy(layers[i], ups);
    for (let i = layers.length - 2; i >= 0; i--) sortBy(layers[i], downs);
    const n = crossings(layers, downs);
    if (n < bestCount) {
      bestCount = n;
      best = snapshot();
    }
  }
  layers.forEach((l, i) => {
    l.splice(0, l.length, ...best[i]);
    l.forEach((s, j) => (s.pos = j));
  });
}

function crossings(layers: Slot[][], downs: Map<Slot, Slot[]>): number {
  let n = 0;
  for (const l of layers) {
    const pairs: [number, number][] = [];
    for (const s of l) for (const t of downs.get(s) ?? []) pairs.push([s.pos, t.pos]);
    for (let i = 0; i < pairs.length; i++)
      for (let j = i + 1; j < pairs.length; j++) {
        const [a, b] = pairs[i];
        const [c, d] = pairs[j];
        if ((a - c) * (b - d) < 0) n++;
      }
  }
  return n;
}

/** How many edges cross in a layout's layers; for tests. */
export function countCrossings(l: Layout): number {
  let n = 0;
  const along = (p: [number, number]) => (l.vertical ? p[0] : p[1]);
  const at = (p: [number, number]) => (l.vertical ? p[1] : p[0]);
  const segs = l.routes.flatMap((r) => r.points.slice(1).map((p, i) => [r.points[i], p] as const));
  for (let i = 0; i < segs.length; i++)
    for (let j = i + 1; j < segs.length; j++) {
      const [a1, a2] = segs[i];
      const [b1, b2] = segs[j];
      if (Math.abs(at(a1) - at(b1)) > 1 || Math.abs(at(a2) - at(b2)) > 1) continue;
      if ((along(a1) - along(b1)) * (along(a2) - along(b2)) < 0) n++;
    }
  return n;
}

/** An SVG path through the points, leaving and entering each along the flow. */
export function edgePath(points: [number, number][], vertical = false): string {
  if (!points.length) return "";
  const r = (n: number) => Math.round(n * 10) / 10;
  let d = `M${r(points[0][0])},${r(points[0][1])}`;
  for (let i = 1; i < points.length; i++) {
    const [x0, y0] = points[i - 1];
    const [x1, y1] = points[i];
    if (vertical) {
      const m = (y1 - y0) / 2;
      d += ` C${r(x0)},${r(y0 + m)} ${r(x1)},${r(y1 - m)} ${r(x1)},${r(y1)}`;
    } else {
      const m = (x1 - x0) / 2;
      d += ` C${r(x0 + m)},${r(y0)} ${r(x1 - m)},${r(y1)} ${r(x1)},${r(y1)}`;
    }
  }
  return d;
}

/** The task a key moves to: `h` and `l` along an edge (to what it waits for, or to what waits for
 * it), the nearest across; `j` and `k` to the next task down or up its layer, into the groups
 * below or above. */
export function step(l: Layout, edges: GEdge[], from: string, key: "h" | "j" | "k" | "l"): string | null {
  const b = l.boxes.get(from);
  if (!b) return null;
  const cross = (x: Box) => (l.vertical ? x.x : x.y);
  if (key === "h" || key === "l") {
    const near = edges.filter((e) => (key === "h" ? e.to === from : e.from === from)).map((e) => (key === "h" ? e.from : e.to));
    let best: Box | null = null;
    for (const k of near) {
      const x = l.boxes.get(k);
      if (x && (!best || Math.abs(cross(x) - cross(b)) < Math.abs(cross(best) - cross(b)))) best = x;
    }
    return best?.key ?? null;
  }
  const same = [...l.boxes.values()].filter((x) => x.layer === b.layer).sort((p, q) => cross(p) - cross(q));
  const i = same.findIndex((x) => x.key === from);
  const next = same[key === "j" ? i + 1 : i - 1];
  return next?.key ?? null;
}

/** The scale and offset that fit a layout in a view of `w` by `h`, no larger than life. */
export function fit(l: Layout, w: number, h: number, pad = 16): { scale: number; x: number; y: number } {
  if (!l.width || !l.height) return { scale: 1, x: pad, y: pad };
  const scale = Math.max(0.2, Math.min(1, (w - 2 * pad) / l.width, (h - 2 * pad) / l.height));
  return { scale, x: Math.max(pad, (w - l.width * scale) / 2), y: Math.max(pad, (h - l.height * scale) / 2) };
}

/** The offset that brings a box into view, moving as little as it must. */
export function reveal(b: Box, view: { scale: number; x: number; y: number }, w: number, h: number, pad = 24): { x: number; y: number } {
  let { x, y } = view;
  const left = b.x * view.scale + x;
  const top = b.y * view.scale + y;
  const right = left + b.w * view.scale;
  const bottom = top + b.h * view.scale;
  if (left < pad) x += pad - left;
  else if (right > w - pad) x -= Math.min(right - (w - pad), left - pad);
  if (top < pad) y += pad - top;
  else if (bottom > h - pad) y -= Math.min(bottom - (h - pad), top - pad);
  return { x, y };
}
