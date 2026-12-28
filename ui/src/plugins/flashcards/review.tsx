// The Flashcards tab (`ox:flashcards`): the decks, a review of some or all of them, cramming
// (which changes no schedule) and statistics. Where it is (and in which decks) is the tab's
// state, so a review goes on where it stopped when Ox starts again.

import type { EditorView } from "@codemirror/view";
import { batch, createEffect, createMemo, createSignal, For, on, onCleanup, onMount, Show } from "solid-js";
import { render } from "solid-js/web";
import { openView } from "../../actions";
import { api } from "../../api";
import { onFlashcards, onIndexChange } from "../../bus";
import { readingView } from "../../editor/livepreview";
import type { PluginContext, ViewContext } from "../../plugins";
import { host } from "../../render/host";
import { narrow, touchScreen } from "../../screen";
import { notify } from "../../state";
import { deckRows, GRADES, interval, outermost, plural, total, type Asked, type DeckList, type Next, type Stats } from "./model";

type Mode = "decks" | "review" | "cram" | "stats";

/** How many of these tabs are drawn. */
let mounted = 0;

export function mountFlashcards(el: HTMLElement, vctx: ViewContext, plugin: PluginContext, changed: () => void): () => void {
  return render(() => <Flashcards vctx={vctx} plugin={plugin} changed={changed} />, el);
}

/** What a command asked the tab to show. */
const [asked, setAsked] = createSignal<{ mode: Mode; decks: string[] } | null>(null);
export async function show(mode: Mode, decks: string[] = []) {
  setAsked({ mode, decks });
  await openView("flashcards");
}

const message = (e: unknown) => (e as Error)?.message ?? String(e);
const noFocus = (e: Event) => e.preventDefault();

function Flashcards(props: { vctx: ViewContext; plugin: PluginContext; changed: () => void }) {
  const saved = props.vctx.state as { mode?: Mode; decks?: string[] };
  const [mode, setMode] = createSignal<Mode>(saved.mode ?? "decks");
  const [decks, setDecks] = createSignal<string[]>(saved.decks ?? []);
  const go = (m: Mode, d?: string[]) =>
    batch(() => {
      if (d) setDecks(d);
      setMode(m);
      props.vctx.setState({ mode: m, decks: decks() });
    });
  createEffect(
    on(asked, (a) => {
      if (!a) return;
      setAsked(null);
      go(a.mode, a.decks);
    }),
  );

  // On a phone the back gesture leaves the review: the page's history has an entry for it. The
  // tab may be drawn anew meanwhile (when a setting changes): the entry then stays.
  mounted++;
  const entry = () => !!(history.state as { flashcards?: boolean } | null)?.flashcards;
  let had = entry();
  const onPop = () => {
    const left = had && !entry();
    had = entry();
    if (left && mode() !== "decks") go("decks");
  };
  window.addEventListener("popstate", onPop);
  createEffect(
    on(mode, (m) => {
      if (m !== "decks" && !entry() && narrow()) {
        history.pushState({ flashcards: true }, "");
        had = true;
      } else if (m === "decks" && entry()) {
        had = false;
        history.back();
      }
    }),
  );
  onCleanup(() => {
    window.removeEventListener("popstate", onPop);
    mounted--;
    setTimeout(() => !mounted && entry() && history.back(), 100);
  });

  return (
    <div class="fc" classList={{ phone: narrow() }}>
      <Show when={mode() === "decks"}>
        <Decks go={go} chosen={decks()} vctx={props.vctx} changed={props.changed} />
      </Show>
      <Show when={mode() === "review" || mode() === "cram"}>
        <Review cram={mode() === "cram"} decks={decks()} leave={() => go("decks")} vctx={props.vctx} plugin={props.plugin} changed={props.changed} />
      </Show>
      <Show when={mode() === "stats"}>
        <Statistics leave={() => go("decks")} vctx={props.vctx} />
      </Show>
    </div>
  );
}

/** Keep the keyboard in `el` while its tab is shown. */
function holdFocus(el: () => HTMLElement | undefined, vctx: ViewContext) {
  const focus = () => queueMicrotask(() => vctx.isActive() && el()?.focus({ preventScroll: true }));
  onMount(focus);
  const onVisible = () => document.visibilityState === "visible" && focus();
  document.addEventListener("visibilitychange", onVisible);
  onCleanup(() => document.removeEventListener("visibilitychange", onVisible));
  return focus;
}

function onChange(f: () => void) {
  const a = onIndexChange(f);
  const b = onFlashcards(f);
  onCleanup(() => {
    a();
    b();
  });
}

// ---------------------------------------------------------------------------------------------
// Decks

function Decks(props: { go: (m: Mode, decks?: string[]) => void; chosen: string[]; vctx: ViewContext; changed: () => void }) {
  let root!: HTMLDivElement;
  const [list, setList] = createSignal<DeckList | null>(null);
  const [at, setAt] = createSignal(0);
  const [picked, setPicked] = createSignal<string[]>([]);
  const focus = holdFocus(() => root, props.vctx);
  const load = async () => {
    try {
      setList(await api.cardDecks());
    } catch (e) {
      notify(`Flashcards: ${message(e)}`, "error");
    }
  };
  onMount(() => void load());
  onChange(() => void load());
  const rows = createMemo(() => deckRows(list()?.decks ?? []));
  createEffect(
    on(rows, (r) => {
      const i = r.findIndex((d) => d.name === props.chosen[0]);
      if (i >= 0 && at() === 0) setAt(i);
      setAt((n) => Math.min(n, Math.max(0, r.length - 1)));
      setPicked((p) => p.filter((n) => r.some((d) => d.name === n)));
    }),
  );
  /** The decks picked, or the one the cursor is on. */
  const wanted = () => (picked().length ? outermost(picked()) : rows()[at()] ? [rows()[at()].name] : []);
  const toggle = (name: string) => setPicked((p) => (p.includes(name) ? p.filter((n) => n !== name) : [...p, name]));
  const onKey = (e: KeyboardEvent) => {
    if (e.ctrlKey || e.metaKey || e.altKey || e.target !== root) return;
    const move = (d: number) => {
      setAt((n) => Math.max(0, Math.min(rows().length - 1, n + d)));
      root.querySelector(".fc-deck.at")?.scrollIntoView({ block: "nearest" });
    };
    if (e.key === "j" || e.key === "ArrowDown") move(1);
    else if (e.key === "k" || e.key === "ArrowUp") move(-1);
    else if (e.key === "x" && rows()[at()]) toggle(rows()[at()].name);
    else if (e.key === "Enter" && rows().length) props.go("review", wanted());
    else if (e.key === "a" && rows().length) props.go("review", []);
    else if (e.key === "c" && rows().length) props.go("cram", wanted());
    else if (e.key === "t") props.go("stats");
    else return;
    e.preventDefault();
    e.stopPropagation();
  };
  const resume = async (x: DeckList["aside"][number]) => {
    try {
      await api.cardAct({ card: x.ref, ask: x.ask, op: "resume", decks: [] });
      props.changed();
      await load();
    } catch (e) {
      notify(message(e), "error");
    }
    focus();
  };
  const plain = (s: string) => s.replace(/\]\{[^}]*\}/g, "").replace(/[[\]*_`]/g, "").replace(/\s+/g, " ").slice(0, 90);
  return (
    <div class="fc-page" ref={root} tabIndex={-1} onKeyDown={onKey}>
      <div class="fc-head">
        <strong>Flashcards</strong>
        <Show when={list()}>
          {(l) => <span class="fc-dim">{total(l().left) ? `${l().left.due} due · ${l().left.learning} learning · ${l().left.new} new` : l().decks.length ? "nothing left today" : ""}</span>}
        </Show>
        <span class="fc-gap" />
        <button onMouseDown={noFocus} onClick={() => props.go("stats")}>
          Statistics <kbd>t</kbd>
        </button>
      </div>
      <Show
        when={rows().length}
        fallback={
          <Show when={list()}>
            <div class="fc-empty">
              <p>No flashcards yet. A card is part of a note:</p>
              <pre>{"::: {.flashcard}\nWhat is the capital of Kenya?\n\n. . .\n\nNairobi\n:::"}</pre>
              <p class="fc-dim">
                <em>New flashcard</em> in the command palette writes one. Its deck is the note's <code>deck</code> property, or the note's name.
              </p>
            </div>
          </Show>
        }
      >
        <div class="fc-actions">
          <button class="primary" onMouseDown={noFocus} onClick={() => props.go("review", picked().length ? outermost(picked()) : [])}>
            {picked().length ? `Review ${plural(picked().length, "deck")}` : "Review all"} <kbd>{picked().length ? "↵" : "a"}</kbd>
          </button>
          <button title="Go through every card of the deck, without changing when they are due" onMouseDown={noFocus} onClick={() => props.go("cram", wanted())}>
            Cram {picked().length ? plural(picked().length, "deck") : rows()[at()]?.label} <kbd>c</kbd>
          </button>
        </div>
        <table class="fc-decks">
          <thead>
            <tr>
              <th />
              <th>Deck</th>
              <th title="Due for review today">Due</th>
              <th title="Being learnt: they come again within minutes">Learning</th>
              <th title="Not seen yet, as many as today's limit allows">New</th>
              <th>Cards</th>
            </tr>
          </thead>
          <tbody>
            <For each={rows()}>
              {(d, i) => (
                <tr class="fc-deck" classList={{ at: at() === i() }} onMouseDown={noFocus} onClick={() => props.go("review", [d.name])}>
                  <td
                    onClick={(e) => {
                      e.stopPropagation();
                      setAt(i());
                      toggle(d.name);
                    }}
                  >
                    <input type="checkbox" tabIndex={-1} checked={picked().includes(d.name)} aria-label={`Choose ${d.name}`} />
                  </td>
                  <td class="fc-deck-name" style={{ "padding-left": `${d.depth * 18 + 6}px` }} title={d.name}>
                    {d.label}
                  </td>
                  <td classList={{ zero: !d.due }}>{d.due}</td>
                  <td classList={{ zero: !d.learning }}>{d.learning}</td>
                  <td classList={{ zero: !d.new }}>{d.new}</td>
                  <td class="fc-dim">{d.cards}</td>
                </tr>
              )}
            </For>
          </tbody>
        </table>
      </Show>
      <Show when={list()?.aside.length}>
        <details class="fc-aside">
          <summary>Set aside ({list()!.aside.length})</summary>
          <For each={list()!.aside}>
            {(x) => (
              <div class="fc-aside-row">
                <button class="link" onClick={() => host.open(x.ref.path, { line: x.ref.line, mode: narrow() ? "current" : "split-right" })}>
                  {plain(x.front)}
                </button>
                <span class="fc-dim">{x.why === "duplicate" ? "its ID is used twice" : x.why === "buried" ? "until tomorrow" : "suspended"}</span>
                <Show when={x.why !== "duplicate"}>
                  <button onMouseDown={noFocus} onClick={() => void resume(x)}>
                    Bring back
                  </button>
                </Show>
              </div>
            )}
          </For>
        </details>
      </Show>
      <Show when={!touchScreen() && rows().length}>
        <div class="fc-dim fc-hint">j/k move · ↵ review · x choose several · a all · c cram · t statistics</div>
      </Show>
    </div>
  );
}

// ---------------------------------------------------------------------------------------------
// Reviewing

/** A side of a card, drawn as its note would show it. */
function Side(props: { text: string; path: string; cls: string }) {
  let box!: HTMLDivElement;
  let view: EditorView | null = null;
  createEffect(() => {
    view?.destroy();
    view = readingView(props.text, props.path, 1);
    box.replaceChildren(view.dom);
  });
  onCleanup(() => view?.destroy());
  return <div ref={box} class={props.cls} />;
}

/** A way back: the lines written, or the card before (cramming). */
interface Step {
  lines?: [number, string][];
  key: string | null;
}

function Review(props: { cram: boolean; decks: string[]; leave: () => void; vctx: ViewContext; plugin: PluginContext; changed: () => void }) {
  let root!: HTMLDivElement;
  const [next, setNext] = createSignal<Next | null>(null);
  const [shown, setShown] = createSignal(false);
  const [busy, setBusy] = createSignal(false);
  const [done, setDone] = createSignal(0);
  /** Cramming: the cards still to come, the one shown first. */
  const [queue, setQueue] = createSignal<Asked[]>([]);
  const [steps, setSteps] = createSignal<Step[]>([]);
  let past: Asked[][] = [];
  let timer: number | undefined;
  const focus = holdFocus(() => root, props.vctx);

  const card = () => (props.cram ? (queue()[0] ?? null) : (next()?.card ?? null));
  const left = () => (props.cram ? queue().length : next() ? total(next()!.left) : 0);

  const take = (n: Next) => {
    setNext(n);
    clearTimeout(timer);
    if (!n.card && n.wait != null) timer = window.setTimeout(() => void load(), Math.max(1000, n.wait));
  };
  const load = async (keep?: string) => {
    try {
      if (props.cram) {
        const all = (await api.cardCram(props.decks)).cards;
        for (let i = all.length - 1; i > 0; i--) {
          const j = Math.floor(Math.random() * (i + 1));
          [all[i], all[j]] = [all[j], all[i]];
        }
        setQueue(all);
      } else take(await api.cardNext(props.decks, keep));
    } catch (e) {
      notify(`Flashcards: ${message(e)}`, "error");
    }
  };
  createEffect(
    on([() => props.decks.join("\n"), () => props.cram], () => {
      setShown(false);
      setDone(0);
      setSteps([]);
      past = [];
      void load();
    }),
  );
  onCleanup(() => clearTimeout(timer));
  // A card changed in its note, or reviewed elsewhere: the one on screen stays, as it is now.
  onChange(() => {
    if (props.cram || busy()) return;
    const key = card()?.key;
    void api.cardNext(props.decks, key ?? undefined).then(
      (n) => {
        if (busy() || card()?.key !== key) return;
        const same = n.card?.key === key && n.card?.ref.front === card()?.ref.front;
        if (same && n.card?.back === card()?.back) return void setNext({ ...n, card: card() });
        if (n.card?.key !== key) setShown(false);
        take(n);
      },
      () => {},
    );
  });

  const act = async (f: (c: Asked) => Promise<Next>, count = 0) => {
    const c = card();
    if (!c || busy()) return;
    setBusy(true);
    try {
      const n = await f(c);
      setSteps((s) => [...s, { lines: n.lines, key: c.key }]);
      setDone((d) => d + count);
      setShown(false);
      take(n);
      props.changed();
    } catch (e) {
      notify(message(e), "error");
      await load();
    } finally {
      setBusy(false);
      focus();
    }
  };
  const grade = (g: number) => {
    if (!shown()) return;
    if (!props.cram) return void act((c) => api.cardAnswer({ card: c.ref, ask: c.ask, grade: g, decks: props.decks }), 1);
    // Cramming: one not remembered comes again after a few others.
    const [c, ...rest] = queue();
    past.push(queue());
    setSteps((s) => [...s, { key: c.key }]);
    if (g === 1) rest.splice(Math.min(6, rest.length), 0, c);
    setQueue(rest);
    setDone((d) => d + 1);
    setShown(false);
    focus();
  };
  const undo = async () => {
    const step = steps()[steps().length - 1];
    if (!step || busy()) return notify("Nothing to undo");
    if (props.cram) {
      setQueue(past.pop()!);
      setDone((d) => d - 1);
    } else {
      setBusy(true);
      try {
        take(await api.cardUndo(step.lines ?? [], props.decks));
        setDone((d) => Math.max(0, d - 1));
        props.changed();
      } catch (e) {
        return void notify(`Not undone: ${message(e)}`, "error");
      } finally {
        setBusy(false);
      }
    }
    setSteps((s) => s.slice(0, -1));
    setShown(false);
    focus();
  };
  const aside = (op: "bury" | "suspend") => {
    if (props.cram) return notify("Cramming changes no card: review the deck to set one aside", "warn");
    void act((c) => api.cardAct({ card: c.ref, ask: c.ask, op, decks: props.decks }));
  };
  const open = () => {
    const c = card();
    if (c) host.open(c.ref.path, { line: c.ref.line, mode: narrow() ? "current" : "split-right" });
  };
  const play = () => {
    const all = [...root.querySelectorAll<HTMLAudioElement>(shown() ? ".fc-back audio, .fc-front audio" : ".fc-front audio")];
    void (all.find((a) => shown() && a.closest(".fc-back")) ?? all[0])?.play().catch(() => {});
  };

  const onKey = (e: KeyboardEvent) => {
    if (e.ctrlKey || e.metaKey || e.altKey || e.isComposing || (e.target as HTMLElement).closest("audio, input, textarea")) return;
    const key = e.key;
    if (key === "Escape" || key === "q") props.leave();
    else if (key === " " || key === "Enter") {
      if (e.repeat) return e.preventDefault();
      if (shown()) grade(3);
      else if (card()) setShown(true);
    } else if (/^[1-4]$/.test(key)) {
      if (!e.repeat) grade(+key);
    } else if (key === "u") void undo();
    else if (key === "e") open();
    else if (key === "b") aside("bury");
    else if (key === "s") aside("suspend");
    else if (key === "p") play();
    else return;
    e.preventDefault();
    e.stopPropagation();
  };

  // A tap shows the answer; a swipe grades it, if that is switched on.
  const [settings, setSettings] = createSignal(props.plugin.settings());
  onCleanup(props.plugin.onSettingsChange(() => setSettings(props.plugin.settings())));
  let from: { x: number; y: number } | null = null;
  const onTouchEnd = (e: TouchEvent) => {
    const t = e.changedTouches[0];
    if (!from || !t || !shown() || !settings().swipe) return;
    const dx = t.clientX - from.x;
    if (Math.abs(dx) > 80 && Math.abs(dx) > 2 * Math.abs(t.clientY - from.y)) grade(dx > 0 ? 3 : 1);
  };
  const onClick = (e: MouseEvent) => {
    focus();
    if (!shown() && card() && !(e.target as HTMLElement).closest("a, button, audio, summary, .cm-ox-link, .cm-ox-tag, iframe")) setShown(true);
  };

  return (
    <div class="fc-review" ref={root} tabIndex={-1} onKeyDown={onKey}>
      <div class="fc-head">
        <button title="Back to the decks (Esc)" onMouseDown={noFocus} onClick={() => props.leave()}>
          ‹ Decks
        </button>
        <span class="fc-dim fc-left">
          {props.cram ? `Cramming: ${left()} left` : next() ? `${next()!.left.due} due · ${next()!.left.learning} learning · ${next()!.left.new} new` : ""}
        </span>
        <span class="fc-gap" />
        <button disabled={!steps().length || busy()} title="Undo (u)" onMouseDown={noFocus} onClick={() => void undo()}>
          Undo
        </button>
        <Show when={card()}>
          <button title="Open the card in its note (e)" onMouseDown={noFocus} onClick={open}>
            Edit
          </button>
          <Show when={!props.cram}>
            <button title="Not before tomorrow (b)" disabled={busy()} onMouseDown={noFocus} onClick={() => aside("bury")}>
              Bury
            </button>
            <button title="Not until you bring it back (s)" disabled={busy()} onMouseDown={noFocus} onClick={() => aside("suspend")}>
              Suspend
            </button>
          </Show>
        </Show>
      </div>
      <Show
        when={card()}
        fallback={
          <Show when={props.cram || next()}>
            <div class="fc-end">
              <div class="fc-end-title">{done() ? "Done" : "Nothing to review"}</div>
              <div class="fc-dim">
                {done() ? `${plural(done(), "card")} answered. ` : ""}
                {next()?.wait != null && !props.cram ? `The next one comes in ${interval(Math.max(60_000, next()!.wait!))}. ` : ""}
                {!props.cram && next() && next()!.held.new + next()!.held.due ? `Today's limits hold back ${[next()!.held.due ? `${next()!.held.due} due` : "", next()!.held.new ? `${next()!.held.new} new` : ""].filter(Boolean).join(" and ")}. ` : ""}
              </div>
              <button class="primary" onMouseDown={noFocus} onClick={() => props.leave()}>
                Decks
              </button>
            </div>
          </Show>
        }
      >
        {(c) => (
          <>
            <div
              class="fc-ask"
              classList={{ swipe: !!settings().swipe }}
              onClick={onClick}
              onTouchStart={(e) => (from = { x: e.touches[0].clientX, y: e.touches[0].clientY })}
              onTouchEnd={onTouchEnd}
            >
              <div class="fc-dim fc-deckline">{c().deck}</div>
              <Show when={!(shown() && c().kind === "cloze")}>
                <Side text={c().front} path={c().ref.path} cls="fc-front" />
              </Show>
              <Show when={shown()}>
                <Show when={c().kind !== "cloze"}>
                  <hr />
                </Show>
                <Side text={c().back} path={c().ref.path} cls="fc-back" />
              </Show>
            </div>
            <div class="fc-grades">
              <Show
                when={shown()}
                fallback={
                  <button class="fc-show" onMouseDown={noFocus} onClick={() => setShown(true)}>
                    Show the answer <kbd>Space</kbd>
                  </button>
                }
              >
                <For each={GRADES}>
                  {(g) => (
                    <button class={`fc-grade fc-grade-${g.grade}`} title={`${g.what} (${g.grade})`} disabled={busy()} onMouseDown={noFocus} onClick={() => grade(g.grade)}>
                      <span>
                        {g.label} <kbd>{g.grade}</kbd>
                      </span>
                      <span class="fc-dim">{props.cram ? "" : interval(c().grades[g.grade - 1])}</span>
                    </button>
                  )}
                </For>
              </Show>
            </div>
          </>
        )}
      </Show>
    </div>
  );
}

// ---------------------------------------------------------------------------------------------
// Statistics

/** Bars for days, one measure in one colour: each has its number on hover and in the table. */
function Bars(props: { title: string; unit: string; rows: { date: string; n: number; more?: string }[] }) {
  const max = () => Math.max(1, ...props.rows.map((r) => r.n));
  const [over, setOver] = createSignal<number | null>(null);
  const day = (d: string) => new Date(`${d}T12:00`).toLocaleDateString(undefined, { day: "numeric", month: "short" });
  const said = (i: number) => {
    const r = props.rows[i];
    return `${day(r.date)}: ${plural(r.n, props.unit)}${r.more ? ` (${r.more})` : ""}`;
  };
  return (
    <section class="fc-chart">
      <div class="fc-chart-title">
        {props.title}
        <span class="fc-dim">{over() !== null ? said(over()!) : `up to ${max()} a day`}</span>
      </div>
      <div class="fc-bars" role="img" aria-label={`${props.title}: ${props.rows.reduce((s, r) => s + r.n, 0)} in all`} onMouseLeave={() => setOver(null)}>
        <For each={props.rows}>
          {(r, i) => (
            <div class="fc-bar" classList={{ over: over() === i() }} title={said(i())} onMouseEnter={() => setOver(i())} onClick={() => setOver(i())}>
              <div style={{ height: r.n ? `max(2px, ${(100 * r.n) / max()}%)` : "0" }} />
            </div>
          )}
        </For>
      </div>
      <div class="fc-axis fc-dim">
        <span>{day(props.rows[0].date)}</span>
        <span>{day(props.rows[props.rows.length - 1].date)}</span>
      </div>
      <details class="fc-table">
        <summary>As a table</summary>
        <table>
          <tbody>
            <For each={props.rows.filter((r) => r.n)}>
              {(r) => (
                <tr>
                  <td>{r.date}</td>
                  <td>{r.n}</td>
                  <td class="fc-dim">{r.more}</td>
                </tr>
              )}
            </For>
          </tbody>
        </table>
      </details>
    </section>
  );
}

function Statistics(props: { leave: () => void; vctx: ViewContext }) {
  let root!: HTMLDivElement;
  const [stats, setStats] = createSignal<Stats | null>(null);
  holdFocus(() => root, props.vctx);
  const load = () => void api.cardStats().then(setStats, (e) => notify(`Flashcards: ${message(e)}`, "error"));
  onMount(load);
  onChange(load);
  const share = (r: Stats["remembered"][number]) => (r.asked ? `${Math.round((100 * r.kept) / r.asked)}%` : "–");
  return (
    <div
      class="fc-page fc-stats"
      ref={root}
      tabIndex={-1}
      onKeyDown={(e) => {
        if (e.key !== "Escape" && e.key !== "q") return;
        e.preventDefault();
        e.stopPropagation();
        props.leave();
      }}
    >
      <div class="fc-head">
        <button title="Back to the decks (Esc)" onMouseDown={noFocus} onClick={() => props.leave()}>
          ‹ Decks
        </button>
        <strong>Statistics</strong>
      </div>
      <Show when={stats()}>
        {(s) => (
          <>
            <div class="fc-tiles">
              <For each={s().remembered}>
                {(r) => (
                  <div class="fc-tile" title={`${r.kept} of ${plural(r.asked, "review")}, of cards past learning`}>
                    <b>{share(r)}</b>
                    <span class="fc-dim">
                      remembered in {r.days} days (goal {s().goal}%)
                    </span>
                  </div>
                )}
              </For>
              <div class="fc-tile">
                <b>{s().streak}</b>
                <span class="fc-dim">{s().streak === 1 ? "day" : "days"} in a row</span>
              </div>
              <div class="fc-tile">
                <b>{s().stages.new + s().stages.learning + s().stages.review}</b>
                <span class="fc-dim">
                  cards: {s().stages.new} new, {s().stages.learning} learning, {s().stages.review} in review{s().stages.suspended ? `; ${s().stages.suspended} suspended` : ""}
                </span>
              </div>
            </div>
            <Bars
              title="Reviews, last 30 days"
              unit="review"
              rows={s().past.map((d) => ({
                date: d.date,
                n: d.grades.reduce((a, b) => a + b, 0),
                more: GRADES.map((g, i) => (d.grades[i] ? `${d.grades[i]} ${g.label.toLowerCase()}` : "")).filter(Boolean).join(", "),
              }))}
            />
            <Bars title="Due, next 30 days" unit="card" rows={s().coming.map((d) => ({ date: d.date, n: d.cards }))} />
          </>
        )}
      </Show>
    </div>
  );
}
