// ipywidgets in notebooks: the part in Ox's main bundle. It routes the kernel's comm messages
// (relayed by the core, crates/ox-core/src/kernel.rs) to the widget manager of the notebook they
// belong to, and draws widget outputs through it. The manager (render/widgets/manager.ts, with
// ipywidgets' code) is its own chunk, loaded the first time a notebook shows a widget or its
// kernel opens one.

/** Widget state as Jupyter saves it in a notebook (`metadata.widgets`). */
export interface WidgetState {
  version_major: number;
  version_minor: number;
  state: Record<string, { model_name: string; model_module: string; model_module_version: string; state: Record<string, unknown>; buffers?: { path: (string | number)[]; data: string; encoding: string }[] }>;
}

/** The notebook (open document) a set of widgets belongs to. */
export interface WidgetSource {
  /** Its path, for messages to its kernel (the core keys kernels by it). */
  path(): string;
  /** The widget state saved in it. */
  saved(): WidgetState | null;
  /** Whether its kernel runs, so widgets are live. */
  live(): boolean;
  /** Settles once whether its kernel runs is known. */
  ready?(): Promise<unknown>;
}

/** A `kernel` event's comm message. */
export interface CommEvent {
  kind: "comm" | "comm_idle";
  msg_type?: "comm_open" | "comm_msg" | "comm_close";
  comm_id?: string;
  target_name?: string;
  data?: Record<string, unknown>;
  metadata?: Record<string, unknown>;
  buffers?: string[];
  msg_id?: string;
  parent?: string | null;
}

type Manager = import("./widgets/manager").NotebookWidgets;

const managers = new Map<WidgetSource, Promise<Manager>>();
/** Events are handled in order, one after another, per notebook. */
const chains = new Map<WidgetSource, Promise<unknown>>();

function managerFor(src: WidgetSource): Promise<Manager> {
  let m = managers.get(src);
  if (!m) {
    m = import("./widgets/manager").then((mod) => new mod.NotebookWidgets(src));
    managers.set(src, m);
  }
  return m;
}

function queue(src: WidgetSource, f: (m: Manager) => unknown) {
  const next = (chains.get(src) ?? Promise.resolve())
    .then(() => managerFor(src))
    .then(f)
    .catch((e) => console.warn("Widgets:", e));
  chains.set(src, next);
}

/** A comm event for a notebook from its kernel. */
export function widgetEvent(src: WidgetSource, e: CommEvent) {
  // Comms that are not widgets' do not load the manager; once loaded, it gets everything.
  if (!managers.has(src) && !(e.msg_type === "comm_open" && e.target_name === "jupyter.widget")) return;
  queue(src, (m) => m.event(e));
}

/** The notebook's kernel changed state: when it stops or restarts, its widgets stop being
 * live (they keep showing their last state). */
export function widgetKernelState(src: WidgetSource, state: string) {
  if (!managers.has(src)) return;
  if (state === "off" || state === "dead" || state === "starting") queue(src, (m) => m.kernelGone());
}

/** The notebook closed. */
export function disposeWidgets(src: WidgetSource) {
  const m = managers.get(src);
  managers.delete(src);
  chains.delete(src);
  void m?.then((x) => x.dispose()).catch(() => {});
}

/** Show the widget `modelId` (a widget-view output) in `el`. Returns a cleanup. */
export function renderWidget(el: HTMLElement, src: WidgetSource, modelId: string): () => void {
  let gone = false;
  let cleanup: (() => void) | null = null;
  el.classList.add("nb-widget");
  void (chains.get(src) ?? Promise.resolve())
    .then(() => managerFor(src))
    .then((m) => m.render(el, modelId, () => gone))
    .then(
      (c) => {
        if (gone) c();
        else cleanup = c;
      },
      (e) => {
        if (!gone) widgetNote(el, `This widget could not be shown: ${(e as Error)?.message ?? e}`);
      },
    );
  return () => {
    gone = true;
    cleanup?.();
  };
}

/** A line saying why a widget does not show. */
export function widgetNote(el: HTMLElement, text: string) {
  const note = document.createElement("div");
  note.className = "nb-widget-note";
  note.textContent = text;
  el.replaceChildren(note);
}
