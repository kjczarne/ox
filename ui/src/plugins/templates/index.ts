// The templates plugin: insert a template into a note, start a note from a template, and give
// new notes in a folder that folder's template. The core renders templates
// (crates/ox-core/src/template.rs, and jinja.rs for templates with `ox-template: jinja`); this
// side asks their questions, fills in `{{selection}}` and `{{clipboard}}`, and puts the cursor
// at `{{cursor}}`.

import { noteStem } from "../../notekind";
import { api } from "../../api";
import { createAndOpen, currentView, currentPath, notePathFor, setNewNoteContent } from "../../actions";
import { flushAll } from "../../docs";
import { pickFrom, pickTemplate, promptModal } from "../../components/modals";
import { config, fileMap, notify } from "../../state";
import type { PluginSpec } from "../../plugins";
import { answerTemplate, parseFolderRules, ruleFor, type Filled } from "./fill";

async function render(template: string, path: string, selection?: string): Promise<Filled | null> {
  // Pending saves first, so a template that reads the vault (tasks, queries, this note) sees the
  // edits. Not when autosave is off: then saving is the person's to do.
  if ((config()?.editor.autosave_ms ?? 1000) > 0) await flushAll();
  try {
    return await answerTemplate((inputs) => api.renderTemplate(template, noteStem(path), path, true, inputs), {
      selection,
      ask: (q, def) => promptModal({ title: q || "Template question", value: def }),
      choose: (q, options, def) => pickFrom(q || "Choose one", [def, ...options.filter((o) => o !== def)]),
    });
  } catch (e) {
    notify(`Template not used. ${(e as Error).message}`, "error");
    return null;
  }
}

function placeCursor(at: number | null) {
  const v = currentView();
  if (!v || at == null) return;
  v.dispatch({ selection: { anchor: Math.min(at, v.state.doc.length) }, scrollIntoView: true });
}

async function insertTemplate() {
  const view = currentView();
  const path = currentPath();
  if (!view || !path) {
    notify("Open a note to insert a template into", "warn");
    return;
  }
  const tpl = await pickTemplate();
  if (!tpl) return;
  const sel = view.state.selection.main;
  const filled = await render(tpl, path, view.state.sliceDoc(sel.from, sel.to));
  view.focus();
  if (!filled) return;
  view.dispatch({
    changes: { from: sel.from, to: sel.to, insert: filled.text },
    selection: { anchor: sel.from + (filled.cursor ?? filled.text.length) },
    scrollIntoView: true,
  });
}

async function newNoteFromTemplate() {
  const tpl = await pickTemplate("New note from template");
  if (!tpl) return;
  const name = await promptModal({ title: "Name of the new note", value: "", placeholder: "Name, or a path" });
  if (!name?.trim()) return;
  const path = notePathFor(name);
  if (fileMap().has(path)) {
    notify(`${path} exists already`, "warn");
    return;
  }
  const filled = await render(tpl, path);
  if (!filled) return;
  await createAndOpen(path, {}, filled.text);
  placeCursor(filled.cursor);
}

export const templatesPlugin: PluginSpec = {
  id: "templates",
  name: "Templates",
  description: "Insert templates, start notes from them, and give new notes in a folder that folder's template. Placeholders: {{title}}, {{date}}, {{time}}, {{cursor}}, {{prompt:…}} and more; with ox-template: jinja, conditions, loops, includes and lookups into the vault.",
  defaultEnabled: true,
  settings: [
    {
      key: "folder_templates",
      type: "text",
      multiline: true,
      name: "Folder templates",
      desc: "One rule per line: a folder, =, and a template. A new note created in Ox in that folder (or below it) starts from the template; the most specific folder wins. Use / for the whole vault.",
      default: "",
      placeholder: "Projects = Templates/Project Template\nPeople = Templates/Person Template",
    },
    { key: "folder_templates_on", type: "toggle", name: "Use folder templates", desc: "Turn the rules above off without deleting them.", default: true },
  ],
  activate(ctx) {
    ctx.registerCommand(
      { id: "template:insert", title: "Insert template", run: insertTemplate },
      { id: "template:new-note", title: "New note from template", run: newNoteFromTemplate },
    );
    setNewNoteContent(async (path) => {
      const s = ctx.settings();
      if (!s.folder_templates_on) return null;
      const tpl = ruleFor(path, parseFolderRules(s.folder_templates));
      if (!tpl) return null;
      if (!fileMap().has(tpl)) {
        notify(`Folder template ${tpl} does not exist`, "warn");
        return null;
      }
      return render(tpl, path);
    });
    ctx.onDisable(() => setNewNoteContent(null));
  },
};
