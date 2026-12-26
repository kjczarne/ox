// A block that lists a folder's notes. It shows how to read notes, open them, and draw again
// when they change.

const folderOf = (path) => path.slice(0, Math.max(0, path.lastIndexOf("/")));
const nameOf = (path) => path.slice(path.lastIndexOf("/") + 1).replace(/\.md$/i, "");

/** The first line that is text: not frontmatter, a heading or a code fence. */
function firstLine(text) {
  const body = text.replace(/^---\n[\s\S]*?\n---\n/, "");
  return body.split("\n").find((l) => l.trim() && !/^(#|```|~~~|:::)/.test(l)) ?? "";
}

/** @param {import("../../../standard/plugin/ox-plugin").Ox} ox */
export default function activate(ox) {
  ox.registerRenderer("folder-index", async (el, source, ctx) => {
    el.classList.add("folder-index");
    const folder = source.trim().replace(/^\/|\/$/g, "") || folderOf(ctx.path);
    const notes = ox.notes
      .list()
      .filter((f) => f.kind === "markdown" && folderOf(f.path) === folder && f.path !== ctx.path)
      .sort((a, b) => b.mtime - a.mtime);
    if (!notes.length) {
      el.textContent = `No notes in ${folder || "the vault's folder"}`;
      return;
    }
    const list = document.createElement("ul");
    for (const f of notes) {
      const link = document.createElement("a");
      link.textContent = f.title ?? nameOf(f.path);
      const open = (e) => {
        e.preventDefault();
        ox.ui.open(f.path, { where: e.button === 1 || e.ctrlKey || e.metaKey ? "tab" : "current" });
      };
      link.addEventListener("click", open);
      link.addEventListener("auxclick", (e) => e.button === 1 && open(e));
      const first = document.createElement("p");
      // textContent, not innerHTML: a note's text is not to be trusted as HTML.
      first.textContent = firstLine((await ox.notes.read(f.path)).text);
      const item = document.createElement("li");
      item.append(link, first);
      list.append(item);
    }
    el.replaceChildren(list);
  });

  // Many files can change at once (a sync, a Git pull): draw once, a moment after the last.
  let timer;
  ox.onDisable(
    ox.notes.onChange(() => {
      clearTimeout(timer);
      timer = setTimeout(ox.redraw, 300);
    }),
  );
  ox.onDisable(() => clearTimeout(timer));
}
