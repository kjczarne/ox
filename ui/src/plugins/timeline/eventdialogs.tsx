// The calendar's dialogs (P25): the box that makes an item, the editor of an event, which days of
// a repeating event a change is for, and typing another time.

import { createSignal, For, onMount, Show } from "solid-js";
import { clock, minutes, parseDateInput, parseSlot, type Slot, slotText } from "../../render/dateinput";
import { closeModal, openModal } from "../../state";
import type { CalendarEvent, EventCreate, EventFields, EventScope } from "../../types";
import { dayDate } from "./dates";

const SCOPE: Record<EventScope, [string, string]> = {
  this: ["Only this one", "t"],
  later: ["This and later ones", "l"],
  all: ["All of them", "a"],
};

/** Which days of a repeating event a change is for. The first one offered has the focus. */
export function askScope(e: CalendarEvent, scopes: EventScope[], deleting = false): Promise<EventScope | null> {
  return new Promise((resolve) => {
    openModal(
      () => {
        let first: HTMLButtonElement | undefined;
        onMount(() => first?.focus());
        const done = (s: EventScope | null) => {
          resolve(s);
          closeModal();
        };
        return (
          <div
            class="prompt event-scope"
            onKeyDown={(ev) => {
              ev.stopPropagation();
              const s = scopes.find((x) => SCOPE[x][1] === ev.key);
              if (s || ev.key === "Escape") {
                ev.preventDefault();
                done(s ?? null);
              }
            }}
          >
            <div class="prompt-title">
              {deleting ? "Delete" : "Change"} “{e.title}”, which repeats ({e.repeat}):
            </div>
            <div class="prompt-buttons">
              <For each={scopes}>
                {(s, i) => (
                  <button ref={(el) => i() === 0 && (first = el)} class="btn" classList={{ primary: i() === 0 }} data-scope={s} onClick={() => done(s)}>
                    {SCOPE[s][0]} <kbd>{SCOPE[s][1]}</kbd>
                  </button>
                )}
              </For>
            </div>
          </div>
        );
      },
      () => resolve(null),
    );
  });
}

const HINT = "fri 11-13:15, tomorrow 9am+1:30, +2d, all day";

/** How a typed time reads: "Fri 15 Jan, 11:00 – 13:15". */
function slotWords(s: Slot): string {
  return `${dayDate(s.date)}${s.start == null ? ", all day" : `, ${clock(s.start)}${s.end == null ? "" : ` – ${clock(s.end)}${s.end > 1440 ? " the next day" : ""}`}`}`;
}

/** Ask for another time (`r`); the result shows while it is typed. */
export function askWhen(title: string, base: Slot, value = ""): Promise<Slot | null> {
  return new Promise((resolve) => {
    openModal(
      () => {
        let input!: HTMLInputElement;
        const [text, setText] = createSignal(value);
        const slot = () => parseSlot(text(), base);
        onMount(() => {
          input.focus();
          input.select();
        });
        const done = (s: Slot | null) => {
          resolve(s);
          closeModal();
        };
        return (
          <div class="prompt event-when">
            <div class="prompt-title">{title}</div>
            <input
              ref={input}
              class="picker-input"
              value={value}
              placeholder={HINT}
              aria-label="When"
              spellcheck={false}
              onInput={(e) => setText(e.currentTarget.value)}
              onKeyDown={(e) => {
                e.stopPropagation();
                if (e.key === "Enter" && slot()) {
                  e.preventDefault();
                  done(slot());
                } else if (e.key === "Escape") {
                  e.preventDefault();
                  done(null);
                }
              }}
            />
            <div class="event-when-shown" role="status">
              {text().trim() ? (slot() ? `→ ${slotWords(slot()!)}` : `? try ${HINT}`) : `Now ${slotWords(base)}`}
            </div>
          </div>
        );
      },
      () => resolve(null),
    );
  });
}

type Kind = "event" | "task" | "section" | "note";
const KINDS: [Kind, string, string][] = [
  ["event", "Event", "A line in the day's daily note; one that repeats goes in the note for those"],
  ["task", "Task", "A task in the day's daily note, planned then"],
  ["section", "Section", "A heading in the day's daily note, ready for notes"],
  ["note", "Event note", "A note of its own, in the events folder"],
];
const LAST_KIND = "ox.calendar.new-kind";
const LAST_REPEATS = "ox.calendar.repeating-note";

/** The box that makes an item at a time (`n`, or a drag over empty hours). */
export function askNewItem(at: Slot & { endDate?: string }, opts: { repeatingNote: string }): Promise<EventCreate | null> {
  return new Promise((resolve) => {
    openModal(
      () => {
        const saved = localStorage.getItem(LAST_KIND);
        const [title, setTitle] = createSignal("");
        const [when, setWhen] = createSignal(at.start == null ? `${at.date} all day` : slotText(at));
        const [until, setUntil] = createSignal(at.endDate && at.endDate > at.date ? at.endDate : "");
        const [kind, setKind] = createSignal<Kind>(KINDS.find(([k]) => k === saved)?.[0] ?? "event");
        const [repeat, setRepeat] = createSignal("");
        const [remind, setRemind] = createSignal("");
        const [note, setNote] = createSignal(localStorage.getItem(LAST_REPEATS) ?? "Recurring meetings");
        const [error, setError] = createSignal<string | null>(null);
        let first!: HTMLInputElement;
        onMount(() => first.focus());
        // A day alone means all day here: there is no time yet for it to keep.
        const slot = () => parseSlot(when(), { date: at.date, start: null, end: null });
        const last = () => (until().trim() ? parseDateInput(until(), slot()?.date ?? at.date) : null);
        const asks = () => !!repeat().trim() && (kind() === "event" || kind() === "section") && !opts.repeatingNote.trim();
        const done = (c: EventCreate | null) => {
          resolve(c);
          closeModal();
        };
        const make = () => {
          const s = slot();
          if (!title().trim()) return setError("It needs a title");
          if (!s) return setError(`Not a time (try ${HINT})`);
          if (until().trim() && (!last() || last()! < s.date)) return setError("The last day is before the first, or not a date");
          const repeats = repeat().trim();
          const what = repeats && (kind() === "event" || kind() === "section") ? "repeat" : kind();
          if (asks() && !note().trim()) return setError("Which note lists repeating events?");
          localStorage.setItem(LAST_KIND, kind());
          if (asks()) localStorage.setItem(LAST_REPEATS, note().trim());
          done({
            what,
            title: title().trim(),
            date: s.date,
            end_date: s.start == null && kind() !== "task" ? last() : null,
            start: s.start == null ? null : clock(s.start),
            end: s.end == null ? null : clock(s.end),
            all_day: s.start == null,
            repeat: repeats || null,
            remind: kind() === "task" ? null : remind().trim() || null,
            note: asks() ? note().trim() : null,
          });
        };
        return (
          <form
            class="task-editor event-new"
            onSubmit={(e) => {
              e.preventDefault();
              make();
            }}
            onInput={() => setError(null)}
            onKeyDown={(e) => {
              e.stopPropagation();
              if (e.key === "Escape") {
                e.preventDefault();
                done(null);
              } else if ((e.target as HTMLElement).dataset.kind && ["ArrowLeft", "ArrowRight", "Enter"].includes(e.key)) {
                // On the kinds, as on radio buttons: the arrows choose, Enter makes it.
                e.preventDefault();
                if (e.key === "Enter") {
                  setKind((e.target as HTMLElement).dataset.kind as Kind);
                  return make();
                }
                const n = KINDS.findIndex(([k]) => k === kind()) + (e.key === "ArrowLeft" ? KINDS.length - 1 : 1);
                setKind(KINDS[n % KINDS.length][0]);
                e.currentTarget.querySelector<HTMLElement>(`[data-kind="${kind()}"]`)?.focus();
              } else if (e.altKey && /^[1-4]$/.test(e.key)) {
                e.preventDefault();
                setKind(KINDS[+e.key - 1][0]);
              }
            }}
          >
            <div class="prompt-title">New in the calendar</div>
            <div class="task-editor-fields">
              <label class="field wide">
                <span>Title</span>
                <input ref={first} class="event-title" value={title()} onInput={(e) => setTitle(e.currentTarget.value)} spellcheck={false} />
              </label>
              <label class="field wide">
                <span>
                  When <em class="field-hint">{slot() ? slotWords(slot()!) : "?"}</em>
                </span>
                <input class="event-when" value={when()} placeholder={HINT} onInput={(e) => setWhen(e.currentTarget.value)} spellcheck={false} />
              </label>
              <div class="field wide" role="radiogroup" aria-label="What to make">
                <div class="seg event-kinds">
                  <For each={KINDS}>
                    {([k, label, tip], i) => (
                      <button type="button" role="radio" aria-checked={kind() === k} data-kind={k} title={`${tip} (Alt+${i() + 1})`} onClick={() => setKind(k)}>
                        {label}
                      </button>
                    )}
                  </For>
                </div>
                <span class="event-kind-tip">{KINDS.find(([k]) => k === kind())![2]}</span>
              </div>
              <Show when={slot() && slot()!.start == null && kind() !== "task"}>
                <label class="field">
                  <span>Last day</span>
                  <input class="event-until" value={until()} placeholder="the same day" onInput={(e) => setUntil(e.currentTarget.value)} spellcheck={false} />
                </label>
              </Show>
              <label class="field">
                <span>Repeats</span>
                <input class="event-repeat" value={repeat()} placeholder="every week on Tuesday" onInput={(e) => setRepeat(e.currentTarget.value)} spellcheck={false} />
              </label>
              <Show when={kind() !== "task"}>
                <label class="field">
                  <span>Remind</span>
                  <input class="event-remind" value={remind()} placeholder="start-15m" onInput={(e) => setRemind(e.currentTarget.value)} spellcheck={false} />
                </label>
              </Show>
              <Show when={asks()}>
                <label class="field">
                  <span>In the note</span>
                  <input class="event-note" value={note()} onInput={(e) => setNote(e.currentTarget.value)} spellcheck={false} />
                </label>
              </Show>
            </div>
            <Show when={error()}>
              <div class="task-editor-error">{error()}</div>
            </Show>
            <div class="prompt-buttons">
              <span class="hint">Enter makes it · Esc cancels</span>
              <button type="button" class="btn" onClick={() => done(null)}>
                Cancel
              </button>
              <button type="submit" class="btn primary">
                Make it
              </button>
            </div>
          </form>
        );
      },
      () => resolve(null),
    );
  });
}

/** An event of a calendar elsewhere: what it says, and what can be done with it here. */
export function showCalendarEvent(e: CalendarEvent): Promise<"notes" | "note" | null> {
  return new Promise((resolve) => {
    openModal(
      () => {
        let first!: HTMLButtonElement;
        onMount(() => first.focus());
        const done = (a: "notes" | "note" | null) => {
          resolve(a);
          closeModal(!a);
        };
        const c = e.calendar!;
        const days = e.end_date > e.date ? `${dayDate(e.date)} – ${dayDate(e.end_date)}` : dayDate(e.date);
        const url = /^https?:\/\//i.test(c.url ?? "") ? c.url! : null;
        return (
          <div
            class="prompt event-details"
            onKeyDown={(ev) => {
              ev.stopPropagation();
              if (ev.key === "Escape") {
                ev.preventDefault();
                done(null);
              }
            }}
          >
            <div class="prompt-title">{e.title || "(no title)"}</div>
            <div class="event-details-when">
              {days}
              {e.start ? `, ${e.start}${e.end ? ` – ${e.end}` : ""}` : ", all day"}
            </div>
            <Show when={e.location}>
              <div class="event-details-place">{e.location}</div>
            </Show>
            <Show when={e.repeat}>
              <div class="event-details-repeat">↻ {e.repeat}</div>
            </Show>
            <Show when={c.description}>
              <div class="event-details-text" tabIndex={0}>
                {c.description}
              </div>
            </Show>
            <div class="event-where">From the calendar {c.name}. Ox only reads it: change the event there.</div>
            <div class="prompt-buttons">
              <Show when={url}>
                <button type="button" class="btn" onClick={() => window.open(url!, "_blank", "noopener")}>
                  Open its page
                </button>
              </Show>
              <span class="hint" />
              <Show when={!e.notes}>
                <button type="button" class="btn" title="A note of its own, in the events folder" onClick={() => done("note")}>
                  Event note
                </button>
              </Show>
              <button ref={first} type="button" class="btn primary" title={e.notes ? "" : "A heading in that day's daily note"} onClick={() => done("notes")}>
                {e.notes ? "Its notes" : "Take notes"}
              </button>
            </div>
          </div>
        );
      },
      () => resolve(null),
    );
  });
}

export type EventAnswer = { do: "save"; set: EventFields; what: string } | { do: "delete" } | { do: "notes" } | { do: "open" };

/** The editor of an event: its answer is what to do with it. */
export function editEvent(e: CalendarEvent): Promise<EventAnswer | null> {
  return new Promise((resolve) => {
    openModal(
      () => {
        const init = {
          title: e.title,
          date: e.date,
          last: e.all_day && e.end_date > e.date ? e.end_date : "",
          start: e.start ?? "",
          end: e.end ?? "",
          repeat: e.repeat ?? "",
          until: e.until ?? "",
          remind: e.remind ?? "",
        };
        const [v, setV] = createSignal(init);
        const [allDay, setAllDay] = createSignal(e.all_day);
        const [error, setError] = createSignal<string | null>(null);
        let first!: HTMLInputElement;
        onMount(() => {
          first.focus();
          first.select();
        });
        const done = (a: EventAnswer | null, restore = true) => {
          resolve(a);
          closeModal(restore);
        };
        const field = (k: keyof typeof init, label: string, placeholder: string, hint?: () => string, extra: Record<string, unknown> = {}) => (
          <label class="field" classList={{ wide: k === "title" }}>
            <span>
              {label} <em class="field-hint">{hint?.()}</em>
            </span>
            <input
              ref={(el) => k === (e.task ? "date" : "title") && (first = el)}
              class={`event-${k}`}
              value={v()[k]}
              placeholder={placeholder}
              spellcheck={false}
              {...extra}
              onInput={(ev) => {
                setV({ ...v(), [k]: ev.currentTarget.value });
                setError(null);
              }}
            />
          </label>
        );
        const dateHint = (k: "date" | "last" | "until") => () => {
          const t = v()[k].trim();
          const d = t && parseDateInput(t, e.date);
          return !t || d === t ? "" : d ? `→ ${d}` : "?";
        };
        const save = () => {
          const f = v();
          const set: EventFields = {};
          const date = parseDateInput(f.date, e.date);
          if (!f.title.trim() && !e.task) return setError("It needs a title");
          if (!date) return setError("Date: not a date (try 2027-01-12, tomorrow, +3d, fri)");
          if (f.title.trim() !== init.title) set.title = f.title.trim();
          if (date !== e.date) set.date = date;
          if (allDay()) {
            const last = f.last.trim() ? parseDateInput(f.last, date) : null;
            if (f.last.trim() && (!last || last < date)) return setError("The last day is before the first, or not a date");
            if (!e.all_day) set.all_day = true;
            if (f.last !== init.last || (last && set.date)) set.end_date = last && last > date ? last : null;
          } else {
            const start = minutes(f.start);
            const end = f.end.trim() ? minutes(f.end) : null;
            if (start == null) return setError("Start: not a time (try 14:00, 2pm), or make it all day");
            if (f.end.trim() && end == null) return setError("End: not a time (try 15:00, 3pm)");
            if (end === start) return setError("It ends when it starts");
            if (e.all_day) {
              set.all_day = false;
              if (e.end_date > e.date) set.end_date = null;
            }
            if (clock(start) !== e.start) set.start = clock(start);
            if ((end == null ? null : clock(end)) !== e.end) set.end = end == null ? null : clock(end);
          }
          if (f.repeat.trim() !== init.repeat) set.repeat = f.repeat.trim() || null;
          if (f.until.trim() !== init.until) {
            const u = f.until.trim() ? parseDateInput(f.until, e.date) : null;
            if (f.until.trim() && !u) return setError("Until: not a date");
            set.until = u;
          }
          if (f.remind.trim() !== init.remind) set.remind = f.remind.trim() || null;
          if (!Object.keys(set).length) return done(null);
          done({ do: "save", set, what: "Saved" });
        };
        return (
          <form
            class="task-editor event-editor"
            onSubmit={(ev) => {
              ev.preventDefault();
              save();
            }}
            onKeyDown={(ev) => {
              ev.stopPropagation();
              if (ev.key === "Escape") {
                ev.preventDefault();
                done(null);
              }
            }}
          >
            <div class="prompt-title">{e.task ? "Edit time for a task" : "Edit event"}</div>
            <div class="task-editor-fields">
              {field("title", "Title", "", undefined, e.task ? { disabled: true, title: "The task's own title" } : {})}
              {field("date", "Date", "YYYY-MM-DD, +3d, fri", dateHint("date"))}
              <Show when={!allDay()} fallback={field("last", "Last day", "the same day", dateHint("last"))}>
                {field("start", "Start", "14:00")}
                {field("end", "End", "the usual length")}
              </Show>
              <label class="field event-all-day">
                <span>All day</span>
                <input type="checkbox" checked={allDay()} onChange={(ev) => setAllDay(ev.currentTarget.checked)} />
              </label>
              <Show when={!e.task}>
                {field("repeat", "Repeats", "every week on Tuesday")}
                <Show when={v().repeat.trim()}>{field("until", "Until", "for good", dateHint("until"))}</Show>
              </Show>
              {field("remind", "Remind", "start-15m")}
            </div>
            <div class="event-where">
              In {e.path.replace(/\.md$/, "")}
              <Show when={e.warning}>
                <span class="event-warning"> · {e.warning}</span>
              </Show>
            </div>
            <Show when={error()}>
              <div class="task-editor-error">{error()}</div>
            </Show>
            <div class="prompt-buttons">
              <button type="button" class="btn danger" onClick={() => done({ do: "delete" })}>
                Delete
              </button>
              <button type="button" class="btn" onClick={() => done({ do: "open" }, false)}>
                Open the note
              </button>
              <Show when={!e.task}>
                <button type="button" class="btn" onClick={() => done({ do: "notes" }, false)}>
                  {e.notes ? "Its notes" : "Take notes"}
                </button>
              </Show>
              <span class="hint" />
              <button type="button" class="btn" onClick={() => done(null)}>
                Cancel
              </button>
              <button type="submit" class="btn primary">
                Save
              </button>
            </div>
          </form>
        );
      },
      () => resolve(null),
    );
  });
}
