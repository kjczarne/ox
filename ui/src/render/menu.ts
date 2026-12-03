// A small context menu drawn outside Solid, for widgets in the editor. It closes on a choice,
// a click elsewhere or Escape.

export interface MenuItem {
  label: string;
  run: () => void;
  disabled?: boolean;
}

let open: { el: HTMLElement; off: () => void } | null = null;

export function closeMenu() {
  open?.off();
  open?.el.remove();
  open = null;
}

/** Show `items` at a point on the screen, kept inside the window. */
export function popupMenu(items: MenuItem[], at: { x: number; y: number }, className = "") {
  closeMenu();
  const menu = document.createElement("div");
  menu.className = `context-menu ${className}`.trim();
  for (const it of items) {
    const b = document.createElement("button");
    b.type = "button";
    b.textContent = it.label;
    b.disabled = !!it.disabled;
    b.onclick = () => {
      closeMenu();
      it.run();
    };
    menu.append(b);
  }
  // Choosing leaves the focus where it was (in a table cell being edited, say).
  menu.addEventListener("mousedown", (e) => {
    e.stopPropagation();
    e.preventDefault();
  });
  document.body.append(menu);
  const r = menu.getBoundingClientRect();
  menu.style.left = `${Math.max(4, Math.min(at.x, window.innerWidth - r.width - 4))}px`;
  menu.style.top = `${Math.max(4, Math.min(at.y, window.innerHeight - r.height - 4))}px`;
  const away = (e: Event) => {
    if (!menu.contains(e.target as Node)) closeMenu();
  };
  const esc = (e: KeyboardEvent) => {
    if (e.key !== "Escape") return;
    e.preventDefault();
    e.stopPropagation();
    closeMenu();
  };
  // At once, so a key pressed straight after cannot slip past. (Listeners added while an event
  // is being dispatched do not hear that event, so the click that opened the menu cannot close
  // it.) On the window, so the keymap's own capture handler cannot stop them.
  window.addEventListener("mousedown", away, true);
  window.addEventListener("keydown", esc, true);
  open = {
    el: menu,
    off: () => {
      window.removeEventListener("mousedown", away, true);
      window.removeEventListener("keydown", esc, true);
    },
  };
}
