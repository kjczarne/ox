// The strip under a note's title for a note tied to a GitHub item (`gh_ticket:` in its
// frontmatter): the item's status, assignees, iteration and due date, from the pulled copy.
// `g` (or Enter) on the strip, or a click on its reference, opens the item on GitHub.

import { Facet, StateField, type EditorState, type Extension } from "@codemirror/state";
import { Decoration, EditorView, WidgetType, type DecorationSet } from "@codemirror/view";
import { api, type GhItem } from "../../api";
import { onIndexChange } from "../../bus";
import { previewOn } from "../../editor/livepreview";
import { colorOf, initials } from "../../people";
import { config } from "../../state";
import { stripPlace, ticketUrl } from "./model";

const pathFacet = Facet.define<string, string>({ combine: (v) => v[0] ?? "" });

function el<K extends keyof HTMLElementTagNameMap>(tag: K, cls: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  e.className = cls;
  if (text != null) e.textContent = text;
  return e;
}

function fill(box: HTMLElement, ticket: string, item: GhItem | null, title: string | null, companions: number) {
  box.replaceChildren();
  const url = item?.url ?? ticketUrl(ticket);
  box.append(el("span", "ox-gh-mark", "GitHub"));
  if (!item) {
    box.append(el("span", "ox-gh-missing", `${ticket}: not in a pulled project or search`));
  } else {
    if (title) box.append(el("span", "ox-gh-source", title));
    const st = el("span", `ox-gh-status st-${item.status_type.toLowerCase()}`, item.status_name || item.status_type.toLowerCase().replace("_", " "));
    box.append(st);
    const people = config()?.people;
    for (const a of item.task.assignees) {
      const chip = el("span", "ox-assignee", initials(a));
      chip.title = a;
      chip.style.setProperty("--person", colorOf(a, people));
      box.append(chip);
    }
    if (item.iteration) box.append(el("span", "ox-gh-iter", `↻ ${item.iteration.title}`));
    if (item.task.due) box.append(el("span", "ox-gh-due", `📅 ${item.task.due}`));
    if (companions > 1) box.append(el("span", "ox-gh-companions", `${companions} notes and tasks tied to it`));
  }
  const ref = el("a", "ox-gh-ref", item?.reference ?? item?.task.description ?? ticket);
  if (url) {
    ref.href = url;
    ref.target = "_blank";
    ref.rel = "noopener";
    ref.title = "Open on GitHub (g)";
  }
  box.append(ref);
}

class StripWidget extends WidgetType {
  private stop: (() => void) | null = null;

  constructor(
    readonly ticket: string,
    readonly path: string,
  ) {
    super();
  }

  eq(o: StripWidget) {
    return o.ticket === this.ticket && o.path === this.path;
  }

  toDOM() {
    const box = el("div", "ox-gh-strip");
    box.tabIndex = 0;
    box.setAttribute("role", "group");
    box.setAttribute("aria-label", `GitHub item ${this.ticket}`);
    box.textContent = `GitHub: ${this.ticket}…`;
    let url: string | null = ticketUrl(this.ticket);
    const load = async () => {
      try {
        const r = await api.githubItem({ ticket: this.ticket });
        url = r.item?.url ?? ticketUrl(this.ticket);
        fill(box, this.ticket, r.item, r.source_title ?? null, r.companions.length);
      } catch {
        fill(box, this.ticket, null, null, 0);
      }
    };
    void load();
    let timer: number | undefined;
    this.stop = onIndexChange(() => {
      clearTimeout(timer);
      timer = window.setTimeout(() => void load(), 300);
    });
    box.addEventListener("keydown", (e) => {
      if ((e.key === "g" || e.key === "Enter") && !e.ctrlKey && !e.metaKey && !e.altKey && url) {
        e.preventDefault();
        e.stopPropagation();
        window.open(url, "_blank", "noopener");
      }
    });
    return box;
  }

  destroy() {
    this.stop?.();
    this.stop = null;
  }

  ignoreEvent() {
    return true;
  }
}

function build(state: EditorState): DecorationSet {
  if (previewOn(state) === null) return Decoration.none;
  const p = stripPlace(state.doc.sliceString(0, Math.min(state.doc.length, 20000)));
  if (!p) return Decoration.none;
  // Before the line the place falls on (block widgets sit between lines).
  const line = state.doc.lineAt(Math.min(p.at, state.doc.length));
  return Decoration.set([Decoration.widget({ widget: new StripWidget(p.ticket, state.facet(pathFacet)), block: true, side: -1 }).range(line.from)]);
}

const stripField = StateField.define<DecorationSet>({
  create: build,
  update(deco, tr) {
    return tr.docChanged || tr.reconfigured ? build(tr.state) : deco;
  },
  provide: (f) => EditorView.decorations.from(f),
});

/** The strip in an editor of `path`. */
export function stripExtension(path: string): Extension {
  return [pathFacet.of(path), stripField];
}
