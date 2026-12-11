// The sidebars: sections of panel tabs, with drag and drop between them and onto the panes,
// where a panel becomes a tab (see sidebars.ts). A panel's tab dragged from a pane drops here too.

import { createEffect, createMemo, createRoot, createSignal, For, on, Show } from "solid-js";
import { runCommand } from "../commands";
import {
  draggingPanel,
  getPanel,
  movePanel,
  registerPanel,
  selectPanel,
  setDraggingPanel,
  setSplit,
  setWidth,
  shownActive,
  shownTabs,
  sides,
  type Side,
} from "../sidebars";
import { narrow } from "../screen";
import { FileTree } from "./FileTree";
import { anyStatusItem, StatusItems } from "./StatusItems";
import { Outline } from "./Outline";
import { BacklinksPane, GraphPane, SearchPane, TagsPane } from "./Panes";

/** The panels Ox always has. Plugins add theirs through their context. */
export function registerBuiltinPanels() {
  registerPanel({ id: "files", title: "Files", render: () => <FileTree />, home: { side: "left", section: "top" } });
  registerPanel({ id: "search", title: "Search", render: () => <SearchPane />, home: { side: "left", section: "top" } });
  registerPanel({ id: "outline", title: "Outline", render: () => <Outline />, home: { side: "right", section: "top" } });
  registerPanel({ id: "backlinks", title: "Backlinks", render: () => <BacklinksPane />, home: { side: "right", section: "top" } });
  registerPanel({ id: "graph", title: "Graph", render: () => <GraphPane />, home: { side: "right", section: "top" } });
  registerPanel({ id: "tags", title: "Tags", render: () => <TagsPane />, home: { side: "right", section: "top" } });
}

/** Icon for showing and hiding a sidebar: a window with the sidebar's column marked. */
export function SidebarIcon(props: { side: Side }) {
  return (
    <svg viewBox="0 0 16 16" width="15" height="15" aria-hidden="true">
      <rect x="1.5" y="2.5" width="13" height="11" rx="2" fill="none" stroke="currentColor" stroke-width="1.3" />
      <rect x={props.side === "left" ? 2.2 : 10.3} y="3.2" width="3.5" height="9.6" rx="1" fill="currentColor" opacity="0.55" />
    </svg>
  );
}

function SideResizer(props: { side: Side }) {
  const onDown = (e: MouseEvent) => {
    e.preventDefault();
    const start = e.clientX;
    const w0 = sides[props.side].width;
    document.body.classList.add("resizing-col");
    const move = (ev: MouseEvent) => {
      const d = ev.clientX - start;
      setWidth(props.side, props.side === "left" ? w0 + d : w0 - d);
    };
    const up = () => {
      document.body.classList.remove("resizing-col");
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", up);
    };
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", up);
  };
  return <div class="side-resizer" onMouseDown={onDown} />;
}

function SectionResizer(props: { side: Side }) {
  const onDown = (e: MouseEvent) => {
    e.preventDefault();
    const aside = (e.currentTarget as HTMLElement).closest(".sidebar")!;
    const r = aside.getBoundingClientRect();
    document.body.classList.add("resizing-row");
    const move = (ev: MouseEvent) => setSplit(props.side, (ev.clientY - r.top) / r.height);
    const up = () => {
      document.body.classList.remove("resizing-row");
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", up);
    };
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", up);
  };
  return <div class="section-resizer" onMouseDown={onDown} />;
}

/** Where a dragged panel would land: before tab `at` of a section, or into a section. */
const [dropAt, setDropAt] = createSignal<{ side: Side; index: number; at?: number } | null>(null);
// A drag that ends elsewhere (a panel dropped on a pane) leaves no marker behind.
createRoot(() => createEffect(() => !draggingPanel() && setDropAt(null)));

function endDrag() {
  setDraggingPanel(null);
  setDropAt(null);
}

function drop(e: DragEvent, to: { side: Side; index: number; at?: number }) {
  e.preventDefault();
  const id = draggingPanel() ?? e.dataTransfer?.getData("text/x-ox-panel");
  endDrag();
  if (id) movePanel(id, to);
}

function SectionView(props: { side: Side; index: number; first: boolean; last: boolean; count: number; flex: number }) {
  const sec = () => sides[props.side].sections[props.index];
  const tabs = createMemo(() => (sec() ? shownTabs(sec()) : []));
  const active = () => (sec() ? shownActive(sec()) : undefined);
  let strip!: HTMLDivElement;
  // The chosen tab scrolls into sight when the tabs do not all fit (a panel shown by a command
  // or a click elsewhere may be past the edge).
  createEffect(
    on(active, (id) => {
      requestAnimationFrame(() => {
        const b = id ? strip?.querySelector<HTMLElement>(`button[data-panel="${CSS.escape(id)}"]`) : null;
        if (!b) return;
        const s = strip.getBoundingClientRect();
        const r = b.getBoundingClientRect();
        if (r.left < s.left) strip.scrollLeft -= s.left - r.left + 8;
        else if (r.right > s.right) strip.scrollLeft += r.right - s.right + 8;
      });
    }),
  );

  // Insert position from the pointer: before the first tab whose middle is right of it.
  const insertAt = (x: number) => {
    const buttons = [...strip.querySelectorAll<HTMLElement>("[data-panel]")];
    const i = buttons.findIndex((b) => {
      const r = b.getBoundingClientRect();
      return x < r.left + r.width / 2;
    });
    const id = i < 0 ? null : buttons[i].dataset.panel!;
    // Positions count every tab of the section, including ones hidden while their plugin is off.
    return id == null ? sec().tabs.length : sec().tabs.indexOf(id);
  };
  const markerBefore = (id: string) => {
    const d = dropAt();
    return !!d && d.side === props.side && d.index === props.index && d.at === sec().tabs.indexOf(id);
  };
  const markerEnd = () => {
    const d = dropAt();
    return !!d && d.side === props.side && d.index === props.index && d.at === sec().tabs.length;
  };
  const zone = (to: { side: Side; index: number }) => {
    const d = dropAt();
    return !!d && d.at == null && d.side === to.side && d.index === to.index;
  };
  const over = (e: DragEvent, to: { side: Side; index: number; at?: number }) => {
    if (!draggingPanel()) return;
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = "move";
    const d = dropAt();
    if (!d || d.side !== to.side || d.index !== to.index || d.at !== to.at) setDropAt(to);
  };

  return (
    <div class="side-section" style={{ flex: `${props.flex} 1 0` }} data-section={props.index}>
      <div class="side-tabs">
        <div
          class="side-tab-list"
          ref={strip}
          onDragOver={(e) => over(e, { side: props.side, index: props.index, at: insertAt(e.clientX) })}
          onDrop={(e) => drop(e, { side: props.side, index: props.index, at: insertAt(e.clientX) })}
          onWheel={(e) => {
            // A mouse wheel scrolls the tabs sideways when they do not fit.
            if (e.deltaY && strip.scrollWidth > strip.clientWidth) {
              strip.scrollLeft += e.deltaY;
              e.preventDefault();
            }
          }}
        >
          <For each={tabs()}>
          {(id) => (
            <button
              type="button"
              data-panel={id}
              draggable={true}
              classList={{ on: active() === id, "drop-before": markerBefore(id) }}
              title={`${getPanel(id)?.title ?? id} · drag to move, or onto a pane to make it a tab`}
              onClick={() => selectPanel(props.side, props.index, id)}
              onDragStart={(e) => {
                e.dataTransfer?.setData("text/x-ox-panel", id);
                if (e.dataTransfer) e.dataTransfer.effectAllowed = "move";
                setDraggingPanel(id);
              }}
              onDragEnd={endDrag}
            >
              {getPanel(id)?.title ?? id}
            </button>
          )}
        </For>
          <span class="side-tabs-end" classList={{ "drop-before": markerEnd() }} />
        </div>
        <Show when={props.first}>
          <button
            type="button"
            class="side-collapse"
            title={`Hide the ${props.side} sidebar (${props.side === "left" ? "sidebar:toggle-left" : "sidebar:toggle-right"})`}
            onClick={() => void runCommand(props.side === "left" ? "sidebar:toggle-left" : "sidebar:toggle-right")}
          >
            <SidebarIcon side={props.side} />
          </button>
        </Show>
      </div>
      <div class="side-body">
        <Show when={active()} keyed>
          {(id) => getPanel(id)?.render()}
        </Show>
        <Show when={draggingPanel()}>
          <div class="panel-drop">
            <div
              class="panel-drop-zone"
              classList={{ hot: zone({ side: props.side, index: props.index }) }}
              onDragOver={(e) => over(e, { side: props.side, index: props.index })}
              onDragLeave={() => zone({ side: props.side, index: props.index }) && setDropAt(null)}
              onDrop={(e) => drop(e, { side: props.side, index: props.index })}
            >
              <span>Move here</span>
            </div>
            <Show when={props.last && props.count < 2}>
              <div
                class="panel-drop-zone below"
                classList={{ hot: zone({ side: props.side, index: props.count }) }}
                onDragOver={(e) => over(e, { side: props.side, index: props.count })}
                onDragLeave={() => zone({ side: props.side, index: props.count }) && setDropAt(null)}
                onDrop={(e) => drop(e, { side: props.side, index: props.count })}
              >
                <span>Open below</span>
              </div>
            </Show>
          </div>
        </Show>
      </div>
    </div>
  );
}

export function Sidebar(props: { side: Side }) {
  const st = () => sides[props.side];
  // Sections with at least one panel to show (a plugin's section disappears while it is off).
  const visible = createMemo(() =>
    st()
      .sections.map((s, i) => ({ i, n: shownTabs(s).length }))
      .filter((x) => x.n > 0)
      .map((x) => x.i),
  );
  const flex = (pos: number) => (visible().length < 2 ? 1 : pos === 0 ? st().split : 1 - st().split);
  return (
    <>
      <Show when={props.side === "right" && st().open}>
        <SideResizer side="right" />
      </Show>
      <Show when={st().open}>
        <aside class={`sidebar ${props.side}`} style={{ width: `${st().width}px` }}>
          <For each={visible()}>
            {(index, pos) => (
              <>
                <Show when={pos() > 0}>
                  <SectionResizer side={props.side} />
                </Show>
                <SectionView
                  side={props.side}
                  index={index}
                  first={pos() === 0}
                  last={pos() === visible().length - 1}
                  count={st().sections.length}
                  flex={flex(pos())}
                />
              </>
            )}
          </For>
          <Show when={!visible().length}>
            <div
              class="side-empty"
              classList={{ hot: !!dropAt() && dropAt()!.side === props.side && dropAt()!.at == null }}
              onDragOver={(e) => {
                if (!draggingPanel()) return;
                e.preventDefault();
                setDropAt({ side: props.side, index: 0 });
              }}
              onDrop={(e) => drop(e, { side: props.side, index: st().sections.length })}
            >
              <span>Drag a panel here</span>
              <button type="button" class="side-collapse" title={`Hide the ${props.side} sidebar`} onClick={() => void runCommand(props.side === "left" ? "sidebar:toggle-left" : "sidebar:toggle-right")}>
                <SidebarIcon side={props.side} />
              </button>
            </div>
          </Show>
          {/* A phone has no status bar: the plugins' items go at the foot of the left drawer. */}
          <Show when={props.side === "left" && narrow() && anyStatusItem()}>
            <div class="drawer-status">
              <StatusItems />
            </div>
          </Show>
        </aside>
      </Show>
      <Show when={props.side === "left" && st().open}>
        <SideResizer side="left" />
      </Show>
    </>
  );
}
