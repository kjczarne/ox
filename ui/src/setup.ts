// What the welcome screen's Git and Syncthing dialogs work out (P27), without the DOM. The core
// does the rest (crates/ox-core/src/setup.rs).

/** How far a clone is, as the core says. */
export interface CloneProgress {
  phase: "connect" | "receive" | "resolve" | "files" | "";
  done: number;
  total: number;
  bytes: number;
}

/** An SSH server's key, and whether this device has accepted it. */
export interface SshServer {
  server: string;
  fingerprint: string;
  state: "known" | "new" | "changed";
}

/** One of Syncthing's folders on this device. */
export interface SharedFolder {
  id: string;
  label: string;
  path: string;
  paused: boolean;
  readable: boolean;
  vault_like: boolean;
  /** Vaults right inside it, when it is not one itself. */
  inside: string[];
}

/** How a repository's address is reached: `git@host:path` is SSH too. */
export function addressKind(url: string): "ssh" | "https" | "other" {
  const u = url.trim();
  if (/^(ssh|ssh\+git|git\+ssh):\/\/./i.test(u)) return "ssh";
  if (/^https?:\/\//i.test(u)) return "https";
  return !u.includes("://") && !u.includes("::") && /^[^/\s:]+:[^\s]/.test(u) ? "ssh" : "other";
}

/** The folder a clone goes in, as Git names it: `git@host:me/notes.git` → `notes`. */
export function repoName(url: string): string {
  const u = url.trim().replace(/^[a-z+]+:\/\/[^/]*/i, "").replace(/\/+$/, "").replace(/\.git$/, "");
  return u.split(/[/:]/).pop() ?? "";
}

export function joinPath(parent: string, name: string): string {
  return `${parent.replace(/\/+$/, "")}/${name}`;
}

const size = (b: number) => (b >= 1e6 ? `${(b / 1e6).toFixed(1)} MB` : `${Math.ceil(b / 1e3)} kB`);

export function progressText(p: CloneProgress | null): string {
  if (!p || !p.total) return "Connecting…";
  const part = `${Math.min(100, Math.floor((100 * p.done) / p.total))}%`;
  if (p.phase === "receive") return `Receiving: ${part}${p.bytes ? ` (${size(p.bytes)})` : ""}`;
  if (p.phase === "resolve") return `Putting it together: ${part}`;
  if (p.phase === "files") return `Writing the files: ${part}`;
  return "Connecting…";
}

/** A message from the core without its pointers to a command or a plugin's options, which are not
 * there until a vault is open. */
export const withoutCommands = (m: string) => m.replace(/ ?\((git:[^)]*)\)/g, "").replace(/ into the (Syncthing )?plugin's options/g, "");

/** Settings to save once the vault is open: those given, and the plugin switched on unless the
 * vault has it on already (so a fresh clone is not changed for nothing). */
export function pluginSettings(id: string, given: Record<string, string>, on: boolean): Record<string, unknown> {
  const out: Record<string, unknown> = {};
  if (!on) out[`plugins.${id}.enabled`] = true;
  for (const [k, v] of Object.entries(given)) if (v.trim()) out[`plugins.${id}.${k}`] = v.trim();
  return out;
}
