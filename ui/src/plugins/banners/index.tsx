// The Banners plugin: an image across the top of a note, named in its frontmatter as Obsidian's
// Banners plugin does (`banner: "![[image.jpg]]"`, with `banner_y` for where the crop sits). The
// view is in view.ts and the format in model.ts.

import { currentPath, currentView } from "../../actions";
import { Picker } from "../../components/modals";
import { rank } from "../../fuzzy";
import { refreshEditorExtensions, type PluginSpec } from "../../plugins";
import { IMAGE_EXT } from "../../render/images";
import { closeModal, files, notify, openModal } from "../../state";
import { bannerKeys, readBanner, setKey } from "./model";
import { bannerExtension, DEFAULT_SETTINGS, type BannerSettings } from "./view";

const NOTE = /\.(md|markdown|3dmd|qmd)$/i;

function settingsOf(raw: Record<string, any>): BannerSettings {
  return {
    height: Number(raw.height) || DEFAULT_SETTINGS.height,
    style: raw.style === "gradient" ? "gradient" : "solid",
    field: String(raw.field || DEFAULT_SETTINGS.field).trim() || DEFAULT_SETTINGS.field,
    modifier: ["shift", "ctrl", "alt"].includes(raw.drag_modifier) ? raw.drag_modifier : "none",
  };
}

/** The open note's editor, or a notice that there is none. */
function editor() {
  const view = currentView();
  const path = currentPath();
  if (!view || !path || !NOTE.test(path)) {
    notify("Open a note first", "warn");
    return null;
  }
  return { view, path };
}

const head = (view: ReturnType<typeof currentView>) => view!.state.doc.sliceString(0, Math.min(view!.state.doc.length, 20000));

/** How a note links an image: by name when no other file has it, else by path. */
function linkFor(path: string): string {
  const name = path.slice(path.lastIndexOf("/") + 1);
  const same = files().filter((f) => f.path.endsWith(`/${name}`) || f.path === name).length;
  return same > 1 ? path : name;
}

export const bannersPlugin: PluginSpec = {
  id: "banners",
  name: "Banners",
  description:
    "An image across the top of a note, from its frontmatter as Obsidian's Banners plugin writes it: banner (the image) and banner_y (where the crop sits, 0 to 1). Drag the image to move the crop.",
  defaultEnabled: true,
  settings: [
    { key: "height", name: "Height", desc: "How tall a banner is (at most 45% of the window).", type: "number", default: DEFAULT_SETTINGS.height, min: 40, max: 1200, unit: "px" },
    {
      key: "style",
      name: "Style",
      type: "select",
      default: "solid",
      options: [
        { value: "solid", label: "Solid" },
        { value: "gradient", label: "Gradient: fades into the page" },
      ],
    },
    { key: "field", name: "Frontmatter key", desc: "The key naming the image; its others are this with _x, _y, _icon and _lock.", type: "text", default: "banner" },
    {
      key: "drag_modifier",
      name: "Drag to move with",
      desc: "What to hold while dragging the image to move its crop. banner_lock: true in a note stops it there.",
      type: "select",
      default: "none",
      options: [
        { value: "none", label: "Nothing" },
        { value: "shift", label: "Shift" },
        { value: "ctrl", label: "Ctrl (⌘ on a Mac)" },
        { value: "alt", label: "Alt" },
      ],
    },
  ],
  activate(ctx) {
    ctx.registerEditorExtension(({ path }) => (NOTE.test(path) ? bannerExtension(path, settingsOf(ctx.settings())) : []));
    ctx.onSettingsChange(() => refreshEditorExtensions());
    const field = () => settingsOf(ctx.settings()).field;
    const write = (view: NonNullable<ReturnType<typeof currentView>>, change: { from: number; to: number; insert: string } | null) => {
      if (change) view.dispatch({ changes: change, userEvent: "input.banner" });
    };
    ctx.registerCommand(
      {
        id: "banners:add",
        title: "Banners: add or change the note's banner…",
        run: () => {
          const ed = editor();
          if (!ed) return;
          const images = files()
            .map((f) => f.path)
            .filter((p) => IMAGE_EXT.test(p));
          openModal(() => (
            <Picker<{ p: string; idx: number[] }>
              placeholder="An image from the vault for the banner (or type an image's https:// address)"
              allowNone
              source={(q) => rank(images, q, (p) => p).map((r) => ({ p: r.item, idx: r.indices }))}
              row={({ p, idx }) => ({ label: p.slice(p.lastIndexOf("/") + 1), detail: p.includes("/") ? p.slice(0, p.lastIndexOf("/")) : "", labelIdx: [], icon: "▭" })}
              empty={(q) => (/^https?:\/\//.test(q) ? "Enter: use this address" : "No images match")}
              onPick={(item, _how, q) => {
                closeModal(false);
                const value = item ? `"![[${linkFor(item.p)}]]"` : /^https?:\/\//.test(q.trim()) ? `"${q.trim()}"` : null;
                if (!value) return;
                write(ed.view, setKey(head(ed.view), field(), value));
                ed.view.focus();
              }}
            />
          ));
        },
      },
      {
        id: "banners:remove",
        title: "Banners: remove the note's banner",
        run: () => {
          const ed = editor();
          if (!ed) return;
          const text = head(ed.view);
          const changes = bannerKeys(field())
            .map((k) => setKey(text, k, null))
            .filter((c): c is NonNullable<typeof c> => !!c);
          if (!changes.length) return notify("This note has no banner");
          ed.view.dispatch({ changes, userEvent: "delete.banner" });
          // A frontmatter with nothing else in it goes too.
          const left = /^---\r?\n---\r?\n/.exec(head(ed.view));
          if (left) ed.view.dispatch({ changes: { from: 0, to: left[0].length, insert: "" }, userEvent: "delete.banner" });
        },
      },
      {
        id: "banners:toggle-lock",
        title: "Banners: lock or unlock the banner's position",
        run: () => {
          const ed = editor();
          if (!ed) return;
          const text = head(ed.view);
          const b = readBanner(text, field());
          if (!b) return notify("This note has no banner", "warn");
          write(ed.view, setKey(text, `${field()}_lock`, b.lock ? null : "true", field()));
          notify(b.lock ? "The banner can be dragged again" : "The banner's position is locked");
        },
      },
    );
  },
};
