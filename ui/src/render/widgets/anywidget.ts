// anywidget widgets (Plotly's FigureWidget and other newer packages): their code (`_esm`) comes
// from the kernel, so it runs in a sandboxed frame per view, never in Ox's page. The frame gets
// a stand-in for the model (anywidget's small model API: get, set, save_changes, on, off, send)
// that talks to the real model here by messages.
//
// anywidget calls a widget's `initialize` once, when the model is made, so the widget sees every
// change from then on (Plotly's sends each edit as a value then null). A frame starts later, so
// the model keeps its first state and the changes since; a new frame gets the first state, runs
// `initialize`, replays the changes in order, and only then draws, as JupyterLab's page would
// have seen them.

import { DOMWidgetModel, DOMWidgetView } from "@jupyter-widgets/base";
import { createFrame, releaseFrame } from "../frames";

/** The frame's side: anywidget's model API over messages, then the widget's own code. */
const BOOT = (id: string) => `<script>(function(){
var id=${JSON.stringify(id)},state={},dirty={},on={},started=false,waiting=[];
function emit(ev,a,b){(on[ev]||[]).slice().forEach(function(f){try{f(a,b)}catch(e){console.error(e)}})}
function post(m){m.oxFrame=id;m.action="anywidget";parent.postMessage(m,"*")}
function apply(ch){for(var k in ch){state[k]=ch[k];emit("change:"+k,ch[k])}emit("change")}
var model={
 get:function(k){return state[k]},
 set:function(k,v){state[k]=v;dirty[k]=v;emit("change:"+k,v);emit("change")},
 save_changes:function(){var d=dirty;dirty={};post({type:"save",state:d})},
 on:function(ev,f){(on[ev]=on[ev]||[]).push(f)},
 off:function(ev,f){if(!ev){on={};return}if(!f){delete on[ev];return}on[ev]=(on[ev]||[]).filter(function(g){return g!==f})},
 send:function(content,callbacks,buffers){post({type:"send",content:content,buffers:buffers||[]})},
 widget_manager:{get_model:function(){return Promise.reject(new Error("not available in Ox"))}}
};
var experimental={invoke:function(){return Promise.reject(new Error("not available in Ox"))}};
async function start(d){
 state=d.state||{};
 if(d.css){var s=document.createElement("style");s.textContent=d.css;document.head.appendChild(s)}
 var root=document.getElementById("ox-any");
 try{
  var url=/^https?:\\/\\//.test(d.esm)?d.esm:URL.createObjectURL(new Blob([d.esm],{type:"text/javascript"}));
  var mod=await import(url);
  var w=mod.default||mod;
  if(typeof w==="function")w=await w();
  if(w.initialize)await w.initialize({model:model,experimental:experimental});
  (d.log||[]).forEach(apply);
  waiting.splice(0).forEach(apply);
  if(w.render)await w.render({model:model,el:root,experimental:experimental});
 }catch(e){root.textContent="This widget could not start: "+e}
 started=true;
 waiting.splice(0).forEach(apply);
}
addEventListener("message",function(e){
 var d=e.data;if(e.source!==parent||!d||d.oxAny!==id)return;
 if(d.type==="init")start(d);
 else if(d.type==="change"){if(started)apply(d.state);else waiting.push(d.state)}
 else if(d.type==="custom")emit("msg:custom",d.content,d.buffers);
});
// Ox's keys still work from inside: chords the widget leaves alone go to Ox, Escape back to the note.
addEventListener("keydown",function(e){
 if(e.defaultPrevented||!(e.key==="Escape"||e.ctrlKey||e.metaKey||e.altKey))return;
 post({type:"key",key:e.key,code:e.code,ctrlKey:e.ctrlKey,metaKey:e.metaKey,altKey:e.altKey,shiftKey:e.shiftKey});
});
post({type:"ready"});
})()</script>`;

function frameStyle(): string {
  const css = getComputedStyle(document.documentElement);
  const v = (k: string, d: string) => css.getPropertyValue(k).trim() || d;
  const dark = document.documentElement.dataset.theme === "dark";
  return `<style>:root{color-scheme:${dark ? "dark" : "light"}}body{margin:0;font:14px/1.5 ${v("--font-text", "system-ui, sans-serif")};color:${v("--text", "#1f1f24")};background:transparent}</style>`;
}

/** Values a message can carry: the model's own (not other models, not the code). */
function plainState(model: DOMWidgetModel, keys?: string[]): Record<string, unknown> {
  const out: Record<string, unknown> = {};
  for (const k of keys ?? Object.keys(model.attributes)) {
    if (k === "_esm" || k === "_css") continue;
    const v = model.get(k);
    try {
      structuredClone(v);
      out[k] = v;
    } catch {
      // Not something a message can carry (another model, say).
    }
  }
  return out;
}

/** Changes kept for frames that start later; past this many, the oldest go. */
const LOG_LIMIT = 2000;

export class AnyModel extends DOMWidgetModel {
  // Set in initialize, which Backbone calls from its constructor: field initialisers would run
  // after it and wipe them.
  /** The state the model was made with, and its changes since, in order. */
  declare first: Record<string, unknown>;
  declare log: Record<string, unknown>[];
  /** The view whose frame made the change being applied (it is not sent back there). */
  declare from: AnyView | null;

  defaults() {
    return { ...super.defaults(), _model_name: "AnyModel", _view_name: "AnyView", _model_module: "anywidget", _view_module: "anywidget" };
  }

  initialize(attributes: never, options: never) {
    super.initialize(attributes, options);
    this.first = plainState(this);
    this.log = [];
    this.from = null;
    this.on("change", () => {
      const ch = plainState(this, Object.keys(this.changedAttributes() || {}));
      if (!Object.keys(ch).length) return;
      this.log.push(ch);
      if (this.log.length > LOG_LIMIT) this.log.splice(0, this.log.length - LOG_LIMIT);
      this.trigger("any:change", ch, this.from);
    });
  }
}

export class AnyView extends DOMWidgetView {
  private frame: HTMLIFrameElement | null = null;
  declare model: AnyModel;

  render() {
    this.el.classList.add("nb-anywidget");
    const esm = this.model.get("_esm");
    if (typeof esm !== "string" || !esm) {
      const note = document.createElement("div");
      note.className = "nb-widget-note";
      note.textContent = "This widget's code is not saved in the notebook: run the cell to show it.";
      this.el.append(note);
      return;
    }
    const f = createFrame(`<div id="ox-any"></div>`, { scripts: true, autoHeight: true, head: frameStyle(), tail: BOOT, key: `any:${this.model.model_id}` });
    this.frame = f;
    const id = f.dataset.frameId!;
    const post = (m: Record<string, unknown>) => f.contentWindow?.postMessage({ ...m, oxAny: id }, "*");
    let ready = false;
    f.addEventListener("ox-frame-action", (e) => {
      const d = (e as CustomEvent).detail as { action: string; type: string; state?: Record<string, unknown>; content?: unknown; buffers?: ArrayBuffer[] };
      if (d.action !== "anywidget") return;
      if (d.type === "ready") {
        ready = true;
        post({ type: "init", esm: this.model.get("_esm"), css: this.model.get("_css") || "", state: this.model.first, log: this.model.log });
      } else if (d.type === "save" && d.state) {
        // Only the model's own values, and none of anywidget's code.
        const st = { ...d.state };
        delete st._esm;
        delete st._css;
        this.model.from = this;
        try {
          this.model.set(st);
        } finally {
          this.model.from = null;
        }
        this.model.save_changes();
      } else if (d.type === "send") this.model.send(d.content as never, {}, d.buffers);
      else if (d.type === "key") {
        const k = d as unknown as KeyboardEventInit & { key: string };
        if (k.key === "Escape") (this.el.closest(".cm-editor")?.querySelector(".cm-content") as HTMLElement | null)?.focus();
        else f.dispatchEvent(new KeyboardEvent("keydown", { key: k.key, code: k.code, ctrlKey: k.ctrlKey, metaKey: k.metaKey, altKey: k.altKey, shiftKey: k.shiftKey, bubbles: true, cancelable: true }));
      }
    });
    // Changes after the frame started (earlier ones are in the log it got).
    this.listenTo(this.model, "any:change", (ch: Record<string, unknown>, from: AnyView | null) => {
      if (ready && from !== this) post({ type: "change", state: ch });
    });
    this.listenTo(this.model, "msg:custom", (content: unknown, buffers: unknown) => ready && post({ type: "custom", content, buffers }));
    this.el.append(f);
  }

  remove() {
    if (this.frame) releaseFrame(this.frame);
    return super.remove();
  }
}
