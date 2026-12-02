// The outer element of a block widget. CodeMirror measures a block widget's height without its
// vertical margins, and a height it gets wrong moves every position below the widget: clicks,
// and Vim's j and k, then land on the wrong lines. So space above and below a block goes in the
// padding of a plain outer element (styled by `cls`), and the widget's own element, with its
// borders and background, goes inside it.

export function blockShell(inner: HTMLElement, cls: string): HTMLElement {
  const shell = document.createElement("div");
  shell.className = `cm-ox-shell ${cls}`;
  shell.append(inner);
  return shell;
}
