// Sandboxed HTML: every HTML block or embedded HTML document renders in its own
// <iframe srcdoc>. Without opt-in there are no scripts; the frame is same-origin only so its
// height can be measured (with no scripts it cannot reach anything). With opt-in
// (`<!-- ox:scripts -->` or `scripts: true` in frontmatter) scripts run in an opaque origin
// and report their height by message. Heights are cached by content hash, so a frame that
// scrolls back into view gets its size before it renders.

const heights = new Map<string, number>();
const frames = new Map<string, HTMLIFrameElement>();
let listening = false;

export function hash(s: string): string {
  let h1 = 0xdeadbeef ^ s.length;
  let h2 = 0x41c6ce57 ^ s.length;
  for (let i = 0; i < s.length; i++) {
    const c = s.charCodeAt(i);
    h1 = Math.imul(h1 ^ c, 2654435761);
    h2 = Math.imul(h2 ^ c, 1597334677);
  }
  h1 = Math.imul(h1 ^ (h1 >>> 16), 2246822507) ^ Math.imul(h2 ^ (h2 >>> 13), 3266489909);
  h2 = Math.imul(h2 ^ (h2 >>> 16), 2246822507) ^ Math.imul(h1 ^ (h1 >>> 13), 3266489909);
  return (h2 >>> 0).toString(36) + (h1 >>> 0).toString(36);
}

export function cachedHeight(key: string): number | undefined {
  return heights.get(key);
}

export function rememberHeight(key: string, h: number) {
  if (h > 0) heights.set(key, h);
}

export function optsIntoScripts(html: string): boolean {
  if (/<!--\s*ox:scripts\s*-->/i.test(html)) return true;
  const fm = /<script\b[^>]*id=["']?frontmatter["']?[^>]*>([\s\S]*?)<\/script>/i.exec(html);
  return !!fm && /^\s*(ox_scripts|scripts)\s*:\s*true\s*$/m.test(fm[1]);
}

function listen() {
  if (listening) return;
  listening = true;
  window.addEventListener("message", (e) => {
    const d = e.data;
    if (!d || typeof d !== "object" || typeof d.oxFrame !== "string") return;
    const f = frames.get(d.oxFrame);
    if (!f || e.source !== f.contentWindow) return;
    if (typeof d.height === "number") {
      const h = Math.ceil(d.height);
      f.style.height = `${h}px`;
      rememberHeight(f.dataset.key!, h);
    }
    if (d.action) f.dispatchEvent(new CustomEvent("ox-frame-action", { detail: d }));
    if (typeof d.snapshot === "string") f.dispatchEvent(new CustomEvent("ox-frame-snapshot", { detail: d.snapshot }));
  });
}

const HEIGHT_REPORTER = (id: string) =>
  `<script>(function(){var id=${JSON.stringify(id)};function r(){parent.postMessage({oxFrame:id,height:Math.ceil(document.documentElement.getBoundingClientRect().height)},"*")}addEventListener("load",r);if(window.ResizeObserver)new ResizeObserver(r).observe(document.documentElement);r()})()</script>`;

/** Lets the editor copy what a script frame shows (for exports). */
const SNAPSHOT_REPLIER = (id: string) =>
  `<script>(function(){var id=${JSON.stringify(id)};addEventListener("message",function(e){if(e.source===parent&&e.data&&e.data.oxSnapshot===id)parent.postMessage({oxFrame:id,snapshot:document.documentElement.outerHTML},"*")})})()</script>`;

/** The document a frame shows now, as HTML (null if it does not answer). */
export function snapshotFrame(f: HTMLIFrameElement, timeout = 3000): Promise<string | null> {
  const id = f.dataset.frameId;
  if (!id) {
    try {
      return Promise.resolve(f.contentDocument?.documentElement.outerHTML ?? null);
    } catch {
      return Promise.resolve(null);
    }
  }
  return new Promise((resolve) => {
    const done = (v: string | null) => {
      clearTimeout(timer);
      f.removeEventListener("ox-frame-snapshot", on);
      resolve(v);
    };
    const on = (e: Event) => done((e as CustomEvent).detail as string);
    const timer = setTimeout(() => done(null), timeout);
    f.addEventListener("ox-frame-snapshot", on);
    f.contentWindow?.postMessage({ oxSnapshot: id }, "*");
  });
}

function withBase(html: string, extraHead = ""): string {
  const head = `<base target="_blank">${extraHead}`;
  if (/<head[^>]*>/i.test(html)) return html.replace(/<head[^>]*>/i, (m) => m + head);
  if (/<html[^>]*>/i.test(html)) return html.replace(/<html[^>]*>/i, (m) => `${m}<head>${head}</head>`);
  return `<!doctype html><html><head><meta charset="utf-8">${head}</head><body>${html}</body></html>`;
}

export interface FrameOpts {
  /** Allow scripts (opaque origin). */
  scripts: boolean;
  /** Size the frame to its content. */
  autoHeight: boolean;
  /** Extra markup for <head> (styles). */
  head?: string;
  /** Script appended to the body (for query views); gets the frame's message ID. Implies scripts. */
  tail?: (frameId: string) => string;
  /** Cache key for the height (defaults to a hash of the content). */
  key?: string;
}

/** Create a sandboxed frame showing `html`. */
export function createFrame(html: string, opts: FrameOpts): HTMLIFrameElement {
  listen();
  const key = opts.key ?? hash(html);
  const f = document.createElement("iframe");
  f.className = "ox-frame";
  f.dataset.key = key;
  const scripts = opts.scripts || !!opts.tail;
  const id = `f${Math.random().toString(36).slice(2)}`;
  f.setAttribute(
    "sandbox",
    scripts ? "allow-scripts allow-popups allow-popups-to-escape-sandbox" : "allow-same-origin allow-popups allow-popups-to-escape-sandbox",
  );
  f.setAttribute("referrerpolicy", "no-referrer");
  const h = heights.get(key);
  if (opts.autoHeight) f.style.height = `${h ?? 120}px`;
  let doc = withBase(html, opts.head ?? "");
  if (scripts) {
    frames.set(id, f);
    const tail = (opts.tail?.(id) ?? "") + (opts.autoHeight ? HEIGHT_REPORTER(id) : "") + SNAPSHOT_REPLIER(id);
    doc = /<\/body>/i.test(doc) ? doc.replace(/<\/body>(?![\s\S]*<\/body>)/i, `${tail}</body>`) : doc + tail;
    f.dataset.frameId = id;
  } else if (opts.autoHeight) {
    f.addEventListener("load", () => {
      const d = f.contentDocument;
      if (!d) return;
      const measure = () => {
        // The document's own height (scrollHeight would never shrink below the frame's).
        const nh = Math.ceil(d.documentElement.getBoundingClientRect().height);
        if (nh > 0) {
          f.style.height = `${nh}px`;
          rememberHeight(key, nh);
        }
      };
      measure();
      try {
        new ResizeObserver(measure).observe(d.documentElement);
      } catch {}
    });
  }
  f.srcdoc = doc;
  return f;
}

/** Forget a frame created with scripts (call when it is removed). */
export function releaseFrame(f: HTMLIFrameElement) {
  if (f.dataset.frameId) frames.delete(f.dataset.frameId);
}

/** Mount the frame only while its placeholder is near the viewport. */
export function lazyFrame(container: HTMLElement, make: () => HTMLIFrameElement, key: string, fallbackHeight = 120) {
  let frame: HTMLIFrameElement | null = null;
  const placeholder = () => {
    container.style.minHeight = `${cachedHeight(key) ?? fallbackHeight}px`;
  };
  placeholder();
  const io = new IntersectionObserver(
    (entries) => {
      for (const e of entries) {
        if (e.isIntersecting && !frame) {
          frame = make();
          container.append(frame);
          container.style.minHeight = "";
        } else if (!e.isIntersecting && frame) {
          const h = frame.getBoundingClientRect().height;
          if (h > 0) rememberHeight(key, h);
          releaseFrame(frame);
          frame.remove();
          frame = null;
          placeholder();
        }
      }
    },
    { rootMargin: "600px 0px" },
  );
  io.observe(container);
  return () => {
    io.disconnect();
    if (frame) releaseFrame(frame);
  };
}
