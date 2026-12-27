// The task graph (P20): each task a box, after the tasks it waits for, with an arrow from each
// prerequisite to the tasks waiting for it. Drawn in the Deadlines view (Graph), in timeline
// blocks with `layout graph`, and in the task editor. graph-model.ts lays it out; this draws it
// and handles the keys, the pointer, panning and zooming.

import { colorOf, initials } from "../../people";
import { host, type OpenMode } from "../../render/host";
import { escapeHtml } from "../../render/inline";
import { config } from "../../state";
import { nextStatus, setTaskFields } from "../../taskedit";
import type { GraphNode, GraphResult } from "../../types";
import { labelText } from "./dates";
import { edgePath, fit, layout, reveal, step, type Layout } from "./graph-model";

export interface GraphOptions {
  /** Where Ctrl/Cmd+click and `o` open a task's note. */
  openMode: OpenMode;
  /** Smaller boxes, for the task editor; the wheel scrolls the page unless Ctrl is held. */
  compact?: boolean;
  /** A click or Enter on a task (default: edit it). */
  onPick?: (n: GraphNode, e: MouseEvent | KeyboardEvent) => void;
  /** Alt+click or `f` on a task: focus the view on it. */
  onFocus?: (key: string) => void;
  /** Keys the view handles after the graph's own. */
  onKey?: (e: KeyboardEvent) => boolean;
  /** What to say when there is nothing to draw. */
  empty?: string;
  /** After a task's note was opened (the task editor closes). */
  onOpen?: () => void;
}

const SIZES = {
  full: { nodeW: 210, nodeH: 54, gap: 64, spacing: 14, groupGap: 34 },
  compact: { nodeW: 168, nodeH: 46, gap: 40, spacing: 10, groupGap: 24 },
};
/** Narrower than this, layers run top to bottom. */
const PHONE = 560;

/** When a task is due, in words: "3d late", "today", "in 5d". */
function dueText(n: GraphNode): string {
  if (n.level === "done") return n.done ? `done ${n.done.slice(5)}` : "done";
  const d = n.days_left;
  if (d == null) return n.start ? `starts ${n.start.slice(5)}` : "";
  return d < 0 ? `${-d}d late` : d === 0 ? "today" : `in ${d}d`;
}

export class TaskGraphView {
  readonly frame: HTMLDivElement;
  private canvas: HTMLDivElement;
  private result: GraphResult | null = null;
  private nodes = new Map<string, GraphNode>();
  private lay: Layout | null = null;
  private view = { scale: 1, x: 0, y: 0 };
  private sig = "";
  private moved = false;
  private vertical = false;
  private sel: string | null = null;
  private ro: ResizeObserver | null = null;
  private pointers = new Map<number, { x: number; y: number }>();
  private pan: { x: number; y: number; vx: number; vy: number; dist: number; scale: number } | null = null;

  constructor(
    readonly root: HTMLElement,
    public opts: GraphOptions,
  ) {
    this.frame = document.createElement("div");
    this.frame.className = `ox-tgraph${opts.compact ? " compact" : ""}`;
    this.frame.tabIndex = 0;
    this.frame.setAttribute("role", "application");
    this.frame.setAttribute("aria-label", "Task graph");
    this.canvas = document.createElement("div");
    this.canvas.className = "tg-canvas";
    this.frame.append(this.canvas);
    root.append(this.frame);
    this.frame.addEventListener("click", (e) => this.onClick(e));
    this.frame.addEventListener("auxclick", (e) => this.onAuxClick(e));
    this.frame.addEventListener("mousedown", (e) => e.button === 1 && e.preventDefault());
    this.frame.addEventListener("keydown", (e) => this.onKey(e));
    this.frame.addEventListener("wheel", (e) => this.onWheel(e), { passive: false });
    this.frame.addEventListener("pointerdown", (e) => this.onPointerDown(e));
    this.frame.addEventListener("pointermove", (e) => this.onPointerMove(e));
    this.frame.addEventListener("pointerup", (e) => this.onPointerUp(e));
    this.frame.addEventListener("pointercancel", (e) => this.onPointerUp(e));
    this.frame.addEventListener("focusin", (e) => {
      const k = (e.target as HTMLElement).closest<HTMLElement>(".tg-node")?.dataset.key;
      if (k) this.sel = k;
    });
    if (typeof ResizeObserver !== "undefined") {
      this.ro = new ResizeObserver(() => {
        if (!this.result || !this.frame.clientWidth) return;
        const vertical = this.frame.clientWidth < PHONE;
        if (vertical !== this.vertical) this.draw(true);
        else if (!this.moved) this.fitView();
      });
      this.ro.observe(this.frame);
    }
  }

  /** The tasks drawn, by key. */
  get shown(): GraphNode[] {
    return [...this.nodes.values()];
  }

  get selected(): string | null {
    return this.sel;
  }

  set(r: GraphResult) {
    this.result = r;
    this.nodes = new Map(r.nodes.map((n) => [n.key, n]));
    // A different set of tasks is laid out afresh; the same set keeps where it was panned to.
    const sig = r.nodes
      .map((n) => n.key)
      .sort()
      .join("\n");
    const fresh = sig !== this.sig;
    this.sig = sig;
    if (fresh) this.moved = false;
    if (this.sel && !this.nodes.has(this.sel)) this.sel = null;
    this.sel ??= r.focus && this.nodes.has(r.focus) ? r.focus : null;
    this.draw(fresh);
  }

  private draw(refit: boolean) {
    const r = this.result!;
    const refocus = this.frame.contains(document.activeElement) && document.activeElement !== this.frame;
    this.vertical = this.frame.clientWidth > 0 && this.frame.clientWidth < PHONE;
    this.frame.classList.toggle("vertical", this.vertical);
    const size = this.opts.compact ? SIZES.compact : SIZES.full;
    if (!r.nodes.length) {
      this.lay = null;
      const msg = r.errors.length ? r.errors.join("\n") : (this.opts.empty ?? "No task here waits for another, or holds one up.");
      this.canvas.innerHTML = `<div class="tg-empty">${escapeHtml(msg)}${r.hidden ? `<br><span class="tg-hidden">${r.hidden} task${r.hidden === 1 ? "" : "s"} without dependencies not shown</span>` : ""}</div>`;
      this.canvas.style.transform = "";
      return;
    }
    const order = (n: GraphNode) => n.due ?? n.scheduled ?? n.start ?? null;
    const lay = layout(
      r.nodes.map((n) => ({ key: n.key, date: order(n) })),
      r.edges,
      { ...size, vertical: this.vertical },
    );
    this.lay = lay;
    const crit = r.show_critical;
    const edgeBy = new Map(r.edges.map((e) => [`${e.from}\u0000${e.to}`, e]));
    const paths: string[] = [];
    const heads: string[] = [];
    for (const route of lay.routes) {
      const e = edgeBy.get(`${route.from}\u0000${route.to}`);
      const cls = ["tg-edge", e?.conflict ? "conflict" : "", e?.done ? "done" : "", crit && e?.critical ? "critical" : "", e?.in_loop || route.back ? "loop" : ""].filter(Boolean).join(" ");
      const tip = `${labelText(this.nodes.get(route.from)?.description ?? "")} → ${labelText(this.nodes.get(route.to)?.description ?? "")}${e?.conflict ? "\nStarts before the task it waits for is due" : ""}`;
      paths.push(`<path class="${cls}" d="${edgePath(route.points, lay.vertical)}"><title>${escapeHtml(tip)}</title></path>`);
      // The arrowhead, pointing the way the last stretch runs.
      const [x1, y1] = route.points[route.points.length - 1];
      const [x0, y0] = route.points[Math.max(0, route.points.length - 2)];
      const dir = lay.vertical ? Math.sign(y1 - y0) || 1 : Math.sign(x1 - x0) || 1;
      const a = 7;
      const pts = lay.vertical ? `${x1},${y1} ${x1 - a / 1.6},${y1 - dir * a} ${x1 + a / 1.6},${y1 - dir * a}` : `${x1},${y1} ${x1 - dir * a},${y1 - a / 1.6} ${x1 - dir * a},${y1 + a / 1.6}`;
      heads.push(`<polygon class="${cls} tg-head" points="${pts}"/>`);
    }
    const people = config()?.people;
    const boxes: string[] = [];
    for (const n of r.nodes) {
      const b = lay.boxes.get(n.key)!;
      const done = n.status_type === "DONE" || n.status_type === "CANCELLED";
      const badges = [done ? "✓" : "", n.status_type === "IN_PROGRESS" ? "◐" : "", n.blocked && !done ? "⛔" : "", n.problems.length || n.in_loop ? "⚠" : ""].filter(Boolean).join("");
      const cls = ["tg-node", `lv-${n.level}`, done ? "done" : "", n.blocked && !done ? "blocked" : "", crit && n.critical ? "critical" : "", n.outside ? "outside" : "", n.key === r.focus ? "focus" : "", n.problems.length || n.in_loop ? "problem" : ""]
        .filter(Boolean)
        .join(" ");
      const who = (n.assignees ?? []).map((p) => `<i class="tg-who" style="background:${escapeHtml(colorOf(p, people))}" title="${escapeHtml(p)}">${escapeHtml(initials(p))}</i>`).join("");
      const text = labelText(n.description) || n.description;
      const tip = [
        text,
        n.path.replace(/\.md$/, ""),
        [n.start && `Starts ${n.start}`, n.scheduled && `Scheduled ${n.scheduled}`, n.due && `Due ${n.due}`].filter(Boolean).join(" · "),
        n.id ? `ID ${n.id}` : "",
        n.outside ? "Not in this view's filter: drawn so its chain is whole" : "",
        ...n.problems,
      ]
        .filter(Boolean)
        .join("\n");
      boxes.push(
        `<button type="button" class="${cls}" data-key="${escapeHtml(n.key)}" style="left:${b.x}px;top:${b.y}px;width:${b.w}px;height:${b.h}px" title="${escapeHtml(tip)}"><span class="tg-text">${badges ? `<b class="tg-badges">${badges}</b> ` : ""}${escapeHtml(text)}</span><span class="tg-meta"><span class="tg-due">${escapeHtml(dueText(n))}</span>${n.id ? `<span class="tg-id">${escapeHtml(n.id)}</span>` : ""}${who}</span></button>`,
      );
    }
    const hidden = r.hidden ? `<div class="tg-note">${r.hidden} task${r.hidden === 1 ? "" : "s"} without dependencies not shown</div>` : "";
    this.canvas.innerHTML = `<svg class="tg-edges" width="${lay.width}" height="${lay.height}" viewBox="0 0 ${lay.width} ${lay.height}" aria-hidden="true">${paths.join("")}${heads.join("")}</svg>${boxes.join("")}`;
    this.frame.querySelector(".tg-note")?.remove();
    if (hidden) this.frame.insertAdjacentHTML("beforeend", hidden);
    this.canvas.style.width = `${lay.width}px`;
    this.canvas.style.height = `${lay.height}px`;
    if (refit || !this.moved) this.fitView();
    else this.apply();
    if (refocus && this.sel) this.focusNode(this.sel);
  }

  private fitView() {
    if (!this.lay) return;
    const w = this.frame.clientWidth || 600;
    const h = this.frame.clientHeight || 300;
    this.view = fit(this.lay, w, h);
    // A small graph around one task: that task in view, whatever the scale.
    const f = this.result?.focus && this.lay.boxes.get(this.result.focus);
    if (f) Object.assign(this.view, reveal(f, this.view, w, h));
    this.apply();
  }

  private apply() {
    const { scale, x, y } = this.view;
    this.canvas.style.transform = `translate(${x}px, ${y}px) scale(${scale})`;
    this.frame.style.setProperty("--tg-scale", String(scale));
  }

  /** Zoom by `factor` about a point of the frame (its middle by default). */
  zoom(factor: number, cx?: number, cy?: number) {
    const w = this.frame.clientWidth;
    const h = this.frame.clientHeight;
    const px = cx ?? w / 2;
    const py = cy ?? h / 2;
    const s = Math.max(0.2, Math.min(2.5, this.view.scale * factor));
    const k = s / this.view.scale;
    this.view = { scale: s, x: px - (px - this.view.x) * k, y: py - (py - this.view.y) * k };
    this.moved = true;
    this.apply();
  }

  /** Fit the whole graph in view again. */
  fit() {
    this.moved = false;
    this.fitView();
  }

  /** Select a task and bring it into view. */
  focusNode(key: string) {
    const el = this.frame.querySelector<HTMLElement>(`.tg-node[data-key="${CSS.escape(key)}"]`);
    if (!el) return;
    this.sel = key;
    el.focus({ preventScroll: true });
    const b = this.lay?.boxes.get(key);
    if (b) {
      const to = reveal(b, this.view, this.frame.clientWidth, this.frame.clientHeight);
      if (to.x !== this.view.x || to.y !== this.view.y) {
        Object.assign(this.view, to);
        this.moved = true;
        this.apply();
      }
    }
  }

  private open(key: string, mode: OpenMode = this.opts.openMode) {
    const n = this.nodes.get(key);
    if (!n) return;
    this.opts.onOpen?.();
    host.open(n.path, { line: n.line, mode });
  }

  private pick(key: string, e: MouseEvent | KeyboardEvent) {
    const n = this.nodes.get(key);
    if (!n) return;
    if (this.opts.onPick) this.opts.onPick(n, e);
    else host.editTask(graphTask(n));
  }

  private onClick(e: MouseEvent) {
    const node = (e.target as HTMLElement).closest<HTMLElement>(".tg-node");
    const key = node?.dataset.key;
    if (!key) return;
    e.preventDefault();
    if (this.dragged) return;
    this.sel = key;
    if (e.altKey && this.opts.onFocus) this.opts.onFocus(key);
    else if (e.ctrlKey || e.metaKey) this.open(key);
    else this.pick(key, e);
  }

  /** The middle button on a task: its note in a new tab. */
  private onAuxClick(e: MouseEvent) {
    if (e.button !== 1) return;
    const key = (e.target as HTMLElement).closest<HTMLElement>(".tg-node")?.dataset.key;
    if (!key) return;
    e.preventDefault();
    this.open(key, "tab");
  }

  private onKey(e: KeyboardEvent) {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const key = (e.target as HTMLElement).closest<HTMLElement>(".tg-node")?.dataset.key ?? null;
    const done = () => {
      e.preventDefault();
      e.stopPropagation();
    };
    const dirs: Record<string, "h" | "j" | "k" | "l"> = { h: "h", j: "j", k: "k", l: "l", ArrowLeft: "h", ArrowDown: "j", ArrowUp: "k", ArrowRight: "l" };
    // At phone width the layers run down the page, so the arrows turn with them.
    const turned: Record<string, "h" | "j" | "k" | "l"> = { ArrowLeft: "k", ArrowRight: "j", ArrowUp: "h", ArrowDown: "l" };
    const dir = (this.vertical && turned[e.key]) || dirs[e.key];
    if (dir && this.lay) {
      if (!key) {
        const first = (this.sel && this.lay.boxes.has(this.sel) ? this.sel : null) ?? this.result?.focus ?? this.result?.nodes[0]?.key;
        if (first) this.focusNode(first);
        return done();
      }
      const to = step(this.lay, this.result!.edges, key, dir);
      if (to) this.focusNode(to);
      return done();
    }
    if (key) {
      const n = this.nodes.get(key)!;
      switch (this.opts.compact && "xaf".includes(e.key) ? "" : e.key) {
        case "Enter":
          this.pick(key, e);
          return done();
        case "o":
          this.open(key);
          return done();
        case "x":
          void setTaskFields(n, { status: nextStatus(n.status) }, n.level === "done" ? "Reopened" : "Completed");
          return done();
        case "a":
          host.command("task:assign", n);
          return done();
        case "f":
          if (this.opts.onFocus) {
            this.opts.onFocus(key);
            return done();
          }
      }
    } else if (e.key === "Enter" && this.result?.nodes.length) {
      this.focusNode(this.sel ?? this.result.focus ?? this.result.nodes[0].key);
      return done();
    }
    if (e.key === "+" || e.key === "=") {
      this.zoom(1.25);
      return done();
    }
    if (e.key === "-") {
      this.zoom(0.8);
      return done();
    }
    if (e.key === "0") {
      this.fit();
      return done();
    }
    if (this.opts.onKey?.(e)) return done();
  }

  private onWheel(e: WheelEvent) {
    if (!this.lay) return;
    const r = this.frame.getBoundingClientRect();
    if (e.ctrlKey || e.metaKey) {
      e.preventDefault();
      this.zoom(Math.exp(-e.deltaY / 300), e.clientX - r.left, e.clientY - r.top);
      return;
    }
    if (this.opts.compact) return;
    e.preventDefault();
    this.view.x -= e.shiftKey && !e.deltaX ? e.deltaY : e.deltaX;
    this.view.y -= e.shiftKey && !e.deltaX ? 0 : e.deltaY;
    this.moved = true;
    this.apply();
  }

  private dragged = false;

  /** Dragging the background pans; two fingers pinch to zoom. */
  private onPointerDown(e: PointerEvent) {
    if (e.button !== 0 || !this.lay) return;
    this.pointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
    const onNode = (e.target as HTMLElement).closest(".tg-node");
    if (onNode && e.pointerType === "mouse") return;
    this.dragged = false;
    this.startPan();
  }

  private startPan() {
    const ps = [...this.pointers.values()];
    const mid = ps.reduce((a, p) => ({ x: a.x + p.x / ps.length, y: a.y + p.y / ps.length }), { x: 0, y: 0 });
    const dist = ps.length > 1 ? Math.hypot(ps[0].x - ps[1].x, ps[0].y - ps[1].y) : 0;
    this.pan = { x: mid.x, y: mid.y, vx: this.view.x, vy: this.view.y, dist, scale: this.view.scale };
  }

  private onPointerMove(e: PointerEvent) {
    if (!this.pointers.has(e.pointerId) || !this.pan) return;
    this.pointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
    const ps = [...this.pointers.values()];
    const mid = ps.reduce((a, p) => ({ x: a.x + p.x / ps.length, y: a.y + p.y / ps.length }), { x: 0, y: 0 });
    const dx = mid.x - this.pan.x;
    const dy = mid.y - this.pan.y;
    if (!this.dragged && Math.hypot(dx, dy) < 4 && ps.length < 2) return;
    if (!this.dragged) {
      this.dragged = true;
      this.frame.setPointerCapture(e.pointerId);
      this.frame.classList.add("panning");
    }
    let { vx, vy } = this.pan;
    let scale = this.view.scale;
    if (ps.length > 1 && this.pan.dist > 0) {
      const r = this.frame.getBoundingClientRect();
      scale = Math.max(0.2, Math.min(2.5, (this.pan.scale * Math.hypot(ps[0].x - ps[1].x, ps[0].y - ps[1].y)) / this.pan.dist));
      const k = scale / this.pan.scale;
      const px = this.pan.x - r.left;
      const py = this.pan.y - r.top;
      vx = px - (px - vx) * k;
      vy = py - (py - vy) * k;
    }
    this.view = { scale, x: vx + dx, y: vy + dy };
    this.moved = true;
    this.apply();
  }

  private onPointerUp(e: PointerEvent) {
    this.pointers.delete(e.pointerId);
    this.frame.classList.remove("panning");
    if (this.pointers.size) this.startPan();
    else {
      this.pan = null;
      // The click that ends a drag is not a pick.
      if (this.dragged) setTimeout(() => (this.dragged = false), 0);
    }
  }

  destroy() {
    this.ro?.disconnect();
    this.frame.remove();
  }
}

/** A graph's task as the task editor takes it. */
export function graphTask(n: GraphNode) {
  return {
    path: n.path,
    line: n.line,
    raw: n.raw,
    description: n.description,
    status: n.status,
    priority: n.priority,
    start: n.start,
    scheduled: n.scheduled,
    due: n.due,
    start_rule: n.start_rule,
    scheduled_rule: n.scheduled_rule,
    recurrence: n.recurrence,
    remind: n.remind,
    assignees: n.assignees,
    estimate: n.estimate,
  };
}
