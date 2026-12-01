// HTML from widgets (the HTML and HTMLMath widgets' values), made safe to put in Ox's page:
// rebuilt from allowed elements and attributes only. No scripts, event handlers, styles sheets,
// frames, forms or SVG; links and images only to web, mail and data-image addresses.

const TAGS = new Set(
  "a abbr b bdi bdo blockquote br caption center cite code col colgroup dd del details dfn div dl dt em figcaption figure font h1 h2 h3 h4 h5 h6 hr i img ins kbd label li mark ol p pre q s samp small span strong sub summary sup table tbody td tfoot th thead time tr u ul var wbr".split(" "),
);
const ATTRS = new Set(["title", "class", "style", "dir", "lang", "align", "valign", "colspan", "rowspan", "width", "height", "color", "size", "start", "type", "open", "datetime"]);
const DROP_WITH_CONTENT = new Set(["SCRIPT", "STYLE", "TEMPLATE", "IFRAME", "OBJECT", "EMBED", "NOSCRIPT", "SVG", "MATH", "TEXTAREA", "SELECT", "BUTTON", "INPUT", "FORM", "LINK", "META", "BASE", "HEAD", "TITLE"]);

/** Web addresses only (a relative one would point into Ox): links also to mail and anchors,
 * images also as data. */
export function safeUrl(u: string, image: boolean): boolean {
  const s = u.trim().toLowerCase();
  if (image) return /^https?:\/\//.test(s) || (s.startsWith("data:image/") && !s.startsWith("data:image/svg"));
  return /^(https?:\/\/|mailto:|#)/.test(s);
}

export function safeStyle(s: string): boolean {
  return !/expression\s*\(|javascript:|@import|behavior\s*:|-moz-binding|position\s*:\s*fixed/i.test(s);
}

/** `html` with only what is allowed in it. */
export function sanitizeHtml(html: string): string {
  const src = new DOMParser().parseFromString(`<body>${html}</body>`, "text/html");
  const out = document.implementation.createHTMLDocument("");
  const copy = (n: Node, into: Node) => {
    if (n.nodeType === Node.TEXT_NODE) {
      into.appendChild(out.createTextNode(n.textContent ?? ""));
      return;
    }
    if (n.nodeType !== Node.ELEMENT_NODE) return;
    const e = n as Element;
    const tag = e.tagName.toUpperCase();
    if (DROP_WITH_CONTENT.has(tag)) return;
    const name = e.tagName.toLowerCase();
    if (!TAGS.has(name)) {
      // Unknown elements go; their text stays.
      for (const c of Array.from(e.childNodes)) copy(c, into);
      return;
    }
    // An image only with an address it may load.
    if (name === "img" && !safeUrl(e.getAttribute("src") ?? "", true)) return;
    const c = out.createElement(name);
    for (const a of Array.from(e.attributes)) {
      const k = a.name.toLowerCase();
      if (ATTRS.has(k)) {
        if (k === "style" && !safeStyle(a.value)) continue;
        c.setAttribute(k, a.value);
      } else if (k === "href" && name === "a" && safeUrl(a.value, false)) {
        c.setAttribute("href", a.value);
        c.setAttribute("target", "_blank");
        c.setAttribute("rel", "noopener noreferrer");
      } else if ((k === "src" && name === "img" && safeUrl(a.value, true)) || (k === "alt" && name === "img")) {
        c.setAttribute(k, a.value);
      }
    }
    for (const ch of Array.from(e.childNodes)) copy(ch, c);
    into.appendChild(c);
  };
  const wrap = out.createElement("div");
  for (const ch of Array.from(src.body.childNodes)) copy(ch, wrap);
  return wrap.innerHTML;
}
