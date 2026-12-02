// The database plugin: Obsidian Bases in Ox. A `.base` file opens as its views (tables and
// cards); a `base` code block or `![[File.base]]` shows one inside a note.

import { render } from "solid-js/web";
import { api } from "../../api";
import { createAndOpen, currentPath, currentView, dirname, runCommand } from "../../actions";
import type { PluginSpec } from "../../plugins";
import { notify } from "../../state";
import { BaseView } from "./view";

/** A property name as YAML: plain when it can be. */
function yamlKey(s: string): string {
  return /^[\p{L}\p{N}_][\p{L}\p{N}_ ().-]*$/u.test(s) && !/:\s|\s#/.test(s) ? s : JSON.stringify(s);
}

/** A starting base for a folder: its Markdown notes, with the properties they use most. */
export function starterBase(folder: string, props: string[], indent = ""): string {
  const lines = [
    "filters:",
    "  and:",
    ...(folder ? [`    - file.inFolder(${JSON.stringify(folder)})`] : []),
    '    - file.ext == "md"',
    "views:",
    "  - type: table",
    "    name: Table",
    "    order:",
    "      - file.name",
    ...props.slice(0, 6).map((p) => `      - ${yamlKey(p)}`),
    "  - type: cards",
    "    name: Cards",
    "    order:",
    "      - file.name",
    ...props.slice(0, 3).map((p) => `      - ${yamlKey(p)}`),
  ];
  return lines.map((l) => indent + l).join("\n") + "\n";
}

export const databasePlugin: PluginSpec = {
  id: "database",
  name: "Database",
  description: "Tables and cards over your notes' properties, in the format of Obsidian Bases: .base files, base code blocks and embeds.",
  defaultEnabled: true,
  settings: [],
  activate(ctx) {
    ctx.registerFileView({
      hint: "base",
      title: "Database",
      mount: (el, vctx) =>
        render(
          () => (
            <BaseView
              path={vctx.path}
              this={vctx.path}
              initialView={typeof vctx.state.view === "string" ? vctx.state.view : undefined}
              onView={(view) => vctx.setState({ view })}
              onEdit={() => void runCommand("view:toggle-source")}
            />
          ),
          el,
        ),
    });
    ctx.registerRenderer("base", (el, src, rctx) => {
      el.classList.add("ox-base-block");
      return render(
        () => <BaseView source={src} this={rctx.path} initialView={rctx.view} file={rctx.file} blockNote={rctx.file ? undefined : rctx.path} embedded />,
        el,
      );
    });
    ctx.registerCommand(
      {
        id: "database:new",
        title: "New database for this folder",
        run: async () => {
          const folder = dirname(currentPath() ?? "");
          const name = folder ? folder.slice(folder.lastIndexOf("/") + 1) : "Notes";
          const path = `${folder ? `${folder}/` : ""}${name}.base`;
          const props = await api.baseProperties(folder);
          await createAndOpen(path, {}, starterBase(folder, props));
          notify(`Created ${path}: notes in ${folder || "the vault"}, with the properties they use most`);
        },
      },
      {
        id: "database:freeze-columns",
        title: "Database: freeze columns…",
        run: () => {
          // The table view in the active tab: a .base file, or a base block in the note.
          const btn = document.querySelector<HTMLButtonElement>(".pane.active .db-view .db-freeze-btn");
          if (!btn) return notify("Open a database's table view first (a .base file, or a note with a base block)", "warn");
          if (btn.getAttribute("aria-expanded") === "true") btn.parentElement?.querySelector<HTMLInputElement>(".db-freeze-menu input")?.focus();
          else btn.click();
        },
      },
      {
        id: "database:insert-block",
        title: "Insert database block",
        run: async () => {
          const v = currentView();
          const path = currentPath();
          if (!v || !path) return notify("Open a note first", "warn");
          const folder = dirname(path);
          const props = await api.baseProperties(folder);
          const text = "```base\n" + starterBase(folder, props).split("  - type: cards")[0] + "```\n";
          const line = v.state.doc.lineAt(v.state.selection.main.head);
          const at = line.length ? line.to : line.from;
          const insert = (line.length ? "\n\n" : "") + text;
          v.dispatch({ changes: { from: at, insert }, selection: { anchor: at + insert.length } });
          v.focus();
        },
      },
    );
  },
};
