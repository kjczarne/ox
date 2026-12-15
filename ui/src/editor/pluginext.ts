// Editor extensions that plugins add (PluginContext.registerEditorExtension). They live in one
// compartment of every editor, so they come and go with their plugin without rebuilding views.
// Also the completion sources and link handlers plugins add.

import type { CompletionContext, CompletionResult, CompletionSource } from "@codemirror/autocomplete";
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

// ---------------------------------------------------------------------------------------------
// Completion sources (PluginContext.registerCompletionSource). The editor has one list of
// sources (CodeMirror allows only one), and this is one entry in it.

const completionSources = new Map<string, CompletionSource[]>();

export function addCompletionSource(plugin: string, s: CompletionSource) {
  completionSources.set(plugin, [...(completionSources.get(plugin) ?? []), s]);
}

export function removeCompletionSource(plugin: string, s: CompletionSource) {
  completionSources.set(plugin, (completionSources.get(plugin) ?? []).filter((x) => x !== s));
}

/** The first plugin completion that applies where the cursor is. */
export async function pluginCompletions(ctx: CompletionContext): Promise<CompletionResult | null> {
  for (const list of completionSources.values()) {
    for (const s of list) {
      try {
        const r = await s(ctx);
        if (r) return r;
      } catch (e) {
        console.error("a plugin's completion source failed", e);
      }
    }
  }
  return null;
}

// ---------------------------------------------------------------------------------------------
// Links to notes that do not exist (PluginContext.registerLinkHandler): a plugin can make the
// note itself (a literature note from its template, say) and say where it is.

/** Makes the note a link names, or returns null to leave it to the next handler (and in the
 * end to Ox, which makes an empty note). Returns the new note's path. */
export type LinkHandler = (target: string, from: string) => Promise<string | null>;

const linkHandlers = new Map<string, LinkHandler[]>();

export function addLinkHandler(plugin: string, h: LinkHandler) {
  linkHandlers.set(plugin, [...(linkHandlers.get(plugin) ?? []), h]);
}

export function removeLinkHandler(plugin: string, h: LinkHandler) {
  linkHandlers.set(plugin, (linkHandlers.get(plugin) ?? []).filter((x) => x !== h));
}

export function linkHandlersList(): LinkHandler[] {
  return [...linkHandlers.values()].flat();
}

// ---------------------------------------------------------------------------------------------
// Links with a scheme a plugin opens itself (PluginContext.registerUrlHandler), such as the
// Logbook's `sha256:` links to blobs, rather than the browser.

/** Opens `href` (a link whose scheme the handler was registered for). */
export type UrlHandler = (href: string, from: string) => void | Promise<void>;

const urlHandlers = new Map<string, UrlHandler>();

export function addUrlHandler(scheme: string, h: UrlHandler) {
  urlHandlers.set(scheme.toLowerCase(), h);
}

export function removeUrlHandler(scheme: string, h: UrlHandler) {
  if (urlHandlers.get(scheme.toLowerCase()) === h) urlHandlers.delete(scheme.toLowerCase());
}

/** The handler for `href`'s scheme, if a plugin opens such links. */
export function urlHandlerFor(href: string): UrlHandler | undefined {
  const scheme = /^([a-z][a-z0-9+.-]*):/i.exec(href)?.[1];
  return scheme ? urlHandlers.get(scheme.toLowerCase()) : undefined;
}
