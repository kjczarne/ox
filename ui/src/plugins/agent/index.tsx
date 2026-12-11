// The agent plugin: a chat panel for an AI agent on your notes. The model runs in Ollama (more
// providers can follow); the core runs the conversation and the note tools
// (crates/ox-core/src/agent.rs). The open note and selection go along as context, the answer
// streams in, and any change to a note is asked for first.

import { createSignal, For, onCleanup, onMount, Show } from "solid-js";
import { createStore, produce } from "solid-js/store";
import { api } from "../../api";
import { activeNoteEditor } from "../../bridge";
import { onAgentEvent } from "../../bus";
import { followTarget, notePath, saveSettings } from "../../actions";
import type { PluginContext, PluginSpec } from "../../plugins";
import { showPanel } from "../../sidebars";
import { editorTick, notify } from "../../state";

interface Item {
  kind: "user" | "assistant" | "tool" | "notice" | "error";
  text: string;
  html?: string;
  thinking?: string;
  name?: string;
  args?: Record<string, unknown>;
  ok?: boolean;
  result?: string;
}

// The conversation outlives the panel (switching sidebar tabs remounts it).
const [items, setItems] = createStore<Item[]>([]);
let history: unknown[] = [];
const [running, setRunning] = createSignal<number | null>(null);
const [models, setModels] = createSignal<string[]>([]);
const [modelError, setModelError] = createSignal("");
const [draft, setDraft] = createSignal("");

/** `[[Note|alias]]` as links the panel can follow. */
function linkify(md: string): string {
  return md.replace(/\[\[([^\]|#\n]*)(#[^\]|\n]*)?(?:\|([^\]\n]+))?\]\]/g, (_, t: string, sub: string | undefined, alias: string | undefined) => {
    const target = `${t}${sub ?? ""}`;
    return `[${(alias ?? target).replace(/[[\]]/g, "")}](ox-note:${encodeURIComponent(target)})`;
  });
}

let renderTimer: number | undefined;
function renderSoon(index: number, now = false) {
  clearTimeout(renderTimer);
  const go = async () => {
    const it = items[index];
    if (!it || it.kind !== "assistant") return;
    try {
      const { html } = await api.markdownHtml(linkify(it.text));
      setItems(index, "html", html);
    } catch {
      /* keep the plain text */
    }
  };
  if (now) void go();
  else renderTimer = window.setTimeout(go, 250);
}

function contextText(includeNote: boolean): string {
  const ed = activeNoteEditor();
  if (!ed?.path) return "";
  const s = ed.view.state;
  const parts = [`Open note: ${ed.path}`];
  const { from, to } = s.selection.main;
  if (to > from) {
    const a = s.doc.lineAt(from).number;
    const b = s.doc.lineAt(to).number;
    const sel = s.sliceDoc(from, to);
    parts.push(`Selected text (lines ${a}–${b}):\n${(sel.length > 4000 ? sel.slice(0, 4000) + "…" : sel).split("\n").map((l) => `> ${l}`).join("\n")}`);
  }
  if (includeNote) {
    const text = s.doc.toString();
    parts.push(`Text of the open note${text.length > 8000 ? " (first part)" : ""}:\n~~~~\n${text.slice(0, 8000)}\n~~~~`);
  }
  return parts.join("\n\n");
}

async function loadModels(ctx: PluginContext) {
  try {
    const r = await api.agentModels(ctx.settings().url);
    setModels(r.models);
    setModelError(r.models.length ? "" : "Ollama has no models yet. Pull one with: ollama pull qwen3");
    if (!ctx.settings().model && r.models.length) await saveSettings({ "plugins.agent.model": r.models[0] });
  } catch (e) {
    setModels([]);
    setModelError(String((e as Error)?.message ?? e));
  }
}

async function send(ctx: PluginContext, text: string) {
  const s = ctx.settings();
  const q = text.trim();
  if (!q || running() != null) return;
  if (!s.model) {
    notify("Choose a model first (Ollama must be running)", "warn");
    return;
  }
  setDraft("");
  setItems(produce((l) => l.push({ kind: "user", text: q })));
  history.push({ role: "user", content: q });
  let current = -1;
  const assistant = () => {
    if (current < 0 || items[current]?.kind !== "assistant") {
      setItems(produce((l) => l.push({ kind: "assistant", text: "" })));
      current = items.length - 1;
    }
    return current;
  };
  let run: number;
  try {
    run = (
      await api.agentChat({
        url: s.url,
        model: s.model,
        messages: history,
        context: contextText(!!s.include_note),
        allow_writes: !!s.allow_writes,
        num_ctx: s.num_ctx ?? 0,
      })
    ).run;
  } catch (e) {
    history.pop();
    setItems(produce((l) => l.push({ kind: "error", text: String((e as Error)?.message ?? e) })));
    return;
  }
  setRunning(run);
  const off = onAgentEvent(run, (d: any) => {
    switch (d.kind) {
      case "delta": {
        const i = assistant();
        setItems(i, "text", (t) => t + d.text);
        renderSoon(i);
        break;
      }
      case "thinking": {
        const i = assistant();
        setItems(i, "thinking", (t) => (t ?? "") + d.text);
        break;
      }
      case "tool_call":
        setItems(produce((l) => l.push({ kind: "tool", text: "", name: d.name, args: d.args })));
        current = -1;
        break;
      case "tool_result": {
        const i = items.map((it, k) => (it.kind === "tool" && it.name === d.name && it.ok == null ? k : -1)).filter((k) => k >= 0).pop();
        if (i != null) {
          setItems(i, "ok", !!d.ok);
          setItems(i, "result", String(d.text ?? ""));
        }
        break;
      }
      case "notice":
        setItems(produce((l) => l.push({ kind: "notice", text: d.message })));
        break;
      case "done":
        history.push(...(d.messages ?? []));
        if (current >= 0) renderSoon(current, true);
        if (d.cancelled) setItems(produce((l) => l.push({ kind: "notice", text: "Stopped." })));
        off();
        setRunning(null);
        break;
      case "error":
        if (history.length && (history[history.length - 1] as any)?.role === "user") history.pop();
        setItems(produce((l) => l.push({ kind: "error", text: d.message })));
        off();
        setRunning(null);
        break;
    }
  });
}

function newChat() {
  const r = running();
  if (r != null) void api.agentCancel(r);
  history = [];
  setItems([]);
}

function toolLabel(it: Item): string {
  const a = it.args ?? {};
  const main = a.path ?? a.query ?? a.name ?? a.folder ?? a.tag ?? "";
  return `${it.name}${main ? ` · ${String(main).slice(0, 60)}` : ""}`;
}

function ChatPanel(props: { ctx: PluginContext }) {
  const s = () => props.ctx.settings();
  let list!: HTMLDivElement;
  let input!: HTMLTextAreaElement;
  onMount(() => {
    if (!models().length) void loadModels(props.ctx);
  });
  // Keep the newest message in view while answers stream in.
  const follow = new MutationObserver(() => {
    if (list.scrollHeight - list.scrollTop - list.clientHeight < 120) list.scrollTop = list.scrollHeight;
  });
  onMount(() => follow.observe(list, { childList: true, subtree: true, characterData: true }));
  onCleanup(() => follow.disconnect());

  const onClick = (e: MouseEvent) => {
    const a = (e.target as HTMLElement).closest("a");
    if (!a) return;
    e.preventDefault();
    const href = a.getAttribute("href") ?? "";
    if (href.startsWith("ox-note:")) void followTarget(decodeURIComponent(href.slice(8)), notePath() ?? "", { mode: e.button === 1 || e.ctrlKey || e.metaKey ? "tab" : "current" });
    else if (/^https?:/i.test(href)) window.open(href, "_blank", "noopener");
  };
  const note = () => {
    void running();
    // Again when an editor opens (a tab's editor is made after the tab).
    editorTick();
    return activeNoteEditor()?.path ?? null;
  };

  return (
    <div class="agent-panel">
      <div class="agent-head">
        <select
          class="agent-model"
          aria-label="Model"
          value={s().model}
          title={modelError() || "Ollama model"}
          onFocus={() => void loadModels(props.ctx)}
          onChange={(e) => void saveSettings({ "plugins.agent.model": e.currentTarget.value })}
        >
          <Show when={s().model && !models().includes(s().model)}>
            <option value={s().model}>{s().model}</option>
          </Show>
          <Show when={!s().model}>
            <option value="">No model</option>
          </Show>
          <For each={models()}>{(m) => <option value={m}>{m}</option>}</For>
        </select>
        <button type="button" class="btn small" title="Start a new conversation (agent:new)" onClick={newChat}>
          New
        </button>
      </div>
      <div class="agent-messages" ref={list} onClick={onClick} onAuxClick={(e) => e.button === 1 && onClick(e)} onMouseDown={(e) => e.button === 1 && (e.target as HTMLElement).closest("a") && e.preventDefault()}>
        <Show when={!items.length}>
          <div class="agent-empty">
            <Show when={modelError()} fallback={<p>Ask about your notes. The agent can search and read them{s().allow_writes ? ", and change them when you allow it" : ""}.</p>}>
              <p class="agent-error">{modelError()}</p>
              <button type="button" class="btn small" onClick={() => void loadModels(props.ctx)}>
                Try again
              </button>
            </Show>
          </div>
        </Show>
        <For each={items}>
          {(it) => (
            <div class={`agent-msg ${it.kind}`}>
              <Show when={it.kind === "tool"}>
                <details class="agent-tool" classList={{ failed: it.ok === false }}>
                  <summary>
                    <span class="agent-tool-dot" classList={{ busy: it.ok == null }} />
                    {toolLabel(it)}
                  </summary>
                  <pre>{it.result ?? "…"}</pre>
                </details>
              </Show>
              <Show when={it.kind === "assistant"}>
                <Show when={it.thinking}>
                  <details class="agent-thinking">
                    <summary>Thinking</summary>
                    <pre>{it.thinking}</pre>
                  </details>
                </Show>
                <Show when={it.html} fallback={<div class="agent-text plain">{it.text}</div>}>
                  <div class="agent-text" innerHTML={it.html} />
                </Show>
              </Show>
              <Show when={it.kind === "user" || it.kind === "notice" || it.kind === "error"}>
                <div class="agent-text plain">{it.text}</div>
              </Show>
            </div>
          )}
        </For>
      </div>
      <div class="agent-input">
        <div class="agent-context">
          <Show when={note()} fallback={<span>No note open</span>}>
            <span title="The open note (and selection) goes along with your question">{note()!.replace(/^.*\//, "")}</span>
          </Show>
          <label title="Send the open note's text too (agent setting)">
            <input type="checkbox" checked={!!s().include_note} onChange={(e) => void saveSettings({ "plugins.agent.include_note": e.currentTarget.checked })} /> note text
          </label>
        </div>
        <textarea
          ref={input}
          class="agent-box"
          // In a tab of its own, the chat's box takes the focus when the tab does.
          data-autofocus
          rows={3}
          placeholder="Ask about your notes… (Enter sends, Shift+Enter new line)"
          value={draft()}
          onInput={(e) => setDraft(e.currentTarget.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey && !e.isComposing) {
              e.preventDefault();
              void send(props.ctx, draft());
            }
          }}
        />
        <div class="agent-actions">
          <Show
            when={running() != null}
            fallback={
              <button type="button" class="btn small primary" disabled={!draft().trim()} onClick={() => void send(props.ctx, draft())}>
                Send
              </button>
            }
          >
            <button type="button" class="btn small" onClick={() => void api.agentCancel(running()!)}>
              Stop
            </button>
          </Show>
        </div>
      </div>
    </div>
  );
}

function focusInput() {
  showPanel("agent");
  requestAnimationFrame(() => document.querySelector<HTMLTextAreaElement>(".agent-box")?.focus());
}

/** Put a message in the chat's box for the user to send (other plugins' commands start
 * conversations this way, leaving the user in control). */
export function draftAgentMessage(text: string) {
  setDraft(text);
  focusInput();
}

export const agentPlugin: PluginSpec = {
  id: "agent",
  name: "Agent chat",
  description: "Chat with an AI agent about your notes, in a sidebar panel. It searches and reads notes with Ox's tools and asks before changing any. Runs on local models in Ollama.",
  defaultEnabled: true,
  settings: [
    { key: "provider", type: "select", name: "Provider", desc: "Where the model runs.", default: "ollama", options: [{ value: "ollama", label: "Ollama (local models)" }] },
    { key: "url", type: "text", name: "Ollama address", desc: "Where Ollama listens (plain http).", default: "http://localhost:11434", placeholder: "http://localhost:11434" },
    { key: "model", type: "text", name: "Model", desc: "An Ollama model that can call tools, e.g. qwen3 or llama3.1. The panel's menu lists the models you have.", default: "", placeholder: "qwen3:8b" },
    { key: "allow_writes", type: "toggle", name: "Let the agent change notes", desc: "Offers the tool that writes notes. Each change is shown to you to allow or refuse.", default: true },
    { key: "include_note", type: "toggle", name: "Send the open note's text", desc: "With every question (the first 8,000 characters). The note's name and the selection always go along.", default: true },
    { key: "num_ctx", type: "number", name: "Context window", desc: "Tokens the model may use (Ollama's num_ctx); larger fits more notes but needs more memory. 0 uses the model's default.", default: 16384, min: 0, max: 262144, unit: "tokens" },
  ],
  activate(ctx) {
    ctx.registerPanel({ id: "agent", title: "Agent", render: () => <ChatPanel ctx={ctx} />, home: { side: "right", section: "top" } });
    ctx.registerCommand(
      { id: "agent:show", title: "Agent: show the chat", run: focusInput },
      { id: "agent:new", title: "Agent: new conversation", run: newChat },
      {
        id: "agent:stop",
        title: "Agent: stop answering",
        run: () => {
          const r = running();
          if (r != null) void api.agentCancel(r);
        },
      },
      {
        id: "agent:ask-selection",
        title: "Agent: ask about the selection",
        run: () => {
          const ed = activeNoteEditor();
          const sel = ed ? ed.view.state.sliceDoc(ed.view.state.selection.main.from, ed.view.state.selection.main.to) : "";
          if (sel.trim() && !draft().trim()) setDraft("Explain the selected text.");
          focusInput();
        },
      },
    );
    let url = ctx.settings().url;
    ctx.onSettingsChange(() => {
      if (ctx.settings().url === url) return;
      url = ctx.settings().url;
      setModels([]);
      setModelError("");
      void loadModels(ctx);
    });
  },
};
