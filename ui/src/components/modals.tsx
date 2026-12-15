// Modal pickers and prompts: command palette, quick switcher, heading jump, folder and template
// pickers, text prompts and confirmations. All keyboard driven.

import { noteStem } from "../notekind";
import { createSignal, For, onMount, Show, type JSX } from "solid-js";
import { api, type AgentChange } from "../api";
import { allCommands, getCommand, recentCommandIds, runCommand } from "../commands";
import { HELP } from "../help";
import { headingsOf } from "../editor/outline";
import { rank } from "../fuzzy";
import { bindingsFor, displayBinding } from "../keymap";
import { closeModal, folders, isMac, notify, openModal, recent } from "../state";
import type { Hit } from "../types";
import { createAndOpen, currentEditor, focusActive, notePathFor, openPath, type OpenMode } from "../actions";

export function Highlighted(props: { text: string; indices?: number[] }) {
  const parts = () => {
    const idx = new Set(props.indices ?? []);
    const chars = [...props.text];
    const out: { t: string; m: boolean }[] = [];
    chars.forEach((c, i) => {
      const m = idx.has(i);
      if (out.length && out[out.length - 1].m === m) out[out.length - 1].t += c;
      else out.push({ t: c, m });
    });
    return out;
  };
  return <For each={parts()}>{(p) => (p.m ? <mark>{p.t}</mark> : <>{p.t}</>)}</For>;
}

export interface Row {
  label: string;
  labelIdx?: number[];
  detail?: string;
  detailIdx?: number[];
  hint?: string;
  icon?: string;
}

export type How = "current" | "tab" | "split" | "create";

interface PickerProps<T> {
  placeholder: string;
  source: (q: string) => Promise<T[]> | T[];
  row: (item: T) => Row;
  onPick: (item: T | null, how: How, query: string) => void;
  footer?: JSX.Element;
  empty?: (q: string) => string;
  /** Allow picking with no matching item (e.g. create a note from the query). */
  allowNone?: boolean;
  initial?: string;
}

export function Picker<T>(props: PickerProps<T>) {
  const [items, setItems] = createSignal<T[]>([]);
  const [sel, setSel] = createSignal(0);
  const [q, setQ] = createSignal(props.initial ?? "");
  let input!: HTMLInputElement;
  let list!: HTMLDivElement;
  let req = 0;

  const load = async (query: string) => {
    const my = ++req;
    const r = await props.source(query);
    if (my !== req) return;
    setItems(r);
    setSel(0);
  };

  onMount(() => {
    input.focus();
    input.select();
    void load(q());
  });

  const move = (d: number) => {
    const n = items().length;
    if (!n) return;
    setSel((s) => (s + d + n) % n);
    list.querySelector(`[data-i="${sel()}"]`)?.scrollIntoView({ block: "nearest" });
  };

  const pick = (how: How) => {
    const item = items()[sel()] ?? null;
    if (!item && !props.allowNone) return;
    props.onPick(how === "create" ? null : item, item ? how : "create", q());
  };

  const onKey = (e: KeyboardEvent) => {
    const mod = isMac ? e.metaKey : e.ctrlKey;
    if (e.key === "Escape") {
      e.preventDefault();
      closeModal();
    } else if (e.key === "ArrowDown" || (e.ctrlKey && (e.key === "n" || e.key === "j"))) {
      e.preventDefault();
      move(1);
    } else if (e.key === "ArrowUp" || (e.ctrlKey && (e.key === "p" || e.key === "k"))) {
      e.preventDefault();
      move(-1);
    } else if (e.key === "PageDown") {
      e.preventDefault();
      move(8);
    } else if (e.key === "PageUp") {
      e.preventDefault();
      move(-8);
    } else if (e.key === "Enter") {
      e.preventDefault();
      if (e.altKey && props.allowNone) pick("create");
      else if (mod) pick("tab");
      else if (e.shiftKey) pick("split");
      else pick("current");
    }
    e.stopPropagation();
  };

  return (
    <div class="picker" onKeyDown={onKey}>
      <input
        ref={input}
        class="picker-input"
        placeholder={props.placeholder}
        value={q()}
        spellcheck={false}
        onInput={(e) => {
          setQ(e.currentTarget.value);
          void load(e.currentTarget.value);
        }}
      />
      <div class="picker-list" ref={list}>
        <For each={items()}>
          {(item, i) => {
            const r = props.row(item);
            return (
              <div
                class="picker-row"
                classList={{ selected: i() === sel() }}
                data-i={i()}
                onMouseMove={() => setSel(i())}
                onMouseDown={(e) => {
                  e.preventDefault();
                  setSel(i());
                  pick(e.button === 1 || e.ctrlKey || e.metaKey ? "tab" : "current");
                }}
              >
                <Show when={r.icon}>
                  <span class="picker-icon">{r.icon}</span>
                </Show>
                <span class="picker-label">
                  <Highlighted text={r.label} indices={r.labelIdx} />
                </span>
                <Show when={r.detail}>
                  <span class="picker-detail">
                    <Highlighted text={r.detail!} indices={r.detailIdx} />
                  </span>
                </Show>
                <Show when={r.hint}>
                  <span class="picker-hint">{r.hint}</span>
                </Show>
              </div>
            );
          }}
        </For>
        <Show when={!items().length}>
          <div class="picker-empty">{props.empty?.(q()) ?? "No matches"}</div>
        </Show>
      </div>
      <Show when={props.footer}>
        <div class="picker-footer">{props.footer}</div>
      </Show>
    </div>
  );
}

const modKey = isMac ? "⌘" : "Ctrl";

function howToMode(how: How): OpenMode {
  return how === "tab" ? "tab" : how === "split" ? "split-right" : "current";
}

/** The switcher's mark for a kind of file: none for notes, ◇ HTML, ◫ notebooks, ▫ the rest. */
function kindIcon(k: string): string {
  return k === "markdown" ? "" : k === "html" ? "◇" : k === "notebook" ? "◫" : "▫";
}

export function showSwitcher(initial = "") {
  openModal(() => (
    <Picker<Hit>
      placeholder="Find a note by name, alias, title, ID or heading (note#heading, #heading)"
      initial={initial}
      allowNone
      source={async (q) => (await api.switcher(q, { recent: recent(), limit: 60 })).hits}
      row={(h) => {
        const folder = h.path.includes("/") ? h.path.slice(0, h.path.lastIndexOf("/")) : "";
        if (h.kind === "heading") return { label: h.detail ?? "", labelIdx: h.indices, detail: `${h.name} ${"#".repeat(h.level ?? 1)}`, icon: "#" };
        if (h.kind === "alias") return { label: h.detail ?? "", labelIdx: h.indices, detail: `→ ${h.name}`, icon: "↪" };
        // A note's frontmatter title, or its ID (`[links] id_key`).
        if (h.kind === "title") return { label: h.detail ?? "", labelIdx: h.indices, detail: `→ ${h.name}`, icon: kindIcon(h.file_kind) };
        if (h.kind === "id") return { label: h.detail ?? "", labelIdx: h.indices, detail: `ID → ${h.name}`, icon: "№" };
        if (h.path_indices?.length) {
          const shown = h.path.replace(/\.md$/, "");
          return { label: shown, labelIdx: h.path_indices, icon: kindIcon(h.file_kind) };
        }
        return { label: h.name, labelIdx: h.indices, detail: folder, icon: kindIcon(h.file_kind) };
      }}
      empty={(q) => (q.trim() ? `No match. Enter creates “${q.trim()}”.` : "No notes")}
      onPick={(h, how, q) => {
        closeModal(false);
        if (!h) {
          if (q.trim()) void createAndOpen(notePathFor(q.split("#")[0]), { mode: howToMode(how === "create" ? "current" : how) });
          return;
        }
        void openPath(h.path, { mode: howToMode(how), target: h.kind === "heading" ? { line: h.line } : undefined });
      }}
      footer={
        <>
          <span>↵ open</span>
          <span>{modKey}+↵ new tab</span>
          <span>⇧+↵ split</span>
          <span>Alt+↵ create</span>
        </>
      }
    />
  ));
}

export function showPalette() {
  openModal(() => (
    <Picker
      placeholder="Run a command"
      source={(q) => {
        const recentIds = recentCommandIds();
        const boost = (id: string) => {
          const i = recentIds.indexOf(id);
          return i < 0 ? 0 : (q.trim() ? 40 : 1000) - i;
        };
        const ranked = rank(allCommands(), q, (c) => `${c.title}  ${c.id}`, (c) => boost(c.id));
        if (!q.trim()) ranked.sort((a, b) => boost(b.item.id) - boost(a.item.id) || a.item.title.localeCompare(b.item.title));
        return ranked.map((r) => ({ cmd: r.item, idx: r.indices }));
      }}
      row={({ cmd, idx }) => {
        const titleIdx = idx.filter((i) => i < cmd.title.length);
        const idIdx = idx.filter((i) => i >= cmd.title.length + 2).map((i) => i - cmd.title.length - 2);
        const keys = bindingsFor(cmd.id);
        return { label: cmd.title, labelIdx: titleIdx, detail: cmd.id, detailIdx: idIdx, hint: keys.length ? displayBinding(keys[0]) : undefined };
      }}
      onPick={(item) => {
        closeModal(true);
        if (item) setTimeout(() => void runCommand(item.cmd.id), 0);
      }}
    />
  ));
}

/** Help text with `code` spans and paragraphs, as elements. */
function HelpText(props: { text: string }) {
  return (
    <For each={props.text.split(/\n\s*\n/)}>
      {(para) => (
        <p>
          <For each={para.split(/(`[^`]+`)/)}>{(part) => (part.startsWith("`") && part.endsWith("`") && part.length > 1 ? <code>{part.slice(1, -1)}</code> : <>{part}</>)}</For>
        </p>
      )}
    </For>
  );
}

export function showCommandHelp(id: string) {
  const cmd = getCommand(id);
  if (!cmd) return notify(`Unknown command: ${id}`, "warn");
  const text = cmd.help ?? HELP[id] ?? `${cmd.title}. There is no longer description of this command yet.`;
  const keys = bindingsFor(id);
  openModal(() => {
    let run!: HTMLButtonElement;
    onMount(() => run.focus());
    return (
      <div
        class="help-dialog"
        role="dialog"
        aria-label={`Help: ${cmd.title}`}
        onKeyDown={(e) => {
          e.stopPropagation();
          if (e.key === "Escape") closeModal();
        }}
      >
        <h2>{cmd.title}</h2>
        <div class="help-meta">
          <code>{id}</code>
          <Show when={keys.length} fallback={<span class="help-nokey">No key bound</span>}>
            <For each={keys}>{(k) => <kbd>{displayBinding(k)}</kbd>}</For>
          </Show>
        </div>
        <div class="help-text">
          <HelpText text={text} />
        </div>
        <div class="dialog-buttons">
          <button type="button" class="btn" onClick={() => showHelpPicker()}>
            Another command…
          </button>
          <button type="button" class="btn" onClick={() => closeModal()}>
            Close
          </button>
          <button
            type="button"
            class="btn primary"
            ref={run}
            onClick={() => {
              closeModal(true);
              setTimeout(() => void runCommand(id), 0);
            }}
          >
            Run
          </button>
        </div>
      </div>
    );
  });
}

/** The palette again, to pick the command to explain. */
export function showHelpPicker() {
  openModal(() => (
    <Picker
      placeholder="Help for which command?"
      source={(q) => rank(allCommands(), q, (c) => `${c.title}  ${c.id}`).map((r) => ({ cmd: r.item, idx: r.indices }))}
      row={({ cmd, idx }) => {
        const titleIdx = idx.filter((i) => i < cmd.title.length);
        const idIdx = idx.filter((i) => i >= cmd.title.length + 2).map((i) => i - cmd.title.length - 2);
        return { label: cmd.title, labelIdx: titleIdx, detail: cmd.id, detailIdx: idIdx, icon: "?" };
      }}
      onPick={(item) => {
        if (item) showCommandHelp(item.cmd.id);
        else closeModal();
      }}
    />
  ));
}

export function pickHeading() {
  const ed = currentEditor();
  if (!ed) {
    notify("Open a note first", "warn");
    return;
  }
  const hs = headingsOf(ed.view.state, ed.kind);
  openModal(() => (
    <Picker
      placeholder="Jump to heading"
      source={(q) => rank(hs, q, (h) => h.text).map((r) => ({ h: r.item, idx: r.indices }))}
      row={({ h, idx }) => ({ label: `${" ".repeat(Math.max(0, h.level - 1))}${h.text}`, labelIdx: idx.map((i) => i + Math.max(0, h.level - 1)), hint: "H" + h.level })}
      empty={() => "No headings"}
      onPick={(item) => {
        closeModal(false);
        if (item) ed.jump({ line: item.h.line });
        focusActive();
      }}
    />
  ));
}

export function pickFolder(title: string): Promise<string | null> {
  return new Promise((resolve) => {
    const all = ["", ...folders()];
    openModal(
      () => (
        <Picker
          placeholder={title}
          source={(q) => rank(all, q, (f) => f || "/").map((r) => ({ f: r.item, idx: r.indices }))}
          row={({ f, idx }) => ({ label: f || "/", labelIdx: f ? idx : [], icon: "▸" })}
          onPick={(item) => {
            resolve(item ? item.f : null);
            closeModal();
          }}
        />
      ),
      () => resolve(null),
    );
  });
}

/** Pick one string from a list (fuzzy). */
export function pickFrom(title: string, items: string[]): Promise<string | null> {
  return new Promise((resolve) => {
    openModal(
      () => (
        <Picker
          placeholder={title}
          source={(q) => rank(items, q, (x) => x).map((r) => ({ x: r.item, idx: r.indices }))}
          row={({ x, idx }) => ({ label: x, labelIdx: idx })}
          onPick={(item) => {
            resolve(item ? item.x : null);
            closeModal();
          }}
        />
      ),
      () => resolve(null),
    );
  });
}

export function pickTemplate(placeholder = "Insert template"): Promise<string | null> {
  return new Promise((resolve) => {
    openModal(
      () => (
        <Picker
          placeholder={placeholder}
          source={async (q) => rank(await api.templates(), q, (p) => noteStem(p)).map((r) => ({ p: r.item, idx: r.indices }))}
          row={({ p, idx }) => ({ label: noteStem(p), labelIdx: idx, detail: p.includes("/") ? p.slice(0, p.lastIndexOf("/")) : "" })}
          empty={() => "No templates (set templates.folder in .ox/config.toml, or add .ox/templates/)"}
          onPick={(item) => {
            resolve(item ? item.p : null);
            closeModal();
          }}
        />
      ),
      () => resolve(null),
    );
  });
}

export function promptModal(opts: { title: string; value: string; placeholder?: string; select?: [number, number] }): Promise<string | null> {
  return new Promise((resolve) => {
    openModal(() => {
      let input!: HTMLInputElement;
      onMount(() => {
        input.focus();
        if (opts.select) input.setSelectionRange(opts.select[0], opts.select[1]);
        else input.select();
      });
      const done = (v: string | null) => {
        resolve(v);
        closeModal(v === null);
      };
      return (
        <div class="prompt">
          <div class="prompt-title">{opts.title}</div>
          <input
            ref={input}
            class="picker-input"
            value={opts.value}
            placeholder={opts.placeholder}
            spellcheck={false}
            onKeyDown={(e) => {
              e.stopPropagation();
              if (e.key === "Enter") {
                e.preventDefault();
                done(e.currentTarget.value);
              } else if (e.key === "Escape") {
                e.preventDefault();
                done(null);
              }
            }}
          />
          <div class="picker-footer">
            <span>↵ confirm</span>
            <span>Esc cancel</span>
          </div>
        </div>
      );
    }, () => resolve(null));
  });
}

export function confirmModal(message: string, yesLabel = "Yes"): Promise<boolean> {
  return new Promise((resolve) => {
    openModal(() => {
      let yes!: HTMLButtonElement;
      onMount(() => yes.focus());
      const done = (v: boolean) => {
        resolve(v);
        closeModal();
      };
      return (
        <div
          class="prompt"
          onKeyDown={(e) => {
            e.stopPropagation();
            // The key answers; it must not also be typed into a prompt the answer opens.
            if (e.key === "Escape" || e.key === "n" || e.key === "y") e.preventDefault();
            if (e.key === "Escape" || e.key === "n") done(false);
            if (e.key === "y") done(true);
          }}
        >
          <div class="prompt-title">{message}</div>
          <div class="prompt-buttons">
            <button ref={yes} class="btn primary" onClick={() => done(true)}>
              {yesLabel} <kbd>y</kbd>
            </button>
            <button class="btn" onClick={() => done(false)}>
              No <kbd>n</kbd>
            </button>
          </div>
        </div>
      );
    }, () => resolve(false));
  });
}

/** Every problem the core finds in the vault's notes (frontmatter, schemas, tags); Enter jumps. */
/** The notes agents changed (through MCP or the agent chat) that no commit has named them for
 * yet: this device's record. */
export function showAgentChanges() {
  let all: Promise<AgentChange[]> | null = null;
  const load = () => (all ??= api.agentsChanges().then((r) => r.changes));
  openModal(() => (
    <Picker
      placeholder="Notes agents changed, not committed yet: filter by note or agent"
      source={async (q) => rank(await load(), q, (c) => `${c.path}  ${c.agent}`).map((r) => ({ c: r.item, idx: r.indices }))}
      row={({ c, idx }) => ({
        label: c.path.replace(/\.md$/, ""),
        labelIdx: idx.filter((i) => i < c.path.length - (c.path.endsWith(".md") ? 3 : 0)),
        detail: c.agent,
        hint: agoText(c.time),
        icon: "✎",
      })}
      empty={(q) => (q ? "No matching notes" : "No agent has changed a note since the last commit")}
      onPick={(item, how) => {
        closeModal(false);
        if (item) void openPath(item.c.path, { mode: howToMode(how) });
      }}
    />
  ));
}

const agoText = (seconds: number) => {
  const d = Math.max(0, Date.now() / 1000 - seconds);
  if (d < 60) return "just now";
  if (d < 3600) return `${Math.floor(d / 60)} min ago`;
  if (d < 86400) return `${Math.floor(d / 3600)} h ago`;
  return new Date(seconds * 1000).toLocaleDateString();
};

export function showVaultProblems() {
  let all: Promise<{ path: string; line: number; message: string; severity: string }[]> | null = null;
  const load = () =>
    (all ??= api.lintAll().then((files) => files.flatMap((f) => f.diagnostics.map((d) => ({ path: f.path, line: d.line, message: d.message, severity: d.severity })))));
  openModal(() => (
    <Picker
      placeholder="Problems in the vault: filter by note or message"
      source={async (q) => rank(await load(), q, (p) => `${p.message}  ${p.path}`).map((r) => ({ p: r.item, idx: r.indices }))}
      row={({ p, idx }) => ({
        label: p.message,
        labelIdx: idx.filter((i) => i < p.message.length),
        detail: `${p.path.replace(/\.md$/, "")}:${p.line + 1}`,
        icon: p.severity === "error" ? "●" : "▲",
      })}
      empty={(q) => (q ? "No matching problems" : "No problems in the vault")}
      onPick={(item, how) => {
        closeModal(false);
        if (item) void openPath(item.p.path, { mode: howToMode(how), target: { line: item.p.line } });
      }}
    />
  ));
}
