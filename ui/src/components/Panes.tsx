// Sidebar panes: search (with replace), backlinks, local graph and tags.

import { forceCenter, forceCollide, forceLink, forceManyBody, forceSimulation, type SimulationLinkDatum, type SimulationNodeDatum } from "d3-force";
import { createEffect, createMemo, createSignal, For, on, onCleanup, onMount, Show } from "solid-js";
import { api } from "../api";
import { onIndexChange } from "../bus";
import { host } from "../render/host";
import { searchQuery, setSearchQuery } from "../state";
import type { GraphData, LineMatch, MentionFile, SearchResult, TagCount } from "../types";
import { focusActive, notePath } from "../actions";
import { confirmModal } from "./modals";
import { groupByType, parseTypes, typeLabel } from "../linktypes";

const name = (p: string) => p.slice(p.lastIndexOf("/") + 1).replace(/\.md$/, "");
const folder = (p: string) => (p.includes("/") ? p.slice(0, p.lastIndexOf("/")) : "");

/** A line of text with highlighted UTF-16 ranges. */
function Highlit(props: { text: string; ranges: [number, number][] }) {
  const parts = () => {
    const out: { t: string; m: boolean }[] = [];
    let at = 0;
    for (const [a, b] of props.ranges) {
      if (a < at) continue;
      if (a > at) out.push({ t: props.text.slice(at, a), m: false });
      out.push({ t: props.text.slice(a, b), m: true });
      at = b;
    }
    if (at < props.text.length) out.push({ t: props.text.slice(at), m: false });
    // Long lines: keep some context around the first match.
    const first = props.ranges[0]?.[0] ?? 0;
    if (first > 60 && out.length) {
      const cut = first - 40;
      let skipped = 0;
      for (const p of out) {
        if (skipped >= cut) break;
        const take = Math.min(p.t.length, cut - skipped);
        if (!p.m) {
          p.t = p.t.slice(take);
          skipped += take;
        } else break;
      }
      out.unshift({ t: "…", m: false });
    }
    return out;
  };
  return <For each={parts()}>{(p) => (p.m ? <mark>{p.t}</mark> : <>{p.t}</>)}</For>;
}

/** Ctrl/Cmd+click or the middle button: a new tab. */
const modeOf = (e: MouseEvent) => (e.button === 1 || e.ctrlKey || e.metaKey ? "tab" : "current");
const noAutoscroll = (e: MouseEvent) => e.button === 1 && e.preventDefault();

function MentionList(props: { files: MentionFile[] }) {
  return (
    <For each={props.files}>
      {(f) => (
        <div class="pane-file">
          <div
            class="pane-file-name"
            title={`${f.path} · middle-click or Ctrl+click for a new tab`}
            onClick={(e) => host.open(f.path, { mode: modeOf(e) })}
            onAuxClick={(e) => e.button === 1 && host.open(f.path, { mode: "tab" })}
            onMouseDown={noAutoscroll}
          >
            <span>{name(f.path)}</span>
            <span class="pane-file-folder">{folder(f.path)}</span>
          </div>
          <For each={f.items}>
            {(m: LineMatch) => (
              <div
                class="pane-line"
                onClick={(e) => host.open(f.path, { line: m.line, mode: modeOf(e) })}
                onAuxClick={(e) => e.button === 1 && host.open(f.path, { line: m.line, mode: "tab" })}
                onMouseDown={noAutoscroll}
              >
                <Show when={m.output}>
                  <span class="pane-line-tag" title="In the output of a code cell">output</span>
                </Show>
                <Highlit text={m.text.trim() ? m.text : " "} ranges={m.ranges} />
              </div>
            )}
          </For>
        </div>
      )}
    </For>
  );
}

// ---------------------------------------------------------------------------------------------

export function SearchPane() {
  const [result, setResult] = createSignal<SearchResult | null>(null);
  const [replaceOpen, setReplaceOpen] = createSignal(false);
  const [find, setFind] = createSignal("");
  const [replacement, setReplacement] = createSignal("");
  const [regex, setRegex] = createSignal(false);
  const [matchCase, setMatchCase] = createSignal(false);
  const [preview, setPreview] = createSignal<{ path: string; count: number }[] | null>(null);
  let timer: number | undefined;
  let seq = 0;
  const run = async (q: string) => {
    const my = ++seq;
    if (!q.trim()) {
      setResult(null);
      return;
    }
    try {
      const r = await api.search(q, 100);
      if (my === seq) setResult(r);
    } catch (e) {
      host.notify(`Search failed: ${(e as Error).message}`, "error");
    }
  };
  createEffect(
    on(searchQuery, (q) => {
      clearTimeout(timer);
      setPreview(null);
      timer = window.setTimeout(() => void run(q), 160);
    }),
  );
  onCleanup(onIndexChange(() => void run(searchQuery())));

  const doPreview = async () => {
    try {
      const r = await api.searchReplace(searchQuery(), find(), replacement(), regex(), matchCase(), true);
      setPreview(r.files);
    } catch (e) {
      host.notify((e as Error).message, "warn");
    }
  };
  const doReplace = async () => {
    const files = preview() ?? (await api.searchReplace(searchQuery(), find(), replacement(), regex(), matchCase(), true)).files;
    const total = files.reduce((a, f) => a + f.count, 0);
    if (!total) {
      host.notify("Nothing to replace");
      return;
    }
    if (!(await confirmModal(`Replace ${total} occurrence${total === 1 ? "" : "s"} in ${files.length} note${files.length === 1 ? "" : "s"}?`))) return;
    try {
      const r = await api.searchReplace(searchQuery(), find(), replacement(), regex(), matchCase(), false);
      host.notify(`Replaced ${r.total} in ${r.files.length} notes`);
      setPreview(null);
    } catch (e) {
      host.notify((e as Error).message, "error");
    }
  };

  return (
    <div class="search-pane pane-scroll">
      <div class="tree-filter">
        <input
          class="search-input"
          placeholder="Search notes"
          value={searchQuery()}
          spellcheck={false}
          onInput={(e) => setSearchQuery(e.currentTarget.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") {
              const h = result()?.hits[0];
              if (h) host.open(h.path, { line: h.matches[0]?.line, mode: e.ctrlKey || e.metaKey ? "tab" : "current" });
            } else if (e.key === "Escape") {
              focusActive();
            }
          }}
        />
        <div class="search-tools">
          <span class="search-help" title="Words match anywhere; quote phrases. Filters: tag:#x path:folder file:name kind:html field=value, -word excludes">
            tag: path: file: kind: field=value -word "phrase"
          </span>
          <button class="btn small" classList={{ on: replaceOpen() }} onClick={() => setReplaceOpen((o) => !o)}>
            Replace
          </button>
        </div>
        <Show when={replaceOpen()}>
          <div class="replace-box">
            <input placeholder="Find (in the notes found above)" value={find()} onInput={(e) => setFind(e.currentTarget.value)} spellcheck={false} />
            <input placeholder="Replace with" value={replacement()} onInput={(e) => setReplacement(e.currentTarget.value)} spellcheck={false} />
            <div class="replace-options">
              <label>
                <input type="checkbox" checked={regex()} onChange={(e) => setRegex(e.currentTarget.checked)} /> Regex
              </label>
              <label>
                <input type="checkbox" checked={matchCase()} onChange={(e) => setMatchCase(e.currentTarget.checked)} /> Match case
              </label>
              <span class="spacer" />
              <button class="btn small" onClick={doPreview}>
                Preview
              </button>
              <button class="btn small primary" onClick={doReplace}>
                Replace all
              </button>
            </div>
            <Show when={preview()}>
              {(p) => (
                <div class="replace-preview">
                  {p().reduce((a, f) => a + f.count, 0)} replacements in {p().length} notes
                  <For each={p().slice(0, 30)}>
                    {(f) => (
                      <div class="pane-line" onClick={(e) => host.open(f.path, { mode: modeOf(e) })} onAuxClick={(e) => e.button === 1 && host.open(f.path, { mode: "tab" })} onMouseDown={noAutoscroll}>
                        {f.path} <span class="pane-file-folder">×{f.count}</span>
                      </div>
                    )}
                  </For>
                </div>
              )}
            </Show>
          </div>
        </Show>
      </div>
      <Show when={result()}>
        {(r) => (
          <>
            <div class="pane-status">
              {r().total} note{r().total === 1 ? "" : "s"} · {r().ms.toFixed(0)} ms{r().indexed ? "" : " · scanning (index building)"}
            </div>
            <MentionList files={r().hits.map((h) => ({ path: h.path, items: h.matches }))} />
          </>
        )}
      </Show>
    </div>
  );
}

// ---------------------------------------------------------------------------------------------

export function BacklinksPane() {
  const [linked, setLinked] = createSignal<MentionFile[]>([]);
  const [unlinked, setUnlinked] = createSignal<MentionFile[] | null>(null);
  const [showUnlinked, setShowUnlinked] = createSignal(false);
  const path = createMemo(() => notePath());
  let seq = 0;
  const load = async () => {
    const p = path();
    const my = ++seq;
    if (!p || p.startsWith(".")) {
      setLinked([]);
      setUnlinked(null);
      return;
    }
    const l = await api.backlinks(p).catch(() => []);
    if (my !== seq) return;
    setLinked(l);
    if (showUnlinked()) {
      const u = await api.unlinked(p).catch(() => []);
      if (my === seq) setUnlinked(u);
    } else setUnlinked(null);
  };
  createEffect(on([path, showUnlinked], () => void load()));
  onCleanup(onIndexChange(() => void load()));
  const count = (fs: MentionFile[]) => fs.reduce((a, f) => a + f.items.length, 0);
  return (
    <div class="backlinks-pane pane-scroll">
      <div class="sidebar-title">Linked mentions · {count(linked())}</div>
      <Show when={linked().length} fallback={<div class="sidebar-empty">{path() ? "No notes link here" : "No note open"}</div>}>
        {/* Grouped by the links' types: frontmatter keys, and the text's own links. */}
        <For each={groupByType(linked())}>
          {(g) => (
            <>
              <Show when={g.type !== null}>
                <div class="backlinks-type" data-type={g.type!}>
                  {typeLabel(g.type!)} · {g.files.length}
                </div>
              </Show>
              <MentionList files={g.files} />
            </>
          )}
        </For>
      </Show>
      <div class="sidebar-title clickable" onClick={() => setShowUnlinked((s) => !s)}>
        {showUnlinked() ? "▾" : "▸"} Unlinked mentions{unlinked() ? ` · ${count(unlinked()!)}` : ""}
      </div>
      <Show when={showUnlinked() && unlinked()}>
        <MentionList files={unlinked()!} />
      </Show>
    </div>
  );
}

// ---------------------------------------------------------------------------------------------

interface GNode extends SimulationNodeDatum {
  id: string;
  name: string;
  depth: number;
  exists: boolean;
  degree: number;
}
type GLink = SimulationLinkDatum<GNode>;

/** The local graph's link types, typed or set by a plugin (the Logbook's lineage). */
export const [graphTypes, setGraphTypes] = createSignal("");

export function GraphPane() {
  const [depth, setDepth] = createSignal(1);
  const [tag, setTag] = createSignal("");
  const [dir, setDir] = createSignal("");
  const [ghosts, setGhosts] = createSignal(false);
  const [data, setData] = createSignal<{ nodes: GNode[]; links: GLink[] }>({ nodes: [], links: [] });
  const [tick, setTick] = createSignal(0);
  const [hover, setHover] = createSignal<string | null>(null);
  const [view, setView] = createSignal({ x: 0, y: 0, k: 1 });
  const [size, setSize] = createSignal({ w: 260, h: 300 });
  let svg!: SVGSVGElement;
  let box!: HTMLDivElement;
  let sim: ReturnType<typeof forceSimulation<GNode>> | null = null;
  const path = createMemo(() => notePath());

  // Only the latest load is drawn: an earlier one answered later (a filter changed while the
  // note's graph was on its way) would draw the graph the filter took away.
  let seq = 0;
  const load = async () => {
    const p = path();
    const my = ++seq;
    if (!p || p.startsWith(".")) {
      setData({ nodes: [], links: [] });
      return;
    }
    const g: GraphData = await api.graph(p, { depth: depth(), tag: tag() || undefined, folder: dir() || undefined, unresolved: ghosts(), types: parseTypes(graphTypes()) }).catch(() => ({ nodes: [], edges: [] }));
    if (my !== seq) return;
    const old = new Map(data().nodes.map((n) => [n.id, n]));
    const degree = new Map<string, number>();
    for (const e of g.edges) {
      degree.set(e.source, (degree.get(e.source) ?? 0) + 1);
      degree.set(e.target, (degree.get(e.target) ?? 0) + 1);
    }
    const { w, h } = size();
    const nodes: GNode[] = g.nodes.map((n) => {
      const prev = old.get(n.id);
      return { ...n, degree: degree.get(n.id) ?? 0, x: prev?.x ?? w / 2 + (Math.random() - 0.5) * 50, y: prev?.y ?? h / 2 + (Math.random() - 0.5) * 50 };
    });
    const links: GLink[] = g.edges.map((e) => ({ source: e.source, target: e.target }));
    sim?.stop();
    sim = forceSimulation(nodes)
      .force("link", forceLink<GNode, GLink>(links).id((d) => d.id).distance(55).strength(0.6))
      .force("charge", forceManyBody().strength(-170))
      .force("center", forceCenter(w / 2, h / 2))
      .force("collide", forceCollide(14))
      .on("tick", () => setTick((t) => t + 1));
    setData({ nodes, links });
  };
  createEffect(on([path, depth, tag, dir, ghosts, graphTypes], () => void load()));
  // Keep the layout centred when the pane is resized.
  createEffect(
    on(
      size,
      (s) => {
        sim?.force("center", forceCenter(s.w / 2, s.h / 2));
        sim?.alpha(0.3).restart();
      },
      { defer: true },
    ),
  );
  onCleanup(onIndexChange(() => void load()));
  onCleanup(() => sim?.stop());
  onMount(() => {
    const ro = new ResizeObserver(() => {
      const r = box.getBoundingClientRect();
      setSize({ w: r.width, h: Math.max(200, r.height) });
    });
    ro.observe(box);
    onCleanup(() => ro.disconnect());
  });

  const neighbours = createMemo(() => {
    const h = hover();
    const s = new Set<string>();
    if (!h) return s;
    s.add(h);
    for (const l of data().links) {
      const a = (l.source as GNode).id;
      const b = (l.target as GNode).id;
      if (a === h) s.add(b);
      if (b === h) s.add(a);
    }
    return s;
  });

  // Pan, zoom and node dragging.
  let drag: { node?: GNode; sx: number; sy: number; vx: number; vy: number; moved: boolean } | null = null;
  const toGraph = (e: PointerEvent) => {
    const r = svg.getBoundingClientRect();
    const v = view();
    return { x: (e.clientX - r.left - v.x) / v.k, y: (e.clientY - r.top - v.y) / v.k };
  };
  const onDown = (e: PointerEvent, node?: GNode) => {
    e.stopPropagation();
    // The middle button on a note opens it in a new tab.
    if (e.button === 1) {
      e.preventDefault();
      if (node?.exists) host.open(node.id, { mode: "tab" });
      return;
    }
    (e.currentTarget as Element).setPointerCapture?.(e.pointerId);
    drag = { node, sx: e.clientX, sy: e.clientY, vx: view().x, vy: view().y, moved: false };
    if (node) {
      node.fx = node.x;
      node.fy = node.y;
      sim?.alphaTarget(0.3).restart();
    }
  };
  const onMove = (e: PointerEvent) => {
    if (!drag) return;
    if (Math.abs(e.clientX - drag.sx) + Math.abs(e.clientY - drag.sy) > 3) drag.moved = true;
    if (drag.node) {
      const p = toGraph(e);
      drag.node.fx = p.x;
      drag.node.fy = p.y;
    } else setView((v) => ({ ...v, x: drag!.vx + e.clientX - drag!.sx, y: drag!.vy + e.clientY - drag!.sy }));
  };
  const onUp = (e: PointerEvent) => {
    if (!drag) return;
    const d = drag;
    drag = null;
    if (d.node) {
      d.node.fx = null;
      d.node.fy = null;
      sim?.alphaTarget(0);
      if (!d.moved && d.node.exists) host.open(d.node.id, { mode: e.ctrlKey || e.metaKey ? "tab" : "current" });
      if (!d.moved && !d.node.exists) host.follow(d.node.name, path() ?? "");
    }
  };
  const onWheel = (e: WheelEvent) => {
    e.preventDefault();
    const r = svg.getBoundingClientRect();
    const mx = e.clientX - r.left;
    const my = e.clientY - r.top;
    setView((v) => {
      const k = Math.min(4, Math.max(0.2, v.k * (e.deltaY < 0 ? 1.12 : 1 / 1.12)));
      return { k, x: mx - ((mx - v.x) * k) / v.k, y: my - ((my - v.y) * k) / v.k };
    });
  };

  return (
    <div class="graph-pane">
      <div class="graph-controls">
        <label title="Steps from this note">
          Depth
          <input type="range" min="1" max="3" value={depth()} onInput={(e) => setDepth(+e.currentTarget.value)} />
          {depth()}
        </label>
        <input placeholder="#tag" value={tag()} onChange={(e) => setTag(e.currentTarget.value)} spellcheck={false} />
        <input placeholder="folder" value={dir()} onChange={(e) => setDir(e.currentTarget.value)} spellcheck={false} />
        <input
          class="graph-types"
          placeholder="link types"
          title="Only links of these types: frontmatter keys, and body for links in the text"
          value={graphTypes()}
          onChange={(e) => setGraphTypes(e.currentTarget.value)}
          spellcheck={false}
        />
        <label title="Show links to notes that do not exist">
          <input type="checkbox" checked={ghosts()} onChange={(e) => setGhosts(e.currentTarget.checked)} /> missing
        </label>
      </div>
      <div class="graph-box" ref={box}>
        <svg ref={svg} width={size().w} height={size().h} onPointerDown={(e) => onDown(e)} onPointerMove={onMove} onPointerUp={onUp} onWheel={onWheel}>
          <g transform={`translate(${view().x},${view().y}) scale(${view().k})`}>
            <For each={data().links}>
              {(l) => {
                const a = () => (tick(), l.source as GNode);
                const b = () => (tick(), l.target as GNode);
                return (
                  <line
                    class="graph-edge"
                    classList={{ lit: neighbours().has(a().id) && neighbours().has(b().id) && !!hover() }}
                    x1={a().x}
                    y1={a().y}
                    x2={b().x}
                    y2={b().y}
                  />
                );
              }}
            </For>
            <For each={data().nodes}>
              {(n) => {
                const r = 4 + Math.min(8, Math.sqrt(n.degree) * 1.6);
                return (
                  <g
                    class="graph-node"
                    classList={{ root: n.depth === 0, ghost: !n.exists, dim: !!hover() && !neighbours().has(n.id) }}
                    transform={(tick(), `translate(${n.x ?? 0},${n.y ?? 0})`)}
                    onPointerDown={(e) => onDown(e, n)}
                    onPointerEnter={() => setHover(n.id)}
                    onPointerLeave={() => setHover(null)}
                  >
                    <circle r={r} />
                    <Show when={n.depth <= 1 || hover() === n.id || data().nodes.length < 40}>
                      <text y={r + 11}>{n.name}</text>
                    </Show>
                  </g>
                );
              }}
            </For>
          </g>
        </svg>
        <Show when={!data().nodes.length}>
          <div class="sidebar-empty graph-empty">{path() ? "No links" : "No note open"}</div>
        </Show>
      </div>
    </div>
  );
}

// ---------------------------------------------------------------------------------------------

interface TagNode {
  name: string;
  full: string;
  count: number;
  children: TagNode[];
}

export function TagsPane() {
  const [tags, setTags] = createSignal<TagCount[]>([]);
  const [filter, setFilter] = createSignal("");
  const [open, setOpen] = createSignal<Set<string>>(new Set());
  const load = async () => setTags(await api.tags().catch(() => []));
  void load();
  onCleanup(onIndexChange(() => void load()));
  const tree = createMemo(() => {
    const f = filter().trim().replace(/^#/, "").toLowerCase();
    const roots: TagNode[] = [];
    const byFull = new Map<string, TagNode>();
    const list = tags().filter((t) => !f || t.tag.toLowerCase().includes(f));
    const keep = new Set<string>();
    for (const t of list) {
      const parts = t.tag.split("/");
      for (let i = 1; i <= parts.length; i++) keep.add(parts.slice(0, i).join("/"));
    }
    for (const t of tags()) {
      if (!keep.has(t.tag)) continue;
      const node: TagNode = { name: t.tag.split("/").pop()!, full: t.tag, count: t.count, children: [] };
      byFull.set(t.tag, node);
      const parent = t.tag.includes("/") ? byFull.get(t.tag.slice(0, t.tag.lastIndexOf("/"))) : undefined;
      (parent ? parent.children : roots).push(node);
    }
    return roots;
  });
  const toggle = (t: string) =>
    setOpen((s) => {
      const n = new Set(s);
      if (n.has(t)) n.delete(t);
      else n.add(t);
      return n;
    });
  const Row = (props: { node: TagNode; depth: number }) => (
    <>
      <div class="tag-row" style={{ "padding-left": `${10 + props.depth * 14}px` }}>
        <span class="tree-icon" onClick={() => toggle(props.node.full)}>
          {props.node.children.length ? (open().has(props.node.full) || filter() ? "▾" : "▸") : ""}
        </span>
        <span class="tag-name" onClick={() => host.search(`tag:#${props.node.full}`)} title={`Search tag:#${props.node.full}`}>
          #{props.node.name}
        </span>
        <span class="tag-count">{props.node.count}</span>
      </div>
      <Show when={open().has(props.node.full) || filter()}>
        <For each={props.node.children}>{(c) => <Row node={c} depth={props.depth + 1} />}</For>
      </Show>
    </>
  );
  return (
    <div class="tags-pane pane-scroll">
      <div class="tree-filter">
        <input placeholder="Filter tags" value={filter()} onInput={(e) => setFilter(e.currentTarget.value)} spellcheck={false} />
      </div>
      <For each={tree()}>{(n) => <Row node={n} depth={0} />}</For>
      <Show when={!tags().length}>
        <div class="sidebar-empty">No tags</div>
      </Show>
    </div>
  );
}
