// The Comments plugin (proposal 10): remarks on a note's text, kept in the note as footnotes
// labelled c1, c2… with who wrote them and when, so Obsidian shows them too:
//
//   Periods ranged from ==1.0–5.7 d==[^c1], with false-alarm probabilities below 0.005.
//
//   [^c1]: **Chris Czarnecki**, 2026-12-06 14:03: The table says 5.4 d at most.
//       - **Ana Nowak**, 2026-12-07 09:12: Fixed in the table; 5.7 is right.
//
// HTML notes use <mark> and <a class="comment-ref">, with the threads in a <section
// class="comments">; a notebook's Markdown cells take them as notes do. Code has no room for a
// footnote: a notebook's code cells, and a paired note's code blocks, keep theirs in the cell's
// metadata (code.ts). The core writes them all (crates/ox-core/src/comments.rs); live preview
// draws the references and folds the definitions (editor/livepreview.ts) while this plugin is
// on; the panel lists the threads.

import type { PluginSpec } from "../../plugins";
import { refreshRenderedBlocks } from "../../plugins";
import { onIndexChange } from "../../bus";
import { commentKind, threadSummary } from "../../comments";
import { setCommentPanel } from "../../editor/livepreview";
import { showPanel } from "../../sidebars";
import { notify } from "../../state";
import { api } from "../../api";
import { commentHover } from "./hover";
import { codeCommentsExtension, codeThreads } from "./code";
import { editable, stepPlace } from "./model";
import { addOnCode, applyOp, commentable, commentBox, goToThread, placeFor, threadFor, threadsIn } from "./ops";
import { CommentsPanel, focusCommentsPanel, loadAll, mode, pointAt, setMode } from "./panel";

const noThread = () => notify("No comment at the cursor: comment:next goes to the next one", "warn");

async function add() {
  const c = commentable();
  if (!c) return;
  const { view, path } = c;
  const sel = view.state.selection.main;
  const place = placeFor(view, path, sel.from, sel.to);
  if (!place) return;
  const quote = view.state.doc.sliceString(sel.from, sel.to).trim();
  const doc = view.state.doc;
  const onCode = "code" in place;
  const text = await commentBox({
    title: quote ? (onCode ? "Comment on the code" : "Comment on the selection") : onCode ? "Comment on this line of code" : "Comment here",
    quote: quote.length > 300 ? `${quote.slice(0, 300)}…` : quote,
    send: "comment",
  });
  if (text == null) return;
  if (onCode && view.state.doc !== doc) return notify("Not commented: the note changed meanwhile. Try again.", "warn");
  const id = onCode ? await addOnCode(view, path, sel.from, sel.to, text) : await applyOp(view, path, { op: "add", from: sel.from, to: sel.to, text, ...place });
  if (id) pointAt(id);
}

async function reply(id?: unknown) {
  const c = commentable();
  if (!c) return;
  const t = threadFor(c.view, c.path, id);
  if (!t) return noThread();
  const text = await commentBox({ title: `Reply to ${t.comment.author || "the comment"}`, quote: t.anchor ?? undefined, context: threadSummary(t), send: "reply" });
  if (text == null) return;
  if (await applyOp(c.view, c.path, { op: "reply", id: t.id, text })) pointAt(t.id);
}

async function edit(id?: unknown) {
  const c = commentable();
  if (!c) return;
  const t = threadFor(c.view, c.path, id);
  if (!t) return noThread();
  const me = (await api.peopleMe(c.path).catch(() => null))?.name;
  const mine = editable(t, me);
  if (!mine) return notify(me ? "None of this thread's remarks is yours" : "Ox does not know your name: set it in Git (git config user.name)", "warn");
  const text = await commentBox({ title: mine.reply == null ? "Edit your comment" : "Edit your reply", quote: t.anchor ?? undefined, value: mine.remark.text, send: "save" });
  if (text == null || text === mine.remark.text) return;
  await applyOp(c.view, c.path, { op: "edit", id: t.id, reply: mine.reply, text });
}

async function resolve(id?: unknown) {
  const c = commentable();
  if (!c) return;
  const t = threadFor(c.view, c.path, id);
  if (!t) return noThread();
  if (await applyOp(c.view, c.path, { op: "resolve", id: t.id }))
    notify(`Resolved: ${threadSummary(t)}. ${t.cell ? "Git keeps its history." : "Undo brings it back."}`, "info", 4000);
}

function step(dir: 1 | -1) {
  const c = commentable();
  if (!c) return;
  const p = threadsIn(c.view, c.path);
  const places = [
    ...p.refs.filter((r) => p.threads.some((t) => t.id === r.id)).map((r) => ({ id: r.id, from: r.from, to: r.to })),
    ...codeThreads(c.view.state).map((x) => ({ id: x.thread.id, from: x.from, to: x.to })),
  ];
  const r = stepPlace(places, c.view.state.selection.main.head, dir);
  if (!r) return notify("No comments in this note", "info", 2000);
  goToThread(c.view, c.path, r.id);
  pointAt(r.id);
}

export const commentsPlugin: PluginSpec = {
  id: "comments",
  name: "Comments",
  description:
    "Comments on a note's text, kept in the note as footnotes (c1, c2…) with who wrote them and when, so they read in Obsidian too. A panel lists the note's threads, or the vault's; reply, edit and resolve from it or with commands. Agents comment through MCP.",
  defaultEnabled: true,
  settings: [
    {
      key: "agents_resolve",
      name: "Agents may resolve comments",
      desc: "Off: agents (through MCP) may add comments and reply, and resolving is left to people.",
      type: "toggle",
      default: false,
    },
  ],
  activate(ctx) {
    // Live preview folds the threads' footnotes away while the panel can show them.
    setCommentPanel(true);
    refreshRenderedBlocks();
    ctx.registerEditorExtension(({ path }) => {
      const kind = commentKind(path);
      // Threads on code: a notebook's, or a Markdown note's that runs (it has a notebook model).
      return kind ? [commentHover(kind), ...(kind === "md" ? [codeCommentsExtension()] : [])] : [];
    });
    // The vault's list follows saves and changes on disk.
    let soon: number | undefined;
    const offIndex = onIndexChange(() => {
      if (mode() !== "all") return;
      clearTimeout(soon);
      soon = window.setTimeout(() => void loadAll(), 800);
    });
    ctx.onDisable(() => {
      offIndex();
      clearTimeout(soon);
      setCommentPanel(false);
      refreshRenderedBlocks();
    });
    ctx.registerCommand(
      { id: "comment:add", title: "Comments: comment on the selection…", run: () => add() },
      { id: "comment:reply", title: "Comments: reply to the comment at the cursor…", run: (id?: unknown) => reply(id) },
      { id: "comment:edit", title: "Comments: edit your remark in the comment at the cursor…", run: (id?: unknown) => edit(id) },
      { id: "comment:resolve", title: "Comments: resolve the comment at the cursor", run: (id?: unknown) => resolve(id) },
      { id: "comment:next", title: "Comments: go to the next comment", run: () => step(1) },
      { id: "comment:prev", title: "Comments: go to the previous comment", run: () => step(-1) },
      {
        id: "comment:panel",
        title: "Comments: show the note's comments",
        run: (id?: unknown) => {
          setMode("note");
          if (typeof id === "string") pointAt(id);
          showPanel("comments");
          focusCommentsPanel();
        },
      },
      {
        id: "comment:all",
        title: "Comments: every comment in the vault",
        run: () => {
          setMode("all");
          void loadAll();
          showPanel("comments");
          focusCommentsPanel();
        },
      },
    );
    ctx.registerPanel({ id: "comments", title: "Comments", render: () => <CommentsPanel />, home: { side: "right", section: "top" } });
  },
};
