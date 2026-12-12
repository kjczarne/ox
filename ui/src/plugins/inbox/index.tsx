// The Inbox plugin (proposal 8): quick capture into an inbox folder, a note per capture, from
// anywhere in Ox (`capture:quick`), and a review that goes through what was captured and puts
// each item where it belongs (`review:inbox`, the `ox:review` view). A status item counts what
// waits and says when a review is due; a notice (and a system notification) says so once.

import { createSignal, onMount, Show } from "solid-js";
import { openView } from "../../actions";
import { api, inApp } from "../../api";
import { onIndexChange } from "../../bus";
import { copiedFilesHidden, imageMime, seenIn } from "../../editor/attach";
import type { PluginContext, PluginSpec } from "../../plugins";
import { closeModal, notify, openModal, vault } from "../../state";
import { fileExt, shouldTell, statusText, untilDue, type ReviewStatus } from "./model";
import { mountReview } from "./review";

/** A picture (or other file) to capture: its extension, bytes in base64, and a preview. */
interface Picked {
  ext: string;
  data: string;
  url: string;
  name: string;
}

function readFile(f: File): Promise<Picked> {
  return new Promise((resolve, reject) => {
    const r = new FileReader();
    r.onload = () => {
      const s = String(r.result);
      const ext = fileExt(f.name, f.type);
      resolve({ ext, data: s.slice(s.indexOf(",") + 1), url: URL.createObjectURL(f), name: f.name || `picture.${ext}` });
    };
    r.onerror = () => reject(r.error);
    r.readAsDataURL(f);
  });
}

/** A file the desktop app read from the clipboard, by its name and its bytes in base64. */
function pickedFrom(name: string, data: string): Picked {
  const ext = fileExt(name);
  return { ext, data, url: `data:${imageMime(ext) ?? "application/octet-stream"};base64,${data}`, name: name || `file.${ext}` };
}

/** The capture box: text (Enter captures, Shift+Enter a new line), and a picture pasted,
 * dropped or chosen. `done` is called after a capture (true) or a cancel (false). */
export function CaptureBox(props: { source: string; text?: string; file?: Picked | null; done: (captured: boolean) => void; standalone?: boolean }) {
  const [file, setFile] = createSignal<Picked | null>(props.file ?? null);
  const [busy, setBusy] = createSignal(false);
  let area!: HTMLTextAreaElement;
  let chooser!: HTMLInputElement;
  onMount(() => {
    area.value = props.text ?? "";
    area.focus();
    area.setSelectionRange(area.value.length, area.value.length);
  });

  const take = async (files: FileList | null | undefined) => {
    const f = files?.[0];
    if (!f) return false;
    try {
      setFile(await readFile(f));
    } catch (e) {
      notify(`Not read: ${(e as Error).message}`, "error");
    }
    return true;
  };

  /** A file copied in a file manager, which the desktop app's webview keeps from the page: the
   * app reads it from the clipboard. */
  const takeCopied = async () => {
    try {
      const c = await api.appCopiedFile();
      if (c) setFile(pickedFrom(c.name, c.data));
    } catch (e) {
      notify(`Not read: ${(e as Error).message}`, "error");
    }
  };

  const capture = async () => {
    const text = area.value;
    const f = file();
    if (!text.trim() && !f) return props.done(false);
    setBusy(true);
    try {
      const r = await api.captureAdd({ text, source: props.source, ...(f ? { ext: f.ext, data: f.data } : {}) });
      if (!props.standalone) notify(`Captured into ${r.path.replace(/\/[^/]*$/, "")}`, "info", 2500);
      props.done(true);
    } catch (e) {
      notify(`Not captured: ${(e as Error).message}`, "error");
      setBusy(false);
    }
  };

  return (
    <div
      class="prompt capture-box"
      classList={{ standalone: !!props.standalone }}
      onDragOver={(e) => e.preventDefault()}
      onDrop={(e) => {
        e.preventDefault();
        void take(e.dataTransfer?.files);
      }}
    >
      <div class="prompt-title">Capture into the inbox</div>
      <textarea
        ref={area}
        class="capture-text"
        rows={3}
        placeholder="A thought, a task ([ ] at the start), a link…"
        disabled={busy()}
        onKeyDown={(e) => {
          e.stopPropagation();
          if (e.key === "Enter" && !e.shiftKey && !e.isComposing) {
            e.preventDefault();
            void capture();
          } else if (e.key === "Escape") {
            e.preventDefault();
            props.done(false);
          }
        }}
        onPaste={(e) => {
          const d = e.clipboardData;
          if (!d) return;
          if ([...d.items].some((i) => i.kind === "file")) {
            e.preventDefault();
            void take(d.files);
          } else if (inApp() && copiedFilesHidden(seenIn(d))) {
            e.preventDefault();
            void takeCopied();
          }
        }}
      />
      <Show when={file()}>
        {(f) => (
          <div class="capture-file">
            <Show when={/^(png|jpe?g|gif|webp|bmp|avif|svg|heic)$/.test(f().ext)} fallback={<span>📎 {f().name}</span>}>
              <img src={f().url} alt="" />
            </Show>
            <button class="link" onClick={() => setFile(null)}>
              Remove
            </button>
          </div>
        )}
      </Show>
      <input ref={chooser} type="file" accept="image/*" capture="environment" hidden onChange={(e) => void take(e.currentTarget.files)} />
      <div class="picker-footer">
        <span>↵ capture</span>
        <span>Shift+↵ new line</span>
        <button class="link" onMouseDown={(e) => e.preventDefault()} onClick={() => chooser.click()}>
          📷 a picture
        </button>
        <span>Esc cancel</span>
      </div>
    </div>
  );
}

/** Open the capture box over whatever is open. */
export function quickCapture(source = "ox", text = "", file: Picked | null = null) {
  openModal(() => <CaptureBox source={source} text={text} file={file} done={() => closeModal()} />, undefined, { cls: "capture-modal" });
}

/** The window `ox-desktop --capture` opens: only the capture box, which closes it. */
export function CaptureWindow() {
  const close = () => {
    if (inApp()) void api.appClose().catch(() => window.close());
    else window.close();
  };
  return (
    <div class="capture-window">
      <CaptureBox source="desktop" standalone done={(ok) => (ok ? setTimeout(close, 150) : close())} />
    </div>
  );
}

function activate(ctx: PluginContext) {
  const [status, setStatus] = createSignal<ReviewStatus | null>(null);
  let timer: number | undefined;
  let debounce: number | undefined;
  let off = false;

  const toldKey = () => `ox.review.told:${vault()?.root ?? ""}`;

  const start = () => void openView("review");

  const refresh = async () => {
    let s: ReviewStatus;
    try {
      s = await api.reviewStatus();
    } catch {
      return;
    }
    if (off) return;
    setStatus(s);
    tell(s);
    clearTimeout(timer);
    const ms = untilDue(s);
    // Look again when it falls due (or in an hour at most, for a computer that slept).
    if (ms != null) timer = window.setTimeout(() => void refresh(), Math.min(ms + 1000, 3600e3));
    void native(s);
  };

  /** Say once that a review is due, in Ox and from the system. */
  const tell = (s: ReviewStatus) => {
    let told: string | null = null;
    try {
      told = localStorage.getItem(toldKey());
    } catch {
      // No storage: it may be said again.
    }
    if (!shouldTell(s, told)) return;
    try {
      localStorage.setItem(toldKey(), s.next!);
    } catch {
      // As above.
    }
    const text = `A review is due: ${s.waiting} item${s.waiting === 1 ? "" : "s"} waiting`;
    notify(`📥 ${text}`, "info", 0, [{ label: "Start", run: start }], "review-due");
    if (!ctx.settings().system || typeof Notification === "undefined" || Notification.permission !== "granted") return;
    try {
      const n = new Notification("Ox: time for a review", { body: text, tag: "ox-review" });
      n.onclick = () => {
        window.focus();
        start();
        n.close();
      };
    } catch {
      // A webview without notifications.
    }
  };

  /** On Android, the system's own notification at the next due time, whether Ox is open
   * then or not. */
  const native = async (s: ReviewStatus) => {
    if (!inApp()) return;
    const ms = untilDue(s);
    await api
      .appScheduleReview({ at: ms == null || !ctx.settings().system ? null : Date.now() + ms, title: "Ox: time for a review", text: "What you captured is waiting in the inbox" })
      .catch(() => {});
  };

  ctx.registerView({ id: "review", title: "Review", mount: (el, vctx) => mountReview(el, vctx, ctx, () => void refresh()) });
  ctx.registerCommand(
    { id: "capture:quick", title: "Quick capture into the inbox", run: () => quickCapture() },
    { id: "review:inbox", title: "Review the inbox", run: start },
  );
  ctx.registerStatusItem({
    id: "inbox",
    render: () => statusText(status()),
    onClick: start,
  });

  // What another app shared into Ox, or the launcher's capture shortcut (Android).
  const pending = async () => {
    if (!inApp()) return;
    const p = await api.appPendingCapture().catch(() => null);
    if (!p || off) return;
    for (const s of p.shared) {
      const file = s.data && s.ext ? { ext: s.ext, data: s.data, url: `data:${s.mime ?? "image/*"};base64,${s.data}`, name: s.name ?? `shared.${s.ext}` } : null;
      quickCapture("shared", s.text ?? "", file);
      return;
    }
    if (p.open) quickCapture("android");
    else if (p.review) start();
  };

  const unIndex = onIndexChange(() => {
    clearTimeout(debounce);
    debounce = window.setTimeout(() => void refresh(), 1500);
  });
  const onVisible = () => {
    if (document.visibilityState !== "visible") return;
    void refresh();
    void pending();
  };
  document.addEventListener("visibilitychange", onVisible);
  const unSettings = ctx.onSettingsChange(() => void refresh());
  void refresh();
  void pending();
  ctx.onDisable(() => {
    off = true;
    clearTimeout(timer);
    clearTimeout(debounce);
    unIndex();
    unSettings();
    document.removeEventListener("visibilitychange", onVisible);
    if (inApp()) void api.appScheduleReview({ at: null, title: "", text: "" }).catch(() => {});
  });
}

const DAYS = ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"];

export const inboxPlugin: PluginSpec = {
  id: "inbox",
  name: "Inbox and review",
  description:
    "Capture a thought, a task or a picture into an inbox folder from anywhere (Alt+C, ox capture, sharing on Android), and go through it in a weekly review that puts each item where it belongs.",
  defaultEnabled: true,
  views: [{ id: "review", title: "Review" }],
  settings: [
    { key: "folder", type: "text", name: "Inbox folder", desc: "Where captures go, a note each, named by when they were taken.", default: "Inbox", placeholder: "Inbox" },
    { key: "sources", type: "text", name: "More folders to review", desc: "Folders the review goes through as well, separated by commas, such as Clippings.", default: "", placeholder: "Clippings, Readwise" },
    {
      key: "daily_tasks_after",
      type: "number",
      name: "Open tasks in daily notes",
      desc: "The review takes in the open tasks left in daily notes older than this. 0: none.",
      default: 7,
      min: 0,
      max: 365,
      unit: "days",
    },
    { key: "work_log", type: "text", name: "Work log heading", desc: "The heading in a daily note that a capture marked done goes under.", default: "Work Log", placeholder: "Work Log" },
    {
      key: "review_day",
      type: "select",
      name: "Review day",
      desc: "A review is due each week on this day; never turns the reminder off.",
      default: "monday",
      options: [...DAYS.map((d) => ({ value: d, label: d[0].toUpperCase() + d.slice(1) })), { value: "never", label: "Never" }],
    },
    { key: "review_time", type: "text", name: "Review time", desc: "When on that day the review falls due (24-hour HH:MM).", default: "09:00", placeholder: "09:00" },
    {
      key: "system",
      type: "toggle",
      name: "System notification",
      desc: "Also say that a review is due with a notification from the system: on the desktop while Ox is open, on Android whether it is open or not.",
      default: true,
    },
  ],
  activate,
};

