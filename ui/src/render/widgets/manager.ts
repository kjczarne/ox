// The widget manager of one notebook: ipywidgets 8's models and views in Ox's page, talking to
// the kernel through the core (render/widgethost.ts hands it the comm events; messages go back
// with the `kernel.comm` call). Only ipywidgets' own packages load here: the base widgets, the
// controls and the Output widget, with HTML sanitised. anywidget widgets run in frames
// (anywidget.ts); widgets from any other package show as unsupported.
//
// When the kernel stops, models keep their last state and views keep showing it, but no longer
// talk to anyone. With no kernel, widgets are drawn from the state saved in the notebook.

import * as base from "@jupyter-widgets/base";
import * as controls from "@jupyter-widgets/controls";
import { ManagerBase } from "@jupyter-widgets/base-manager";
import { Widget } from "@lumino/widgets";
import "@jupyter-widgets/controls/css/widgets-base.css";
import "./widgets.css";
import { api } from "../../api";
import { config } from "../../state";
import { renderMath } from "../math";
import { renderOutputs } from "../outputs";
import { widgetNote, type CommEvent, type WidgetSource, type WidgetState } from "../widgethost";
import { AnyModel, AnyView } from "./anywidget";
import { sanitizeHtml } from "./sanitize";
import { fromBase64, splitMath, toBase64 } from "./text";
import type { NbOutput } from "../../types";

type Callbacks = base.ICallbacks;
type JSONObject = Record<string, unknown>;

// ---------------------------------------------------------------------------------------------
// Math in widget labels and HTMLMath: KaTeX, as elsewhere in Ox.

function typesetIn(el: Element) {
  const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
  const nodes: Text[] = [];
  while (walker.nextNode()) {
    const t = walker.currentNode as Text;
    if (/[$\\]/.test(t.data) && !t.parentElement?.closest(".katex")) nodes.push(t);
  }
  for (const t of nodes) {
    const parts = splitMath(t.data);
    if (!parts.some((p) => "tex" in p)) continue;
    const frag = document.createDocumentFragment();
    for (const p of parts) {
      if ("text" in p) {
        frag.append(p.text);
        continue;
      }
      const span = document.createElement("span");
      span.innerHTML = renderMath(p.tex, p.display);
      frag.append(span);
    }
    t.replaceWith(frag);
  }
}

// ---------------------------------------------------------------------------------------------
// Views whose HTML comes from the kernel: sanitised first.

const stringUpdate = controls.StringView.prototype.update;

class HTMLView extends controls.HTMLView {
  update() {
    this.content.innerHTML = sanitizeHtml(String(this.model.get("value") ?? ""));
    return stringUpdate.call(this);
  }
}

class HTMLMathView extends controls.HTMLMathView {
  update() {
    this.content.innerHTML = sanitizeHtml(String(this.model.get("value") ?? ""));
    this.typeset(this.content);
    return stringUpdate.call(this);
  }
}

const oxControls: Record<string, unknown> = { ...controls, HTMLView, HTMLMathView };

// ---------------------------------------------------------------------------------------------
// The Output widget: what code inside it printed or showed (the core captures it), drawn as
// Ox draws a cell's outputs.

class OutputModel extends base.DOMWidgetModel {
  defaults() {
    return { ...super.defaults(), _model_name: "OutputModel", _view_name: "OutputView", _model_module: "@jupyter-widgets/output", _view_module: "@jupyter-widgets/output", _model_module_version: "1.0.0", _view_module_version: "1.0.0", msg_id: "", outputs: [] };
  }
}

class OutputView extends base.DOMWidgetView {
  private cleanup: (() => void) | null = null;
  render() {
    this.el.classList.add("jupyter-widgets", "widget-output", "nb-widget-output");
    this.listenTo(this.model, "change:outputs", () => this.draw());
    this.draw();
  }
  private draw() {
    this.cleanup?.();
    this.el.replaceChildren();
    const outputs = (this.model.get("outputs") ?? []) as NbOutput[];
    const lines = Number(config()?.plugins?.notebook?.output_lines) || 40;
    const src = (this.model.widget_manager as OxManager).source;
    this.cleanup = renderOutputs(this.el, outputs, { maxLines: lines, widgets: src });
  }
  remove() {
    this.cleanup?.();
    this.cleanup = null;
    return super.remove();
  }
}

/** Take a view down. The editor removes an output's element before cleaning up, and Lumino
 * will not detach a widget whose element is out of the page, so it goes back into a hidden
 * holder first. Never throws (the editor is updating its view when this runs). */
function disposeView(view: base.DOMWidgetView) {
  const lw = view.luminoWidget;
  try {
    if (lw.isDisposed) {
      view.remove();
      return;
    }
    if (lw.isAttached && !lw.node.isConnected) {
      const hold = document.createElement("div");
      hold.hidden = true;
      document.body.append(hold);
      hold.append(lw.node);
      try {
        lw.dispose();
      } finally {
        hold.remove();
      }
    } else lw.dispose();
  } catch (e) {
    console.warn("Widgets: a view could not be removed:", e);
  }
}

// ---------------------------------------------------------------------------------------------
// Comms: messages to the kernel go through the core.

class OxComm implements base.IClassicComm {
  private onMsg: ((msg: never) => void) | null = null;
  private onClose: ((msg: never) => void) | null = null;
  constructor(
    private owner: NotebookWidgets,
    public comm_id: string,
    public target_name: string,
  ) {}
  open(data: unknown, callbacks?: Callbacks, metadata?: JSONObject, buffers?: ArrayBuffer[] | ArrayBufferView[]): string {
    return this.owner.send(this, "comm_open", data, callbacks, metadata, buffers);
  }
  send(data: unknown, callbacks?: Callbacks, metadata?: JSONObject, buffers?: ArrayBuffer[] | ArrayBufferView[]): string {
    return this.owner.send(this, "comm_msg", data, callbacks, metadata, buffers);
  }
  close(data?: unknown, callbacks?: Callbacks, metadata?: JSONObject, buffers?: ArrayBuffer[] | ArrayBufferView[]): string {
    this.owner.comms.delete(this.comm_id);
    return this.owner.send(this, "comm_close", data ?? {}, callbacks, metadata, buffers);
  }
  on_msg(cb: (x: never) => void) {
    this.onMsg = cb;
  }
  on_close(cb: (x: never) => void) {
    this.onClose = cb;
  }
  receive(msg: unknown) {
    this.onMsg?.(msg as never);
  }
  closed(msg: unknown) {
    this.onClose?.(msg as never);
  }
}

// ---------------------------------------------------------------------------------------------
// The manager

class OxManager extends ManagerBase {
  constructor(
    readonly owner: NotebookWidgets,
    readonly source: WidgetSource,
  ) {
    super();
  }

  /** Math in labels: KaTeX. */
  _rendermime = { latexTypesetter: { typeset: (el: Element) => typesetIn(el) } };

  protected async loadClass(className: string, moduleName: string, moduleVersion: string): Promise<typeof base.WidgetModel | typeof base.WidgetView> {
    const major = Number(String(moduleVersion).replace(/^[^\d]*/, "").split(".")[0]);
    let mod: Record<string, unknown>;
    if (moduleName === "@jupyter-widgets/base" || moduleName === "@jupyter-widgets/controls") {
      if (major < 2) throw new Error("widgets from ipywidgets 7 are not supported: install ipywidgets 8 in the kernel's environment");
      mod = moduleName === "@jupyter-widgets/base" ? (base as unknown as Record<string, unknown>) : oxControls;
    } else if (moduleName === "@jupyter-widgets/output") {
      mod = { OutputModel, OutputView };
    } else if (moduleName === "anywidget") {
      mod = { AnyModel, AnyView };
    } else {
      throw new Error(`Ox shows ipywidgets' own widgets and anywidgets, not widgets from ${moduleName}`);
    }
    const cls = mod[className];
    if (!cls) throw new Error(`${moduleName} has no ${className}`);
    return cls as typeof base.WidgetModel;
  }

  protected async _create_comm(target: string, modelId?: string, data?: JSONObject, metadata?: JSONObject, buffers?: ArrayBuffer[] | ArrayBufferView[]): Promise<base.IClassicComm> {
    const comm = new OxComm(this.owner, modelId ?? base.uuid(), target);
    this.owner.comms.set(comm.comm_id, comm);
    if (data || metadata) comm.open(data ?? {}, undefined, metadata, buffers);
    return comm;
  }

  protected async _get_comm_info(): Promise<{}> {
    return {};
  }

  /** Every widget of the running kernel (after the page opened late, say). */
  loadFromKernel() {
    return this._loadFromKernel();
  }
}

export class NotebookWidgets {
  readonly manager: OxManager;
  readonly comms = new Map<string, OxComm>();
  /** Status callbacks of messages sent, by message ID (models throttle updates by them). */
  private pending = new Map<string, (msg: unknown) => void>();
  /** Messages go one after another: the server handles calls concurrently, and the kernel
   * must get a comm's messages in order (its open before its first message). */
  private sending: Promise<unknown> = Promise.resolve();
  /** The running kernel's widgets, asked for once per kernel. */
  private fetching: Promise<void> | null = null;
  /** The saved state loaded last, and its loading. */
  private savedLoaded: WidgetState | null = null;
  private savedLoading: Promise<void> | null = null;

  constructor(readonly source: WidgetSource) {
    this.manager = new OxManager(this, source);
  }

  /** Send a comm message to the kernel. Returns its message ID. */
  send(comm: OxComm, msgType: string, data: unknown, callbacks?: Callbacks, metadata?: JSONObject, buffers?: ArrayBuffer[] | ArrayBufferView[]): string {
    const msgId = base.uuid();
    const status = callbacks?.iopub?.status;
    if (status) this.pending.set(msgId, status as (msg: unknown) => void);
    const m = {
      path: this.source.path(),
      msg_id: msgId,
      msg_type: msgType,
      comm_id: comm.comm_id,
      target_name: comm.target_name,
      data: (data ?? {}) as JSONObject,
      metadata: metadata ?? {},
      buffers: (buffers ?? []).map(toBase64),
    };
    this.sending = this.sending.then(() =>
      api.kernelComm(m).then(
        (r) => {
          // No kernel to answer: let the model go on as if it had.
          if (!r.ok) this.idle(msgId);
        },
        () => this.idle(msgId),
      ),
    );
    return msgId;
  }

  private idle(msgId: string) {
    const cb = this.pending.get(msgId);
    this.pending.delete(msgId);
    cb?.({ header: { msg_type: "status", msg_id: "" }, parent_header: { msg_id: msgId }, content: { execution_state: "idle" }, metadata: {}, channel: "iopub" });
  }

  /** A comm event from the kernel. */
  async event(e: CommEvent) {
    if (e.kind === "comm_idle") {
      if (e.msg_id) this.idle(e.msg_id);
      return;
    }
    const msg = {
      header: { msg_id: e.msg_id ?? "", msg_type: e.msg_type },
      parent_header: e.parent ? { msg_id: e.parent } : {},
      metadata: e.metadata ?? {},
      content: { comm_id: e.comm_id, target_name: e.target_name, data: e.data ?? {} },
      buffers: (e.buffers ?? []).map(fromBase64),
      channel: "iopub",
    };
    const id = e.comm_id ?? "";
    if (e.msg_type === "comm_open") {
      if (e.target_name !== "jupyter.widget") return;
      const comm = new OxComm(this, id, e.target_name);
      this.comms.set(id, comm);
      await this.manager.handle_comm_open(comm, msg as never);
    } else if (e.msg_type === "comm_msg") {
      this.comms.get(id)?.receive(msg);
    } else if (e.msg_type === "comm_close") {
      const c = this.comms.get(id);
      this.comms.delete(id);
      c?.closed(msg);
    }
  }

  /** The kernel stopped or restarted: models keep their state but talk to no one. */
  async kernelGone() {
    this.comms.clear();
    this.fetching = null;
    for (const [, cb] of this.pending) cb({ content: { execution_state: "idle" }, parent_header: {}, header: {}, metadata: {} });
    this.pending.clear();
    const models = (this.manager as unknown as { _models: Record<string, Promise<base.WidgetModel>> })._models;
    for (const p of Object.values(models)) {
      const m = await p.catch(() => null);
      if (m) {
        m.comm = undefined;
        m.comm_live = false;
      }
    }
  }

  /** The model to show for a widget output: a live one, else the kernel's (asked for once),
   * else the saved state's. */
  private async model(id: string): Promise<base.WidgetModel | null> {
    await this.source.ready?.();
    if (this.manager.has_model(id)) return this.manager.get_model(id);
    if (this.source.live()) {
      this.fetching ??= this.manager.loadFromKernel().catch((e) => console.warn("Widgets from the kernel:", e));
      await this.fetching;
      if (this.manager.has_model(id)) return this.manager.get_model(id);
    }
    const saved = this.source.saved();
    if (saved?.state?.[id] && saved !== this.savedLoaded) {
      this.savedLoaded = saved;
      // Only models not already here (live ones are newer).
      const state: WidgetState["state"] = {};
      for (const [k, v] of Object.entries(saved.state)) if (!this.manager.has_model(k)) state[k] = v;
      this.savedLoading = this.manager.set_state({ ...saved, state } as never).then(
        () => {},
        (e) => console.warn("Saved widgets:", e),
      );
    }
    if (this.savedLoading) await this.savedLoading;
    if (this.manager.has_model(id)) return this.manager.get_model(id);
    return null;
  }

  /** Show the widget `id` in `el`. Returns a cleanup. */
  async render(el: HTMLElement, id: string, gone: () => boolean): Promise<() => void> {
    const model = await this.model(id);
    if (gone()) return () => {};
    if (!model) {
      widgetNote(el, this.source.live() ? "This widget is no longer in the kernel: run the cell again to show it." : "An interactive widget: run the cell to show it.");
      return () => {};
    }
    const view = await this.manager.create_view(model as base.DOMWidgetModel, {});
    if (gone()) {
      view.remove();
      return () => {};
    }
    el.replaceChildren();
    Widget.attach(view.luminoWidget, el);
    if (!this.source.live() && !model.comm_live) el.classList.add("nb-widget-static");
    return () => disposeView(view);
  }

  dispose() {
    // Closing the models must not close them in the kernel (which stops with the notebook).
    void this.kernelGone().then(() => this.manager.clear_state().catch(() => {}));
  }
}
