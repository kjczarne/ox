// The Syncthing plugin's model: what the core says about Syncthing on this device
// (crates/ox-core/src/syncthing.rs), put as the status bar shows it. No DOM, so it is tested in
// node (test/unit/syncthing.test.ts).

/** `syncthing.status`. Problems reaching Syncthing are in `problem`, not errors. */
export interface SyncStatus {
  enabled: boolean;
  scan_after_save: boolean;
  /** Conflict copies in the vault. */
  conflicts: number;
  last_scan: { at: number; paths: number; ok: boolean; error: string | null } | null;
  address: string | null;
  /** Syncthing's own settings file the address and key came from (null: the plugin's options). */
  config_file: string | null;
  problem: { code: string; message: string } | null;
  folder: { id: string; label: string; path: string; sub: string; paused: boolean; devices: string[] } | null;
  /** The vault is in a Git repository whose `.git` Syncthing copies too. */
  git?: boolean;
  state?: string;
  error?: string;
  need_items?: number;
  need_bytes?: number;
  global_bytes?: number;
  in_sync_bytes?: number;
  pull_errors?: number;
  devices?: { total: number; connected: number; paused: number };
  /** What the other devices still need from this one, all together. */
  remote?: { completion: number; need_bytes: number; need_items: number };
}

/** `syncthing.conflicts`: a conflict copy and the note it belongs to. */
export interface Conflict {
  path: string;
  original: string;
  /** When Syncthing found the conflict, `2026-12-01 12:00:00`. */
  when: string;
  device: string;
  original_exists: boolean;
  size: number;
}

/** How the status item looks: plain, or asking for attention. */
export type Level = "ok" | "busy" | "warn" | "error";

export interface StatusView {
  text: string;
  title: string;
  level: Level;
}

export function formatBytes(n: number): string {
  if (n < 1024) return `${n} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let v = n / 1024;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v < 10 ? v.toFixed(1) : Math.round(v)} ${units[i]}`;
}

const plural = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

/** Short words for each problem, the message going in the tooltip. */
const PROBLEMS: Record<string, [string, Level]> = {
  not_configured: ["not set up", "warn"],
  bad_address: ["bad address", "error"],
  unreachable: ["not running", "error"],
  unauthorized: ["wrong API key", "error"],
  no_folder: ["vault not shared", "warn"],
};

const worse = (a: Level, b: Level): Level => {
  const order: Level[] = ["ok", "busy", "warn", "error"];
  return order.indexOf(a) >= order.indexOf(b) ? a : b;
};

/** The status item for a status (null: not asked yet; `failed`: the call to the core failed). */
export function describe(s: SyncStatus | null, failed?: string | null): StatusView {
  if (failed) return { text: "Syncthing: ?", title: `Ox could not ask the core about Syncthing: ${failed}`, level: "warn" };
  if (!s) return { text: "Syncthing: …", title: "Asking Syncthing", level: "ok" };
  const title: string[] = [];
  let text: string;
  let level: Level = "ok";
  if (s.problem) {
    const [words, l] = PROBLEMS[s.problem.code] ?? ["error", "error"];
    text = words;
    level = l;
    title.push(s.problem.message);
  } else {
    const f = s.folder!;
    const state = s.state ?? "unknown";
    const need = s.need_items ?? 0;
    const devices = s.devices ?? { total: 0, connected: 0, paused: 0 };
    title.push(`Folder “${f.label || f.id}” (${f.id})${f.sub ? `, the vault at ${f.sub.replace(/\/$/, "")} in it` : ""}`);
    if (devices.total === 0) title.push("Shared with no other device");
    else title.push(`Shared with ${plural(devices.total, "device")}: ${devices.connected} online${devices.paused ? `, ${devices.paused} paused` : ""}`);
    if (f.paused || state === "paused") {
      text = "paused";
      level = "warn";
    } else if (state === "error" || s.error) {
      text = "error";
      level = "error";
      if (s.error) title.push(s.error);
    } else if (state.startsWith("scan")) {
      text = "scanning";
      level = "busy";
    } else if (state.startsWith("sync") || state.startsWith("clean") || need > 0) {
      text = need > 0 ? `syncing, ${need} left (${formatBytes(s.need_bytes ?? 0)})` : "syncing";
      level = "busy";
    } else if (devices.total === 0) {
      text = "not shared with a device";
      level = "warn";
    } else if (devices.connected === 0) {
      text = "no devices online";
    } else {
      text = "up to date";
      if (s.remote && s.remote.completion < 100) title.push(`The other devices have ${Math.floor(s.remote.completion)}% of it (${plural(s.remote.need_items, "item")} to go)`);
    }
    if ((s.pull_errors ?? 0) > 0) {
      text += ` · ${s.pull_errors} not synced`;
      level = worse(level, "warn");
      title.push(`${plural(s.pull_errors!, "file")} could not be synced: see Syncthing's page`);
    }
  }
  if (s.conflicts > 0) {
    text += ` · ${plural(s.conflicts, "conflict")}`;
    level = worse(level, "warn");
    title.push(`${plural(s.conflicts, "conflict copy", "conflict copies")} to resolve (syncthing:conflicts)`);
  }
  if (s.git) {
    level = worse(level, "warn");
    title.push("The vault is in a Git repository, and Syncthing copies its .git folder too: the two fight over it. Add .git to the folder's ignore patterns (.stignore), or sync with one of them.");
  }
  if (s.last_scan && !s.last_scan.ok) {
    level = worse(level, "warn");
    title.push(`The last scan after a save failed: ${s.last_scan.error ?? "unknown error"}`);
  } else if (s.last_scan && s.scan_after_save && !s.problem) {
    title.push(`Last scan after a save: ${new Date(s.last_scan.at).toLocaleTimeString()}`);
  }
  title.push(s.conflicts > 0 ? "Click to resolve the conflicts" : s.problem ? "Click for the plugin's options" : "Click to open Syncthing");
  return { text: `Syncthing: ${text}`, title: title.join("\n"), level };
}

/** How long until asking again: soon while it syncs, less often while nothing changes. */
export function pollDelay(s: SyncStatus | null): number {
  if (!s) return 5000;
  if (s.problem?.code === "not_configured") return 30000;
  return describe(s).level === "busy" ? 2000 : 8000;
}

const nameOf = (p: string) => p.slice(p.lastIndexOf("/") + 1).replace(/\.md$/i, "");
const folderOf = (p: string) => (p.includes("/") ? p.slice(0, p.lastIndexOf("/")) : "");

/** A conflict copy as a row of the list. */
export function conflictRow(c: Conflict): { label: string; detail: string; hint: string } {
  return {
    label: nameOf(c.original),
    detail: [folderOf(c.original), `copy from ${c.when}`].filter(Boolean).join(" · "),
    hint: c.original_exists ? "" : "note gone",
  };
}

/** What the compare dialog says about a conflict copy. */
export function compareTitle(c: Conflict): string {
  return `${nameOf(c.original)}: Syncthing kept two versions`;
}
