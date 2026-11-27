// Date input for rescheduling tasks: "tomorrow", "+3d", "-1d", "2w", "fri", "2026-12-01", "today".

export function todayPlus(n: number, base?: string | null, now = new Date()): string {
  const d = base ? new Date(`${base}T00:00:00`) : new Date(now);
  if (!base) d.setHours(0, 0, 0, 0);
  d.setDate(d.getDate() + n);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

/** A date from user input, relative to `base` (the current value) for "+N" forms. */
export function parseDateInput(s: string, base: string | null, now = new Date()): string | null {
  const t = s.trim().toLowerCase();
  if (!t) return null;
  if (/^\d{4}-\d{2}-\d{2}$/.test(t)) return t;
  if (t === "today") return todayPlus(0, null, now);
  if (t === "tomorrow") return todayPlus(1, null, now);
  if (t === "yesterday") return todayPlus(-1, null, now);
  const m = /^([+-])?(\d+)\s*([dwmy])?$/.exec(t);
  if (m) {
    const n = +m[2] * (m[1] === "-" ? -1 : 1);
    const unit = m[3] ?? "d";
    const days = unit === "w" ? 7 * n : unit === "m" ? 30 * n : unit === "y" ? 365 * n : n;
    return todayPlus(days, base, now);
  }
  // A weekday name: its next occurrence after today.
  const days = ["sunday", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday"];
  const w = t.length >= 2 ? days.findIndex((d) => d.startsWith(t.replace(/^next\s+/, ""))) : -1;
  if (w >= 0) {
    const ahead = (w - now.getDay() + 7) % 7 || 7;
    return todayPlus(ahead, null, now);
  }
  return null;
}
