// The banner at the top of a note: a block widget before its first line, whose image is drawn
// from one edge of the editor to the other (past the readable line width and the gutters) and
// from its very top. Dragging the image moves its crop and writes `banner_y` (and `banner_x`)
// into the note's frontmatter, in the editor, so Undo takes it back.

import { Facet, StateField, type EditorState, type Extension } from "@codemirror/state";
import { Decoration, EditorView, ViewPlugin, WidgetType, type DecorationSet, type ViewUpdate } from "@codemirror/view";
import { api } from "../../api";
import { previewOn } from "../../editor/livepreview";
import { imageUrl } from "../../render/images";
import { bannerTarget, dragged, formatPosition, objectPosition, overflowOf, readBanner, setKey, type Banner } from "./model";

export interface BannerSettings {
  /** The banner's height in pixels (at most 45% of the window's on a small screen). */
  height: number;
  /** "solid", or "gradient": the image fades into the page at the bottom. */
  style: string;
  /** The frontmatter key naming the image; `<field>_x` and so on are its others. */
  field: string;
  /** What must be held to drag the image: "none", "shift", "ctrl" or "alt". */
  modifier: string;
}

export const DEFAULT_SETTINGS: BannerSettings = { height: 250, style: "solid", field: "banner", modifier: "none" };

const settingsFacet = Facet.define<BannerSettings, BannerSettings>({ combine: (v) => v[0] ?? DEFAULT_SETTINGS });
const pathFacet = Facet.define<string, string>({ combine: (v) => v[0] ?? "" });

/** Room under the banner for an icon that sits across its lower edge. */
const ICON = 56;

const held = (e: PointerEvent, modifier: string) =>
  modifier === "shift" ? e.shiftKey : modifier === "ctrl" ? e.ctrlKey || e.metaKey : modifier === "alt" ? e.altKey : true;

/** Write a position into the note's frontmatter (no change when it is the same). */
function writePosition(view: EditorView, field: string, axis: "x" | "y", v: number) {
  const text = view.state.doc.sliceString(0, Math.min(view.state.doc.length, 20000));
  const change = setKey(text, `${field}_${axis}`, formatPosition(v), field);
  if (change) view.dispatch({ changes: change, userEvent: "input.banner" });
}

class BannerWidget extends WidgetType {
  constructor(
    readonly b: Banner,
    readonly path: string,
    readonly s: BannerSettings,
  ) {
    super();
  }

  /** Same image and look: only the crop or the lock may differ (updateDOM handles those). */
  sameImage(o: BannerWidget) {
    return o.b.src === this.b.src && o.b.icon === this.b.icon && o.path === this.path && o.s.height === this.s.height && o.s.style === this.s.style && o.s.field === this.s.field && o.s.modifier === this.s.modifier;
  }

  eq(o: BannerWidget) {
    return this.sameImage(o) && o.b.x === this.b.x && o.b.y === this.b.y && o.b.lock === this.b.lock;
  }

  updateDOM(dom: HTMLElement): boolean {
    const img = dom.querySelector<HTMLImageElement>(".ox-banner-img");
    if (!img || dom.dataset.src !== this.b.src || dom.dataset.icon !== this.b.icon || dom.dataset.look !== this.look()) return false;
    img.style.objectPosition = objectPosition(this.b.x, this.b.y);
    dom.classList.toggle("locked", this.b.lock);
    this.mark(dom);
    return true;
  }

  /** The crop and lock as they are now, for a drag to start from (the element outlives widgets). */
  mark(dom: HTMLElement) {
    dom.dataset.x = String(this.b.x);
    dom.dataset.y = String(this.b.y);
    dom.dataset.lock = String(this.b.lock);
  }

  look() {
    return `${this.path}|${this.s.height}|${this.s.style}|${this.s.field}|${this.s.modifier}`;
  }

  get estimatedHeight() {
    return this.s.height - 24 + (this.b.icon ? ICON / 2 + 4 : 0);
  }

  toDOM(view: EditorView) {
    const wrap = document.createElement("div");
    wrap.className = `ox-banner${this.s.style === "gradient" ? " gradient" : ""}${this.b.icon ? " with-icon" : ""}${this.b.lock ? " locked" : ""}`;
    wrap.dataset.src = this.b.src;
    wrap.dataset.icon = this.b.icon;
    wrap.dataset.look = this.look();
    this.mark(wrap);
    wrap.style.setProperty("--ox-banner-h", `min(${Math.max(40, this.s.height)}px, 45vh)`);
    const frame = document.createElement("div");
    frame.className = "ox-banner-frame";
    const img = document.createElement("img");
    img.className = "ox-banner-img";
    img.alt = "";
    img.draggable = false;
    img.style.objectPosition = objectPosition(this.b.x, this.b.y);
    frame.append(img);
    wrap.append(frame);
    const missing = (why: string) => {
      frame.classList.add("missing");
      const note = document.createElement("div");
      note.className = "ox-banner-missing";
      note.textContent = why;
      frame.append(note);
    };
    const t = bannerTarget(this.b.src);
    const load =
      t.kind === "url"
        ? Promise.resolve(t.value)
        : t.kind === "link"
          ? api.resolve(t.value, this.path).then((r) => (r.path ? imageUrl(r.path) : Promise.reject(new Error("missing"))))
          : imageUrl(t.value);
    load.then(
      (url) => {
        img.src = url;
        img.onerror = () => missing(`The banner image did not load: ${this.b.src}`);
      },
      () => missing(`No banner image ${this.b.src} in the vault`),
    );
    if (this.b.icon) {
      const icon = document.createElement("span");
      icon.className = "ox-banner-icon";
      icon.textContent = this.b.icon;
      wrap.append(icon);
    }
    // Dragging the image moves its crop; written into the frontmatter when let go.
    frame.addEventListener("pointerdown", (e) => {
      if (e.button !== 0 || wrap.dataset.lock === "true" || e.pointerType === "touch" || !held(e, this.s.modifier) || !img.naturalWidth) return;
      e.preventDefault();
      const box = frame.getBoundingClientRect();
      const over = overflowOf(img.naturalWidth, img.naturalHeight, box.width, box.height);
      if (!over.x && !over.y) return;
      const start = { x: Number(wrap.dataset.x), y: Number(wrap.dataset.y), cx: e.clientX, cy: e.clientY };
      let now = { x: start.x, y: start.y };
      frame.setPointerCapture(e.pointerId);
      wrap.classList.add("dragging");
      const move = (ev: PointerEvent) => {
        now = { x: dragged(start.x, ev.clientX - start.cx, over.x), y: dragged(start.y, ev.clientY - start.cy, over.y) };
        img.style.objectPosition = objectPosition(now.x, now.y);
      };
      const up = () => {
        frame.removeEventListener("pointermove", move);
        frame.removeEventListener("pointerup", up);
        frame.removeEventListener("pointercancel", up);
        wrap.classList.remove("dragging");
        if (over.y && formatPosition(now.y) !== formatPosition(start.y)) writePosition(view, this.s.field, "y", now.y);
        if (over.x && formatPosition(now.x) !== formatPosition(start.x)) writePosition(view, this.s.field, "x", now.x);
      };
      frame.addEventListener("pointermove", move);
      frame.addEventListener("pointerup", up);
      frame.addEventListener("pointercancel", up);
    });
    return wrap;
  }

  ignoreEvent() {
    return true;
  }
}

function build(state: EditorState): DecorationSet {
  if (previewOn(state) === null) return Decoration.none;
  const s = state.facet(settingsFacet);
  const b = readBanner(state.doc.sliceString(0, Math.min(state.doc.length, 20000)), s.field);
  if (!b) return Decoration.none;
  return Decoration.set([Decoration.widget({ widget: new BannerWidget(b, state.facet(pathFacet), s), block: true, side: -1 }).range(0)]);
}

const bannerField = StateField.define<DecorationSet>({
  create: build,
  update(deco, tr) {
    return tr.docChanged || tr.reconfigured ? build(tr.state) : deco;
  },
  provide: (f) => EditorView.decorations.from(f),
});

/** Where the editor's edges are, for the banner to reach them: the content's offset from the
 * scroller's left edge, the scroller's inner width, and the content's top padding. */
const geometry = ViewPlugin.fromClass(
  class {
    constructor(readonly view: EditorView) {
      this.measure();
    }
    update(u: ViewUpdate) {
      if (u.geometryChanged || u.viewportChanged || u.docChanged) this.measure();
    }
    measure() {
      this.view.requestMeasure({
        key: this,
        read: (v) => {
          const scroller = v.scrollDOM.getBoundingClientRect();
          const content = v.contentDOM.getBoundingClientRect();
          return { left: content.left - scroller.left, width: v.scrollDOM.clientWidth, pad: parseFloat(getComputedStyle(v.contentDOM).paddingTop) || 0 };
        },
        write: (m, v) => {
          v.dom.style.setProperty("--ox-banner-left", `${m.left}px`);
          v.dom.style.setProperty("--ox-banner-width", `${m.width}px`);
          v.dom.style.setProperty("--ox-banner-pad", `${m.pad}px`);
        },
      });
    }
  },
);

/** Banners in an editor of `path`. */
export function bannerExtension(path: string, s: BannerSettings): Extension {
  return [settingsFacet.of(s), pathFacet.of(path), bannerField, geometry];
}
