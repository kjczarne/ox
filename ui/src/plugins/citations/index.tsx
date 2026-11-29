// Citations: references from the library (Zotero, or a .bib or CSL JSON file; the core reads
// it, crates/ox-core/src/library.rs) cited in notes. Pandoc's `[@key]` and links to literature
// notes (`[[@key]]`) show as the style renders them, hover shows the reference, `[@` and
// `[[@` complete from the library, and following a citation opens its literature note,
// making it from the template the first time.

import type { CompletionContext, CompletionResult } from "@codemirror/autocomplete";
import type { EditorView } from "@codemirror/view";
import { currentView, openPath, refreshFiles, type OpenMode } from "../../actions";
import { api, RpcError, type CiteHit, type CiteStatus } from "../../api";
import { onLibraryChange } from "../../bus";
import { Picker } from "../../components/modals";
import { host } from "../../render/host";
import type { PluginSpec } from "../../plugins";
import { closeModal, notify, openModal } from "../../state";
import { groupAtPos, keyOfName, type CiteGroup } from "./scan";
import { citationGroups, citationsExtension, refreshCitations, setCiteHandlers } from "./view";

let status: CiteStatus | null = null;

async function loadStatus() {
  status = await api.citeStatus().catch(() => null);
  return status;
}

const pattern = () => status?.note_name || "@{{citekey}}";

/** Pick a reference from the library (searched as you type). */
function pickReference(placeholder: string): Promise<CiteHit | null> {
  return new Promise((resolve) => {
    openModal(
      () => (
        <Picker
          placeholder={placeholder}
          source={(q) => api.citeSearch(q, 50).catch(() => [])}
          row={(h: CiteHit) => ({ label: h.detail || h.title || h.key, detail: `@${h.key}${h.note ? " · note" : ""}` })}
          empty={() => (status?.count ? "No references match" : "No reference library (see [citations] in .ox/config.toml)")}
          onPick={(h) => {
            resolve(h);
            closeModal();
          }}
        />
      ),
      () => resolve(null),
    );
  });
}

/** Open a reference's literature note, making it from the template if there is none. */
async function openNote(key: string, mode: OpenMode = "current") {
  try {
    const r = await api.citeNote(key);
    if (r.created) await refreshFiles();
    await openPath(r.path, { mode });
  } catch (e) {
    notify((e as Error).message, "error");
  }
}

async function showInZotero(key: string) {
  try {
    await api.citeZotero(key);
  } catch (e) {
    notify((e as Error).message, "warn");
  }
}

/** The key a command acts on: the citation at the cursor (asking which, for several), else
 * one picked from the library. */
async function keyHere(title: string): Promise<string | null> {
  const v = currentView();
  const g = v ? groupAtPos(citationGroups(v.state) ?? [], v.state.selection.main.head) : null;
  if (g) {
    if (g.keys.length === 1) return g.keys[0].key;
    const pos = v!.state.selection.main.head;
    const at = g.keys.find((k) => pos >= k.from && pos <= k.to);
    if (at) return at.key;
    const h = await pickReference(title);
    return h?.key ?? null;
  }
  return (await pickReference(title))?.key ?? null;
}

/** Following a citation: a link goes where links go (a missing literature note is made from
 * the template); a Pandoc citation opens its note, asking which for several. */
function openCitation(view: EditorView, g: CiteGroup, mode: "current" | "tab" | "split-right") {
  if (g.kind === "link" && g.target) {
    host.follow(g.target, "", { mode });
    view.focus();
    return;
  }
  if (g.keys.length === 1) {
    void openNote(g.keys[0].key, mode);
    return;
  }
  void pickReference("Which reference?").then((h) => h && openNote(h.key, mode));
}

/** `[@sm…` (or after `;` in a citation): references from the library. */
async function citeCompletions(ctx: CompletionContext): Promise<CompletionResult | null> {
  const m = ctx.matchBefore(/@[\p{L}\p{N}_:.#$%&+?<>~/-]*$/u);
  if (!m) return null;
  const line = ctx.state.doc.lineAt(m.from);
  const before = line.text.slice(0, m.from - line.from);
  const open = before.lastIndexOf("[");
  if (open < 0 || before.lastIndexOf("]") > open || before[open - 1] === "[" || before[open + 1] === "[") return null;
  const prev = before.replace(/-$/, "").slice(-1);
  if (prev && prev !== "[" && prev !== ";" && !/\s/.test(prev)) return null;
  const hits = await api.citeSearch(m.text.slice(1), 30).catch(() => []);
  if (ctx.aborted || !hits.length) return null;
  return {
    from: m.from,
    filter: false,
    options: hits.map((h, i) => ({ label: `@${h.key}`, detail: h.detail, apply: `@${h.key}`, boost: -i })),
  };
}

async function insertCitation() {
  const v = currentView();
  if (!v) {
    notify("Open a note to cite in", "warn");
    return;
  }
  const h = await pickReference("Cite a reference");
  v.focus();
  if (!h) return;
  const pos = v.state.selection.main.head;
  // Inside a citation already: add to it.
  const g = groupAtPos(citationGroups(v.state) ?? [], pos);
  if (g && g.kind === "pandoc" && pos < g.to) {
    v.dispatch({ changes: { from: g.to - 1, insert: `; @${h.key}` }, selection: { anchor: g.to - 1 + h.key.length + 3 } });
    return;
  }
  const text = `[@${h.key}]`;
  v.dispatch({ changes: { from: pos, to: v.state.selection.main.to, insert: text }, selection: { anchor: pos + text.length }, scrollIntoView: true });
}

async function reload() {
  const s = await api.citeReload().catch((e) => {
    notify((e as Error).message, "error");
    return null;
  });
  if (!s) return;
  status = s;
  describe(s, true);
}

function describe(s: CiteStatus, always: boolean) {
  if (s.error) notify(`The reference library could not be read: ${s.error}`, "error");
  else if (s.style_error) notify(`Citation style: ${s.style_error}`, "warn");
  else if (always) {
    const from = s.source ? `${s.count} references from ${s.source}` : "No reference library";
    notify([from, ...s.notes].join(". "), s.source ? "info" : "warn");
  }
}

export const citationsPlugin: PluginSpec = {
  id: "citations",
  name: "Citations",
  description:
    "Cite references from Zotero (or a .bib or CSL JSON file): [@key] and links to literature notes show as formatted citations, with the reference on hover; [@ and [[@ complete from the library; literature notes are made from their template. Settings are [citations] in .ox/config.toml.",
  defaultEnabled: true,
  settings: [],
  activate(ctx) {
    setCiteHandlers({
      pattern,
      open: openCitation,
      openNote: (key) => void openNote(key),
      zotero: (key) => void showInZotero(key),
    });
    void loadStatus().then((s) => {
      if (s) describe(s, false);
      refreshCitations();
    });
    ctx.registerEditorExtension(() => citationsExtension());
    ctx.registerCompletionSource(citeCompletions);
    // `[[@key]]` to a note that does not exist yet: the literature note, from its template.
    ctx.registerLinkHandler(async (target) => {
      const key = keyOfName(target, pattern());
      if (!key) return null;
      try {
        return (await api.citeNote(key)).path;
      } catch (e) {
        if (e instanceof RpcError && (e.code === "not_found" || e.code === "invalid")) return null;
        throw e;
      }
    });
    ctx.onDisable(
      onLibraryChange(() => {
        void loadStatus().then((s) => {
          if (s) describe(s, false);
          refreshCitations();
        });
      }),
    );
    ctx.registerCommand(
      { id: "citations:insert", title: "Citations: cite a reference", run: insertCitation },
      {
        id: "citations:open-note",
        title: "Citations: open the literature note",
        run: async () => {
          const k = await keyHere("Open the literature note of");
          if (k) await openNote(k);
        },
      },
      {
        id: "citations:open-in-zotero",
        title: "Citations: show the reference in Zotero",
        run: async () => {
          const k = await keyHere("Show in Zotero");
          if (k) await showInZotero(k);
        },
      },
      { id: "citations:reload", title: "Citations: read the reference library again", run: reload },
    );
  },
};
