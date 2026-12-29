// Calendars from elsewhere (P25): Outlook's and Google's, by the address each publishes. The core
// fetches them and keeps this device's copies; here is when, and the commands and dialogs for
// them. Also `.ics` files, read and written.

import { createSignal, For, onMount, Show } from "solid-js";
import { currentPath } from "../../actions";
import { api } from "../../api";
import { confirmModal, pickFrom, promptModal } from "../../components/modals";
import { type PluginContext, pluginSettings } from "../../plugins";
import { host } from "../../render/host";
import { closeModal, notify, openModal } from "../../state";
import type { CalendarInfo, CalendarSet, IcsPreview } from "../../types";
import { nextPullIn } from "../github/model";
import { calendarWords, COLORS, eventChoice, isAddress, nextColor } from "./calendars-model";
import { addDays, todayIso } from "./dates";
import { noteFrom, runEvent } from "./eventops";

const [status, setStatus] = createSignal<CalendarInfo[]>([]);
/** The calendars and how fetching each went, for the view's boxes. */
export const calendarStatus = status;

const text = (e: unknown) => (e as Error)?.message ?? String(e);

let lastFetch: number | null = null;

async function refresh(): Promise<CalendarInfo[]> {
  const list = await api.calendarsList().catch(() => []);
  setStatus(list);
  // As old as the oldest copy; one never fetched is due now, unless that was just tried.
  const on = list.filter((c) => c.on);
  const at = on.map((c) => (c.fetched ? Date.parse(c.fetched) : 0));
  lastFetch = on.length ? Math.max(lastFetch ?? 0, Math.min(...at)) || null : lastFetch;
  return list;
}

async function sync(force: boolean): Promise<CalendarInfo[]> {
  lastFetch = Date.now();
  const list = await api.calendarsSync(force);
  setStatus(list);
  return list;
}

/** Fetch them every so often while Ox is in sight. */
export function keepFetching(ctx: PluginContext) {
  let timer: number | undefined;
  let stopped = false;
  const schedule = () => {
    clearTimeout(timer);
    if (stopped || document.hidden || !status().some((c) => c.on)) return;
    const wait = nextPullIn(lastFetch, Number(ctx.settings().calendar_interval ?? 30));
    if (wait == null) return;
    timer = window.setTimeout(async () => {
      // What went wrong shows at the calendar's box: no notice for each try.
      await sync(false).catch(() => {});
      schedule();
    }, Math.max(0, wait));
  };
  const start = () => void refresh().then(schedule);
  const onVisible = () => !document.hidden && schedule();
  document.addEventListener("visibilitychange", onVisible);
  start();
  ctx.onSettingsChange(start);
  ctx.onDisable(() => {
    stopped = true;
    clearTimeout(timer);
    document.removeEventListener("visibilitychange", onVisible);
  });
}

export async function refreshCalendars() {
  if (!(await refresh()).some((c) => c.on)) return notify("No calendars from elsewhere yet: calendars:add adds one", "warn");
  notify("Fetching the calendars…");
  try {
    const list = (await sync(true)).filter((c) => c.on);
    const failed = list.filter((c) => c.error);
    if (failed.length) notify(failed.map((c) => `${c.name}: ${c.error}`).join("\n"), "error");
    else notify(list.map(calendarWords).join("\n"));
  } catch (e) {
    notify(`Calendars not fetched: ${text(e)}`, "error");
  }
}

// ---------------------------------------------------------------------------------------------
// Adding and changing one

/** The form for a calendar; resolves once it is saved, taken out or called off. */
function calendarForm(c: CalendarInfo | null): Promise<void> {
  return new Promise((resolve) => {
    openModal(
      () => {
        const [name, setName] = createSignal(c?.name ?? "");
        const [address, setAddress] = createSignal("");
        const [color, setColor] = createSignal(c?.color || nextColor(status().map((x) => x.color)));
        const [meetings, setMeetings] = createSignal(c?.meetings ?? false);
        const [on, setOn] = createSignal(c?.on ?? true);
        const [error, setError] = createSignal<string | null>(null);
        const [busy, setBusy] = createSignal(false);
        let first!: HTMLInputElement;
        let shown = true;
        onMount(() => first.focus());
        const done = () => {
          shown = false;
          resolve();
          closeModal();
        };
        const run = async (what: () => Promise<CalendarInfo[]>, said: (list: CalendarInfo[]) => string) => {
          setBusy(true);
          setError(null);
          try {
            const list = await what();
            setStatus(list);
            notify(said(list));
            if (shown) done();
          } catch (e) {
            if (shown) setError(text(e));
            else notify(`Calendar not saved: ${text(e)}`, "error");
          }
          setBusy(false);
        };
        const save = () => {
          if (busy()) return;
          const a = address().trim();
          if (!name().trim()) return setError("It needs a name");
          if (!c && !a) return setError("It needs its address");
          if (a && !isAddress(a)) return setError("The address begins with https:// or webcal://");
          const set: CalendarSet = { id: c?.id, name: name().trim(), address: a || undefined, color: color(), meetings: meetings(), on: on() };
          let id = "";
          void run(
            async () => {
              const r = await api.calendarsSet(set);
              id = r.id;
              return r.calendars;
            },
            (list) => {
              const now = list.find((x) => x.id === id);
              return now ? calendarWords(now) : "Saved";
            },
          );
        };
        const remove = async () => {
          // The question takes this dialog's place.
          done();
          if (!(await confirmModal(`Take ${c!.name} out of Ox on this device? The calendar itself is not touched, nor are notes made from it.`, "Take it out"))) return;
          try {
            setStatus(await api.calendarsRemove(c!.id));
            notify(`${c!.name} taken out`);
          } catch (e) {
            notify(`Not taken out: ${text(e)}`, "error");
          }
        };
        return (
          <form
            class="task-editor calendar-form"
            onSubmit={(e) => {
              e.preventDefault();
              save();
            }}
            onInput={() => setError(null)}
            onKeyDown={(e) => {
              e.stopPropagation();
              if (e.key === "Escape") {
                e.preventDefault();
                done();
              }
            }}
          >
            <div class="prompt-title">{c ? `The calendar ${c.name}` : "Add a calendar from elsewhere"}</div>
            <div class="task-editor-fields">
              <label class="field wide">
                <span>Name</span>
                <input ref={first} class="cal-name" value={name()} placeholder="Work" spellcheck={false} onInput={(e) => setName(e.currentTarget.value)} />
              </label>
              <label class="field wide">
                <span>Address</span>
                <input
                  class="cal-address"
                  type="password"
                  autocomplete="off"
                  value={address()}
                  placeholder={c ? "as it is" : "https://…/calendar.ics"}
                  spellcheck={false}
                  onInput={(e) => setAddress(e.currentTarget.value)}
                />
                <span class="event-kind-tip">The ICS address Outlook on the web gives a published calendar, or Google's secret address in iCal format. Whoever has it can read the calendar: Ox keeps it on this device, not in your notes.</span>
              </label>
              <div class="field wide" role="radiogroup" aria-label="Colour">
                <span>Colour</span>
                <div class="cal-colors">
                  <For each={c?.color && !COLORS.some(([x]) => x === c.color) ? [[c.color, "Its own"] as [string, string], ...COLORS] : COLORS}>
                    {([x, label]) => <input type="radio" name="cal-color" aria-label={label} title={label} checked={color() === x} style={{ "--c": x }} onChange={() => setColor(x)} />}
                  </For>
                </div>
              </div>
              <label class="field wide cal-switch">
                <input class="cal-meetings" type="checkbox" checked={meetings()} onChange={(e) => setMeetings(e.currentTarget.checked)} />
                <span>Its meetings get headings in daily notes ({"{{meetings}}"})</span>
              </label>
              <Show when={c}>
                <label class="field wide cal-switch">
                  <input class="cal-on" type="checkbox" checked={on()} onChange={(e) => setOn(e.currentTarget.checked)} />
                  <span>Show and fetch it</span>
                </label>
              </Show>
            </div>
            <Show when={!error() && c?.error}>
              <div class="event-warning">Not fetched: {c!.error}</div>
            </Show>
            <Show when={error()}>
              <div class="task-editor-error" role="alert">
                {error()}
              </div>
            </Show>
            <div class="prompt-buttons">
              <Show when={c}>
                <button type="button" class="btn danger" disabled={busy()} onClick={() => void remove()}>
                  Take it out
                </button>
              </Show>
              <span class="hint">{busy() ? "Fetching it…" : ""}</span>
              <button type="button" class="btn" onClick={done}>
                Cancel
              </button>
              <button type="submit" class="btn primary" disabled={busy()}>
                {c ? "Save" : "Add"}
              </button>
            </div>
          </form>
        );
      },
      () => resolve(),
    );
  });
}

export async function addCalendar() {
  await refresh();
  await calendarForm(null);
}

export async function editCalendar() {
  const list = await refresh();
  if (!list.length) return calendarForm(null);
  const names = list.map((c) => `${c.name}${c.on ? "" : " (off)"}${c.error ? " ⚠" : ""}`);
  const pick = list.length === 1 ? names[0] : await pickFrom("Which calendar?", names);
  const c = list[names.indexOf(pick ?? "")];
  if (c) await calendarForm(c);
}

// ---------------------------------------------------------------------------------------------
// Notes for a meeting

/** An event note, or a section in the daily note, for a meeting of the coming days or the last. */
export async function fromSubscription() {
  const today = todayIso();
  try {
    const all = await api.eventsList({ from: addDays(today, -7), to: addDays(today, 30) });
    const list = all.filter((e) => e.calendar);
    if (!list.length) return notify((await refresh()).some((c) => c.on) ? "No meeting in your calendars from a week ago to a month ahead" : "No calendars from elsewhere yet: calendars:add adds one", "warn");
    // Today's first, then those to come, then the days before.
    list.sort((a, b) => Number(a.date < today) - Number(b.date < today) || (a.date < today ? b.date.localeCompare(a.date) : a.date.localeCompare(b.date)) || (a.start ?? "").localeCompare(b.start ?? ""));
    const names = list.map(eventChoice);
    const e = list[names.indexOf((await pickFrom("A note from which meeting?", names)) ?? "")];
    if (!e) return;
    if (e.notes) return host.open(e.notes.path, { line: e.notes.line });
    const how = ["An event note", "A section in that day's daily note"];
    const what = await pickFrom(e.title, how);
    if (what === how[0]) await noteFrom(e);
    else if (what === how[1]) {
      const d = await runEvent(() => api.eventsTakeNotes({ path: e.path, line: e.line, raw: e.raw, kind: e.kind, day: e.day }), "Section made", e.title);
      if (d) host.open(d.path, { line: d.line });
    }
  } catch (e) {
    notify(`No note made: ${text(e)}`, "error");
  }
}

// ---------------------------------------------------------------------------------------------
// .ics files

function chooseIcs(): Promise<File | null> {
  return new Promise((resolve) => {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = ".ics,.ical,.ifb,text/calendar";
    input.hidden = true;
    input.className = "ics-file";
    document.body.append(input);
    const finish = (f: File | null) => {
      input.remove();
      resolve(f);
    };
    input.addEventListener("change", () => finish(input.files?.[0] ?? null));
    input.addEventListener("cancel", () => finish(null));
    input.click();
  });
}

const plural = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;

/** What a file has, and where its events go; null: called off. */
function askImport(file: string, p: IcsPreview): Promise<"note" | "notes" | null> {
  return new Promise((resolve) => {
    openModal(
      () => {
        let first!: HTMLButtonElement;
        onMount(() => first.focus());
        const done = (a: "note" | "notes" | null) => {
          resolve(a);
          closeModal(!a);
        };
        return (
          <div
            class="prompt ics-import"
            onKeyDown={(e) => {
              e.stopPropagation();
              if (e.key === "Escape") {
                e.preventDefault();
                done(null);
              }
            }}
          >
            <div class="prompt-title">
              {plural(p.events, "event")} in {file}
              {p.there ? `, and ${p.there} you have already` : ""}
            </div>
            <ul class="ics-sample">
              <For each={p.sample}>
                {(s) => (
                  <li>
                    {s.date}
                    {s.start ? ` ${s.start}` : ""} {s.title}
                    {s.repeat ? ` ↻ ${s.repeat}` : ""}
                  </li>
                )}
              </For>
              <Show when={p.events > p.sample.length}>
                <li>and {p.events - p.sample.length} more</li>
              </Show>
            </ul>
            <Show when={p.need_notes}>
              <div class="event-where">{plural(p.need_notes, "event")} repeat{p.need_notes === 1 ? "s" : ""} in a way only an event note can say, and will be one in either case.</div>
            </Show>
            <Show when={p.unknown_zones.length}>
              <div class="event-warning">Unknown time zones, read as this device's: {p.unknown_zones.join(", ")}</div>
            </Show>
            <div class="prompt-buttons">
              <span class="hint" />
              <button type="button" class="btn" onClick={() => done(null)}>
                Cancel
              </button>
              <button type="button" class="btn" title="In the events folder" onClick={() => done("notes")}>
                A note for each
              </button>
              <button ref={first} type="button" class="btn primary" onClick={() => done("note")}>
                Lines in one note
              </button>
            </div>
          </div>
        );
      },
      () => resolve(null),
    );
  });
}

export async function importIcs() {
  const file = await chooseIcs();
  if (!file) return;
  try {
    const ics = await file.text();
    const p = await api.icsPreview(ics);
    if (!p.events) return notify(p.there ? `Every event in ${file.name} is in the vault already` : `${file.name} has no events`, "warn");
    const how = await askImport(file.name, p);
    if (!how) return;
    let note: string | null = null;
    if (how === "note") {
      const name = file.name.replace(/\.[^.]*$/, "");
      note = await promptModal({ title: "Into which note? One that is there gets the lines at its end.", value: name });
      if (!note?.trim()) return;
    }
    const d = await runEvent(() => api.icsImport(ics, note), `${plural(p.events, "event")} imported`);
    if (d) host.open(d.path, { line: d.line });
  } catch (e) {
    notify(`${file.name} not imported: ${text(e)}`, "error");
  }
}

export async function exportIcs() {
  const path = currentPath();
  const mine = path && /\.md$/i.test(path) ? `The events of ${path.replace(/\.md$/i, "")}` : null;
  const whole = "Every event in the vault";
  const what = mine ? await pickFrom("Export to an .ics file", [mine, whole]) : whole;
  if (!what) return;
  try {
    const r = await api.icsExport(what === mine ? path : null, String(pluginSettings("export").folder ?? ""));
    notify(`${plural(r.events, "event")} exported to ${r.path}`, "info", 9000);
  } catch (e) {
    notify(`Not exported: ${text(e)}`, "error");
  }
}
