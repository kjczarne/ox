// The Deadlines view's calendar: a month of days with the tasks due on each (calendar-model.ts
// says which), in place of the timeline. A day is selected with the arrow keys or hjkl; Enter
// goes into its tasks, where Enter edits one, o opens its note and x completes it. A click edits a
// task, Ctrl+click opens its note, and a middle click opens it in a new tab, as on the timeline.

import { host, type OpenMode } from "../../render/host";
import { escapeHtml } from "../../render/inline";
import { nextStatus, setTaskFields } from "../../taskedit";
import type { TimelineResult, TimelineRow } from "../../types";
import { type CalDay, type CalItem, calendarMonth } from "./calendar-model";
import { addDays, dayDate, dayOfMonth, labelText, todayIso, weekday } from "./dates";

const WEEKDAYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const KIND_MARK: Record<CalItem["kind"], string> = { due: "", scheduled: "⏳ ", repeat: "↻ ", done: "✓ " };
const KIND_WORD: Record<CalItem["kind"], string> = { due: "Due", scheduled: "Scheduled", repeat: "Repeats", done: "Done" };

export interface CalendarOptions {
  /** Where Ctrl/Cmd-click and `o` open a task's note. */
  openMode: OpenMode;
  /** Keys the view handles first ([, ], t, / and c). */
  onKey?: (e: KeyboardEvent) => boolean;
  /** The selection moved off the month shown: show the month of `date`. */
  onLeave?: (date: string) => void;
}

export class DeadlineCalendar {
  readonly frame: HTMLDivElement;
  private weeks: CalDay[][] = [];
  private rows = new Map<string, TimelineRow>();
  private first = "";
  private sel = todayIso();

  constructor(
    readonly root: HTMLElement,
    public opts: CalendarOptions,
  ) {
    this.frame = document.createElement("div");
    this.frame.className = "ox-dcal";
    this.frame.tabIndex = 0;
    this.frame.setAttribute("role", "grid");
    this.frame.setAttribute("aria-label", "Deadlines calendar");
    root.append(this.frame);
    this.frame.addEventListener("click", (e) => this.onClick(e));
    this.frame.addEventListener("auxclick", (e) => this.onAuxClick(e));
    this.frame.addEventListener("mousedown", (e) => e.button === 1 && e.preventDefault());
    this.frame.addEventListener("keydown", (e) => this.onKey(e));
  }

  /** Draw the month starting `first` with a timeline result for its weeks. */
  set(first: string, weekStart: 0 | 1, r: TimelineResult) {
    this.first = first;
    this.weeks = calendarMonth(first, weekStart, r);
    this.rows.clear();
    for (const w of this.weeks) for (const d of w) for (const i of d.items) this.rows.set(i.key, i.row);
    if (this.sel.slice(0, 7) !== first.slice(0, 7)) this.sel = todayIso().slice(0, 7) === first.slice(0, 7) ? todayIso() : first;
    this.render();
  }

  get shown(): CalDay[][] {
    return this.weeks;
  }

  private render() {
    const today = todayIso();
    const refocus = this.frame.contains(document.activeElement) && document.activeElement !== this.frame ? (document.activeElement as HTMLElement).dataset.key : null;
    const head = this.weeks[0].map((d) => `<div class="dc-head" role="columnheader">${WEEKDAYS[weekday(d.date)]}</div>`).join("");
    const day = (d: CalDay) => {
      const cls = ["dc-day", d.inMonth ? "" : "out", d.date === today ? "today" : "", [0, 6].includes(weekday(d.date)) ? "weekend" : "", d.date === this.sel ? "sel" : ""].filter(Boolean).join(" ");
      const label = `${dayDate(d.date)}${d.items.length ? `, ${d.items.length} task${d.items.length === 1 ? "" : "s"}` : ""}`;
      const items = d.items.map((i) => this.item(i)).join("");
      return `<div class="${cls}" role="gridcell" data-date="${d.date}" aria-label="${escapeHtml(label)}" aria-selected="${d.date === this.sel}"><div class="dc-num">${dayOfMonth(d.date)}</div><div class="dc-items">${items}</div></div>`;
    };
    this.frame.innerHTML = `<div class="dc-row dc-heads" role="row">${head}</div>${this.weeks.map((w) => `<div class="dc-row" role="row">${w.map(day).join("")}</div>`).join("")}`;
    if (refocus) this.items(this.sel).find((b) => b.dataset.key === refocus)?.focus();
  }

  private item(i: CalItem): string {
    const r = i.row;
    const text = labelText(r.description) || r.description;
    const blocked = r.blocked_by.length > 0;
    const tip = [`${KIND_WORD[i.kind]}: ${text}`, r.path.replace(/\.md$/, ""), blocked ? `Waiting for: ${r.blocked_by.map(labelText).join(", ")}` : ""].filter(Boolean).join("\n");
    const cls = ["dc-item", `k-${i.kind}`, `lv-${r.level}`, blocked ? "blocked" : ""].filter(Boolean).join(" ");
    return `<button type="button" class="${cls}" data-key="${escapeHtml(i.key)}" title="${escapeHtml(tip)}">${blocked ? "⛔ " : ""}${KIND_MARK[i.kind]}${escapeHtml(text)}</button>`;
  }

  private items(date: string): HTMLButtonElement[] {
    return [...this.frame.querySelectorAll<HTMLButtonElement>(`.dc-day[data-date="${date}"] .dc-item`)];
  }

  /** Select a day (moving to its month if it is not shown). */
  select(date: string) {
    if (date.slice(0, 7) !== this.first.slice(0, 7) && this.opts.onLeave) {
      this.sel = date;
      this.opts.onLeave(date);
      return;
    }
    this.sel = date;
    for (const el of this.frame.querySelectorAll<HTMLElement>(".dc-day")) {
      const on = el.dataset.date === date;
      el.classList.toggle("sel", on);
      el.setAttribute("aria-selected", String(on));
      if (on) el.scrollIntoView({ block: "nearest" });
    }
  }

  get selected(): string {
    return this.sel;
  }

  private open(key: string, mode: OpenMode = this.opts.openMode) {
    const row = this.rows.get(key);
    if (row) host.open(row.path, { line: row.line, mode });
  }

  private edit(key: string) {
    const row = this.rows.get(key);
    if (row) host.editTask({ ...row, priority: row.priority });
  }

  private async complete(key: string) {
    const row = this.rows.get(key);
    if (!row) return;
    await setTaskFields(row, { status: nextStatus(row.status) }, row.level === "done" ? "Reopened" : "Completed");
  }

  private onClick(e: MouseEvent) {
    const t = e.target as HTMLElement;
    const item = t.closest<HTMLElement>(".dc-item");
    if (item?.dataset.key) {
      e.preventDefault();
      const day = item.closest<HTMLElement>(".dc-day")?.dataset.date;
      if (day) this.select(day);
      if (e.ctrlKey || e.metaKey) this.open(item.dataset.key);
      else this.edit(item.dataset.key);
      return;
    }
    const day = t.closest<HTMLElement>(".dc-day")?.dataset.date;
    if (day) {
      this.select(day);
      this.frame.focus();
    }
  }

  /** The middle button on a task: its note in a new tab. */
  private onAuxClick(e: MouseEvent) {
    if (e.button !== 1) return;
    const item = (e.target as HTMLElement).closest<HTMLElement>(".dc-item");
    if (!item?.dataset.key) return;
    e.preventDefault();
    this.open(item.dataset.key, "tab");
  }

  private onKey(e: KeyboardEvent) {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const target = e.target as HTMLElement;
    const item = target.closest<HTMLElement>(".dc-item");
    let handled = true;
    if (item?.dataset.key) {
      // On a task: Enter (the button's click) edits it.
      const list = this.items(this.sel);
      const i = list.indexOf(item as HTMLButtonElement);
      switch (e.key) {
        case "o":
          this.open(item.dataset.key);
          break;
        case "x":
          void this.complete(item.dataset.key);
          break;
        case "j":
        case "ArrowDown":
          list[Math.min(list.length - 1, i + 1)]?.focus();
          break;
        case "k":
        case "ArrowUp":
          list[Math.max(0, i - 1)]?.focus();
          break;
        case "Escape":
          this.frame.focus();
          break;
        default:
          handled = false;
      }
    } else if (target === this.frame) {
      if (this.opts.onKey?.(e)) {
        e.preventDefault();
        e.stopPropagation();
        return;
      }
      switch (e.key) {
        case "h":
        case "ArrowLeft":
          this.select(addDays(this.sel, -1));
          break;
        case "l":
        case "ArrowRight":
          this.select(addDays(this.sel, 1));
          break;
        case "k":
        case "ArrowUp":
          this.select(addDays(this.sel, -7));
          break;
        case "j":
        case "ArrowDown":
          this.select(addDays(this.sel, 7));
          break;
        case "Enter":
          if (this.items(this.sel).length) this.items(this.sel)[0].focus();
          else handled = false;
          break;
        default:
          handled = false;
      }
    } else handled = false;
    if (handled) {
      e.preventDefault();
      e.stopPropagation();
    }
  }

  destroy() {
    this.frame.remove();
  }
}
