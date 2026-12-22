---
aliases:
  - ipywidgets in notebooks
tags:
  - ox
  - proposals
  - notebooks
created: 2026-11-28
updated: 2026-12-22
status: implemented
---

# P4. ipywidgets in notebooks

Shelved on 2026-11-28 from step 4 of [the notebooks plan](P0-notebooks.md), after steps 1–3 (notebooks as notes, kernels, paired notes) were built.

**Status: implemented** on 2026-12-01, and added to [the design document](../DESIGN_DOC.md) as OX-61–63. Exports of notebook outputs (step 5 of [the notebooks plan](P0-notebooks.md), OX-119) came on 2026-12-08; widgets in them are their text.

- **The spike** (2026-12-01):
  - **Size.** ipywidgets 8's base, manager and controls build to a chunk of 670 KB minified (197 KB gzipped) and 43 KB of CSS, loaded the first time a notebook shows a widget. Ox's main bundle does not grow.
  - **Plotly's FigureWidget is an anywidget now** (Plotly 6 and later, with the `anywidget` package). The kernel sends its JavaScript in the widget's state (`_esm`): 5 MB for each FigureWidget, mostly plotly.js. Other newer packages work the same way.
  - **ipywidgets 8.1.9** speaks widget protocol 2.1, which echoes every update back to the page (`echo_update`), and answers `request_states` on its control comm, so a page that opens later gets every widget's state in one message.
- **Decisions** (2026-12-01), taken from the recommendations below:
  - **Where widget code runs:** in Ox's page, with the bundled ipywidgets 8 controls and Output only. The content of HTML widgets and of descriptions that allow HTML is sanitised.
  - **Other widget packages:** anywidget-based widgets (Plotly's FigureWidget among them) run in a sandboxed frame per view, so code from the kernel never runs in Ox's page. Classic packages that need JavaScript from npm or a CDN (ipyleaflet, bqplot) show as unsupported.
  - **Saving widget state:** automatically, kept small. The core keeps the state from the messages it relays and writes it whenever it writes the notebook and when the kernel stops. It saves only widgets shown in outputs (and what they refer to), not every widget the kernel made. anywidget code (`_esm`) is left out, so those widgets show a note when no kernel runs.
- **Built:**
  - **Core.** `widgets.rs` keeps a kernel's widget state from the comm messages relayed both ways (state, binary buffers by path), captures Output widgets' outputs, and makes the saved state (`metadata.widgets`). In `kernel.rs`, `Cmd::Comm` and the `kernel.comm` RPC send the page's messages; comm messages from the kernel go out as `kernel` events with `kind: "comm"`, and the page hears when the kernel is idle after each of its messages (`comm_idle`). `testkernel.rs` is a stand-in kernel that speaks widgets (`ox test-kernel --widgets`), for the core tests and the e2e tests.
  - **UI.** `render/widgethost.ts` (main bundle) routes comm events to one manager per open notebook and draws widget outputs; `render/widgets/` (its own chunk) holds the manager on `@jupyter-widgets/base-manager`, the controls with sanitised HTML views (`sanitize.ts`), an Output view drawn with Ox's output renderer, KaTeX for maths in labels, and anywidget views in frames (`anywidget.ts`).
- **Different from the plan, or settled while building:**
  - **Not `@jupyter-widgets/html-manager`.** It brings JupyterLab's output area and rendermime (and ipywidgets 7's packages); Ox's manager subclasses `base-manager` directly and draws Output widgets with its own output renderer. The chunk is 682 KB (201 KB gzipped).
  - **The core captures Output widgets' outputs,** not the page: it sees every message first, so `with out:` output never reaches the cell, and it sends the captured outputs to the page and back to the kernel (as JupyterLab's page does, so `out.outputs` has them), echoes excluded.
  - **Messages from the page go one after another.** `ox serve` runs each call on its own thread, so a comm's open could reach the kernel after its first message; the page waits for each `kernel.comm` call before the next.
  - **A notebook asks whether its kernel runs when it opens,** so after a page reload the bar is right and widgets come from the running kernel (`request_states`), not from the saved state.
  - **anywidget frames replay.** anywidget runs a widget's `initialize` when the model is made; a frame starts later (Plotly's code is 5 MB), so the model keeps its first state and its changes, and a new frame replays them after `initialize`, before `render`. Without this, `fig.data[0].y = …` run straight after showing the figure was lost.
  - **Keys from frames.** Inside an anywidget's frame, Escape returns to the note and chords the widget does not handle go to Ox (otherwise a click in the frame left Ox's shortcuts dead).
  - **Outputs that did not change keep their views** when the notebook is read again (after a cell finishes, say), so live widgets are not drawn again under the cursor.
  - **No `comm_info_request`.** The manager asks the kernel for its widgets through ipywidgets' control comm; nothing needed `comm_info`.
  - **Saving on demand.** The state is written with the notebook; saving a notebook with no text changes writes nothing, so the latest slider positions reach the file when a cell finishes, the notebook is saved after an edit, or the kernel stops.
  - **Checked** with ipywidgets 8.1.9, Plotly 7.2 and anywidget 0.11 against a real ipykernel (sliders, `jslink`, `interact`, Output widgets, buttons, HTML and HTMLMath, a FigureWidget updated from Python, reload while the kernel runs, the dark theme) in headless Chrome, and with the stand-in kernel in WebKitGTK.

## 4.1 Today

- **What a widget shows as.** A cell whose output is a widget (`application/vnd.jupyter.widget-view+json`) shows the note "An interactive widget: it shows when the notebook runs." (`ui/src/render/outputs.ts`). Sliders, dropdowns and `interact` do nothing.
- **Plotly works without widgets.** Plotly figures shown the usual way (`fig.show()`, a figure as a cell's last line) draw through Plotly's own MIME type. Only `go.FigureWidget`, which is an ipywidget, is affected.
- **Comm messages are ignored.** The kernel session (`crates/ox-core/src/kernel.rs`) reads every broadcast from the kernel but drops `comm_open`, `comm_msg` and `comm_close`. Nothing goes from the editor back to the kernel except run, interrupt, restart and shutdown.
- **Something to build on.**
  - Each notebook has one session task holding the shell, iopub and control channels, with a command queue from the RPC side (`Cmd`).
  - Outputs travel to the editor as `kernel` events.
  - Notebooks are written through `Vault::update_notebook`, which keeps unknown metadata, so `metadata.widgets` would survive as it is.

## 4.2 Proposal

- **The channel.** The core relays Jupyter's comm messages both ways.
  - The kernel's `comm_open`, `comm_msg` and `comm_close` go out as `kernel` events with `kind: "comm"`.
  - A `kernel.comm` RPC sends the editor's messages back on the shell channel, and answers `comm_info_request`.
  - Binary buffers travel base64-encoded.
- **The widget manager.** `@jupyter-widgets/html-manager` with `@jupyter-widgets/controls`, one manager per open notebook, loaded in its own chunk the first time a notebook shows a widget.
  - It registers the `jupyter.widget` comm target.
  - It renders each widget-view output into its output area.
- **Where widget code runs.** Settle this first, in a spike of about a day.
  - **In Ox's page**, as in JupyterLab, with only the bundled packages: the standard controls, Output, and Plotly's `FigureWidget`. Views in different outputs stay in step easily. A widget from any other package shows as unsupported, and the HTML and HTMLMath widgets' content is sanitised.
  - **In a sandboxed frame per output**, with messages relayed through the editor. Widget code is kept away from Ox, but linked widgets in different outputs need the relay to keep them in step.
- **Saved state.**
  - On save, the manager's state is written to `metadata.widgets` (`application/vnd.jupyter.widget-state+json`) as JupyterLab writes it. For a paired note, it goes in the sidecar.
  - With no kernel running, widgets render from that saved state. They can be looked at but are not live, as nbconvert shows them.
- **Export.** HTML export embeds the saved widget state and the html-manager. PDF snapshots the rendered widgets through the frame snapshots export already uses.

## 4.3 Steps

1. **Spike:** page or frames, measured with sliders linked across two outputs, plus a check of the bundle size. About a day.
2. **The comm relay** in `kernel.rs`, the `kernel.comm` RPC, and core tests with the stand-in kernel (canned `comm_open` and `comm_msg`). 1–2 days.
3. **The manager** in the UI: the comm target, rendering views in output areas, and cleaning up when an output area or notebook closes. 2 days.
4. **Saved state:** writing it on save, rendering from it with no kernel, and export. 1–2 days.
5. **Guide and e2e:** a slider driving a printed value in the stand-in kernel, plus a check by hand against real ipykernel with ipywidgets 8.

## 4.4 Decisions

- **Page or frames**, from the spike's numbers. The recommendation is the page, with the bundled packages only.
- **Other widget packages** (ipyleaflet, bqplot, ipydatagrid). JupyterLab loads them from a CDN; Ox could do so too, only in frames, or not at all (recommended to start).
- **Saving widget state** on every save (as JupyterLab's "Save widget state automatically" does), or only on request. State can be large, such as the data behind a FigureWidget.

## 4.5 Risks

- **Security.** In the page, widget code and HTML widgets run with Ox's access to the vault and the API token. Hence the allowlist and the sanitising.
- **Versions.** ipywidgets 7 and 8 speak different protocol versions, and the bundled manager must match the kernels the user has.
- **Size.** The html-manager and the controls add roughly 1–2 MB, so they must load in their own chunk.
- **Linked views** must stay in step across outputs and across views of the same notebook in split panes.
