// Command registry. Every action in Ox is a command with a stable ID; hotkeys, the palette,
// the vimrc (`exmap`) and `:ox <id>` all run commands through here.

import { notify } from "./state";

export interface Command {
  id: string;
  title: string;
  run: (arg?: any) => unknown;
  /** Hidden from the palette (still runnable and bindable). */
  hidden?: boolean;
  /** What the command does, for help:command (else the text in help.ts). */
  help?: string;
}

const registry = new Map<string, Command>();
const RECENT_KEY = "ox-recent-commands";
let recentCommands: string[] = [];
try {
  recentCommands = JSON.parse(localStorage.getItem(RECENT_KEY) ?? "[]");
} catch {}

export function register(...cmds: Command[]) {
  for (const c of cmds) registry.set(c.id, c);
}

export function unregister(...ids: string[]) {
  for (const id of ids) registry.delete(id);
}

export function getCommand(id: string) {
  return registry.get(id);
}

export function allCommands(): Command[] {
  return [...registry.values()].filter((c) => !c.hidden);
}

export function recentCommandIds(): string[] {
  return recentCommands;
}

export async function runCommand(id: string, arg?: any): Promise<void> {
  const cmd = registry.get(id);
  if (!cmd) {
    notify(`Unknown command: ${id}`, "warn");
    return;
  }
  recentCommands = [id, ...recentCommands.filter((x) => x !== id)].slice(0, 30);
  try {
    localStorage.setItem(RECENT_KEY, JSON.stringify(recentCommands));
  } catch {}
  try {
    await cmd.run(arg);
  } catch (e: any) {
    console.error(e);
    notify(`${cmd.title}: ${e?.message ?? e}`, "error");
  }
}
