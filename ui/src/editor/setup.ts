// CodeMirror extensions for a document, by file type.

import { isMarkdownPath } from "../notekind";
import { autocompletion, closeBrackets, closeBracketsKeymap, completionKeymap } from "@codemirror/autocomplete";
import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import { html } from "@codemirror/lang-html";
import { bracketMatching, foldGutter, foldKeymap, indentOnInput, indentUnit, LanguageDescription, syntaxHighlighting } from "@codemirror/language";
import { languages } from "@codemirror/language-data";
import { highlightSelectionMatches, search, searchKeymap } from "@codemirror/search";
import { Compartment, EditorState, type Extension } from "@codemirror/state";
import { drawSelection, dropCursor, EditorView, highlightActiveLine, highlightActiveLineGutter, highlightSpecialChars, keymap, lineNumbers, rectangularSelection, ViewPlugin, type ViewUpdate } from "@codemirror/view";
import { getCM, vim } from "@replit/codemirror-vim";
import type { Config } from "../types";
import { getDoc } from "../docs";
import { fileMap } from "../state";
import { codeBlocks } from "./codeblocks";
import { notebookExtension } from "./notebook";
import { pluginExtensions, pluginSlot } from "./pluginext";
import { livePreview } from "./livepreview";
import { crossrefSource, wikilinkSource } from "./complete";
import { linkAt } from "./links";
import { markdownSupport } from "./lang";
import { noteChecks, noteCompletionSource } from "./notecheck";
import { pasteImages } from "./paste";
import { pluginCompletions } from "./pluginext";
import { remeasure } from "./remeasure";
import { oxHighlight, oxTheme } from "./theme";

export type FollowMode = "current" | "tab" | "split-right";

export interface EditorEnv {
  pathOf(view: EditorView): string | null;
  follow(view: EditorView, pos: number, mode: FollowMode): void;
  update(view: EditorView, u: ViewUpdate): void;
  focus(view: EditorView): void;
  vimMode(view: EditorView, mode: string): void;
}

export type DocKind = "markdown" | "html" | "notebook" | "text";

/** Markdown notes, and notebooks, which are edited as Markdown (their text view). */
export function markdownLike(kind: DocKind): boolean {
  return kind === "markdown" || kind === "notebook";
}

export function docKind(path: string): DocKind {
  const ext = path.toLowerCase().split(".").pop() ?? "";
  if (isMarkdownPath(path)) return "markdown";
  if (ext === "html" || ext === "htm") return "html";
  if (ext === "ipynb") return "notebook";
  return "text";
}

/** Reports Vim mode changes (the Vim adapter is created per state, so re-attach each time). */
function vimModeTracker(env: EditorEnv) {
  return ViewPlugin.define((view) => {
    let cm: any = null;
    let alive = true;
    const handler = (e: { mode: string; subMode?: string }) => env.vimMode(view, e.subMode ? `${e.mode}-${e.subMode}` : e.mode);
    queueMicrotask(() => {
      if (!alive) return;
      cm = getCM(view);
      cm?.on("vim-mode-change", handler);
    });
    return {
      destroy() {
        alive = false;
        cm?.off?.("vim-mode-change", handler);
      },
    };
  });
}

export const languageSlot = new Compartment();

export type EditorMode = "live" | "source" | "reading";
export const previewSlot = new Compartment();

export function previewExtension(path: string, mode: EditorMode): Extension {
  return mode === "source" ? [] : livePreview(mode, path);
}

export function buildExtensions(path: string, cfg: Config, env: EditorEnv, mode: EditorMode = "live", tabId: string | null = null): Extension[] {
  const kind = docKind(path);
  const ed = cfg.editor;
  const ext: Extension[] = [pluginSlot.of(pluginExtensions({ path, tabId }))];
  if (ed.vim) ext.push(vim({ status: false }), vimModeTracker(env));
  if (ed.line_numbers) ext.push(lineNumbers(), highlightActiveLineGutter());
  ext.push(
    foldGutter({ openText: "▾", closedText: "▸" }),
    highlightSpecialChars(),
    history(),
    drawSelection(),
    dropCursor(),
    EditorState.allowMultipleSelections.of(true),
    indentOnInput(),
    bracketMatching(),
    closeBrackets(),
    rectangularSelection(),
    highlightActiveLine(),
    highlightSelectionMatches(),
    search({ top: true }),
    syntaxHighlighting(oxHighlight),
    oxTheme,
    remeasure,
    EditorState.tabSize.of(ed.tab_size),
    indentUnit.of(" ".repeat(Math.max(1, ed.tab_size))),
    EditorView.contentAttributes.of({ spellcheck: "false", autocorrect: "off", autocapitalize: "off" }),
    keymap.of([...closeBracketsKeymap, ...defaultKeymap, ...searchKeymap, ...historyKeymap, ...foldKeymap, ...completionKeymap, indentWithTab]),
    EditorView.updateListener.of((u) => env.update(u.view, u)),
    EditorView.domEventHandlers({
      focus: (_e, view) => env.focus(view),
      mousedown: (e, view) => {
        // Ctrl/Cmd+click follows a link; the middle button opens it in a new tab.
        const middle = e.button === 1;
        if (!middle && (e.button !== 0 || !(e.ctrlKey || e.metaKey))) return false;
        const pos = view.posAtCoords({ x: e.clientX, y: e.clientY });
        if (pos == null || !linkAt(view.state, pos)) return false;
        e.preventDefault();
        env.follow(view, pos, middle || e.shiftKey ? "tab" : e.altKey ? "split-right" : "current");
        return true;
      },
      auxclick: (e, view) => {
        if (e.button !== 1) return false;
        const pos = view.posAtCoords({ x: e.clientX, y: e.clientY });
        if (pos == null || !linkAt(view.state, pos)) return false;
        e.preventDefault();
        return true;
      },
    }),
  );
  if (ed.line_wrap) ext.push(EditorView.lineWrapping);
  if (markdownLike(kind)) {
    // Notebooks, and notes paired with one (`jupyter:` in their frontmatter). A sidecar shown
    // on its own is read-only.
    const doc = getDoc(path);
    if (doc?.notebook) ext.push(notebookExtension(doc.notebook, doc.cells() ?? doc.notebook.spans, kind === "notebook" ? fileMap().get(path)?.paired_with : null, doc.widgetSource));
    ext.push(
      languageSlot.of(markdownSupport()),
      autocompletion({ override: [wikilinkSource(env.pathOf), crossrefSource, noteCompletionSource(env.pathOf), pluginCompletions], icons: false, activateOnTyping: true }),
      noteChecks(env.pathOf),
      pasteImages(env.pathOf),
      codeBlocks,
      previewSlot.of(previewExtension(path, mode)),
    );
  } else if (kind === "html") {
    ext.push(languageSlot.of(html()), autocompletion({ icons: false }), noteChecks(env.pathOf));
  } else {
    ext.push(languageSlot.of([]));
  }
  return ext;
}

/** Load the language for other text files (JSON, YAML, Python, …) after the view exists. */
export function loadLanguageFor(view: EditorView, path: string) {
  if (docKind(path) !== "text") return;
  const name = path.split("/").pop() ?? path;
  const desc = LanguageDescription.matchFilename(languages, name);
  desc?.load().then((support) => view.dispatch({ effects: languageSlot.reconfigure(support) }));
}
