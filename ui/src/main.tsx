import { render } from "solid-js/web";
import { api, onEvent } from "./api";
import { advancePinnedDaily, applyConfigPayload, defaultLayout, focusActive, handleEvent, registerCommands, restoreWorkspace } from "./actions";
import { flushAll } from "./docs";
import { installKeymap } from "./keymap";
import { registerPlugin } from "./plugins";
import { terminalPlugin } from "./plugins/terminal";
import { timelinePlugin } from "./plugins/timeline";
import { setFiles, setFolders, setTheme, setVault, theme } from "./state";
import { App } from "./components/App";
import "katex/dist/katex.min.css";
import "./styles.css";

async function boot() {
  setTheme(theme());
  registerCommands();
  registerPlugin(timelinePlugin);
  registerPlugin(terminalPlugin);
  installKeymap();
  onEvent((e) => void handleEvent(e));

  const info = await api.info();
  setVault(info);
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

  window.addEventListener("blur", () => void flushAll());
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "hidden") void flushAll();
  });
  window.addEventListener("beforeunload", () => void flushAll());
}

boot().catch((e) => {
  console.error(e);
  const root = document.getElementById("root")!;
  root.innerHTML = `<div class="boot-error"><h1>Ox could not open the vault</h1><pre></pre></div>`;
  root.querySelector("pre")!.textContent = String(e?.message ?? e);
});
