// What an outside plugin's plugin.json allows it to register, without the page: tested in node.

import type { SettingSpec } from "./plugins";

/** The settings Settings shows (the core has checked them against the schema). A plugin's values
 * are in the vault: only built-in plugins have settings kept on the device. */
export function registeredSettings(settings: unknown[] | undefined): SettingSpec[] {
  return (settings ?? []).map((s) => {
    const { device: _, ...rest } = s as SettingSpec;
    return rest as SettingSpec;
  });
}

/** Throws unless `name` is in the manifest's list of `kind`, so what Settings shows is all there is. */
export function requireNamed(kind: string, names: readonly string[] | undefined, name: string) {
  if (!names?.includes(name)) throw new Error(`"${name}" is not in plugin.json, under contributes.${kind}`);
}

/** Attributes as an object, for a plugin (`{.x key=value}`: `{ key: "value" }`). */
export function named(kv: [string, string][]): Record<string, string> {
  return Object.fromEntries(kv);
}

export function escapeText(s: string): string {
  return s.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]!);
}

/** Statuses whose responses have no body (`new Response` refuses one). */
export const bodiless = (status: number) => status === 101 || status === 204 || status === 205 || status === 304;
