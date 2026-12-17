// The Comments panel: the active note's threads in the order they come in it, or every thread in
// the vault, newest first. Keys: j/k (or the arrows) move through the threads, Enter goes to one
// (Ctrl+Enter: the note in a new tab), r replies, e edits your last remark, x resolves, / finds
// in the vault's; in a reply box Enter sends, Shift+Enter starts a new line, Esc cancels.

import { noteStem } from "../../notekind";
import { createEffect, createMemo, createResource, createSignal, For, Index, on, onCleanup, onMount, Show } from "solid-js";
import { api } from "../../api";
import { bringNoteForward, focusActive, notePath as contextPath } from "../../actions";
import { onIndexChange } from "../../bus";
import { commentKind, parseDoc, type ListedThread, type Remark, type Thread } from "../../comments";
import { activeTab, noteTab } from "../../layout";
import { colorOf, initials } from "../../people";
import { config, docTick, editorTick, notify } from "../../state";
import { codeThreads, codeTick } from "./code";
import { countText, editable, filterThreads, isMine, mergeThreads, when } from "./model";
import { applyOp, goToThread, openThread, shownEditor } from "./ops";

export type Mode = "note" | "all";
export const [mode, setMode] = createSignal<Mode>("note");
const [all, setAll] = createSignal<ListedThread[] | null>(null);
const [allFailed, setAllFailed] = createSignal<string | null>(null);
/** The thread the panel points at (its label, and its note in the vault's list). */
const [current, setCurrent] = createSignal<string | null>(null);

/** Read every thread in the vault again (the vault's list shows them). */
export async function loadAll() {
  try {
    setAll(await api.commentsAll());
    setAllFailed(null);
  } catch (e) {
    setAllFailed((e as Error).message);
  }
}

/** Point the panel at a thread, as the editor's cursor moves to it. */
export function pointAt(id: string | null) {
  setCurrent(id);
}

const nameOf = (p: string) => noteStem(p);
const inNewTab = (e: MouseEvent | KeyboardEvent) => ("button" in e && e.button === 1) || e.ctrlKey || e.metaKey;

export function focusCommentsPanel() {
  const go = () => {
    const p = document.querySelector<HTMLElement>(".comments-panel");
    if (!p) return false;
    (p.querySelector<HTMLElement>(".comment-card.current") ?? p.querySelector<HTMLElement>(".comment-card") ?? p).focus();
    return true;
  };
  if (!go()) requestAnimationFrame(go);
}

export function CommentsPanel() {
  let el!: HTMLDivElement;
  let find!: HTMLInputElement;
  const [q, setQ] = createSignal("");
  /** The card whose box is open, and what for. */
  const [box, setBox] = createSignal<{ key: string; kind: "reply" | "edit"; reply?: number; value: string } | null>(null);

  // The note shown, read again as it changes (docTick is debounced, so not on every key), and at
  // once after the panel changes it.
  const [changed, setChanged] = createSignal(0);
  const note = createMemo(() => {
    changed();
    docTick();
    editorTick();
    codeTick();
    activeTab();
    // The note's, also while the panel is in a tab of its own.
    const ed = shownEditor(noteTab());
    const kind = commentKind(ed?.path);
    if (!ed?.path || !kind) return null;
    return { path: ed.path, view: ed.view, doc: ed.view.state.doc, kind };
  });
  // Read once per version of the note: the same threads (and cards) until it changes.
  const parsed = createMemo(() => {
    const n = note();
    return n ? parseDoc(n.doc, n.kind) : null;
  });
  // With the threads on code (a notebook's code cells, a paired note's code blocks), in place.
  const inNote = createMemo(() => {
    const n = note();
    return n ? mergeThreads(parsed()?.threads ?? [], codeThreads(n.view.state).map((p) => p.thread)) : [];
  });
  // A note that takes comments but is not in an editor (an HTML note shown rendered): its threads
  // as saved, read again when notes change.
  const [saved, setSaved] = createSignal(0);
  const offIndex = onIndexChange(() => setSaved((n) => n + 1));
  onCleanup(offIndex);
  const unedited = createMemo(() => {
    activeTab();
    const p = contextPath();
    return !note() && commentKind(p) ? p : null;
  });
  const [savedThreads] = createResource(
    () => (unedited() ? { path: unedited()!, n: saved() } : null),
    ({ path }) => api.commentsList(path).catch(() => [] as Thread[]),
  );
  const threads = createMemo(() => (note() ? inNote() : unedited() ? (savedThreads.latest ?? []) : []));
  const notePath = createMemo(() => note()?.path ?? unedited());
  // Your name, for which remarks you may edit (it can differ between repositories).
  const [me] = createResource(
    () => notePath() ?? "",
    async (p) => (await api.peopleMe(p || undefined).catch(() => null))?.name ?? null,
  );
  // The same card for the same thread while the note does not change, so focus and an open
  // reply box stay as the cursor moves.
  const listed = new WeakMap<Thread, ListedThread>();
  const asListed = (t: Thread, path: string) => {
    let l = listed.get(t);
    if (l?.path !== path) listed.set(t, (l = { ...t, path }));
    return l;
  };
  const shown = createMemo(() => (mode() === "all" ? filterThreads(all() ?? [], q()) : threads().map((t) => asListed(t, notePath()!))));

  createEffect(on(mode, (m) => m === "all" && all() == null && void loadAll()));
  // The cursor in the note points at its thread.
  createEffect(() => {
    editorTick();
    const n = note();
    if (!n || mode() !== "note") return;
    const pos = n.view.state.selection.main.head;
    const on = parseDoc(n.doc, n.kind).refs.find((r) => pos >= (r.mark?.from ?? r.from) && pos <= r.to) ?? codeThreads(n.view.state).find((c) => pos >= c.from && pos <= c.to) ?? null;
    if (on) setCurrent("id" in on ? on.id : on.thread.id);
  });

  const keyOf = (t: ListedThread) => `${t.path}#${t.id}`;
  const cards = () => Array.from(el.querySelectorAll<HTMLElement>(".comment-card"));
  const byKey = (k: string) => shown().find((t) => keyOf(t) === k);

  /** Act on a thread in the note's editor, opening the note first from the vault's list. */
  const act = async (t: ListedThread, f: (view: NonNullable<ReturnType<typeof note>>["view"]) => Promise<unknown>) => {
    bringNoteForward();
    let ed = shownEditor();
    if (ed?.path !== t.path) {
      await openThread(t.path, t.id, t.line, "current", false);
      ed = shownEditor();
    }
    if (ed?.path !== t.path)
      return notify(commentKind(t.path) === "html" ? "Comment on an HTML note in its source: Ctrl+E shows it" : `Could not open ${t.path}`, "warn");
    await f(ed.view);
    setChanged((n) => n + 1);
    if (mode() === "all") void loadAll();
  };
  const go = (t: ListedThread, e?: MouseEvent | KeyboardEvent) => {
    setCurrent(t.id);
    bringNoteForward();
    void openThread(t.path, t.id, t.line, e && inNewTab(e) ? "tab" : "current");
  };
  const resolve = (t: ListedThread) => act(t, (view) => applyOp(view, t.path, { op: "resolve", id: t.id }));
  const send = async (t: ListedThread) => {
    const b = box();
    if (!b || !b.value.trim()) return;
    await act(t, async (view) => {
      const id = await applyOp(view, t.path, b.kind === "reply" ? { op: "reply", id: t.id, text: b.value } : { op: "edit", id: t.id, reply: b.reply, text: b.value });
      if (id) setBox(null);
    });
    if (!box()) focusCard(keyOf(t));
  };
  const focusCard = (key: string) => (el.querySelector<HTMLElement>(`.comment-card[data-key="${CSS.escape(key)}"]`) ?? el).focus();
  const openBox = (t: ListedThread, kind: "reply" | "edit") => {
    if (kind === "reply") return setBox({ key: keyOf(t), kind, value: "" });
    const mine = editable(t, me());
    if (!mine) return notify(me() ? "None of this thread's remarks is yours" : "Ox does not know your name: set it in Git (git config user.name)", "warn");
    setBox({ key: keyOf(t), kind, reply: mine.reply, value: mine.remark.text });
  };

  const onKey = (e: KeyboardEvent) => {
    const t = e.target as HTMLElement;
    if (t.matches("textarea, input, select")) return;
    const list = cards();
    const i = list.indexOf(t.closest(".comment-card") as HTMLElement);
    const move = (n: number) => list[Math.max(0, Math.min(list.length - 1, n))]?.focus();
    const thread = i >= 0 ? byKey(list[i].dataset.key!) : undefined;
    const handled = () => {
      e.preventDefault();
      e.stopPropagation();
    };
    switch (e.key) {
      case "j":
      case "ArrowDown":
        handled();
        move(i < 0 ? 0 : i + 1);
        break;
      case "k":
      case "ArrowUp":
        handled();
        move(i < 0 ? 0 : i - 1);
        break;
      case "g":
        handled();
        move(0);
        break;
      case "G":
        handled();
        move(list.length - 1);
        break;
      case "Enter":
        if (thread) {
          handled();
          go(thread, e);
        }
        break;
      case "r":
      case "e":
        if (thread) {
          handled();
          openBox(thread, e.key === "r" ? "reply" : "edit");
        }
        break;
      case "x":
        if (thread) {
          handled();
          void resolve(thread).then(() => {
            const left = cards();
            (left[Math.min(i, left.length - 1)] ?? el).focus();
          });
        }
        break;
      case "/":
        if (mode() === "all") {
          handled();
          find.focus();
        }
        break;
      case "Escape":
        handled();
        focusActive();
        break;
    }
  };

  return (
    <div class="comments-panel" tabindex="0" ref={el} onKeyDown={onKey}>
      <div class="comments-top">
        <div class="comments-modes" role="tablist">
          <button type="button" role="tab" classList={{ on: mode() === "note" }} aria-selected={mode() === "note"} onClick={() => setMode("note")} title="The note's threads, in their order (comment:panel)">
            This note
          </button>
          <button type="button" role="tab" classList={{ on: mode() === "all" }} aria-selected={mode() === "all"} onClick={() => setMode("all")} title="Every thread in the vault, newest first (comment:all)">
            All notes
          </button>
        </div>
        <Show when={mode() === "all"}>
          <button type="button" class="btn small comments-refresh" title="Read the vault's comments again" aria-label="Refresh" onClick={() => void loadAll()}>
            ↻
          </button>
        </Show>
      </div>
      <Show when={mode() === "all"}>
        <input
          ref={find}
          class="comments-find"
          placeholder="Find in comments, authors, notes…"
          value={q()}
          spellcheck={false}
          onInput={(e) => setQ(e.currentTarget.value)}
          onKeyDown={(e) => {
            e.stopPropagation();
            if (e.key === "Escape" || e.key === "ArrowDown" || e.key === "Enter") {
              e.preventDefault();
              (el.querySelector<HTMLElement>(".comment-card") ?? el).focus();
            }
          }}
        />
        <Show when={allFailed()}>
          <div class="comments-empty">Ox could not read the vault's comments: {allFailed()}</div>
        </Show>
      </Show>
      <div class="comments-count">
        <Show
          when={mode() === "all"}
          fallback={<Show when={notePath()} fallback={"Open a Markdown or HTML note, or a notebook, to see its comments."}>{`${countText(threads().length)} in ${nameOf(notePath()!)}`}</Show>}
        >
          {all() == null ? "Reading the vault's comments…" : `${countText(shown().length)}${q().trim() ? " found" : " in the vault"}`}
        </Show>
      </div>
      <Show when={mode() === "note" && note() && !threads().length}>
        <div class="comments-empty">Select some text and comment on it with comment:add.</div>
      </Show>
      {/* By place, not by thread: a note's threads are read again on every change to it, and
          the cards (focus, an open box) stay. */}
      <Index each={shown()}>
        {(t) => (
          <ThreadCard
            t={t()}
            showPath={mode() === "all"}
            current={mode() === "note" ? current() === t().id : current() === keyOf(t())}
            mine={(r) => isMine(r, me())}
            box={box()?.key === keyOf(t()) ? box() : null}
            onBox={(v) => setBox((b) => (b ? { ...b, value: v } : b))}
            onCancel={() => {
              setBox(null);
              focusCard(keyOf(t()));
            }}
            onSend={() => void send(t())}
            onGo={(e) => {
              if (mode() === "all") setCurrent(keyOf(t()));
              go(t(), e);
            }}
            onReply={() => openBox(t(), "reply")}
            onEdit={() => openBox(t(), "edit")}
            onResolve={() => void resolve(t())}
            onFocus={() => {
              if (mode() === "all") setCurrent(keyOf(t()));
              else {
                setCurrent(t().id);
                const n = note();
                if (n) goToThread(n.view, n.path, t().id, false);
              }
            }}
          />
        )}
      </Index>
    </div>
  );
}

function ThreadCard(props: {
  t: ListedThread;
  showPath: boolean;
  current: boolean;
  mine: (r: Remark) => boolean;
  box: { kind: "reply" | "edit"; reply?: number; value: string } | null;
  onBox: (v: string) => void;
  onCancel: () => void;
  onSend: () => void;
  onGo: (e: MouseEvent | KeyboardEvent) => void;
  onReply: () => void;
  onEdit: () => void;
  onResolve: () => void;
  onFocus: () => void;
}) {
  const color = (who: string) => colorOf(who || "?", config()?.people);
  const anyMine = () => [props.t.comment, ...props.t.replies].some((r) => props.mine(r));
  return (
    <div
      class="comment-card"
      classList={{ current: props.current }}
      tabindex="-1"
      data-key={`${props.t.path}#${props.t.id}`}
      data-comment={props.t.id}
      style={{ "--who": color(props.t.comment.author) }}
      onFocus={(e) => e.target === e.currentTarget && props.onFocus()}
      onClick={(e) => {
        if ((e.target as HTMLElement).closest("button, textarea")) return;
        props.onGo(e);
      }}
      onAuxClick={(e) => {
        if (e.button === 1 && !(e.target as HTMLElement).closest("button, textarea")) {
          e.preventDefault();
          props.onGo(e);
        }
      }}
    >
      <Show when={props.showPath}>
        <div class="comment-path" title={props.t.path}>
          {nameOf(props.t.path)}
        </div>
      </Show>
      <div class="comment-anchor" classList={{ missing: props.t.line == null }}>
        {props.t.line == null ? "Its reference is gone from the note" : props.t.anchor ? `“${props.t.anchor}”` : `At line ${props.t.line + 1}`}
      </div>
      <RemarkView r={props.t.comment} color={color(props.t.comment.author)} editing={props.box?.kind === "edit" && props.box.reply == null} />
      <For each={props.t.replies}>{(r, i) => <RemarkView r={r} reply color={color(r.author)} editing={props.box?.kind === "edit" && props.box.reply === i()} />}</For>
      <Show when={props.box}>
        {(b) => (
          <div class="comment-reply-box">
            <ReplyText
              placeholder={b().kind === "reply" ? "Your reply" : "Your words"}
              value={b().value}
              onInput={props.onBox}
              onSend={props.onSend}
              onCancel={props.onCancel}
            />
            <div class="comment-actions">
              <button type="button" class="btn small primary" disabled={!b().value.trim()} onClick={() => props.onSend()}>
                {b().kind === "reply" ? "Reply" : "Save"}
              </button>
              <button type="button" class="btn small" onClick={() => props.onCancel()}>
                Cancel
              </button>
            </div>
          </div>
        )}
      </Show>
      <Show when={!props.box}>
        <div class="comment-actions">
          <button type="button" class="link" title="Reply (r)" onClick={() => props.onReply()}>
            Reply
          </button>
          <Show when={anyMine()}>
            <button type="button" class="link" title="Edit your last remark (e)" onClick={() => props.onEdit()}>
              Edit
            </button>
          </Show>
          <button type="button" class="link" title="Resolve: take the thread out of the note (x)" onClick={() => props.onResolve()}>
            Resolve
          </button>
        </div>
      </Show>
    </div>
  );
}

/** The reply box's text, focused as soon as it is there, so the first key typed lands in it. */
function ReplyText(props: { placeholder: string; value: string; onInput: (v: string) => void; onSend: () => void; onCancel: () => void }) {
  let area!: HTMLTextAreaElement;
  onMount(() => {
    area.focus();
    area.setSelectionRange(area.value.length, area.value.length);
  });
  return (
    <textarea
      ref={area}
      class="comment-text-input"
      rows={2}
      placeholder={props.placeholder}
      value={props.value}
      onInput={(e) => props.onInput(e.currentTarget.value)}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === "Enter" && !e.shiftKey && !e.isComposing) {
          e.preventDefault();
          props.onSend();
        } else if (e.key === "Escape") {
          e.preventDefault();
          props.onCancel();
        }
      }}
    />
  );
}

function RemarkView(props: { r: Remark; reply?: boolean; color: string; editing: boolean }) {
  return (
    <div class="comment-remark" classList={{ reply: !!props.reply, editing: props.editing }} style={{ "--who": props.color }}>
      <div class="comment-head">
        <span class="comment-who" aria-hidden="true">
          {props.r.author ? initials(props.r.author) : "?"}
        </span>
        <span class="comment-author">{props.r.author || "Someone"}</span>
        <span class="comment-time" title={props.r.time}>
          {when(props.r.time)}
        </span>
      </div>
      <div class="comment-words">{props.r.text}</div>
    </div>
  );
}
