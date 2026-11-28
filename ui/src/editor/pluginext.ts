// Editor extensions that plugins add (PluginContext.registerEditorExtension). They live in one
// compartment of every editor, so they come and go with their plugin without rebuilding views.

import { Compartment, type Extension } from "@codemirror/state";

/** What an extension knows of the editor it goes in. */
export interface EditorExtensionContext {
  path: string;
  /** The tab the editor shows (null for editors outside tabs). */
  tabId: string | null;
}

export type EditorExtensionFactory = (ctx: EditorExtensionContext) => Extension;

export const pluginSlot = new Compartment();
const factories = new Map<string, EditorExtensionFactory[]>();

export function addEditorExtension(plugin: string, f: EditorExtensionFactory) {
  factories.set(plugin, [...(factories.get(plugin) ?? []), f]);
}

export function removeEditorExtension(plugin: string, f: EditorExtensionFactory) {
  factories.set(plugin, (factories.get(plugin) ?? []).filter((x) => x !== f));
}

/** The plugins' extensions for one editor. */
export function pluginExtensions(ctx: EditorExtensionContext): Extension[] {
  const out: Extension[] = [];
  for (const list of factories.values()) {
    for (const f of list) {
      try {
        out.push(f(ctx));
      } catch (e) {
        console.error("a plugin's editor extension failed", e);
      }
    }
  }
  return out;
}
