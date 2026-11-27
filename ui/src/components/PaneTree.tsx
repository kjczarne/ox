import { For, Match, Show, Switch } from "solid-js";
import { setSizes, type Leaf, type LayoutNode, type Split } from "../layout";
import { PaneView } from "./Pane";

function Resizer(props: { split: Split; index: number }) {
  const onDown = (e: MouseEvent) => {
    e.preventDefault();
    const handle = e.currentTarget as HTMLElement;
    const container = handle.parentElement!;
    const row = props.split.dir === "row";
    const cells = [...container.children].filter((c) => c.classList.contains("split-cell")) as HTMLElement[];
    const a = cells[props.index - 1];
    const b = cells[props.index];
    const ra = a.getBoundingClientRect();
    const rb = b.getBoundingClientRect();
    const total = row ? ra.width + rb.width : ra.height + rb.height;
    const sizes = [...props.split.sizes];
    const pair = sizes[props.index - 1] + sizes[props.index];
    const start = row ? e.clientX : e.clientY;
    const startA = row ? ra.width : ra.height;
    document.body.classList.add(row ? "resizing-col" : "resizing-row");
    const move = (ev: MouseEvent) => {
      const delta = (row ? ev.clientX : ev.clientY) - start;
      const na = Math.min(Math.max(startA + delta, 80), total - 80);
      const next = [...sizes];
      next[props.index - 1] = (pair * na) / total;
      next[props.index] = pair - next[props.index - 1];
      setSizes(props.split.id, next);
    };
    const up = () => {
      document.body.classList.remove("resizing-col", "resizing-row");
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", up);
    };
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", up);
  };
  return <div class={`resizer ${props.split.dir}`} onMouseDown={onDown} />;
}

function SplitView(props: { split: Split }) {
  return (
    <div class={`split ${props.split.dir}`}>
      <For each={props.split.children}>
        {(child, i) => (
          <>
            <Show when={i() > 0}>
              <Resizer split={props.split} index={i()} />
            </Show>
            <div class="split-cell" style={{ flex: `${props.split.sizes[i()] ?? 1} 1 0` }}>
              <NodeView node={child} />
            </div>
          </>
        )}
      </For>
    </div>
  );
}

export function NodeView(props: { node: LayoutNode }) {
  return (
    <Switch>
      <Match when={props.node.type === "leaf" && (props.node as Leaf)} keyed>
        {(leaf) => <PaneView leaf={leaf} />}
      </Match>
      <Match when={props.node.type === "split" && (props.node as Split)} keyed>
        {(split) => <SplitView split={split} />}
      </Match>
    </Switch>
  );
}
