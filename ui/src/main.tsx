import type { JSX } from "solid-js";
import { render } from "solid-js/web";
import { api, inApp, onEvent } from "./api";
import { advancePinnedDaily, applyConfigPayload, defaultLayout, flushWorkspaceSave, focusActive, handleEvent, registerCommands, restoreWorkspace } from "./actions";
import { emitStarted } from "./bus";
import { flushAll } from "./docs";
import { installKeymap } from "./keymap";
import { installDragCleanup } from "./dnd";
import { absent, plugins } from "virtual:ox-plugins";
import { registerPlugin, setAbsentPlugins } from "./plugins";
import { startExtensions } from "./extensions";
import { features, setFiles, setFolders, setModalFocusFallback, setTheme, setVault, theme } from "./state";
import { App } from "./components/App";
import { VaultChooser } from "./components/VaultChooser";
import { registerBuiltinPanels } from "./components/Sidebar";
import "katex/dist/katex.min.css";
import "./styles.css";

async function boot() {
  setTheme(theme());
  // `ox-desktop --capture` (or `?capture` in a browser): the capture box alone, which closes.
  if (new URLSearchParams(location.search).has("capture")) return bootCapture();
  registerCommands();
  registerBuiltinPanels();
  installKeymap();
  installDragCleanup();
  onEvent((e) => void handleEvent(e));

  // The app with no vault open yet (Android's first run, say): choose one first.
  if (inApp()) await chooseVault();

  const info = await api.info();
  setVault(info);
  // The plugins of this build (ui/plugins.mjs) that this platform and the core have the means for.
  const have = features();
  for (const p of plugins) if (!p.needs || have[p.needs]) registerPlugin(p);
  setAbsentPlugins(absent);
  document.title = `${info.name} · Ox`;
  const f = await api.files();
  setFiles(f.files);
  setFolders(f.folders);
  applyConfigPayload(info, true);
  await startExtensions();

  if (!restoreWorkspace(info.workspace)) await defaultLayout();
  else await advancePinnedDaily();

  const root = document.getElementById("root")!;
  root.textContent = "";
  render(() => <App />, root);
  focusActive();
  setModalFocusFallback(focusActive);
  emitStarted();

  window.addEventListener("blur", () => void flushAll());
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState !== "hidden") return;
    flushWorkspaceSave();
    void flushAll();
  });
  window.addEventListener("beforeunload", () => {
    flushWorkspaceSave();
    void flushAll();
  });
  // Where other apps' changes may not reach the watcher (Android's shared storage), look again
  // when Ox comes back to the front, and every minute while it is there.
  if (features().rescan) {
    const rescan = () => void api.rescan().catch(() => {});
    document.addEventListener("visibilitychange", () => document.visibilityState === "visible" && rescan());
    setInterval(() => document.visibilityState === "visible" && rescan(), 60_000);
  }
}

function bootCapture() {
  document.title = "Capture · Ox";
  document.documentElement.classList.add("capture-only");
  const root = document.getElementById("root")!;
  root.textContent = "";
  const inbox = plugins.find((p) => p.id === "inbox")?.shared as { CaptureWindow: () => JSX.Element } | undefined;
  if (!inbox) {
    root.textContent = "This build of Ox was made without the Inbox plugin, which captures.";
    return;
  }
  render(() => <inbox.CaptureWindow />, root);
}

/** In the app, until a vault is open: the chooser. */
async function chooseVault() {
  const status = await api.appStatus();
  if (status.vault) return;
  const root = document.getElementById("root")!;
  root.textContent = "";
  await new Promise<void>((resolve) => {
    const dispose = render(() => <VaultChooser status={status} onOpen={() => (dispose(), resolve())} />, root);
  });
}

boot().catch((e) => {
  console.error(e);
  const root = document.getElementById("root")!;
  root.innerHTML = `<div class="boot-error"><h1>Ox could not open the vault</h1><pre></pre></div>`;
  root.querySelector("pre")!.textContent = String(e?.message ?? e);
});
