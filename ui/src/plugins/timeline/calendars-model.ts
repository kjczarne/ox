// Calendars from elsewhere without the DOM (P25). Unit tests import it.

import type { CalendarEvent, CalendarInfo } from "../../types";
import { dayDate } from "./dates";

export const COLORS: [string, string][] = [
  ["#2a9d8f", "Teal"],
  ["#e76f51", "Orange"],
  ["#8e6bbf", "Purple"],
  ["#3b82c4", "Blue"],
  ["#c2447a", "Pink"],
  ["#7a9a3a", "Green"],
  ["#c79a1e", "Yellow"],
  ["#7d8590", "Grey"],
];

/** The first colour no other calendar has. */
export function nextColor(used: string[]): string {
  const taken = new Set(used.map((c) => c.toLowerCase()));
  return (COLORS.find(([c]) => !taken.has(c)) ?? COLORS[used.length % COLORS.length])[0];
}

export const isAddress = (s: string) => /^(https?|webcals?):\/\/[^\s/]+/i.test(s.trim());

/** "Work: 12 events", and what is to be known of it. */
export function calendarWords(c: CalendarInfo): string {
  if (!c.on) return `${c.name} is off`;
  if (c.error) return `${c.name}: ${c.error}`;
  const n = c.events ?? 0;
  const zones = c.unknown_zones.length ? `; unknown time zones, read as this device's: ${c.unknown_zones.join(", ")}` : "";
  return `${c.name}: ${n} event${n === 1 ? "" : "s"}${zones}`;
}

/** An event in a list to pick from. Each is another, so that two alike can be told apart. */
export function eventChoice(e: CalendarEvent, i: number, all: CalendarEvent[]): string {
  const say = (x: CalendarEvent) => `${dayDate(x.date)}${x.start ? ` ${x.start}` : ""} · ${x.title} · ${x.calendar?.name ?? ""}`;
  const before = all.slice(0, i).filter((x) => say(x) === say(e)).length;
  return `${say(e)}${before ? ` (${before + 1})` : ""}`;
}
