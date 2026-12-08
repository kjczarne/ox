// The review (`ox:review`): the inbox, the folders added to it, and the open tasks left in old
// daily notes, one item at a time, each put where it belongs with one key. A part of an item
// (selected) can go one way and the rest another. Every action goes through the core
// (`review.act`) and can be undone (`review.undo`). Reaching the end finishes the review.

import { createSignal, For, onCleanup, onMount, Show } from "solid-js";
import { render } from "solid-js/web";
import { notePathFor } from "../../actions";
import { api } from "../../api";
import { Picker } from "../../components/modals";
import type { PluginContext, ViewContext } from "../../plugins";
import { host } from "../../render/host";
import { imageUrl } from "../../render/images";
import { closeModal, config, notify, openModal, vault } from "../../state";
import { promptModal } from "../../components/modals";
import { imageEmbeds, itemLabel, keywords, KEYS, nameOf, nthAt, parseTaskDates, rankFound, remember, splitFrontmatter, titleFrom, type Acted, type Action, type Place, type ReviewItem } from "./model";

/** An action taken, to undo it. */
interface Done {
  acted: Acted;
  /** Where the item was in the list, and the item as it was. */
  index: number;
  item: ReviewItem;
  /** The whole item went (not only a part). */
  gone: boolean;
}

const store = {
  get<T>(name: string, fallback: T): T {
    try {
      const v = JSON.parse(localStorage.getItem(`ox.review.${name}:${vault()?.root ?? ""}`) ?? "null");
      return v ?? fallback;
    } catch {
      return fallback;
    }
  },
  set(name: string, v: unknown) {
    try {
      localStorage.setItem(`ox.review.${name}:${vault()?.root ?? ""}`, JSON.stringify(v));
    } catch {
      // Storage off: the last places are forgotten.
    }
  },
};

export function mountReview(el: HTMLElement, vctx: ViewContext, plugin: PluginContext, finished: () => void): () => void {
  return render(() => <Review vctx={vctx} plugin={plugin} finished={finished} />, el);
}

const message = (e: unknown) => (e as Error)?.message ?? String(e);
const isConflict = (e: unknown) => (e as { code?: string })?.code === "conflict";

function Review(props: { vctx: ViewContext; plugin: PluginContext; finished: () => void }) {
  const [items, setItems] = createSignal<ReviewItem[]>([]);
  const [at, setAt] = createSignal(0);
  const [loading, setLoading] = createSignal(true);
  const [editing, setEditing] = createSignal(false);
  const [busy, setBusy] = createSignal(false);
  const [acted, setActed] = createSignal(0);
  const [skipped, setSkipped] = createSignal(0);
  const [last, setLast] = createSignal<string | null>(null);
  const [images, setImages] = createSignal<string[]>([]);
  const history: Done[] = [];
  let area: HTMLTextAreaElement | undefined;
  let root!: HTMLDivElement;

  const cur = () => items()[at()];
  const focus = () => queueMicrotask(() => (area ?? root)?.focus({ preventScroll: true }));

  const load = async () => {
    setLoading(true);
    try {
      setItems((await api.reviewItems()).items);
      setAt(0);
      setActed(0);
      setSkipped(0);
      setLast(null);
      history.length = 0;
    } catch (e) {
      notify(`The review: ${message(e)}`, "error");
    } finally {
      setLoading(false);
      show();
    }
  };

  /** Draw the item at `at`, or finish when there is none left. */
  const show = () => {
    setEditing(false);
    const it = cur();
    if (area && it) {
      area.value = it.text;
      area.setSelectionRange(0, 0);
      area.scrollTop = 0;
    }
    setImages([]);
    if (it) void loadImages(it);
    if (!it && !loading() && last() === null) {
      api.reviewFinish().then(
        (r) => {
          setLast(r.last);
          props.finished();
        },
        (e) => notify(`The review's date was not kept: ${message(e)}`, "warn"),
      );
    }
    focus();
  };

  const loadImages = async (it: ReviewItem) => {
    const urls: string[] = [];
    for (const link of imageEmbeds(it.text)) {
      const r = await api.resolve(link, it.path).catch(() => ({ path: null }));
      if (r.path) urls.push(await imageUrl(r.path).catch(() => ""));
    }
    if (cur() === it) setImages(urls.filter(Boolean));
  };

  onMount(() => {
    void load();
  });

  const next = (skip = false) => {
    if (skip) setSkipped((n) => n + 1);
    setAt((i) => Math.min(i + 1, items().length));
    show();
  };

  /** The part of a note's text selected, if only a part is. */
  const part = (it: ReviewItem): { part?: string; nth?: number } => {
    if (!area || it.kind !== "note") return {};
    const text = area.value;
    let s = area.selectionStart;
    let e = area.selectionEnd;
    while (s < e && /[\r\n]/.test(text[s])) s++;
    while (e > s && /[\r\n]/.test(text[e - 1])) e--;
    const p = text.slice(s, e);
    if (!p.trim() || p.trim() === text.trim()) return {};
    return { part: p, nth: nthAt(text, p, s) };
  };

  const places = () => store.get<Place[]>("places", []);

  /** Act on the item shown (or the part selected). */
  const act = async (action: Action, extra: { target?: string; heading?: string; scheduled?: string; due?: string; template?: string } = {}, said?: string) => {
    const it = cur();
    if (!it || busy()) return;
    const p = part(it);
    setBusy(true);
    try {
      const r = await api.reviewAct({
        path: it.path,
        hash: it.kind === "note" ? it.hash : undefined,
        line: it.line,
        raw: it.kind === "task" ? it.text : undefined,
        ...p,
        action,
        ...extra,
      });
      const index = at();
      history.push({ acted: r, index, item: it, gone: !r.left });
      setActed((n) => n + 1);
      if (r.left) {
        const left = { ...it, hash: r.left.hash, text: r.left.text };
        setItems((xs) => xs.map((x, i) => (i === index ? left : x)));
      } else {
        setItems((xs) => xs.filter((_, i) => i !== index));
      }
      const target = r.target;
      notify(
        said ?? "Done",
        "info",
        4000,
        [...(target ? [{ label: "Open", run: () => host.open(target, { mode: "split-right" }) }] : []), { label: "Undo", run: () => void undo() }],
      );
      show();
    } catch (e) {
      if (isConflict(e)) {
        notify(`${nameOf(it.path)} changed since the review began: skipped, for the next review`, "warn");
        next(true);
      } else notify(message(e), "error");
    } finally {
      setBusy(false);
      focus();
    }
  };

  const undo = async () => {
    const d = history.pop();
    if (!d) return notify("Nothing to undo");
    try {
      await api.reviewUndo(d.acted.steps);
    } catch (e) {
      history.push(d);
      return notify(isConflict(e) ? `Not undone: ${nameOf((e as { message?: string }).message ?? "")} changed since` : `Not undone: ${message(e)}`, "warn");
    }
    setItems((xs) => {
      const out = [...xs];
      if (d.gone) out.splice(Math.min(d.index, out.length), 0, d.item);
      else {
        const i = out.findIndex((x) => x.path === d.item.path && x.kind === d.item.kind);
        if (i >= 0) out[i] = d.item;
      }
      return out;
    });
    setActed((n) => Math.max(0, n - 1));
    setAt(Math.min(d.index, items().length - 1));
    setLast(null);
    notify("Undone");
    show();
  };

  /** Pick the note (and heading) an item goes to: the last places and notes found by the
   * item's words, or any note or heading typed. */
  const pickPlace = (it: ReviewItem, title: string): Promise<Place | null> => {
    const folder = config()?.plugins?.inbox?.folder ?? "Inbox";
    const daily = config()?.daily?.folder?.replace(/^\/+|\/+$/g, "") ?? "";
    const skip = (p: string) => p === it.path || p.startsWith(`${folder}/`) || (!!daily && p.startsWith(`${daily}/`));
    const words = keywords(part(it).part ?? it.text);
    const found = Promise.all(words.map((w) => api.search(w, 12).then((r) => ({ word: w, hits: r.hits }), () => ({ word: w, hits: [] })))).then((f) => rankFound(f, skip));
    type Row = { place: Place; why: "last" | "found" | "note" | "heading" };
    const last = places();
    return new Promise((resolve) => {
      openModal(
        () => (
          <Picker<Row>
            placeholder={title}
            allowNone
            source={async (q) => {
              if (!q.trim()) {
                const f = await found;
                return [
                  ...last.map((place) => ({ place, why: "last" as const })),
                  ...f.filter((p) => !last.some((l) => l.path === p && !l.heading)).map((path) => ({ place: { path, heading: "" }, why: "found" as const })),
                ];
              }
              const hits = (await api.switcher(q, { limit: 40, headings: true })).hits.filter((h) => h.file_kind === "markdown" && !skip(h.path) && h.kind !== "alias");
              return hits.map((h) => (h.kind === "heading" ? { place: { path: h.path, heading: h.detail ?? "" }, why: "heading" as const } : { place: { path: h.path, heading: "" }, why: "note" as const }));
            }}
            row={(r) => ({
              label: r.place.heading ? `${nameOf(r.place.path)} › ${r.place.heading}` : nameOf(r.place.path),
              detail: r.place.path.includes("/") ? r.place.path.slice(0, r.place.path.lastIndexOf("/")) : "",
              hint: r.why === "last" ? "used last" : r.why === "found" ? "found by its words" : undefined,
              icon: r.why === "last" ? "↺" : r.why === "found" ? "⌕" : r.place.heading ? "#" : "",
            })}
            empty={(q) => (q.trim() ? `No note matches: Alt+Enter makes ${notePathFor(q)}` : "Type a note's name, or note#heading")}
            onPick={(r, _how, q) => {
              resolve(r ? r.place : q.trim() ? { path: notePathFor(q.trim()), heading: "" } : null);
              closeModal();
            }}
            footer={
              <>
                <span>↵ there</span>
                <span>note#heading: under a heading</span>
                <span>Alt+↵ a new note</span>
                <span>Esc cancel</span>
              </>
            }
          />
        ),
        () => resolve(null),
      );
    });
  };

  const placed = (p: Place) => store.set("places", remember(places(), p));

  const asTask = async (it: ReviewItem) => {
    const p = await pickPlace(it, "A task: in which note? (note#heading for a heading)");
    if (!p) return;
    let input = "";
    for (;;) {
      const v = await promptModal({ title: "When? fri, tomorrow, +3d or 2026-12-08 (scheduled); due fri; both: fri due 12-24. Empty: no date", value: input, placeholder: "fri" });
      if (v === null) return;
      const dates = parseTaskDates(v);
      if (dates) {
        placed(p);
        const when = [dates.scheduled ? `scheduled ${dates.scheduled}` : "", dates.due ? `due ${dates.due}` : ""].filter(Boolean).join(", ");
        return act("task", { target: p.path, heading: p.heading, ...dates }, `A task in ${nameOf(p.path)}${when ? `, ${when}` : ""}`);
      }
      notify(`Not a date: ${v}`, "warn");
      input = v;
    }
  };

  const move = async (it: ReviewItem) => {
    const p = await pickPlace(it, "Move into which note? (note#heading for a heading)");
    if (!p) return;
    placed(p);
    return act("move", { target: p.path, heading: p.heading }, `Moved to ${nameOf(p.path)}${p.heading ? ` › ${p.heading}` : ""}`);
  };

  const newNote = async (it: ReviewItem) => {
    const folder = store.get<string>("folder", "");
    const title = titleFrom(part(it).part ?? it.text);
    const value = folder ? `${folder}/${title}` : title;
    const v = await promptModal({ title: "A new note: its folder and name", value, select: [value.length - title.length, value.length] });
    if (!v?.trim()) return;
    const target = notePathFor(v.trim());
    const templates = await api.templates().catch(() => [] as string[]);
    let template = "";
    if (templates.length) {
      const lastT = store.get<string>("template", "");
      const list = ["", ...templates.filter((t) => t === lastT), ...templates.filter((t) => t !== lastT)];
      const picked = await new Promise<string | null>((resolve) => {
        openModal(
          () => (
            <Picker<string>
              placeholder="With a template?"
              source={(q) => list.filter((t) => !q || (t || "no template").toLowerCase().includes(q.toLowerCase()))}
              row={(t) => ({ label: t ? nameOf(t) : "No template", detail: t, hint: t && t === lastT ? "used last" : undefined })}
              onPick={(t) => {
                resolve(t);
                closeModal();
              }}
            />
          ),
          () => resolve(null),
        );
      });
      if (picked === null) return;
      template = picked;
      store.set("template", template);
    }
    store.set("folder", target.includes("/") ? target.slice(0, target.lastIndexOf("/")) : "");
    return act("new", { target, template }, `A new note: ${nameOf(target)}`);
  };

  /** Change the item's text (or the task's line) before acting on it. */
  const edit = () => {
    if (!area || !cur()) return;
    setEditing(true);
    queueMicrotask(() => area?.focus());
  };

  const saveEdit = async () => {
    const it = cur();
    if (!it || !area) return setEditing(false);
    let text = area.value;
    if (text === it.text.replace(/\r\n/g, "\n")) return setEditing(false);
    try {
      const r = await api.read(it.path);
      const crlf = r.content.includes("\r\n");
      if (it.kind === "note") {
        if (r.hash !== it.hash) throw Object.assign(new Error("changed"), { code: "conflict" });
        const [fm] = splitFrontmatter(r.content);
        if (crlf) text = text.replace(/\r?\n/g, "\r\n");
        const w = await api.write(it.path, fm + text, it.hash);
        setItems((xs) => xs.map((x) => (x === it ? { ...it, text, hash: w.hash } : x)));
      } else {
        const lines = r.content.split("\n");
        const raw = (i: number) => lines[i]?.replace(/\r$/, "");
        const want = it.line ?? 0;
        const i = raw(want) === it.text ? want : lines.findIndex((_, j) => raw(j) === it.text);
        if (i < 0) throw Object.assign(new Error("changed"), { code: "conflict" });
        const line = text.replace(/\s*\n\s*/g, " ");
        lines[i] = line + (lines[i].endsWith("\r") ? "\r" : "");
        const w = await api.write(it.path, lines.join("\n"), r.hash);
        setItems((xs) => xs.map((x) => (x === it ? { ...it, text: line, hash: w.hash, line: i } : x)));
      }
    } catch (e) {
      notify(isConflict(e) ? `${nameOf(it.path)} changed elsewhere: not saved` : `Not saved: ${message(e)}`, "warn");
      area.value = it.text;
    }
    setEditing(false);
    focus();
  };

  const run = (key: string) => {
    const it = cur();
    if (key === "u") return void undo();
    if (key === "r") return void load();
    if (!it || busy()) return;
    switch (key) {
      case "t":
        return void asTask(it);
      case "x":
        return void act("done", {}, it.kind === "task" ? "Marked done" : "Done: in the Work Log of its day");
      case "c":
        return void act("cancel", {}, it.kind === "task" ? "Marked cancelled" : "Cancelled: in the Work Log of its day");
      case "m":
        return void move(it);
      case "n":
        return void newNote(it);
      case "s":
        return next(true);
      case "S":
        setAt((i) => Math.max(0, i - 1));
        return show();
      case "d":
        return void act("delete", {}, it.kind === "task" ? "Dropped" : part(it).part ? "Deleted that part" : "To the trash");
      case "e":
        return edit();
      case "o":
        return host.open(it.path, { line: it.line, mode: "split-right" });
    }
  };

  const onKey = (e: KeyboardEvent) => {
    if (editing()) {
      if (e.key === "Escape" || (e.key === "Enter" && (e.ctrlKey || e.metaKey))) {
        e.preventDefault();
        e.stopPropagation();
        void saveEdit();
      }
      return;
    }
    if (e.ctrlKey || e.metaKey || e.altKey || e.isComposing) return;
    if (!"txcmnsSdeuro".includes(e.key) || e.key.length !== 1) return;
    e.preventDefault();
    e.stopPropagation();
    run(e.key);
  };

  // Back to the item when the tab is shown again.
  const onVisible = () => props.vctx.isActive() && focus();
  document.addEventListener("visibilitychange", onVisible);
  onCleanup(() => document.removeEventListener("visibilitychange", onVisible));

  const total = () => items().length;

  return (
    <div class="review" ref={root} tabIndex={-1} onKeyDown={onKey} onClick={(e) => e.target === root && focus()}>
      <div class="review-head">
        <strong>Review</strong>
        <Show when={!loading()} fallback={<span class="review-dim">Looking…</span>}>
          <span class="review-dim">
            {cur() ? `${at() + 1} of ${total()}` : `${total()} left`} · {acted()} done · {skipped()} skipped
          </span>
        </Show>
        <button class="review-reload" title="Look again for items (r)" onMouseDown={(e) => e.preventDefault()} onClick={() => void load()}>
          ↻
        </button>
      </div>
      <Show
        when={!loading() && cur()}
        fallback={
          <Show when={!loading()}>
            <div class="review-end">
              <div class="review-end-title">{total() === 0 && acted() === 0 ? "Nothing to review" : "The review is done"}</div>
              <div class="review-dim">
                {acted() ? `${acted()} item${acted() === 1 ? "" : "s"} put away` : ""}
                {acted() && skipped() ? ", " : ""}
                {skipped() ? `${skipped()} left for next time` : ""}
                {last() ? `${acted() || skipped() ? ". " : ""}Reviewed ${last()}.` : ""}
              </div>
              <div class="review-end-actions">
                <button onClick={() => void load()}>Look again</button>
                <Show when={history.length}>
                  <button onClick={() => void undo()}>Undo the last</button>
                </Show>
              </div>
            </div>
          </Show>
        }
      >
        <div class="review-item" classList={{ task: cur()?.kind === "task" }}>
          <div class="review-from">
            <span>{cur() ? itemLabel(cur()!) : ""}</span>
            <button class="link" title="Open its note beside the review (o)" onMouseDown={(e) => e.preventDefault()} onClick={() => run("o")}>
              {cur() ? nameOf(cur()!.path) : ""}
            </button>
          </div>
          <Show when={images().length}>
            <div class="review-images">
              <For each={images()}>{(src) => <img src={src} alt="" />}</For>
            </div>
          </Show>
          <textarea
            ref={area}
            class="review-text"
            classList={{ editing: editing() }}
            readOnly={!editing()}
            spellcheck={editing()}
            aria-label="The item's text: select a part to act on it alone"
          />
          <div class="review-dim review-hint">
            {editing() ? "Editing: Esc or Ctrl+Enter keeps the change" : cur()?.kind === "task" ? "An open task left in an old daily note" : "Select a part to act on it alone; the rest stays"}
          </div>
        </div>
        <div class="review-keys">
          <For each={KEYS}>
            {(k) => (
              <button title={k.what} disabled={busy() || editing()} onMouseDown={(e) => e.preventDefault()} onClick={() => run(k.key)}>
                <kbd>{k.key}</kbd> {k.label}
              </button>
            )}
          </For>
        </div>
      </Show>
    </div>
  );
}
