import { render } from "solid-js/web";
import { api, inApp, onEvent } from "./api";
import { advancePinnedDaily, applyConfigPayload, defaultLayout, flushWorkspaceSave, focusActive, handleEvent, registerCommands, restoreWorkspace } from "./actions";
import { flushAll } from "./docs";
import { installKeymap } from "./keymap";
import { installDragCleanup } from "./dnd";
import { registerPlugin } from "./plugins";
import { calendarPlugin } from "./plugins/calendar";
import { agentPlugin } from "./plugins/agent";
import { databasePlugin } from "./plugins/database";
import { kanbanPlugin } from "./plugins/kanban";
import { notebookPlugin } from "./plugins/notebook";
import { threedmdPlugin } from "./plugins/threedmd";
import { citationsPlugin } from "./plugins/citations";
import { syncthingPlugin } from "./plugins/syncthing";
import { gitPlugin } from "./plugins/git";
import { bannersPlugin } from "./plugins/banners";
import { remindersPlugin } from "./plugins/reminders";
import { CaptureWindow, inboxPlugin } from "./plugins/inbox";
import { commentsPlugin } from "./plugins/comments";
import { tableTabPlugin } from "./plugins/tabletab";
import { exportPlugin } from "./plugins/export";
import { templatesPlugin } from "./plugins/templates";
import { terminalPlugin } from "./plugins/terminal";
import { sendtoPlugin } from "./plugins/sendto";
import { quartoPlugin } from "./plugins/quarto";
import { lintPlugin } from "./plugins/lint";
import { githubPlugin } from "./plugins/github";
import { teamPlugin } from "./plugins/team";
import { timelinePlugin } from "./plugins/timeline";
import { logbookPlugin } from "./plugins/logbook";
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
  registerPlugin(timelinePlugin);
  registerPlugin(teamPlugin);
  registerPlugin(githubPlugin);
  registerPlugin(calendarPlugin);
  registerPlugin(templatesPlugin);
  registerPlugin(exportPlugin);
  registerPlugin(agentPlugin);
  registerPlugin(databasePlugin);
  registerPlugin(kanbanPlugin);
  registerPlugin(notebookPlugin);
  registerPlugin(threedmdPlugin);
  registerPlugin(tableTabPlugin);
  registerPlugin(citationsPlugin);
  registerPlugin(syncthingPlugin);
  registerPlugin(gitPlugin);
  registerPlugin(bannersPlugin);
  registerPlugin(remindersPlugin);
  registerPlugin(inboxPlugin);
  registerPlugin(commentsPlugin);
  registerPlugin(logbookPlugin);
  installKeymap();
  installDragCleanup();
  onEvent((e) => void handleEvent(e));

  // The app with no vault open yet (Android's first run, say): choose one first.
  if (inApp()) await chooseVault();

  const info = await api.info();
  setVault(info);
  // Plugins for what this platform has (no terminal on Android).
  if (features().terminal) registerPlugin(terminalPlugin);
  if (features().send_to) registerPlugin(sendtoPlugin);
  // The linter runs through Send to.
  if (features().send_to) registerPlugin(lintPlugin);
  // Its commands only where programs can run; its shortcode and tabsets everywhere.
  registerPlugin(quartoPlugin);
  document.title = `${info.name} · Ox`;
  const f = await api.files();
  setFiles(f.files);
  setFolders(f.folders);
  applyConfigPayload(info, true);

  if (!restoreWorkspace(info.workspace)) await defaultLayout();
  else await advancePinnedDaily();

  const root = document.getElementById("root")!;
  root.textContent = "";
  render(() => <App />, root);
  focusActive();
  setModalFocusFallback(focusActive);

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
  render(() => <CaptureWindow />, root);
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
