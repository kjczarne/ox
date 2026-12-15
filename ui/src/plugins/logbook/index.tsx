// The Logbook plugin (OX-161): Ox as the editor of logbooks, folders of records under the
// Logbook's rules (crates/ox-logbook). The rules themselves (checks on save, sealed notes, the
// rename and trash rules) are the core's, and hold with the plugin off; the plugin adds the
// record bar, the Log panel, the matrix, the commands that make and seal records, the `logbook`
// and `logbook-matrix` blocks, and blob links (`sha256:…`).

import type { PluginSpec } from "../../plugins";
import { blobAddress } from "./model";
import { recordBar } from "./bar";
import { mountMatrixView, renderLogBlock, renderMatrixBlock } from "./blocks";
import { commands } from "./commands";
import { mountImportView } from "./import";
import { LogPanel } from "./panel";
import { showBlob } from "./views";

export const logbookPlugin: PluginSpec = {
  id: "logbook",
  name: "Logbook",
  description:
    "Logbooks: folders of records (entities, and entries about them) whose rules keep what was recorded from changing. A bar above each record, a Log panel (also the log of any note, from the notes that link to it in their properties), a matrix of results, an import of plate exports, commands to make, derive, seal and correct records, and blocks that show a log or a matrix in a note. The rules hold with the plugin off.",
  defaultEnabled: true,
  views: [
    { id: "logbook-matrix", title: "Matrix" },
    { id: "logbook-import", title: "Plate import" },
  ],
  settings: [
    {
      key: "user",
      name: "Your name in records",
      desc: "Who records a record (`recorded_by`). Empty: Git's user.name.",
      type: "text",
      default: "",
      device: true,
    },
  ],
  activate(ctx) {
    ctx.registerEditorExtension(({ path }) => recordBar(path));
    ctx.registerPanel({ id: "logbook", title: "Log", render: () => <LogPanel />, home: { side: "right", section: "top" } });
    ctx.registerView({ id: "logbook-matrix", title: "Matrix", mount: (el, vctx) => mountMatrixView(el, vctx) });
    ctx.registerView({ id: "logbook-import", title: "Plate import", mount: (el, vctx) => mountImportView(el, vctx) });
    ctx.registerRenderer("logbook", (el, src, rctx) => renderLogBlock(el, src, rctx.path));
    ctx.registerRenderer("logbook-matrix", (el, src) => renderMatrixBlock(el, src));
    ctx.registerUrlHandler("sha256", (href, from) => {
      const address = blobAddress(href);
      if (address) return showBlob(address, from);
    });
    ctx.registerCommand(...commands);
  },
};
