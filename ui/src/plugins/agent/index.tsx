// The Agent plugin: a chat panel for an AI agent on your notes (P18). The core keeps the
// conversation and runs the agent (crates/ox-core/src/agent/): Ox's own on a model in Ollama, or
// a harness such as Hermes or Claude Code over the Agent Client Protocol. The panel draws a copy,
// kept up to date by numbered events, and fetched whole again after a reconnect or a missed
// event. The open note and selection go along as context, the answer streams in, and anything
// an agent wants to change is asked for first. A notes-only conversation (P21) sees only the notes
// chosen for it, shown as chips below the box.

import { createSignal, For, onCleanup, onMount, Show } from "solid-js";
import { createStore, produce, reconcile } from "solid-js/store";
import { api } from "../../api";
import { activeNoteEditor } from "../../bridge";
import { onAgentEvent, onAgentResync } from "../../bus";
import { runCommand } from "../../commands";
import { confirmModal, Picker, promptModal } from "../../components/modals";
import { rank } from "../../fuzzy";
import { followTarget, notePath, openPath, saveSettings } from "../../actions";
import type { PluginContext, PluginSpec } from "../../plugins";
import { showPanel } from "../../sidebars";
import { closeModal, editorTick, notify, openModal } from "../../state";
import { askPermission, type Asking } from "./approve";
import {
  agentName,
  applyEvent,
  diffView,
  emptyText,
  historyRow,
  linkify,
  modelChoices,
  noteLabel,
  notePickRows,
  notesCount,
  notesOnly,
  sendsContext,
  statusText,
  step,
  toolLabel,
  usableAgents,
  usageText,
  withNote,
  withoutNote,
  type NotePick,
  type AgentEvent,
  type AgentInfo,
  type AgentSessionEntry,
  type AgentSnapshot,
  type Conv,
  type Item,
} from "./model";

// The conversation outlives the panel (switching sidebar tabs remounts it).
const [conv, setConv] = createStore<Conv & { id: string | null }>({ id: null, state: null, items: [], seq: 0 });
const [html, setHtml] = createStore<Record<number, string>>({});
const [agents, setAgents] = createSignal<AgentInfo[]>([]);
const [models, setModels] = createSignal<string[]>([]);
const [modelError, setModelError] = createSignal("");
const [draft, setDraft] = createSignal("");
const [now, setNow] = createSignal(Date.now());
let ctxRef: PluginContext | null = null;
/** While a conversation is fetched, its events wait here. */
let loading: { id: string; queued: [number, AgentEvent][] } | null = null;
let asking: { id: number; dialog: Asking } | null = null;
const backgroundAsked = new Set<number>();

const settings = () => ctxRef?.settings() ?? {};

function renderSoon(index: number, at = 250) {
  const go = async () => {
    const it = conv.items[index];
    if (!it || it.kind !== "assistant" || !it.text) return;
    try {
      const { html: h } = await api.markdownHtml(linkify(it.text));
      if (conv.items[index] === it || conv.items[index]?.text === it.text) setHtml(index, h);
    } catch {
      /* keep the plain text */
    }
  };
  const key = `r${index}`;
  clearTimeout(timers.get(key));
  timers.set(key, window.setTimeout(go, at));
}
const timers = new Map<string, number>();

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

async function loadModels() {
  try {
    const r = await api.agentModels(settings().url);
    setModels(r.models);
    setModelError(r.models.length ? "" : "Ollama has no models yet. Pull one with: ollama pull qwen3");
    if (!settings().model && r.models.length) await saveSettings({ "plugins.agent.model": r.models[0] });
  } catch (e) {
    setModels([]);
    setModelError(String((e as Error)?.message ?? e));
  }
}

async function loadAgents() {
  try {
    setAgents((await api.agentAgents()).agents);
  } catch {
    /* the list stays as it was */
  }
}

/** Show the conversation's request for permission, or take it away once answered. */
function syncPermission() {
  const p = conv.state?.permission ?? null;
  if (asking && asking.id !== p?.id) {
    asking.dialog.dismiss();
    asking = null;
  }
  if (p && !asking && conv.id) {
    const id = conv.id;
    showPanel("agent");
    asking = {
      id: p.id,
      dialog: askPermission(p, (option) => {
        asking = null;
        void api.agentPermission(id, p.id, option).catch((e) => notify(String((e as Error)?.message ?? e), "error"));
      }),
    };
  }
}

function show(snap: AgentSnapshot) {
  setHtml(reconcile({}));
  setConv({ id: snap.state.id, state: snap.state, items: snap.items, seq: snap.seq });
  snap.items.forEach((it, i) => it.kind === "assistant" && renderSoon(i, 0));
  syncPermission();
}

/** Fetch a conversation whole and show it; events that come meanwhile are applied after. */
async function openConversation(id: string) {
  loading = { id, queued: [] };
  try {
    const snap = await api.agentOpen(id);
    const queued = loading?.id === id ? loading.queued : [];
    loading = null;
    show(snap);
    for (const [seq, e] of queued) apply(id, seq, e);
  } catch (e) {
    loading = null;
    notify(String((e as Error)?.message ?? e), "error");
  }
}

function apply(session: string, seq: number, e: AgentEvent) {
  if (session !== conv.id) return;
  const s = step(conv.seq, seq);
  if (s === "stale") return;
  if (s === "gap") {
    void openConversation(session);
    return;
  }
  setConv(produce((c) => applyEvent(c, seq, e)));
  if (e.kind === "item" || e.kind === "delta") {
    if (conv.items[e.index]?.kind === "assistant") renderSoon(e.index, e.kind === "item" && !conv.state?.running ? 0 : 250);
  }
  if (e.kind === "state") {
    syncPermission();
    // The last answer in full once the turn is over.
    if (!e.state.running) conv.items.forEach((it, i) => it.kind === "assistant" && i >= conv.items.length - 3 && renderSoon(i, 0));
  }
}

function onEvent(session: string, seq: number, data: AgentEvent) {
  if (loading?.id === session) {
    loading.queued.push([seq, data]);
    return;
  }
  if (session === conv.id) return apply(session, seq, data);
  // Another conversation, still answering in the background, asks something.
  if (data.kind === "state" && data.state.permission && !backgroundAsked.has(data.state.permission.id)) {
    backgroundAsked.add(data.state.permission.id);
    notify(`“${data.state.title}” is waiting for your approval. Open it with agent:history.`, "warn");
  }
}

function defaultAgent(): string {
  const want = String(settings().agent || "ollama");
  return agents().some((a) => a.id === want && a.found) ? want : "ollama";
}

/** Start a conversation: on the whole vault, or, with `notes`, on those notes alone. */
async function newConversation(agent?: string, notes?: string[]): Promise<boolean> {
  // The default is checked against the agents found on this computer: load them first.
  if (!agent) {
    if (!agents().length) await loadAgents();
    agent = defaultAgent();
  }
  // "New conversations see: the notes you choose" starts with the open note.
  if (!notes && settings().access === "notes") {
    const open = activeNoteEditor()?.path;
    notes = open ? [open] : [];
  }
  try {
    const model = agent === "ollama" ? String(settings().model ?? "") : "";
    show(await api.agentNew(agent, model, notes ? "notes" : "", notes ?? []));
    return true;
  } catch (e) {
    notify(String((e as Error)?.message ?? e), "error");
    return false;
  }
}

/** The conversation shown last, or the newest, or a new one. */
async function ensureConversation() {
  if (conv.id) return;
  try {
    const { sessions } = await api.agentSessions();
    if (conv.id) return;
    if (sessions.length) await openConversation(sessions[0].id);
    else await newConversation();
  } catch (e) {
    notify(String((e as Error)?.message ?? e), "error");
  }
}

async function send(text: string) {
  const q = text.trim();
  if (!q || conv.state?.running) return;
  if (!conv.id) await ensureConversation();
  const id = conv.id;
  if (!id) return;
  const s = settings();
  setDraft("");
  // A notes-only conversation is told of the open note only when it is one of its notes, and
  // has the notes' text already.
  const open = activeNoteEditor()?.path ?? "";
  const context = sendsContext(conv.state, open) ? contextText(!!s.include_note && !notesOnly(conv.state)) : "";
  try {
    await api.agentPrompt(
      id,
      q,
      context,
      {
        url: s.url,
        model: conv.state?.model || s.model || "",
        allow_writes: !!s.allow_writes,
        num_ctx: s.num_ctx ?? 0,
        idle_timeout: s.idle_timeout ?? 0,
      },
      open,
    );
  } catch (e) {
    setDraft(q);
    notify(String((e as Error)?.message ?? e), "warn");
  }
}

function stop() {
  if (conv.id && conv.state?.running) void api.agentCancel(conv.id);
}

async function chooseAgent(forNotes = false): Promise<AgentInfo | null> {
  await loadAgents();
  const list = usableAgents(agents(), defaultAgent());
  if (list.length <= 1) return list[0] ?? null;
  // For a notes-only conversation, a harness that has no sandbox here says so.
  const detail = (a: AgentInfo) => (a.kind === "builtin" ? "Ox's own agent, on a model in Ollama" : forNotes && a.sandbox ? a.sandbox : a.command);
  return new Promise((resolve) => {
    openModal(
      () => (
        <Picker<AgentInfo>
          placeholder={forNotes ? "A conversation on these notes only, with…" : "New conversation with…"}
          source={(q) => rank(list, q, (a) => a.name).map((r) => r.item)}
          row={(a) => ({ label: a.name, detail: detail(a), icon: "✦" })}
          onPick={(a) => {
            resolve(a);
            closeModal(false);
          }}
        />
      ),
      () => resolve(null),
    );
  });
}

async function startNew(pick: boolean) {
  await loadAgents();
  if (!pick && usableAgents(agents(), defaultAgent()).length <= 1) return newConversation();
  const a = await chooseAgent();
  if (a) {
    await newConversation(a.id);
    focusInput();
  }
}

/** Distinct note paths from the switcher's hits. */
async function findNotes(q: string): Promise<string[]> {
  const { hits } = await api.switcher(q, { limit: 60, notes_only: true, headings: false });
  return [...new Set(hits.map((h) => h.path))];
}

/** Choose notes: Enter adds the highlighted note (or takes a chosen one off), and the first row
 * starts with them. With `one`, the first note picked is the answer. */
function chooseNotes(initial: string[], opts: { one?: boolean; placeholder?: string } = {}): Promise<string[] | null> {
  return new Promise((resolve) => {
    let gen = 0;
    let done = false;
    const finish = (v: string[] | null) => {
      if (done) return;
      done = true;
      resolve(v);
    };
    const open = (chosen: string[]) => {
      const my = ++gen;
      openModal(
        () => (
          <Picker<NotePick>
            placeholder={opts.placeholder ?? "Find a note to add… (Enter adds it; the first row starts the conversation)"}
            source={async (q) => notePickRows(opts.one ? [] : chosen, q.trim() ? await findNotes(q) : opts.one ? [] : [], q)}
            row={(r) =>
              r.kind === "start"
                ? { label: r.count === 1 ? "Start with this note" : `Start with these ${r.count} notes`, icon: "▶" }
                : { label: noteLabel(r.path), detail: r.chosen ? `${r.path} · chosen (Enter takes it off)` : r.path, icon: r.chosen ? "✓" : "+" }
            }
            empty={(q) => (q.trim() ? "No note by that name" : "Type to find a note")}
            onPick={(r) => {
              if (!r) return;
              if (opts.one && r.kind === "note") {
                finish([r.path]);
                closeModal(false);
              } else if (r.kind === "start") {
                finish(chosen);
                closeModal(false);
              } else open(r.chosen ? withoutNote(chosen, r.path) : withNote(chosen, r.path));
            }}
          />
        ),
        () => {
          if (my === gen) finish(null);
        },
      );
    };
    open(initial);
  });
}

/** A notes-only conversation on `notes`, with the agent picked (when there is more than one). */
async function startOnNotes(notes: string[]) {
  const a = await chooseAgent(true);
  if (a && (await newConversation(a.id, notes))) focusInput();
}

async function newOnNote() {
  const open = activeNoteEditor()?.path;
  if (!open) {
    notify("Open a note first: the conversation will see that note only.", "warn");
    return;
  }
  await startOnNotes([open]);
}

async function newOnNotes() {
  const open = activeNoteEditor()?.path;
  const notes = await chooseNotes(open ? [open] : []);
  if (notes?.length) await startOnNotes(notes);
}

/** Change the notes of the conversation shown. */
async function setNotes(notes: string[]) {
  if (!conv.id) return;
  try {
    show(await api.agentSetNotes(conv.id, notes));
  } catch (e) {
    notify(String((e as Error)?.message ?? e), "error");
  }
}

function needsNotesOnly(): boolean {
  if (notesOnly(conv.state)) return true;
  notify("This conversation is on the whole vault. Start one on chosen notes with agent:new-on-notes.", "warn");
  return false;
}

/** Add a note to the conversation: the open note, or one picked when it is already there (or `pick`). */
async function addNote(pick = false) {
  if (!needsNotesOnly()) return;
  const notes = conv.state?.notes ?? [];
  const open = activeNoteEditor()?.path;
  if (!pick && open && !notes.includes(open)) return setNotes(withNote(notes, open));
  const got = await chooseNotes([], { one: true, placeholder: "Add a note to this conversation…" });
  if (got?.[0]) await setNotes(withNote(notes, got[0]));
}

async function removeNote() {
  if (!needsNotesOnly()) return;
  const notes = conv.state?.notes ?? [];
  if (!notes.length) {
    notify("This conversation has no notes.");
    return;
  }
  openModal(() => (
    <Picker<string>
      placeholder="Take a note off this conversation…"
      source={(q) => rank(notes, q, (n) => n).map((r) => r.item)}
      row={(n) => ({ label: noteLabel(n), detail: n, icon: "×" })}
      onPick={(n) => {
        closeModal();
        if (n) void setNotes(withoutNote(notes, n));
      }}
    />
  ));
}

async function history() {
  await loadAgents();
  let list: AgentSessionEntry[] = [];
  try {
    list = (await api.agentSessions()).sessions;
  } catch (e) {
    notify(String((e as Error)?.message ?? e), "error");
    return;
  }
  if (!list.length) {
    notify("No conversations yet.");
    return;
  }
  const t = Date.now();
  openModal(
    () => (
      <Picker<AgentSessionEntry>
        placeholder="Open a conversation… (Shift+Enter deletes it)"
        source={(q) => rank(list, q, (e) => `${e.title} ${agentName(e.agent, agents())}`).map((r) => r.item)}
        row={(e) => ({ ...historyRow(e, agents(), t), icon: e.running ? "●" : "✦" })}
        onPick={(e, how) => {
          closeModal(false);
          if (!e) return;
          if (how === "split") void deleteConversation(e.id, e.title);
          else {
            void openConversation(e.id);
            focusInput();
          }
        }}
      />
    ),
  );
}

async function deleteConversation(id = conv.id ?? "", title = conv.state?.title ?? "") {
  if (!id) return;
  if (!(await confirmModal(`Delete the conversation “${title || "Conversation"}”? It cannot be brought back.`, "Delete"))) return;
  try {
    await api.agentDelete(id);
    if (id === conv.id) {
      setConv({ id: null, state: null, items: [], seq: 0 });
      await ensureConversation();
    }
  } catch (e) {
    notify(String((e as Error)?.message ?? e), "error");
  }
}

async function renameConversation() {
  if (!conv.id || !conv.state) return;
  const t = await promptModal({ title: "Rename the conversation", value: conv.state.title });
  if (t?.trim()) await api.agentRename(conv.id, t.trim()).catch((e) => notify(String((e as Error)?.message ?? e), "error"));
}

async function setModel(value: string) {
  const st = conv.state;
  if (!value) return;
  if (!st || st.agent === "ollama") await saveSettings({ "plugins.agent.model": value });
  else await saveSettings({ [`plugins.agent.models.${st.agent}`]: value });
  if (conv.id) {
    const opt = st && st.agent !== "ollama" ? (st.options.find((o) => o.category === "model")?.id ?? "model") : "model";
    await api.agentSetOption(conv.id, opt, value).catch((e) => notify(String((e as Error)?.message ?? e), "error"));
  }
}

async function pickModel() {
  if (!conv.state) await ensureConversation();
  if ((conv.state?.agent ?? "ollama") === "ollama") await loadModels();
  const choices = modelChoices(conv.state, models(), String(settings().model ?? ""));
  if (!choices.length) {
    notify(modelError() || "This agent offers no choice of model.", "warn");
    return;
  }
  openModal(() => (
    <Picker<{ value: string; name: string }>
      placeholder="Model…"
      source={(q) => rank(choices, q, (c) => c.name).map((r) => r.item)}
      row={(c) => ({ label: c.name, detail: c.value === (conv.state?.model || settings().model) ? "current" : c.value !== c.name ? c.value : "" })}
      onPick={(c) => {
        closeModal();
        if (c) void setModel(c.value);
      }}
    />
  ));
}

function focusInput() {
  showPanel("agent");
  requestAnimationFrame(() => document.querySelector<HTMLTextAreaElement>(".agent-box")?.focus());
}

function ToolItem(props: { it: Item }) {
  const busy = () => props.it.status === "pending" || props.it.status === "in_progress";
  return (
    <details class="agent-tool" classList={{ failed: props.it.status === "failed" }}>
      <summary>
        <span class="agent-tool-dot" classList={{ busy: busy() }} />
        {toolLabel(props.it)}
      </summary>
      <For each={props.it.diffs ?? []}>
        {(d) => (
          <pre class="agent-diff-lines">
            <div class="agent-diff-path">{d.path}</div>
            <For each={diffView(d.old, d.new).slice(0, 200)}>
              {(l) => <div class={`agent-diff-line op-${l.op === " " ? "same" : l.op === "-" ? "del" : l.op === "+" ? "add" : "gap"}`}>{l.op === "…" ? `… ${l.text}` : `${l.op} ${l.text}`}</div>}
            </For>
          </pre>
        )}
      </For>
      <Show when={props.it.result || !(props.it.diffs ?? []).length}>
        <pre>{props.it.result || (busy() ? "…" : "")}</pre>
      </Show>
    </details>
  );
}

function PlanItem(props: { it: Item }) {
  const mark = (s?: string) => (s === "completed" ? "✓" : s === "in_progress" ? "◐" : "○");
  return (
    <div class="agent-plan">
      <For each={props.it.entries ?? []}>
        {(e) => (
          <div class="agent-plan-entry" classList={{ done: e.status === "completed" }}>
            <span class="agent-plan-mark">{mark(e.status)}</span> {e.content}
          </div>
        )}
      </For>
    </div>
  );
}

function ChatPanel(props: { ctx: PluginContext }) {
  const s = () => props.ctx.settings();
  let list!: HTMLDivElement;
  const tick = window.setInterval(() => setNow(Date.now()), 1000);
  onCleanup(() => clearInterval(tick));
  onMount(() => {
    void loadAgents();
    if (!models().length) void loadModels();
    void ensureConversation();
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
    void conv.state?.running;
    // Again when an editor opens (a tab's editor is made after the tab).
    editorTick();
    return activeNoteEditor()?.path ?? null;
  };
  const agentLabel = () => agentName(conv.state?.agent ?? defaultAgent(), agents());
  const builtin = () => (conv.state?.agent ?? "ollama") === "ollama";
  const choices = () => modelChoices(conv.state, models(), String(s().model ?? ""));
  const currentModel = () => conv.state?.model || (builtin() ? String(s().model ?? "") : "");
  const modes = () => conv.state?.options.find((o) => o.category === "mode") ?? null;
  const running = () => !!conv.state?.running;
  const readonly = () => conv.state?.readonly ?? "";
  const only = () => notesOnly(conv.state);
  const notes = () => conv.state?.notes ?? [];
  const openNote = (path: string, e: MouseEvent) => void openPath(path, { mode: e.button === 1 || e.ctrlKey || e.metaKey ? "tab" : "current" });

  return (
    <div class="agent-panel">
      <div class="agent-head">
        <button type="button" class="agent-title" title="Earlier conversations (agent:history); double-click to rename" onClick={() => void history()} onDblClick={() => void renameConversation()}>
          <span class="agent-title-text">{conv.state?.title || "New conversation"}</span>
          <span class="agent-title-agent">{agentLabel()}</span>
          <Show when={only()}>
            <span class="agent-title-only" title="This conversation's agent sees only its notes (below the box), nothing else of the vault">
              {notesCount(notes().length)}
            </span>
          </Show>
        </button>
        <button type="button" class="btn small" title="Start a new conversation (agent:new)" onClick={() => void startNew(false)}>
          New
        </button>
      </div>
      <div class="agent-messages" ref={list} onClick={onClick} onAuxClick={(e) => e.button === 1 && onClick(e)} onMouseDown={(e) => e.button === 1 && (e.target as HTMLElement).closest("a") && e.preventDefault()}>
        <Show when={!conv.items.length}>
          <div class="agent-empty">
            <Show
              when={builtin() && modelError()}
              fallback={
                <p>{emptyText(conv.state, agentLabel(), builtin(), !!s().allow_writes)}</p>
              }
            >
              <p class="agent-error">{modelError()}</p>
              <button type="button" class="btn small" onClick={() => void loadModels()}>
                Try again
              </button>
            </Show>
          </div>
        </Show>
        <For each={conv.items}>
          {(it, i) => (
            <div class={`agent-msg ${it.kind}`} classList={{ warn: !!it.reason && it.reason !== "cancelled" && it.kind === "notice" }}>
              <Show when={it.kind === "tool"}>
                <ToolItem it={it} />
              </Show>
              <Show when={it.kind === "plan"}>
                <PlanItem it={it} />
              </Show>
              <Show when={it.kind === "assistant"}>
                <Show when={it.thinking}>
                  <details class="agent-thinking" open={running() && i() === conv.items.length - 1 && !it.text}>
                    <summary>Thinking</summary>
                    <pre>{it.thinking}</pre>
                  </details>
                </Show>
                <Show when={html[i()] && !(running() && i() === conv.items.length - 1)} fallback={<div class="agent-text plain">{it.text}</div>}>
                  <div class="agent-text" innerHTML={html[i()]} />
                </Show>
              </Show>
              <Show when={it.kind === "user" || it.kind === "notice" || it.kind === "error"}>
                <div class="agent-text plain">{it.text}</div>
                <Show when={it.kind === "error" && it.reason === "auth"}>
                  <button type="button" class="btn small" onClick={() => void runCommand("terminal:open")}>
                    Open a terminal
                  </button>
                </Show>
              </Show>
            </div>
          )}
        </For>
      </div>
      <Show when={conv.state?.status}>
        {(st) => (
          <div class="agent-status" role="status">
            <span class="agent-tool-dot busy" />
            {statusText(st(), agentLabel(), now())}
          </div>
        )}
      </Show>
      <Show when={readonly()}>
        <div class="agent-readonly">
          <span>{readonly()}</span>
          <button type="button" class="btn small" onClick={() => void newConversation(conv.state?.agent)}>
            New conversation
          </button>
        </div>
      </Show>
      <div class="agent-input">
        <Show
          when={only()}
          fallback={
            <div class="agent-context">
              <Show when={note()} fallback={<span>No note open</span>}>
                <span title="The open note (and selection) goes along with your question">{note()!.replace(/^.*\//, "")}</span>
              </Show>
              <label title="Send the open note's text too (agent setting)">
                <input type="checkbox" checked={!!s().include_note} onChange={(e) => void saveSettings({ "plugins.agent.include_note": e.currentTarget.checked })} /> note text
              </label>
            </div>
          }
        >
          <div class="agent-notes" title="The only notes this conversation's agent sees">
            <For each={notes()}>
              {(n) => (
                <span class="agent-note" classList={{ open: n === note() }}>
                  <button type="button" class="agent-note-name" title={`${n} (click opens it)`} onClick={(e) => openNote(n, e)} onAuxClick={(e) => e.button === 1 && openNote(n, e)}>
                    {noteLabel(n)}
                  </button>
                  <button type="button" class="agent-note-off" title={`Take ${noteLabel(n)} off this conversation (agent:remove-note)`} disabled={running()} onClick={() => void setNotes(withoutNote(notes(), n))}>
                    ×
                  </button>
                </span>
              )}
            </For>
            <button type="button" class="agent-note-add" title="Add a note (agent:add-note)" disabled={running() || !!readonly()} onClick={() => void addNote(true)}>
              +
            </button>
          </div>
          <Show when={note() && !notes().includes(note()!)}>
            <div class="agent-context agent-not-here">
              <span>{noteLabel(note()!)} is not in this conversation</span>
              <button type="button" class="btn small" disabled={running() || !!readonly()} onClick={() => void setNotes(withNote(notes(), note()!))}>
                Add it
              </button>
            </div>
          </Show>
        </Show>
        <textarea
          class="agent-box"
          // In a tab of its own, the chat's box takes the focus when the tab does.
          data-autofocus
          rows={3}
          disabled={!!readonly()}
          placeholder={`Ask ${agentLabel()} about your notes… (Enter sends, Shift+Enter new line)`}
          value={draft()}
          onInput={(e) => setDraft(e.currentTarget.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey && !e.isComposing) {
              e.preventDefault();
              void send(draft());
            }
          }}
        />
        <div class="agent-actions">
          <select
            class="agent-menu agent-model"
            aria-label="Model"
            value={currentModel()}
            title={(builtin() && modelError()) || `Model (agent:model)`}
            onFocus={() => builtin() && void loadModels()}
            onChange={(e) => void setModel(e.currentTarget.value)}
          >
            <Show when={!currentModel()}>
              <option value="">{builtin() ? "No model" : "Model"}</option>
            </Show>
            <For each={choices()}>{(m) => <option value={m.value}>{m.name}</option>}</For>
          </select>
          <Show when={modes()}>
            {(m) => (
              <select
                class="agent-menu agent-mode"
                aria-label={m().name}
                title={m().name}
                value={m().current}
                onChange={(e) => conv.id && void api.agentSetOption(conv.id, m().id, e.currentTarget.value).catch((err) => notify(String(err?.message ?? err), "error"))}
              >
                <For each={m().options}>{(o) => <option value={o.value}>{o.name}</option>}</For>
              </select>
            )}
          </Show>
          <span class="agent-usage" title="How full the model's context window is">
            {usageText(conv.state?.usage)}
          </span>
          <Show
            when={running()}
            fallback={
              <button type="button" class="btn small primary agent-send" disabled={!draft().trim() || !!readonly()} onClick={() => void send(draft())}>
                Send
              </button>
            }
          >
            <button type="button" class="btn small agent-send" onClick={stop}>
              Stop
            </button>
          </Show>
        </div>
      </div>
    </div>
  );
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
  description:
    "Chat with an AI agent about your notes, in a sidebar panel: Ox's own on local models in Ollama, or a harness such as Hermes, Claude Code or OpenCode. It searches and reads notes with Ox's tools and asks before changing any. Conversations are kept in .ox/chats/.",
  defaultEnabled: true,
  settings: [
    {
      key: "access",
      type: "select",
      name: "New conversations see",
      desc: "What New starts: a conversation on the whole vault, or one whose agent sees only the notes you choose (the open note to start with). agent:new-on-note and agent:new-on-notes start one on chosen notes either way.",
      default: "vault",
      options: [
        { value: "vault", label: "The whole vault" },
        { value: "notes", label: "Only the notes you choose" },
      ],
    },
    { key: "agent", type: "text", name: "Agent", desc: "Who new conversations are with: ollama (Ox's own), hermes, claude-code, opencode, or one of this computer's own agents. One that is not found here falls back to Ollama.", default: "ollama", placeholder: "ollama" },
    { key: "url", type: "text", name: "Ollama address", desc: "Where Ollama listens (plain http).", default: "http://localhost:11434", placeholder: "http://localhost:11434" },
    { key: "model", type: "text", name: "Model", desc: "An Ollama model that can call tools, e.g. qwen3 or llama3.1. The menu below the question box lists the models you have.", default: "", placeholder: "qwen3:8b" },
    { key: "allow_writes", type: "toggle", name: "Let the agent change notes", desc: "Offers Ox's own agent the tool that writes notes. Each change is shown to you to allow or refuse.", default: true },
    { key: "include_note", type: "toggle", name: "Send the open note's text", desc: "With every question (the first 8,000 characters). The note's name and the selection always go along.", default: true },
    { key: "num_ctx", type: "number", name: "Context window", desc: "Tokens the model may use (Ollama's num_ctx); larger fits more notes but needs more memory. 0 uses the model's default.", default: 16384, min: 0, max: 262144, unit: "tokens" },
    { key: "idle_timeout", type: "number", name: "Give up after", desc: "Seconds without a word from Ollama before an answer is given up (loading a large model can take a while).", default: 300, min: 10, max: 3600, unit: "s" },
  ],
  activate(ctx) {
    ctxRef = ctx;
    ctx.registerPanel({ id: "agent", title: "Agent", render: () => <ChatPanel ctx={ctx} />, home: { side: "right", section: "top" } });
    ctx.registerCommand(
      { id: "agent:show", title: "Agent: show the chat", run: focusInput },
      { id: "agent:new", title: "Agent: new conversation", run: () => void startNew(false).then(focusInput) },
      { id: "agent:new-with", title: "Agent: new conversation with…", run: () => void startNew(true) },
      { id: "agent:new-on-note", title: "Agent: new conversation on this note", run: () => void newOnNote() },
      { id: "agent:new-on-notes", title: "Agent: new conversation on chosen notes…", run: () => void newOnNotes() },
      { id: "agent:add-note", title: "Agent: add the open note to the conversation", run: () => void addNote() },
      { id: "agent:remove-note", title: "Agent: take a note off the conversation", run: () => void removeNote() },
      { id: "agent:history", title: "Agent: open an earlier conversation", run: () => void history() },
      { id: "agent:model", title: "Agent: choose the model", run: () => void pickModel() },
      { id: "agent:rename", title: "Agent: rename the conversation", run: () => void renameConversation() },
      { id: "agent:delete", title: "Agent: delete the conversation", run: () => void deleteConversation() },
      { id: "agent:stop", title: "Agent: stop answering", run: stop },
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
    const offEvents = onAgentEvent((session, seq, data) => onEvent(session, seq, data as AgentEvent));
    const offResync = onAgentResync(() => {
      if (conv.id) void openConversation(conv.id);
    });
    ctx.onDisable(() => {
      offEvents();
      offResync();
      asking?.dialog.dismiss();
      asking = null;
      // Harnesses stop with the plugin.
      void api.agentShutdown().catch(() => {});
    });
    let url = ctx.settings().url;
    ctx.onSettingsChange(() => {
      if (ctx.settings().url === url) return;
      url = ctx.settings().url;
      setModels([]);
      setModelError("");
      void loadModels();
    });
  },
};
