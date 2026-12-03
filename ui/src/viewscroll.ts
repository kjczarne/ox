// Where a file shown by a plugin (a board, a database) is scrolled to, kept per tab. Such a view
// is built afresh each time its tab shows, so the parts that were scrolled (a table moved
// sideways, a list of cards moved down) are put back once they are drawn and long enough again.

interface Spot {
  top: number;
  left: number;
  cls: string;
}

/** By tab and the file or view it shows, then by the scrolled element's path from the view. */
const kept = new Map<string, Map<string, Spot>>();

const keyOf = (tabId: string, path: string) => `${tabId}\n${path}`;

/** The child indexes from `root` down to `el` ("" for `root` itself). */
function pathTo(root: Element, el: Element): string | null {
  const out: number[] = [];
  for (let n: Element = el; n !== root; ) {
    const p = n.parentElement;
    if (!p) return null;
    out.push(Array.prototype.indexOf.call(p.children, n) as number);
    n = p;
  }
  return out.reverse().join("/");
}

function at(root: Element, path: string): Element | null {
  let n: Element | null = root;
  if (path) for (const i of path.split("/")) n = n?.children[Number(i)] ?? null;
  return n;
}

/** The element's first class (its part of the view), not the states it may be in. */
const classOf = (el: Element) => el.classList[0] ?? "";

/** Follow scrolling in `root`, the view of `path` in tab `tabId`, and scroll it back to where it
 * was when this tab last showed it. Returns the function that stops following. */
export function keepScroll(tabId: string, path: string, root: HTMLElement): () => void {
  const key = keyOf(tabId, path);
  const spots = kept.get(key) ?? new Map<string, Spot>();
  kept.set(key, spots);
  // Still to put back. Given up when the user scrolls or the view scrolls itself (to a card it
  // was asked to show, say), or after a few seconds.
  const pending = new Map(spots);
  let observer: MutationObserver | null = null;
  let timer = 0;
  const done = () => {
    pending.clear();
    observer?.disconnect();
    observer = null;
    clearTimeout(timer);
  };
  const restore = (last = false) => {
    for (const [p, s] of pending) {
      const el = at(root, p);
      if (!el || classOf(el) !== s.cls) continue;
      const room = el.scrollHeight - el.clientHeight >= s.top - 1 && el.scrollWidth - el.clientWidth >= s.left - 1;
      if (!room && !last) continue;
      pending.delete(p);
      el.scrollTop = s.top;
      el.scrollLeft = s.left;
    }
    if (!pending.size || last) done();
  };
  const onScroll = (e: Event) => {
    const el = e.target;
    if (!(el instanceof Element) || !root.contains(el)) return;
    const p = pathTo(root, el);
    if (p == null) return;
    pending.delete(p);
    if (el.scrollTop > 0 || el.scrollLeft > 0) spots.set(p, { top: el.scrollTop, left: el.scrollLeft, cls: classOf(el) });
    else spots.delete(p);
  };
  const interrupt = () => done();
  root.addEventListener("scroll", onScroll, true);
  for (const t of ["wheel", "pointerdown", "keydown", "touchstart"]) root.addEventListener(t, interrupt, { capture: true, passive: true });
  if (pending.size) {
    observer = new MutationObserver(() => restore());
    observer.observe(root, { childList: true, subtree: true });
    requestAnimationFrame(() => restore());
    timer = window.setTimeout(() => restore(true), 3000);
  }
  return () => {
    done();
    root.removeEventListener("scroll", onScroll, true);
    for (const t of ["wheel", "pointerdown", "keydown", "touchstart"]) root.removeEventListener(t, interrupt, { capture: true });
  };
}

/** A closed tab's places are forgotten. */
export function forgetScroll(tabId: string) {
  for (const k of [...kept.keys()]) if (k.startsWith(`${tabId}\n`)) kept.delete(k);
}
