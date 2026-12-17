// Hovering a comment's reference or its highlighted text shows the thread: each remark with its
// author (in their colour), time and words, and buttons to reply and resolve.

import type { Extension } from "@codemirror/state";
import { hoverTooltip } from "@codemirror/view";
import { runCommand } from "../../commands";
import { parseDoc, type CommentKind, type Remark, type Thread } from "../../comments";
import { colorOf, initials } from "../../people";
import { config } from "../../state";
import { threadOn, when } from "./model";

function remark(r: Remark, reply: boolean): HTMLElement {
  const d = document.createElement("div");
  d.className = reply ? "comment-remark reply" : "comment-remark";
  d.style.setProperty("--who", colorOf(r.author || "?", config()?.people));
  const head = document.createElement("div");
  head.className = "comment-head";
  const who = document.createElement("span");
  who.className = "comment-who";
  who.textContent = r.author ? initials(r.author) : "?";
  const name = document.createElement("span");
  name.className = "comment-author";
  name.textContent = r.author || "Someone";
  const time = document.createElement("span");
  time.className = "comment-time";
  time.textContent = when(r.time);
  time.title = r.time;
  head.append(who, name, time);
  const words = document.createElement("div");
  words.className = "comment-words";
  words.textContent = r.text;
  d.append(head, words);
  return d;
}

export function card(t: Thread): HTMLElement {
  const d = document.createElement("div");
  d.className = "comment-hover";
  d.append(remark(t.comment, false), ...t.replies.map((r) => remark(r, true)));
  const actions = document.createElement("div");
  actions.className = "comment-actions";
  const button = (label: string, title: string, command: string) => {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "link";
    b.textContent = label;
    b.title = title;
    b.onmousedown = (e) => e.preventDefault();
    b.onclick = () => void runCommand(command, t.id);
    return b;
  };
  actions.append(
    button("Reply", "Reply to the thread (comment:reply)", "comment:reply"),
    button("Resolve", "Take the thread out of the note (comment:resolve)", "comment:resolve"),
    button("Panel", "Show the note's comments (comment:panel)", "comment:panel"),
  );
  d.append(actions);
  return d;
}

/** The thread on hover, in a note of this kind (a click on its marker is the widget's). */
export function commentHover(kind: CommentKind): Extension {
  const hover = hoverTooltip(
    (view, pos) => {
      const p = parseDoc(view.state.doc, kind);
      if (!p.threads.length) return null;
      const t = threadOn(p, pos);
      const r = t && p.refs.find((x) => x.id === t.id);
      if (!t || !r) return null;
      return { pos: r.mark?.from ?? r.from, end: Math.max(r.to, r.mark?.to ?? 0), above: true, create: () => ({ dom: card(t) }) };
    },
    { hoverTime: 300 },
  );
  return hover;
}
