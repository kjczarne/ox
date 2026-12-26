// The Logbook plugin (OX-161): Ox as the editor of logbooks, folders of records under the
// Logbook's rules (crates/ox-logbook). The rules themselves (checks on save, sealed notes, the
// rename and trash rules) are the core's, and hold with the plugin off; the plugin adds the
// record bar, the Log panel, the matrix, the commands that make and seal records, the `logbook`
// and `logbook-matrix` blocks, and blob links (`sha256:…`).

import { definePlugin } from "../../plugins";
import manifest from "./plugin.json";
import { blobAddress } from "./model";
import { recordBar } from "./bar";
import { mountMatrixView, renderLogBlock, renderMatrixBlock } from "./blocks";
import { commands } from "./commands";
import { mountImportView } from "./import";
import { LogPanel } from "./panel";
import { showBlob } from "./views";

export const logbookPlugin = definePlugin(manifest, {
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
});
