// The Reminders plugin: a task with `[remind:: 2026-12-10]` or `[remind:: 2026-12-10 14:30]` is
// shown when that time comes, as a notice in Ox (Open, Done, Snooze) and a notification from the
// system. The core lists the open tasks with reminders (`reminders.list`); model.ts decides
// which are due and reads the times people type.

import { isMarkdownPath } from "../../notekind";
import { createSignal } from "solid-js";
import { currentPath, currentView } from "../../actions";
import { api, inApp } from "../../api";
import { onIndexChange } from "../../bus";
import { Picker, promptModal } from "../../components/modals";
import { rank } from "../../fuzzy";
import type { PluginContext, PluginSpec } from "../../plugins";
import { host, type OpenMode } from "../../render/host";
import { closeModal, dismissNotice, notify, openModal, vault } from "../../state";
import { nextStatus, setTaskFields } from "../../taskedit";
import type { Reminder } from "../../types";
import { asRule, bodyOf, dueNow, isoDay, missedWindow, nextAt, parseTime, parseWhen, pruneShown, reminderId, remindAt, resolveRemind, ruleParts, titleOf, type Timing, untilText, whenText } from "./model";

/** More reminders than this at once (after Ox was closed) share one notice. */
const MAX_NOTICES = 3;
const WHEN_HINT = "10m, 2h, 14:30, tomorrow 9am, fri, 2026-12-10 09:00, due-2d";

/** A reminder shown and not dealt with yet: its notice, and its system notification. */
interface Shown {
  r: Reminder;
  notice: number;
  sys?: Notification;
}

function activate(ctx: PluginContext) {
  let list: Reminder[] = [];
  let timer: number | undefined;
  let loads = 0;
  let off = false;
  /** Reminders shown on this device whose tasks are still open, oldest first. */
  const pending = new Map<string, Shown>();
  // Set on every check (each minute at most), so the status item, which reads the clock too,
  // is drawn again even when the next reminder is the same one.
  const [next, setNext] = createSignal<Reminder | null>(null, { equals: false });

  const timing = (): Timing => {
    const s = ctx.settings();
    return { defaultTime: parseTime(s.time) ? s.time : "09:00", missedMs: missedWindow(s.missed_days) };
  };
  const at = (r: Reminder) => remindAt(r.remind, timing().defaultTime) ?? 0;

  // Which reminders this device has shown, so each shows once (localStorage is shared by Ox's
  // windows on one origin, so two windows do not both show one).
  const key = () => `ox.reminders.shown:${vault()?.root ?? ""}`;
  const readShown = (): Record<string, number> => {
    try {
      const v = JSON.parse(localStorage.getItem(key()) ?? "{}");
      return v && typeof v === "object" ? v : {};
    } catch {
      return {};
    }
  };
  const writeShown = (s: Record<string, number>) => {
    try {
      localStorage.setItem(key(), JSON.stringify(s));
    } catch {
      // Storage full or off: reminders may show again next time.
    }
  };

  const load = async () => {
    const my = ++loads;
    let r: Reminder[];
    try {
      r = (await api.reminders()).reminders;
    } catch {
      return; // No vault open yet: the next index change tries again.
    }
    if (my !== loads || off) return;
    list = r;
    // A reminder shown whose task is done, or whose reminder moved: its notices go.
    const now = new Map(list.map((x) => [reminderId(x), x]));
    for (const [id, s] of pending) {
      const fresh = now.get(id);
      if (fresh) s.r = fresh;
      else forget(id);
    }
    check();
  };

  const forget = (id: string) => {
    const s = pending.get(id);
    if (!s) return;
    pending.delete(id);
    if (![...pending.values()].some((o) => o.notice === s.notice)) dismissNotice(s.notice);
    s.sys?.close();
  };

  /** Show what is due, then wait for the next one (a minute at most, so a computer that slept,
   * or a clock that changed, is noticed). */
  const check = () => {
    clearTimeout(timer);
    if (off) return;
    const t = timing();
    const now = Date.now();
    const shown = readShown();
    const due = dueNow(list, now, shown, t);
    if (due.length) {
      for (const r of due) shown[reminderId(r)] = now;
      writeShown(pruneShown(shown, now, Math.max(t.missedMs, 30 * 864e5) + 864e5));
      present(due);
    }
    const n = nextAt(list, now, shown, t);
    setNext(n == null ? null : (list.find((r) => at(r) === n && !(reminderId(r) in shown)) ?? null));
    if (n != null) timer = window.setTimeout(check, Math.min(n - now + 50, 60e3));
  };

  const present = (due: Reminder[]) => {
    const today = isoDay(new Date());
    if (due.length > MAX_NOTICES) {
      const notice = notify(`⏰ ${due.length} reminders`, "info", 0, [{ label: "Show", run: () => showList() }], "reminder");
      for (const r of due) pending.set(reminderId(r), { r, notice });
      system(`${due.length} reminders`, due.map(titleOf).slice(0, 5).join("\n"), "ox-reminders", () => showList());
      return;
    }
    for (const r of due) {
      const id = reminderId(r);
      const body = bodyOf(r, today);
      const notice = notify(`⏰ ${titleOf(r)}${body ? ` — ${body}` : ""}`, "info", 0, [
        { label: "Open", run: () => openTask(id) },
        { label: "Done", run: () => void complete(id) },
        { label: "Snooze", run: () => void snooze(id, ctx.settings().snooze) },
      ], "reminder");
      pending.set(id, { r, notice });
      system(titleOf(r), body || "Reminder", id, () => openTask(id), (n) => {
        const s = pending.get(id);
        if (s) s.sys = n;
        else n.close();
      });
    }
  };

  /** A notification from the system, where the setting and the platform allow one. The
   * browser asks for leave the first time; Android's webview has no notifications. */
  const system = (title: string, body: string, tag: string, onClick: () => void, shown?: (n: Notification) => void) => {
    if (!ctx.settings().system || typeof Notification === "undefined") return;
    const show = () => {
      try {
        const n = new Notification(title, { body, tag });
        n.onclick = () => {
          window.focus();
          onClick();
          n.close();
        };
        shown?.(n);
      } catch {
        // A webview that names Notification but cannot show one.
      }
    };
    if (Notification.permission === "granted") show();
    else if (Notification.permission === "default") {
      void Notification.requestPermission().then((p) => p === "granted" && show(), () => {});
    }
  };

  const find = (id: string): Reminder | undefined => pending.get(id)?.r ?? list.find((r) => reminderId(r) === id);

  const openTask = (id: string, mode?: OpenMode) => {
    const r = find(id);
    if (!r) return;
    window.focus();
    host.open(r.path, { line: r.line, mode });
  };

  const complete = async (id: string) => {
    const r = find(id);
    if (!r) return;
    if (await setTaskFields(r, { status: nextStatus(r.status) }, "Completed")) forget(id);
  };

  const snooze = async (id: string, input: string) => {
    const r = find(id);
    if (!r) return;
    const dates = { due: r.due, scheduled: r.scheduled, start: r.start };
    let value = parseWhen(input, new Date()) ?? parseWhen("15m", new Date())!;
    // A rule typed (`due-1d`) comes at its time from the task's date, if the task has that date.
    let when = resolveRemind(value, dates);
    if (!when) when = value = parseWhen("15m", new Date())!;
    // A reminder that was a rule stays one, relative to the same date, so it keeps following it.
    if (r.rule && !ruleParts(value)) value = asRule(value, r.rule, dates);
    if (await setTaskFields(r, { remind: value }, `Snoozed ${untilText(remindAt(when, timing().defaultTime)!, Date.now())}`)) forget(id);
  };

  /** The reminder shown last whose task is still open. */
  const last = (): string | null => {
    const ids = [...pending.keys()];
    return ids.length ? ids[ids.length - 1] : null;
  };
  const withLast = (f: (id: string) => void) => {
    const id = last();
    if (id) f(id);
    else notify("No reminder has come yet that is still open");
  };

  const showList = async () => {
    await load();
    const now = Date.now();
    const items = [...list].sort((a, b) => at(a) - at(b));
    const row = (r: Reminder) => {
      const note = r.path.replace(/^.*\//, "").replace(/\.md$/, "");
      return { label: titleOf(r), detail: `${whenText(at(r), now)} · ${note}`, icon: at(r) <= now ? "⏰" : "◷" };
    };
    openModal(() => (
      <Picker<{ r: Reminder; idx: number[] }>
        placeholder={items.length ? `${items.length} reminder${items.length === 1 ? "" : "s"}: Enter opens the task (Ctrl+Enter in a new tab)` : "No reminders"}
        source={(q) => rank(items, q, (r) => `${titleOf(r)} ${r.path}`).map((x) => ({ r: x.item, idx: x.indices }))}
        row={({ r, idx }) => ({ ...row(r), labelIdx: idx.filter((i) => i < titleOf(r).length) })}
        empty={() => "No open task has a reminder: add [remind:: 2026-12-10 09:00] to one"}
        onPick={(item, how) => {
          closeModal(false);
          if (item) openTask(reminderId(item.r), how === "tab" ? "tab" : how === "split" ? "split-right" : "current");
        }}
      />
    ));
  };

  /** Set, change or remove the reminder on the task at the cursor, as an edit in the editor
   * (so it is undone with u or Ctrl+Z like any other). */
  const setOnCursor = async () => {
    const view = currentView();
    const path = currentPath();
    if (!view || !path || !isMarkdownPath(path)) {
      notify("Put the cursor on a task in a note first", "warn");
      return;
    }
    const line = view.state.doc.lineAt(view.state.selection.main.head);
    const text = line.text;
    const old = /[[(]remind::\s*([^\])]*?)\s*[\])]/i.exec(text)?.[1] ?? "";
    if (!/^\s*(?:>\s*)*(?:[-*+]|\d+[.)])\s+\[.\]/.test(text)) {
      notify("Put the cursor on a task (- [ ] …) first", "warn");
      return;
    }
    const input = await promptModal({ title: `Remind me (${WHEN_HINT}; empty removes it)`, value: old || "tomorrow 9am", placeholder: WHEN_HINT });
    if (input === null) return;
    const value = input.trim() ? parseWhen(input, new Date()) : null;
    if (input.trim() && !value) {
      notify(`Not a time to remind: ${input} (try ${WHEN_HINT})`, "warn");
      return;
    }
    let lines: string[];
    try {
      lines = (await api.tasksPreviewFields(text, { remind: value })).lines;
    } catch (e) {
      notify(`Reminder not set: ${(e as Error).message}`, "error");
      return;
    }
    // The line may have changed while the prompt was open: find it again.
    const now = view.state.doc;
    const at = line.number <= now.lines && now.line(line.number).text === text ? now.line(line.number) : null;
    if (!at) {
      notify("The line changed: try again", "warn");
      return;
    }
    view.dispatch({ changes: { from: at.from, to: at.to, insert: lines[0] } });
    view.focus();
    if (value) notify(`Reminder set: ${whenText(remindAt(value, timing().defaultTime)!, Date.now())}`);
  };

  ctx.registerCommand(
    { id: "reminders:list", title: "Show reminders", run: () => void showList() },
    { id: "reminders:set", title: "Set a reminder on this task", run: () => void setOnCursor() },
    { id: "reminders:open-last", title: "Open the last reminder's task", run: () => withLast((id) => openTask(id)) },
    { id: "reminders:complete-last", title: "Complete the last reminder's task", run: () => withLast((id) => void complete(id)) },
    {
      id: "reminders:snooze-last",
      title: "Snooze the last reminder",
      run: () =>
        withLast(async (id) => {
          const input = await promptModal({ title: `Snooze until (${WHEN_HINT})`, value: ctx.settings().snooze, placeholder: WHEN_HINT });
          if (input === null) return;
          if (!parseWhen(input, new Date())) notify(`Not a time to snooze to: ${input}`, "warn");
          else await snooze(id, input);
        }),
    },
    {
      id: "reminders:test",
      title: "Show a test reminder",
      run: () => {
        notify("⏰ A test reminder — this is how reminders look", "info", 8000, [], "reminder");
        if (!ctx.settings().system) notify("System notifications are off in the Reminders plugin's settings", "warn");
        else if (typeof Notification === "undefined") notify("No system notifications here: reminders show in Ox only", "warn");
        else if (Notification.permission === "denied") notify("The browser blocks notifications from Ox: allow them in its site settings", "warn");
        system("A test reminder", "This is how reminders look", "ox-reminders-test", () => {});
      },
    },
  );

  ctx.registerStatusItem({
    id: "reminders",
    render: () => {
      const r = next();
      if (!r) return null;
      const when = at(r);
      if (when - Date.now() > 864e5) return null;
      return { text: `⏰ ${new Date(when).toTimeString().slice(0, 5)}`, title: `Next reminder: ${titleOf(r)}, ${whenText(when, Date.now())}` };
    },
    onClick: () => void showList(),
  });

  // WebKitGTK (the desktop app) asks for leave to show notifications only from a click or a
  // key, which a reminder's timer is not; the app grants it without asking the user. So ask
  // with the first click or key there. A browser asks the user, so it is asked when a reminder
  // first comes (or by Show a test reminder), where the question makes sense.
  const askOnGesture = () => {
    document.removeEventListener("pointerdown", askOnGesture, true);
    document.removeEventListener("keydown", askOnGesture, true);
    if (ctx.settings().system && typeof Notification !== "undefined" && Notification.permission === "default") {
      void Notification.requestPermission().catch(() => {});
    }
  };
  const armAsk = () => {
    if (!inApp() || typeof Notification === "undefined" || Notification.permission !== "default") return;
    document.addEventListener("pointerdown", askOnGesture, true);
    document.addEventListener("keydown", askOnGesture, true);
  };
  armAsk();

  const unsubscribe = onIndexChange(() => void load());
  const onVisible = () => document.visibilityState === "visible" && check();
  document.addEventListener("visibilitychange", onVisible);
  const unsettings = ctx.onSettingsChange(() => {
    armAsk();
    check();
  });
  void load();
  ctx.onDisable(() => {
    off = true;
    clearTimeout(timer);
    unsubscribe();
    unsettings();
    document.removeEventListener("visibilitychange", onVisible);
    document.removeEventListener("pointerdown", askOnGesture, true);
    document.removeEventListener("keydown", askOnGesture, true);
    for (const id of [...pending.keys()]) forget(id);
  });
}

export const remindersPlugin: PluginSpec = {
  id: "reminders",
  name: "Reminders",
  description:
    "Reminds you of a task when the time in its [remind:: 2026-12-10 09:00] field comes, or a time from its own date such as [remind:: due-2d] (two days before it is due, following the due date when it moves): a notice in Ox with Open, Done and Snooze, and a notification from the system.",
  defaultEnabled: true,
  settings: [
    { key: "time", type: "text", name: "Time for a date alone", desc: "When a reminder with a date and no time comes, such as [remind:: 2026-12-10]. 24-hour HH:MM.", default: "09:00", placeholder: "09:00" },
    { key: "snooze", type: "text", name: "Snooze for", desc: "How long Snooze puts a reminder off: 10m, 1h, 1d, or a time such as tomorrow 9am.", default: "15m", placeholder: "15m" },
    {
      key: "missed_days",
      type: "number",
      name: "Missed reminders",
      desc: "Show a reminder whose time came while Ox was closed, if it came within this many days. 0: only those that come while Ox is open.",
      default: 7,
      min: 0,
      max: 60,
      unit: "days",
    },
    {
      key: "system",
      type: "toggle",
      name: "System notifications",
      desc: "Also show each reminder as a notification from the system, outside Ox's window. A browser asks for leave the first time. Not on Android yet.",
      default: true,
    },
  ],
  activate,
};
